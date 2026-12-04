use std::sync::Arc;
use std::time::Duration;

use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::MainThreadMarker;
use tokio::sync::oneshot::{self, Sender};
use tokio::time;

use super::caller_thread::CallerThread;
use super::main_thread::{MainThread, NO_EVENT_LOOP};
use crate::WebviewError;

/// A session's state on the main thread, reached from any thread through jobs on the main
/// dispatch queue, which the main thread's run loop serves.
pub(crate) struct UiThread<T: 'static> {
    /// The state, shared with the jobs still queued; `None` only while it is dropped.
    state: Option<Arc<MainThreadBound<T>>>,
}

impl<T: 'static> UiThread<T> {
    /// Creates the state on the main thread with `make_state` and returns once it exists, waiting
    /// at most `timeout`. From another thread it first looks for the main thread's run loop for a
    /// second at most, and fails when it never sees it run.
    pub(crate) async fn start(
        timeout: Duration,
        make_state: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Self, WebviewError> {
        MainThread::wait_until_reachable(timeout).await?;
        let (ready_sender, ready_receiver) = oneshot::channel();
        DispatchQueue::main().exec_async(move || {
            MainThread::run_with_marker(|mtm| Self::create(mtm, make_state, ready_sender));
        });
        match CallerThread::wait_serving_windows(time::timeout(timeout, ready_receiver)).await {
            Ok(Ok(ui_thread)) => Ok(ui_thread),
            Ok(Err(_)) => Err(WebviewError::unavailable(NO_EVENT_LOOP)),
            Err(_) => Err(MainThread::start_timeout_error(timeout)),
        }
    }

    /// Queues `job` to run with the state on the main thread, after the jobs queued before it.
    pub(crate) fn queue_job(&self, job: impl FnOnce(&T) + Send + 'static) {
        if let Some(state) = &self.state {
            let state = Arc::clone(state);
            DispatchQueue::main().exec_async(move || MainThread::run_with_state(state, job));
        }
    }

    /// Creates the state with `make_state` on the main thread and sends its handle through
    /// `ready_sender`; when the caller stopped waiting, the handle is dropped here, which queues
    /// the state's drop.
    fn create(mtm: MainThreadMarker, make_state: impl FnOnce() -> T, ready_sender: Sender<Self>) {
        let state = MainThreadBound::new(make_state(), mtm);
        let _ = ready_sender.send(Self {
            state: Some(Arc::new(state)),
        });
    }
}

impl<T: 'static> Drop for UiThread<T> {
    fn drop(&mut self) {
        if let Some(state) = self.state.take() {
            DispatchQueue::main().exec_async(move || MainThread::drop_state(state));
        }
    }
}
