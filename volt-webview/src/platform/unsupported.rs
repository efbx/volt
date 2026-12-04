use std::convert::Infallible;
use std::future::{self, Ready};
use std::marker::PhantomData;
use std::time::Duration;

use url::Url;
use volt_browser::Cookie;

use super::{LoadEvent, PageSettings, WebviewStore};
use crate::WebviewError;

/// Why no session can start: on Linux and the BSDs the crate was built without its `webkitgtk`
/// feature, and no other target but macOS and Windows has a system webview the crate drives.
const NO_WEBVIEW: &str = cfg_select! {
    any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ) => "volt-webview was built without its `webkitgtk` feature",
    _ => "this target has no system webview",
};

/// The thread that would run webviews on a target without any, which never starts.
pub(crate) struct UiThread<T> {
    /// The proof that no value exists.
    never: Infallible,
    /// The state its jobs would get.
    state: PhantomData<fn(&T)>,
}

impl<T> UiThread<T> {
    /// Fails with [`WebviewError::Unavailable`].
    pub(crate) fn start(
        _timeout: Duration,
        _make_state: impl FnOnce() -> T + Send + 'static,
    ) -> Ready<Result<Self, WebviewError>> {
        future::ready(Err(WebviewError::unavailable(NO_WEBVIEW)))
    }

    /// Cannot run, since no thread exists.
    pub(crate) fn queue_job(&self, _job: impl FnOnce(&T) + Send + 'static) {
        match self.never {}
    }
}

/// The window with its webview on a target without any, which never exists.
pub(crate) enum WebviewWindow {}

impl WebviewWindow {
    /// Fails with [`WebviewError::Unavailable`].
    pub(crate) fn open(
        _store: &WebviewStore,
        _settings: &PageSettings,
        _on_load: impl Fn(LoadEvent) + Clone + 'static,
    ) -> Result<Self, WebviewError> {
        Err(WebviewError::unavailable(NO_WEBVIEW))
    }

    /// Cannot run, since no window exists.
    pub(crate) fn start_load(&self, _url: &str, _on_refused: impl FnOnce(WebviewError)) {
        match *self {}
    }

    /// Cannot run, since no window exists.
    pub(crate) fn evaluate(
        &self,
        _script: &str,
        _on_answer: impl FnOnce(Result<String, WebviewError>) + Send + 'static,
    ) {
        match *self {}
    }

    /// Cannot run, since no window exists.
    pub(crate) fn cookies(
        &self,
        _url: &Url,
        _on_answer: impl FnOnce(Result<Vec<Cookie>, WebviewError>) + 'static,
    ) {
        match *self {}
    }

    /// Cannot run, since no window exists.
    pub(crate) fn set_cookie(
        &self,
        _cookie: &Cookie,
        _on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        match *self {}
    }

    /// Cannot run, since no window exists.
    pub(crate) fn delete_cookie(
        &self,
        _cookie: &Cookie,
        _on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        match *self {}
    }

    /// Cannot run, since no window exists.
    pub(crate) fn set_visible(&self, _visible: bool) {
        match *self {}
    }
}
