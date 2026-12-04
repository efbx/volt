use std::time::Duration;

use url::Url;
use volt_browser::Cookie;

/// A page the test webview loads at once; every cookie store starts with a cookie of its host.
pub(crate) struct ExamplePage;

impl ExamplePage {
    /// The URL of the page.
    pub(crate) const URL: &str = "https://example.com/";

    /// Returns the parsed URL of the page.
    pub(crate) fn url() -> Url {
        TestUrl::parse(Self::URL)
    }

    /// Returns the cookie every cookie store starts with: `cf_clearance`, `HttpOnly`, for the page.
    pub(crate) fn cookie() -> Cookie {
        Cookie {
            secure: true,
            http_only: true,
            ..Cookie::new("cf_clearance", "abc", "example.com")
        }
    }
}

/// The URLs the test webview loads in a way of its own; it loads every other URL at once.
pub(crate) struct TestUrl;

impl TestUrl {
    /// A URL whose load stays under way and never ends.
    pub(crate) const STUCK: &str = "https://test.invalid/stuck";
    /// A URL whose load the webview gives up before it starts and reports nothing of, as
    /// `WKWebView` does with a server it cannot reach.
    pub(crate) const GIVEN_UP: &str = "https://test.invalid/given-up";
    /// A URL whose load reports no event, so that only an earlier load's events can answer its
    /// goto.
    pub(crate) const UNREPORTED: &str = "https://test.invalid/unreported";
    /// A URL the webview refuses to load.
    pub(crate) const REFUSED: &str = "https://test.invalid/refused";
    /// A URL whose load starts, fails and finishes, as in `WebKitGTK`.
    pub(crate) const FAILING: &str = "https://test.invalid/failing";
    /// A URL in whose place the webview opens `about:blank`, as newer `WebKit` does with a URL
    /// it refuses.
    pub(crate) const OPENS_BLANK_PAGE: &str = "https://test.invalid/opens-blank-page";
    /// The blank page in capitals, which the webview opens as it does `about:blank`.
    pub(crate) const BLANK_IN_CAPITALS: &str = "ABOUT:blank";
    /// A URL whose load finishes on the webview's own error page, as a failed load does in
    /// `WebView2`.
    pub(crate) const ERROR_PAGE: &str = "https://test.invalid/error-page";
    /// The error code the page at [`TestUrl::ERROR_PAGE`] names.
    pub(crate) const ERROR_CODE: &str = "ERR_TEST";
    /// A URL whose load ends the web content process.
    pub(crate) const CRASHING: &str = "https://test.invalid/crashing";
    /// A URL whose load events arrive only with the next call on the page.
    pub(crate) const REPORTED_WITH_NEXT_CALL: &str = "https://test.invalid/reported-with-next-call";
    /// A URL whose load keeps the UI thread busy for [`TestUrl::BUSY_DURATION`].
    pub(crate) const BUSY: &str = "https://test.invalid/busy";
    /// How long [`TestUrl::BUSY`] and [`TestScript::BUSY`] keep the UI thread busy.
    pub(crate) const BUSY_DURATION: Duration = Duration::from_secs(3);

    /// Returns `url` parsed.
    pub(crate) fn parse(url: &str) -> Url {
        Url::parse(url).unwrap()
    }
}

/// The expressions the test webview answers in a way of its own; it answers every other one with
/// the expression's own text as the value's JSON.
pub(crate) struct TestScript;

impl TestScript {
    /// An expression the webview never answers.
    pub(crate) const NEVER_ANSWERED: &str = "test:never-answered";
    /// An expression the webview drops without answering.
    pub(crate) const DROPPED: &str = "test:dropped";
    /// An expression the webview refuses to start, as `WebView2` may.
    pub(crate) const REFUSED: &str = "test:refused";
    /// An expression whose evaluation panics, as a webview call may.
    pub(crate) const PANICKING: &str = "test:panicking";
    /// An expression whose evaluation keeps the UI thread busy for [`TestUrl::BUSY_DURATION`],
    /// then gives 1.
    pub(crate) const BUSY: &str = "test:busy";
}

/// The user agents the test webview opens a page with in a way of its own.
pub(crate) struct TestUserAgent;

impl TestUserAgent {
    /// A user agent the webview refuses to open a page with.
    pub(crate) const REFUSED: &str = "test:refused";
    /// A user agent that opens a page whose cookie store fails every read.
    pub(crate) const FAILS_COOKIE_READS: &str = "test:fails-cookie-reads";
}
