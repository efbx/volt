use std::sync::{Arc, Mutex, PoisonError};

use url::Url;
use volt_browser::Cookie;
use wry::{BackgroundThrottlingPolicy, PageLoadEvent, PermissionResponse, WebView, WebViewBuilder};

use crate::WebviewError;
use crate::platform::window_defaults::BLANK_PAGE_URL;
use crate::platform::wry_cookie::NativeCookie;
use crate::platform::{LoadEvent, NativeWindow, PageSettings, WebviewStore};

/// The script every document starts with, which keeps the system's file and colour pickers shut:
/// a click on such a field loses its effect, so does a script's own call for the field's picker,
/// and a file field is told each time that the choice was cancelled, as it is where a person
/// closes the picker. The webviews offer no way to refuse a picker, and on macOS an open one
/// holds the main thread until a person answers it.
const NO_PICKERS_SCRIPT: &str = include_str!("no_pickers.js");

/// A page's window and the wry webview filling it, on macOS and Windows.
pub(crate) struct WebviewWindow {
    /// The webview, dropped before the window it fills.
    webview: WebView,
    /// The window.
    window: NativeWindow,
}

impl WebviewWindow {
    /// Opens a window on `about:blank` in an incognito store, shown without the keyboard focus
    /// when `settings` say so, whose load events go to `on_load`.
    pub(crate) fn open(
        store: &WebviewStore,
        settings: &PageSettings,
        on_load: impl Fn(LoadEvent) + Clone + 'static,
    ) -> Result<Self, WebviewError> {
        let window = NativeWindow::new()?;
        let on_load_event = on_load.clone();
        let webview = window.build_webview(
            store,
            move || on_load(LoadEvent::Crashed),
            |builder| Self::configure(builder, settings, on_load_event),
        )?;
        if settings.visible {
            window.show_without_focus();
        }
        Ok(Self { webview, window })
    }

    /// Starts loading `url`, or calls `on_refused` with the reason the webview refused it at once.
    pub(crate) fn start_load(&self, url: &str, on_refused: impl FnOnce(WebviewError)) {
        if let Err(error) = NativeWindow::start_load(&self.webview, url) {
            on_refused(error);
        }
    }

    /// Evaluates `script`, handing `on_answer` its value as JSON text, or the reason the webview
    /// could not start the script.
    pub(crate) fn evaluate(
        &self,
        script: &str,
        on_answer: impl FnOnce(Result<String, WebviewError>) + Send + 'static,
    ) {
        let on_answer = Arc::new(Mutex::new(Some(on_answer)));
        let on_value = Arc::clone(&on_answer);
        let started = self
            .webview
            .evaluate_script_with_callback(script, move |json| {
                if let Some(on_answer) = Self::take_callback(&on_value) {
                    on_answer(Ok(json));
                }
            });
        if let Err(error) = started
            && let Some(on_answer) = Self::take_callback(&on_answer)
        {
            on_answer(Err(error.into()));
        }
    }

    /// Takes the callback `slot` holds, unless it was taken already, whatever a panic left the
    /// slot as.
    fn take_callback<T>(slot: &Mutex<Option<T>>) -> Option<T> {
        slot.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Reads the cookies the page's cookie store sends to `url`, `HttpOnly` ones included, and
    /// hands them to `on_answer`.
    pub(crate) fn cookies(
        &self,
        url: &Url,
        on_answer: impl FnOnce(Result<Vec<Cookie>, WebviewError>) + 'static,
    ) {
        let cookies = self.webview.cookies().map_err(WebviewError::from);
        on_answer(cookies.map(|cookies| {
            cookies
                .iter()
                .map(NativeCookie::to_shared)
                .filter(|cookie| cookie.applies_to(url))
                .collect()
        }));
    }

    /// Adds `cookie` to the page's cookie store and tells `on_answer` how that went.
    pub(crate) fn set_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        let stored = self.webview.set_cookie(&NativeCookie::from_shared(cookie));
        on_answer(stored.map_err(WebviewError::from));
    }

    /// Removes `cookie` from the page's cookie store and tells `on_answer` how that went. The store
    /// removes a cookie only under the domain exactly as it keeps it, plain for a cookie of that
    /// host alone and with a leading dot for one of the whole domain, so it is asked for both.
    pub(crate) fn delete_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        let removed = self
            .webview
            .delete_cookie(&NativeCookie::from_shared_for_host(cookie))
            .and_then(|()| {
                self.webview
                    .delete_cookie(&NativeCookie::from_shared_for_domain(cookie))
            });
        on_answer(removed.map_err(WebviewError::from));
    }

    /// Whether the webview has a load under way.
    #[cfg(target_os = "macos")]
    pub(crate) fn is_loading(&self) -> bool {
        NativeWindow::is_webview_loading(&self.webview)
    }

    /// Shows the window in front with the page focused, or hides it.
    pub(crate) fn set_visible(&self, visible: bool) {
        if visible {
            self.window.show_with_focus();
            let _ = self.webview.focus();
        } else {
            self.window.hide();
        }
    }

    /// Sets up the webview: `about:blank` in an incognito store, no developer tools, no focus or
    /// activation of the program when built, no throttling while hidden, every permission and
    /// download refused, no file or colour picker in any frame, the user agent override, and the
    /// starts and ends of its loads to `on_load`.
    fn configure<'a>(
        builder: WebViewBuilder<'a>,
        settings: &PageSettings,
        on_load: impl Fn(LoadEvent) + 'static,
    ) -> WebViewBuilder<'a> {
        let builder = builder
            .with_url(BLANK_PAGE_URL)
            .with_incognito(true)
            .with_devtools(false)
            .with_focused(false)
            .with_accept_first_mouse(true)
            .with_background_throttling(BackgroundThrottlingPolicy::Disabled)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_initialization_script_for_main_only(NO_PICKERS_SCRIPT, false)
            .with_on_page_load_handler(move |event, url| {
                Self::report_load(&on_load, &event, &url);
            });
        match settings.user_agent.as_deref() {
            Some(user_agent) => builder.with_user_agent(user_agent),
            None => builder,
        }
    }

    /// Hands the start or the end of a load to `on_load`, and after a start at `about:blank`
    /// the blank page the load opened.
    fn report_load(on_load: &impl Fn(LoadEvent), event: &PageLoadEvent, url: &str) {
        match event {
            PageLoadEvent::Started => {
                on_load(LoadEvent::Started);
                if url == BLANK_PAGE_URL {
                    on_load(LoadEvent::OpenedBlank);
                }
            }
            PageLoadEvent::Finished => on_load(LoadEvent::Ended(Ok(()))),
        }
    }
}

impl From<wry::Error> for WebviewError {
    fn from(error: wry::Error) -> Self {
        Self::Webview(Box::new(error))
    }
}
