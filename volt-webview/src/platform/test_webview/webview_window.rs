use std::cell::{Cell, RefCell};
use std::mem;
use std::thread;

use url::Url;
use volt_browser::Cookie;

use super::special_inputs::{ExamplePage, TestScript, TestUrl, TestUserAgent};
use crate::WebviewError;
use crate::platform::{ErrorPage, LoadEvent, PageSettings, WebviewStore};
use crate::wrapped_expression::WrappedExpression;

/// What takes the answer to an expression.
type EvaluateCallback = Box<dyn FnOnce(Result<String, WebviewError>) + Send>;

/// The webview of unit tests, which has no window: it loads at once, answers an expression with
/// the expression's own text as the value's JSON, and keeps a cookie store that starts with one
/// `HttpOnly` cookie.
pub(crate) struct WebviewWindow {
    /// Where its load events go.
    on_load: Box<dyn Fn(LoadEvent)>,
    /// The cookies in its cookie store.
    cookies: RefCell<Vec<Cookie>>,
    /// Whether its cookie store fails every read.
    fails_cookie_reads: bool,
    /// Whether the window is shown.
    visible: Cell<bool>,
    /// The callbacks of the expressions it never answers.
    unanswered: RefCell<Vec<EvaluateCallback>>,
    /// The load events it reports with the next call.
    late_events: RefCell<Vec<LoadEvent>>,
    /// Whether the page it shows is its own error page.
    on_error_page: Cell<bool>,
    /// Whether a load is under way whose end it has not reported.
    loading: Cell<bool>,
}

impl WebviewWindow {
    /// Opens a page, whose `about:blank` loads at once, unless the user agent is
    /// [`TestUserAgent::REFUSED`].
    pub(crate) fn open(
        _store: &WebviewStore,
        settings: &PageSettings,
        on_load: impl Fn(LoadEvent) + Clone + 'static,
    ) -> Result<Self, WebviewError> {
        let user_agent = settings.user_agent.as_deref();
        if user_agent == Some(TestUserAgent::REFUSED) {
            return Err(Self::webview_error("the test webview refused to open"));
        }
        let window = Self {
            on_load: Box::new(on_load),
            cookies: RefCell::new(vec![ExamplePage::cookie()]),
            fails_cookie_reads: user_agent == Some(TestUserAgent::FAILS_COOKIE_READS),
            visible: Cell::new(settings.visible),
            unanswered: RefCell::new(Vec::new()),
            late_events: RefCell::new(Vec::new()),
            on_error_page: Cell::new(false),
            loading: Cell::new(false),
        };
        window.complete_load();
        Ok(window)
    }

    /// Starts loading `url`, which loads at once unless it is one of [`TestUrl`]'s; a refused URL
    /// goes to `on_refused`, and [`TestUrl::ERROR_PAGE`] loads the error page. A load whose end is
    /// still to come stays under way.
    pub(crate) fn start_load(&self, url: &str, on_refused: impl FnOnce(WebviewError)) {
        self.report_late_events();
        self.on_error_page.set(url == TestUrl::ERROR_PAGE);
        self.loading.set(matches!(
            url,
            TestUrl::STUCK | TestUrl::REPORTED_WITH_NEXT_CALL
        ));
        match url {
            TestUrl::STUCK | TestUrl::GIVEN_UP | TestUrl::UNREPORTED => {}
            TestUrl::REFUSED => on_refused(Self::webview_error("the test webview refused the URL")),
            TestUrl::FAILING => {
                (self.on_load)(LoadEvent::Started);
                (self.on_load)(LoadEvent::Ended(Err(Box::from("the test load failed"))));
                (self.on_load)(LoadEvent::Ended(Ok(())));
            }
            TestUrl::OPENS_BLANK_PAGE | TestUrl::BLANK_IN_CAPITALS => {
                (self.on_load)(LoadEvent::Started);
                (self.on_load)(LoadEvent::OpenedBlank);
                (self.on_load)(LoadEvent::Ended(Ok(())));
            }
            TestUrl::CRASHING => (self.on_load)(LoadEvent::Crashed),
            TestUrl::REPORTED_WITH_NEXT_CALL => self
                .late_events
                .borrow_mut()
                .extend([LoadEvent::Started, LoadEvent::Ended(Ok(()))]),
            TestUrl::BUSY => {
                thread::sleep(TestUrl::BUSY_DURATION);
                self.complete_load();
            }
            _ => self.complete_load(),
        }
    }

