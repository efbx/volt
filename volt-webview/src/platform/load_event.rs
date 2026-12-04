use volt_browser::Cause;

/// How a page's load is going, as its webview reports it.
#[derive(Debug)]
pub(crate) enum LoadEvent {
    /// A load has started: committed on macOS, content loading on Windows, started in
    /// `WebKitGTK`.
    Started,
    /// The load under way opened `about:blank`, which a webview also does in place of a URL it
    /// refuses to load.
    OpenedBlank,
    /// A load has finished, or failed for a reason, which only `WebKitGTK` reports. `WebView2` ends
    /// a failed load as a finished one, on its error page, which the goto then looks for.
    Ended(Result<(), Cause>),
    /// The page's web content process ended; reported on macOS, Linux and the BSDs.
    Crashed,
    /// The webview has no load under way although none has started since the goto: it gave the
    /// load up before a page came, as when the server cannot be reached. `WKWebView` reports no
    /// such load at all, so on macOS a waiting goto looks for it.
    #[cfg(any(test, target_os = "macos"))]
    GivenUp,
}
