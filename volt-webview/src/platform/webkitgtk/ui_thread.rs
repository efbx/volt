use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time;

use super::gtk_thread::GtkThread;
use super::pending_session::PendingSession;
use crate::WebviewError;
use crate::platform::job::Job;

/// Why no session can start without the socket pair that wakes the GTK thread.
const NO_WAKE_SOCKETS: &str = "the session's wake-up socket could not be made";
/// Why a session got no answer from the thread that runs GTK.
const NOT_SERVED: &str = "the thread that runs GTK dropped the session";

/// A session's state on the thread that runs GTK, which owns `GLib`'s default main context: the
/// program's own GTK thread when GTK runs through gtk-rs, otherwise one this crate starts once
/// for the rest of the process. Jobs go through a channel and wake that thread through a socket
/// that its main loop watches, so that the thread never polls a future of this crate.
pub(crate) struct UiThread<T: 'static> {
    /// Where jobs go.
    job_sender: Sender<Job<T>>,
    /// The end of the socket pair this side writes a byte to for every job; dropping it tells
    /// the GTK thread that the session's last handle is gone.
    wake_sender: UnixStream,
}

impl<T: 'static> UiThread<T> {
    /// Hands the session to the thread that runs GTK, starting that thread when nothing runs GTK
    /// yet, creates the state there with `make_state` and returns once it exists, waiting at most
    /// `timeout`.
    pub(crate) async fn start(
        timeout: Duration,
        make_state: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Self, WebviewError> {
        let (job_sender, job_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) =
            Self::wake_sockets().map_err(|_| WebviewError::unavailable(NO_WAKE_SOCKETS))?;
        let (ready_sender, ready_receiver) = oneshot::channel();
        GtkThread::hand_over(PendingSession {
            job_receiver,
            wake_receiver,
            make_state,
            ready_sender,
        })?;
        let ui_thread = Self {
            job_sender,
            wake_sender,
        };
        match time::timeout(timeout, ready_receiver).await {
            Ok(Ok(Ok(()))) => Ok(ui_thread),
            Ok(Ok(Err(error))) => Err(error),
            Ok(Err(_)) => Err(WebviewError::unavailable(NOT_SERVED)),
            Err(_) => Err(WebviewError::Timeout(timeout)),
        }
    }

    /// Queues `job` to run with the state on the GTK thread, after the jobs queued before it.
    pub(crate) fn queue_job(&self, job: impl FnOnce(&T) + Send + 'static) {
        if self.job_sender.send(Box::new(job)).is_ok() {
            let _ = (&self.wake_sender).write_all(&[1]);
        }
    }

    /// Returns the two ends of a socket pair, neither of which ever blocks: a full socket already
    /// holds a byte that wakes the GTK thread.
    fn wake_sockets() -> io::Result<(UnixStream, UnixStream)> {
        let (wake_sender, wake_receiver) = UnixStream::pair()?;
        wake_sender.set_nonblocking(true)?;
        wake_receiver.set_nonblocking(true)?;
        Ok((wake_sender, wake_receiver))
    }
}