    /// Evaluates `script`, handing `on_answer` its value as JSON text, the way wry does.
    pub(crate) fn evaluate(
        &self,
        script: &str,
        on_answer: impl FnOnce(Result<String, WebviewError>) + Send + 'static,
    ) {
        self.report_late_events();
        let expression = script
            .strip_prefix(WrappedExpression::START_SCRIPT)
            .and_then(|rest| rest.strip_suffix(WrappedExpression::END_SCRIPT))
            .unwrap_or(script);
        match expression {
            TestScript::NEVER_ANSWERED => self.unanswered.borrow_mut().push(Box::new(on_answer)),
            TestScript::DROPPED => drop(on_answer),
            TestScript::REFUSED => {
                let error = Self::webview_error("the test webview refused the script");
                on_answer(Err(error));
            }
            TestScript::PANICKING => panic!("the test webview panicked"),
            TestScript::BUSY => {
                thread::sleep(TestUrl::BUSY_DURATION);
                on_answer(Ok(Self::json_string("1")));
            }
            ErrorPage::ERROR_CODE_SCRIPT => on_answer(Ok(self.error_code())),
            "undefined" => on_answer(Ok("null".to_owned())),
            _ => on_answer(Ok(Self::json_string(expression))),
        }
    }

    /// Returns what [`ErrorPage::ERROR_CODE_SCRIPT`] gives, as JSON text: the page's error code on
    /// the error page, and `null` on any other.
    fn error_code(&self) -> String {
        if self.on_error_page.get() {
            Self::json_string(TestUrl::ERROR_CODE)
        } else {
            "null".to_owned()
        }
    }

    /// Reads the cookies the cookie store sends to `url`, after the load events that are due.
    pub(crate) fn cookies(
        &self,
        url: &Url,
        on_answer: impl FnOnce(Result<Vec<Cookie>, WebviewError>) + 'static,
    ) {
        self.report_late_events();
        if self.fails_cookie_reads {
            return on_answer(Err(Self::webview_error("the test store fails every read")));
        }
        let cookies = self.cookies.borrow();
        on_answer(Ok(cookies
            .iter()
            .filter(|cookie| cookie.applies_to(url))
            .cloned()
            .collect()));
    }

    /// Adds `cookie` to the cookie store, in place of the one it names.
    pub(crate) fn set_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        self.report_late_events();
        let mut cookies = self.cookies.borrow_mut();
        cookies.retain(|stored| !Self::is_same_cookie(stored, cookie));
        cookies.push(cookie.clone());
        on_answer(Ok(()));
    }

    /// Removes the cookie `cookie` names from the cookie store.
    pub(crate) fn delete_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        self.report_late_events();
        self.cookies
            .borrow_mut()
            .retain(|stored| !Self::is_same_cookie(stored, cookie));
        on_answer(Ok(()));
    }

    /// Shows or hides the window.
    pub(crate) fn set_visible(&self, visible: bool) {
        self.report_late_events();
        self.visible.set(visible);
    }

    /// Whether the window is shown.
    pub(crate) fn is_visible(&self) -> bool {
        self.visible.get()
    }

    /// Whether a load is under way.
    pub(crate) fn is_loading(&self) -> bool {
        self.loading.get()
    }

    /// Reports a load that starts, then finishes.
    fn complete_load(&self) {
        (self.on_load)(LoadEvent::Started);
        (self.on_load)(LoadEvent::Ended(Ok(())));
    }

    /// Reports the load events held for the next call, which end the load they belong to.
    fn report_late_events(&self) {
        let late_events = mem::take(&mut *self.late_events.borrow_mut());
        if !late_events.is_empty() {
            self.loading.set(false);
        }
        for event in late_events {
            (self.on_load)(event);
        }
    }

    /// Whether `one` and `other` name the same cookie of a cookie store.
    fn is_same_cookie(one: &Cookie, other: &Cookie) -> bool {
        one.name == other.name && one.domain == other.domain && one.path == other.path
    }

    /// Returns the webview's failure for `reason`.
    fn webview_error(reason: &'static str) -> WebviewError {
        WebviewError::Webview(Box::from(reason))
    }

    /// Returns `text` as a JSON string.
    fn json_string(text: &str) -> String {
        serde_json::to_string(text).expect("text always serializes")
    }
}
