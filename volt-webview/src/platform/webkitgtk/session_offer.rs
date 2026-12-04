use std::ops::ControlFlow;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gtk::glib::{self, MainContext, MainContextAcquireGuard};

use super::gtk_start::GtkStart;
use super::pending_session::PendingSession;
use crate::panic::Panic;

/// How long a session waits for a thread that already serves the default main context to pick
/// it up, each round, before it tries to become that thread.
const PICKUP_TIMEOUT: Duration = Duration::from_millis(250);

/// A session offered to whichever thread serves the default context first.
pub(super) struct SessionOffer<T, M> {
    /// The session, until a thread takes it.
    session: Arc<Mutex<Option<PendingSession<T, M>>>>,
    /// Told when a thread has run the offer.
    pickup_receiver: Receiver<()>,
}

/// A session taken back, with the guard of the default context under which GTK starts.
type ReturnedSession<'a, T, M> = (PendingSession<T, M>, MainContextAcquireGuard<'a>);

impl<T: 'static, M: FnOnce() -> T + Send + 'static> SessionOffer<T, M> {
    /// Makes the offer: queues a job on the default context that takes `session` and serves it on
    /// the thread that runs the job.
    pub(super) fn make(session: PendingSession<T, M>) -> Self {
        let session = Arc::new(Mutex::new(Some(session)));
        let (pickup_sender, pickup_receiver) = mpsc::channel();
        let offered = Arc::clone(&session);
        let _ = glib::idle_add_once(move || {
            let session = Self::take_from(&offered);
            let _ = pickup_sender.send(());
            if let Some(session) = session {
                Panic::catch(|| session.start_serving());
            }
        });
        Self {
            session,
            pickup_receiver,
        }
    }

    /// Waits until a thread took the session or its caller stopped waiting, or until this thread
    /// may own the unused default context, and then takes the session back with the guard of that
    /// context.
    pub(super) fn wait_or_take_back<'a>(
        &self,
        context: &'a MainContext,
    ) -> Option<ReturnedSession<'a, T, M>> {
        loop {
            if let ControlFlow::Break(returned) = self.wait_one_round(context) {
                return returned;
            }
        }
    }

    /// Waits one round. The wait is over once a thread ran the offer within [`PICKUP_TIMEOUT`] or
    /// the caller stopped waiting. It is also over, with the session taken back, once this thread
    /// holds the default context while nothing runs GTK and no display is open.
    fn wait_one_round<'a>(
        &self,
        context: &'a MainContext,
    ) -> ControlFlow<Option<ReturnedSession<'a, T, M>>> {
        if self.wait_for_pickup() || self.is_abandoned() {
            return ControlFlow::Break(None);
        }
        let Ok(context_guard) = context.acquire() else {
            return ControlFlow::Continue(());
        };
        if gtk::is_initialized() || GtkStart::has_open_display() {
            return ControlFlow::Continue(());
        }
        let session = Self::take_from(&self.session);
        ControlFlow::Break(session.map(|session| (session, context_guard)))
    }

    /// Waits for a thread to run the offer, at most [`PICKUP_TIMEOUT`], and returns whether one
    /// did.
    fn wait_for_pickup(&self) -> bool {
        !matches!(
            self.pickup_receiver.recv_timeout(PICKUP_TIMEOUT),
            Err(RecvTimeoutError::Timeout)
        )
    }

    /// Whether the caller stopped waiting for the session still offered.
    fn is_abandoned(&self) -> bool {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(PendingSession::is_abandoned)
    }

    /// Takes the session out of `offered`, unless a thread took it already.
    fn take_from(offered: &Mutex<Option<PendingSession<T, M>>>) -> Option<PendingSession<T, M>> {
        offered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}
