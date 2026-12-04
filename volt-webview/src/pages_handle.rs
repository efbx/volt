use std::fmt::{self, Debug};
use std::future::Future;
use std::time::Duration;
#[cfg(any(test, target_os = "macos"))]
use std::time::Instant;

use tokio::runtime::Handle;
use tokio::sync::oneshot::{self, Receiver};
use tokio::time::{self, Timeout};
use volt_browser::Settings;

use crate::WebviewError;
use crate::pages::{AnswerSender, Pages};
use crate::panic::Panic;
use crate::platform::{CallerThread, PageSettings, UiThread};

/// The handle through which any thread reaches a session's pages, which stay on the one thread
/// that may touch their windows. It holds the most a call waits and the Tokio runtime whose timers
/// the calls use.
pub(crate) struct PagesHandle {
    /// The thread the pages live on.
    ui_thread: UiThread<Pages>,
    /// The most any call waits for its answer.
    timeout: Duration,
    /// The runtime the session was launched in, whose timers bound every call, so that a page
    /// can be used from any executor while that runtime runs.
    runtime: Handle,
}

impl Debug for PagesHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PagesHandle")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl PagesHandle {
    /// Reaches the thread that may touch webviews and puts a session's pages there, as `settings`
    /// say, waiting at most `settings.timeout`.
    pub(crate) async fn start(settings: &Settings) -> Result<Self, WebviewError> {
        let runtime = Handle::try_current().map_err(|_| WebviewError::NoRuntime)?;
        let timeout = settings.timeout;
        let page_settings = PageSettings {
            visible: settings.visible,
            user_agent: settings.user_agent.clone(),
        };
        let ui_thread = UiThread::start(timeout, move || Pages::new(page_settings)).await?;
        Ok(Self {
            ui_thread,
            timeout,
            runtime,
        })
    }

    /// Runs `job` with the pages on their thread and waits, at most the handle's timeout, for the
    /// answer it sends through its answer sender.
    pub(crate) async fn call<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Pages, AnswerSender<T>) + Send + 'static,
    ) -> Result<T, WebviewError> {
        self.call_with_timeout(self.timeout, job).await
    }

    /// Runs `job` with the pages on their thread and waits, at most `timeout`, for the answer it
    /// sends through its answer sender. A job whose caller stopped waiting before the job's turn
    /// came, as after a timeout while the thread was busy, never runs, so that it neither opens a
    /// window nobody waits for nor replaces a live caller's goto. A job that panics drops its
    /// answer sender, so the call fails with [`WebviewError::Closed`].
    pub(crate) async fn call_with_timeout<T: Send + 'static>(
        &self,
        timeout: Duration,
        job: impl FnOnce(&Pages, AnswerSender<T>) + Send + 'static,
    ) -> Result<T, WebviewError> {
        let answer = self.start_call(job);
        match CallerThread::wait_serving_windows(self.bounded(timeout, answer)).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => Err(WebviewError::Closed),
            Err(_) => Err(WebviewError::Timeout(timeout)),
        }
    }

    /// Runs `job` with the pages on their thread and waits, at most the handle's timeout, for the
    /// answer it sends through its answer sender, running `check` with the pages after every
    /// `pause` for as long as the answer is still to come.
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) async fn call_with_checks<T: Send + 'static>(
        &self,
        pause: Duration,
        job: impl FnOnce(&Pages, AnswerSender<T>) + Send + 'static,
        check: impl Fn(&Pages) + Clone + Send + 'static,
    ) -> Result<T, WebviewError> {
        let mut answer = self.start_call(job);
        let start = Instant::now();
        loop {
            let Some(left) = self.timeout.checked_sub(start.elapsed()) else {
                return Err(WebviewError::Timeout(self.timeout));
            };
            let wait = self.bounded(pause.min(left), &mut answer);
            match CallerThread::wait_serving_windows(wait).await {
                Ok(Ok(outcome)) => return outcome,
                Ok(Err(_)) => return Err(WebviewError::Closed),
                Err(_) => self.run_without_waiting(check.clone()),
            }
        }
    }

    /// Runs `job` with the pages on their thread and waits, at most the handle's timeout, for
    /// what it returns.
    pub(crate) async fn call_answered_at_once<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Pages) -> Result<T, WebviewError> + Send + 'static,
    ) -> Result<T, WebviewError> {
        self.call(move |pages, answer_sender| {
            let _ = answer_sender.send(job(pages));
        })
        .await
    }

    /// Closes every page of the session on their thread, without waiting.
    pub(crate) fn close_all(&self) {
        self.run_without_waiting(Pages::close_all);
    }

    /// Hands `job` to the pages' thread and returns where the answer it sends through its answer
    /// sender arrives. The job runs only while that answer is still awaited.
    fn start_call<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Pages, AnswerSender<T>) + Send + 'static,
    ) -> Receiver<Result<T, WebviewError>> {
        let (answer_sender, answer) = oneshot::channel();
        self.ui_thread.queue_job(move |pages| {
            if !answer_sender.is_closed() {
                Panic::catch(|| job(pages, answer_sender));
            }
        });
        answer
    }

    /// Hands `job` to the pages' thread, without waiting.
    fn run_without_waiting(&self, job: impl FnOnce(&Pages) + Send + 'static) {
        self.ui_thread.queue_job(move |pages| {
            Panic::catch(|| job(pages));
        });
    }

    /// Returns `future` bounded by `timeout` on the runtime's timers, whichever executor polls
    /// it.
    fn bounded<F: Future>(&self, timeout: Duration, future: F) -> Timeout<F> {
        let _entered = self.runtime.enter();
        time::timeout(timeout, future)
    }
}
