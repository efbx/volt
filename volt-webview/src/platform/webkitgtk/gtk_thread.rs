use std::thread::Builder;

use gtk::glib::{self, MainContext, MainContextAcquireGuard, MainLoop};

use super::gtk_start::GtkStart;
use super::pending_session::PendingSession;
use super::session_offer::SessionOffer;
use crate::WebviewError;
use crate::panic::Panic;

/// The name of the thread this crate runs GTK on when nothing else in the process does.
const THREAD_NAME: &str = "volt-webview-gtk";
/// Why no session can start when its GTK thread cannot.
const NO_THREAD: &str = "the GTK thread could not start";

/// The thread that runs GTK: the one that owns `GLib`'s default main context. This crate starts
/// one only when no thread serves that context; it runs for the rest of the process and serves
/// every later session too.
pub(super) struct GtkThread;

impl GtkThread {
    /// Queues `session` on the thread that runs GTK through gtk-rs. When there is none, starts a
    /// thread that offers the session to the default context's thread or serves it itself.
    pub(super) fn hand_over<T: 'static>(
        session: PendingSession<T, impl FnOnce() -> T + Send + 'static>,
    ) -> Result<(), WebviewError> {
        if gtk::is_initialized() {
            let _ = glib::idle_add_once(move || {
                Panic::catch(|| session.start_serving());
            });
            Ok(())
        } else {
            Self::spawn_offering_thread(session)
        }
    }

    /// Checks that GTK can run here at all, then starts a thread that offers `session` to the
    /// default context's thread or serves it itself.
    fn spawn_offering_thread<T: 'static>(
        session: PendingSession<T, impl FnOnce() -> T + Send + 'static>,
    ) -> Result<(), WebviewError> {
        GtkStart::require_display()?;
        GtkStart::refuse_setuid_program()?;
        Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || Self::offer_or_serve(session))
            .map(drop)
            .map_err(|_| WebviewError::unavailable(NO_THREAD))
    }

    /// Offers `session` to whichever thread serves the default context, and serves it here when
    /// none does.
    fn offer_or_serve<T: 'static>(session: PendingSession<T, impl FnOnce() -> T + Send + 'static>) {
        let context = MainContext::default();
        let offer = SessionOffer::make(session);
        if let Some((session, context_guard)) = offer.wait_or_take_back(&context) {
            Self::serve(session, context_guard);
        }
    }

    /// Starts GTK under `context_guard`, then serves `session` and every later one until the
    /// process ends; a start that fails leaves the thread, and the next session tries again.
    fn serve<T: 'static>(
        session: PendingSession<T, impl FnOnce() -> T + Send + 'static>,
        context_guard: MainContextAcquireGuard<'_>,
    ) {
        let initialized = GtkStart::initialize();
        drop(context_guard);
        match initialized {
            Ok(()) => {
                Panic::catch(|| session.start_serving());
                MainLoop::new(None, false).run();
            }
            Err(error) => session.fail(error),
        }
    }
}
