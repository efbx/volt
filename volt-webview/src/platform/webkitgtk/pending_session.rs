use std::os::unix::net::UnixStream;
use std::sync::mpsc::Receiver;

use tokio::sync::oneshot::Sender;

use super::gtk_start::GtkStart;
use super::served_session::ServedSession;
use crate::WebviewError;
use crate::platform::job::Job;

/// A session waiting to be served on the thread that runs GTK.
pub(super) struct PendingSession<T, M> {
    /// Where the session's jobs arrive.
    pub(super) job_receiver: Receiver<Job<T>>,
    /// The end of the socket pair the GTK thread watches.
    pub(super) wake_receiver: UnixStream,
    /// Creates the session's state on the GTK thread.
    pub(super) make_state: M,
    /// Tells the caller that the session is ready, or why it is not.
    pub(super) ready_sender: Sender<Result<(), WebviewError>>,
}

impl<T: 'static, M: FnOnce() -> T + Send + 'static> PendingSession<T, M> {
    /// Starts serving the session on this thread, which owns the default context, unless its
    /// caller stopped waiting, and tells the caller how that went.
    pub(super) fn start_serving(self) {
        if self.is_abandoned() {
            return;
        }
        let outcome = GtkStart::ensure_initialized().map(|()| {
            let state = (self.make_state)();
            ServedSession::attach_to_main_loop(state, self.job_receiver, self.wake_receiver);
        });
        let _ = self.ready_sender.send(outcome);
    }

    /// Whether the caller stopped waiting for the session.
    pub(super) fn is_abandoned(&self) -> bool {
        self.ready_sender.is_closed()
    }

    /// Tells the caller that GTK could not start, for the reason `error` gives.
    pub(super) fn fail(self, error: WebviewError) {
        let _ = self.ready_sender.send(Err(error));
    }
}
