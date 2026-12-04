use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::Builder;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time;

use super::win32::{MessageQueue, ThreadWaker};
use crate::WebviewError;
use crate::platform::job::Job;

/// The name of every session's window thread.
const THREAD_NAME: &str = "volt-webview";
/// Why no session can start when its window thread cannot.
const NO_THREAD: &str = "the window thread could not start";

/// A session's state on a window thread of its own, which runs a Win32 message loop for the
/// session's windows and webviews, so that nothing depends on the program's own threads.
pub(crate) struct UiThread<T: 'static> {
    /// Where jobs go.
    job_sender: Sender<Job<T>>,
    /// Set once the session's last handle is gone, so that the thread starts no further job.
    is_ending: Arc<AtomicBool>,
    /// Wakes the thread from any thread.
    waker: ThreadWaker,
}

impl<T: 'static> UiThread<T> {
    /// Starts the session's window thread, creates the state there with `make_state` and returns
    /// once it exists, waiting at most `timeout`.
    pub(crate) async fn start(
        timeout: Duration,
        make_state: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Self, WebviewError> {
        let (job_sender, job_receiver) = mpsc::channel();
        let (ready_sender, ready_receiver) = oneshot::channel();
        let is_ending = Arc::new(AtomicBool::new(false));
        let job_loop = JobLoop {
            job_receiver,
            is_ending: Arc::clone(&is_ending),
        };
        let thread = Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || job_loop.run(make_state, ready_sender))
            .map_err(|_| WebviewError::unavailable(NO_THREAD))?;
        let ui_thread = Self {
            job_sender,
            is_ending,
            waker: ThreadWaker::new(thread),
        };
        match time::timeout(timeout, ready_receiver).await {
            Ok(Ok(())) => Ok(ui_thread),
            Ok(Err(_)) => Err(WebviewError::unavailable(NO_THREAD)),
            Err(_) => Err(WebviewError::Timeout(timeout)),
        }
    }

    /// Queues `job` to run with the state on the window thread, after the jobs queued before it.
    pub(crate) fn queue_job(&self, job: impl FnOnce(&T) + Send + 'static) {
        if self.job_sender.send(Box::new(job)).is_ok() {
            self.waker.wake();
        }
    }
}

impl<T: 'static> Drop for UiThread<T> {
    fn drop(&mut self) {
        self.is_ending.store(true, Ordering::Release);
        self.waker.end_message_loop();
    }
}

/// The loop a session's window thread runs: it takes the jobs the thread receives and the messages
/// of its windows until the session ends.
struct JobLoop<T> {
    /// Where jobs arrive.
    job_receiver: Receiver<Job<T>>,
    /// Set once the session's last handle is gone.
    is_ending: Arc<AtomicBool>,
}

impl<T> JobLoop<T> {
    /// Creates the thread's message queue, creates the state with `make_state`, reports through
    /// `ready_sender`, then serves jobs until the session ends.
    fn run(self, make_state: impl FnOnce() -> T, ready_sender: oneshot::Sender<()>) {
        let mut queue = MessageQueue::create();
        let state = make_state();
        if ready_sender.send(()).is_ok() {
            self.serve(&state, &mut queue);
        }
    }

    /// Runs every job that arrived before each wait for a window message, so that a wake-up that
    /// a nested message loop of the webview swallowed never strands a job, until the session ends
    /// or a quit message arrives.
    fn serve(&self, state: &T, queue: &mut MessageQueue) {
        while self.run_jobs(state).is_continue() && queue.wait_for_message() {
            queue.dispatch_message();
        }
    }

    /// Runs every job in the channel with `state`, stopping once the session ends.
    fn run_jobs(&self, state: &T) -> ControlFlow<()> {
        while let Some(job) = self.next_job()? {
            job(state);
        }
        ControlFlow::Continue(())
    }

    /// Returns the next job, none when the channel is empty, or the end of the session.
    fn next_job(&self) -> ControlFlow<(), Option<Job<T>>> {
        if self.is_ending.load(Ordering::Acquire) {
            return ControlFlow::Break(());
        }
        match self.job_receiver.try_recv() {
            Ok(job) => ControlFlow::Continue(Some(job)),
            Err(TryRecvError::Empty) => ControlFlow::Continue(None),
            Err(TryRecvError::Disconnected) => ControlFlow::Break(()),
        }
    }
}
