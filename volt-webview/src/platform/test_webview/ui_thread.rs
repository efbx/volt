use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time;

use crate::WebviewError;
use crate::platform::job::Job;

/// The UI thread of unit tests: a thread of its own that runs jobs in order with the state they
/// share, and drops that state there once every handle is gone.
pub(crate) struct UiThread<T> {
    /// Where jobs go.
    job_sender: Sender<Job<T>>,
}

impl<T: 'static> UiThread<T> {
    /// Starts the thread, creates its state there with `make_state` and waits, at most `timeout`,
    /// until it has.
    pub(crate) async fn start(
        timeout: Duration,
        make_state: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Self, WebviewError> {
        let (job_sender, job_receiver) = mpsc::channel();
        let (ready_sender, ready_receiver) = oneshot::channel();
        thread::spawn(move || Self::serve(make_state, ready_sender, &job_receiver));
        time::timeout(timeout, ready_receiver)
            .await
            .map_err(|_| WebviewError::Timeout(timeout))?
            .map_err(|_| WebviewError::Closed)?;
        Ok(Self { job_sender })
    }

    /// Queues `job` to run on the thread after the jobs before it, or drops it once the thread is
    /// gone.
    pub(crate) fn queue_job(&self, job: impl FnOnce(&T) + Send + 'static) {
        let _ = self.job_sender.send(Box::new(job));
    }

    /// Creates the state, reports that it exists, then runs every job until no handle is left.
    fn serve(
        make_state: impl FnOnce() -> T,
        ready_sender: oneshot::Sender<()>,
        job_receiver: &Receiver<Job<T>>,
    ) {
        let state = make_state();
        let _ = ready_sender.send(());
        for job in job_receiver {
            job(&state);
        }
    }
}
