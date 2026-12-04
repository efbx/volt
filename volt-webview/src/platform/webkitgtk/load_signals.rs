use std::cell::Cell;
use std::error;
use std::fmt;
use std::rc::Rc;

use gtk::glib;
use volt_browser::Cause;
use webkit2gtk::{AuthenticationRequestExt, NetworkError, WebView, WebViewExt};

use crate::platform::LoadEvent;
use crate::platform::window_defaults::BLANK_PAGE_URL;

/// The signals a webview sends about its loads, handed on as load events, and what they remember
/// between each other about the load a goto asked for.
#[derive(Default)]
pub(super) struct LoadSignals {
    /// Whether a goto asked for a load that has not started yet.
    load_awaited: Cell<bool>,
    /// Whether a password request was refused in a load that has not ended yet.
    password_refused: Cell<bool>,
}

impl LoadSignals {
    /// Hands `webview`'s load starts, ends, failures and the end of its web content process to
    /// `on_load`.
    pub(super) fn connect(
        webview: &WebView,
        on_load: impl Fn(LoadEvent) + Clone + 'static,
    ) -> Rc<Self> {
        let signals = Rc::<Self>::default();
        Rc::clone(&signals).report_steps(webview, on_load.clone());
        Rc::clone(&signals).report_failures(webview, on_load.clone());
        Rc::clone(&signals).report_fragment_moves(webview, on_load.clone());
        Rc::clone(&signals).refuse_passwords(webview);
        webview.connect_web_process_terminated(move |_, _| on_load(LoadEvent::Crashed));
        signals
    }

    /// Notes that a goto asked for a load.
    pub(super) fn note_goto(&self) {
        self.load_awaited.set(true);
        self.password_refused.set(false);
    }

    /// Hands the start and the end of each load to `on_load`.
    fn report_steps(self: Rc<Self>, webview: &WebView, on_load: impl Fn(LoadEvent) + 'static) {
        webview.connect_load_changed(move |webview, step| {
            self.note_step(step);
            if let Some(event) = Self::load_event(webview, step) {
                on_load(event);
            }
        });
    }

    /// Hands each failed load to `on_load` with its cause, and keeps `WebKitGTK` from loading
    /// its error page: that page would replace the document, and its own load would end the
    /// goto that follows a failed one.
    fn report_failures(self: Rc<Self>, webview: &WebView, on_load: impl Fn(LoadEvent) + 'static) {
        webview.connect_load_failed(move |_, _, _, error| {
            if let Some(cause) = self.failure_cause(error) {
                on_load(LoadEvent::Ended(Err(cause)));
            }
            true
        });
    }

    /// Hands `on_load` the start and the end of a goto that only moved inside the document, to a
    /// fragment of it: `WebKitGTK` reports no load for one and only stops loading.
    fn report_fragment_moves(
        self: Rc<Self>,
        webview: &WebView,
        on_load: impl Fn(LoadEvent) + 'static,
    ) {
        webview.connect_is_loading_notify(move |webview| {
            if !webview.is_loading() && self.stop_awaiting_load() {
                on_load(LoadEvent::Started);
                on_load(LoadEvent::Ended(Ok(())));
            }
        });
    }

    /// Refuses every password request, which cancels the load that asked.
    fn refuse_passwords(self: Rc<Self>, webview: &WebView) {
        webview.connect_authenticate(move |_, request| {
            self.password_refused.set(true);
            request.cancel();
            true
        });
    }

    /// Returns the start or the end of a load as this crate's event, and the commit of
    /// `about:blank` in `webview` as the blank page the load opened; the other steps of a load
    /// change nothing.
    fn load_event(webview: &WebView, step: webkit2gtk::LoadEvent) -> Option<LoadEvent> {
        match step {
            webkit2gtk::LoadEvent::Started => Some(LoadEvent::Started),
            webkit2gtk::LoadEvent::Committed
                if webview.uri().as_deref() == Some(BLANK_PAGE_URL) =>
            {
                Some(LoadEvent::OpenedBlank)
            }
            webkit2gtk::LoadEvent::Finished => Some(LoadEvent::Ended(Ok(()))),
            _ => None,
        }
    }

    /// Notes a step of a load: its start ends the wait for a goto's load, and its end forgets
    /// a refused password request, which counts for the load it was made in. The start does
    /// not forget one: the two processes of a webview report on their own, and the request of
    /// a load can arrive before its start does.
    fn note_step(&self, step: webkit2gtk::LoadEvent) {
        match step {
            webkit2gtk::LoadEvent::Started => self.load_awaited.set(false),
            webkit2gtk::LoadEvent::Finished => self.password_refused.set(false),
            _ => {}
        }
    }

    /// Ends the wait for a goto's load and returns whether one was still awaited.
    fn stop_awaiting_load(&self) -> bool {
        self.load_awaited.replace(false)
    }

    /// Returns why a load that ended with `error` failed, or nothing when it was only cancelled:
    /// by a later load, by the page itself or by a stop. A load cancelled because its password
    /// request was refused did fail.
    fn failure_cause(&self, error: &glib::Error) -> Option<Cause> {
        if !error.matches(NetworkError::Cancelled) {
            return Some(Box::new(error.clone()));
        }
        self.password_refused
            .get()
            .then(|| Cause::from(PasswordAsked))
    }
}

/// Why a load failed whose page asked for a password.
#[derive(Debug)]
struct PasswordAsked;

impl fmt::Display for PasswordAsked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the page asks for a password, and no one is there to give one")
    }
}

impl error::Error for PasswordAsked {}
