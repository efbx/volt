use std::borrow::Cow;
use std::time::Duration;

use volt_browser::{Cause, Error};

/// The crate's own failure to reach, open or drive a page. It becomes a [`volt_browser::Error`]
/// for the caller. `NoRuntime`, `InvalidUrl`, `Closed`, `Json` and `Timeout` become the kind of the
/// same name. Every other failure travels inside [`Engine`](Error::Engine).
#[derive(Debug, thiserror::Error)]
pub(crate) enum WebviewError {
    /// The system webview cannot run in this process, for the reason given:
    ///
    /// - On macOS no event loop serves the main thread and the call is not awaited there.
    /// - On macOS the call blocks the main thread from inside its event loop.
    /// - On Linux and the BSDs there is no display.
    /// - On Linux and the BSDs GTK refused to start.
    /// - On Linux and the BSDs GTK belongs to a thread that does not serve the crate.
    /// - On Linux and the BSDs the crate was built without its `webkitgtk` feature.
    /// - On Windows the session's window thread could not start.
    /// - Every other target has no system webview.
    #[error("the system webview cannot run here: {0}")]
    Unavailable(Cow<'static, str>),
    /// [`Webview::launch`](crate::Webview::launch) was awaited outside a Tokio runtime, whose
    /// timers every call of the session uses.
    #[error("volt-webview needs a Tokio runtime with timers")]
    NoRuntime,
    /// The webview or its window failed: it could not be built, refused a call, or could not read
    /// cookies.
    #[error("webview: {0}")]
    Webview(#[source] Cause),
    /// The webview cannot parse the URL. Only on macOS is that known before a load; `WebView2`
    /// refuses such a URL with an error of its own, and `WebKitGTK` fails its load.
    #[cfg(any(test, target_os = "macos"))]
    #[error("the webview cannot load this URL")]
    InvalidUrl,
    /// The load failed. `WebKitGTK` reports failed loads with their reason; `WebView2` shows its
    /// error page for one, whose error code is then the reason; `WKWebView` gives such a load up
    /// without a word, which the waiting goto notices. A webview that opens `about:blank` in
    /// place of a URL it refuses fails the load on any platform.
    #[error("the load failed: {0}")]
    LoadFailed(#[source] Cause),
    /// The page's web content process ended, by a crash or for lack of memory, while a load was
    /// awaited; reported on macOS, Linux and the BSDs.
    #[error("the page's web content process ended")]
    Crashed,
    /// A later [`goto`](volt_browser::Page::goto) on the same page started before this one's load
    /// ended.
    #[error("a later goto on the same page replaced this one")]
    Replaced,
    /// The page or its session is closed, or the webview went away without answering.
    #[error("the page or its session is closed")]
    Closed,
    /// A script's value is not the JSON the call expects.
    #[error("unexpected script value: {0}")]
    Json(#[from] serde_json::Error),
    /// A call did not finish within the timeout it carries.
    #[error("operation timed out after {0:?}")]
    Timeout(Duration),
}

impl WebviewError {
    /// Returns the failure of a webview that cannot run in this process, for `reason`.
    pub(crate) fn unavailable(reason: &'static str) -> Self {
        Self::Unavailable(Cow::Borrowed(reason))
    }

    /// Returns the crate's own failure inside the engine error `outcome` failed with, or nothing
    /// when it did not fail with one.
    #[cfg(test)]
    pub(crate) fn inside_engine_error<T>(outcome: &Result<T, Error>) -> Option<&Self> {
        match outcome {
            Err(Error::Engine(cause)) => cause.downcast_ref(),
            _ => None,
        }
    }
}

impl From<WebviewError> for Error {
    fn from(error: WebviewError) -> Self {
        match error {
            WebviewError::NoRuntime => Self::NoRuntime,
            #[cfg(any(test, target_os = "macos"))]
            WebviewError::InvalidUrl => Self::InvalidUrl,
            WebviewError::Closed => Self::Closed,
            WebviewError::Json(error) => Self::Json(error),
            WebviewError::Timeout(timeout) => Self::Timeout(timeout),
            error @ (WebviewError::Unavailable(_)
            | WebviewError::Webview(_)
            | WebviewError::LoadFailed(_)
            | WebviewError::Crashed
            | WebviewError::Replaced) => Self::Engine(Box::new(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use volt_browser::Error;

    use super::WebviewError;

    #[test]
    fn a_webview_that_cannot_run_says_why_inside_the_engine_error() {
        assert!(matches!(
            Error::from(WebviewError::unavailable("no display")),
            Error::Engine(cause)
                if cause.to_string() == "the system webview cannot run here: no display"
        ));
    }

    #[test]
    fn failures_the_shared_commands_know_keep_their_kind() {
        let timeout = Duration::from_secs(2);
        assert!(matches!(
            Error::from(WebviewError::Timeout(timeout)),
            Error::Timeout(kept) if kept == timeout
        ));
        let closed = Error::from(WebviewError::Closed);
        assert!(matches!(closed, Error::Closed));
        let invalid_url = Error::from(WebviewError::InvalidUrl);
        assert!(matches!(invalid_url, Error::InvalidUrl));
        let no_runtime = Error::from(WebviewError::NoRuntime);
        assert!(matches!(no_runtime, Error::NoRuntime));
    }

    #[test]
    fn the_webviews_own_failures_travel_inside_the_engine_error() {
        let replaced = Error::from(WebviewError::Replaced);
        assert!(matches!(
            &replaced,
            Error::Engine(cause)
                if matches!(cause.downcast_ref(), Some(WebviewError::Replaced))
        ));
        assert_eq!(
            replaced.to_string(),
            "a later goto on the same page replaced this one"
        );
    }
}
