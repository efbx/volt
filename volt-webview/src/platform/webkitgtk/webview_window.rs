use std::rc::Rc;

use gtk::gio::Cancellable;
use gtk::glib::{self, Propagation, SignalHandlerId};
use gtk::prelude::{Cast, ContainerExt, GtkWindowExt, ObjectExt, WidgetExt, WindowGroupExt};
use gtk::{OffscreenWindow, Widget, Window, WindowGroup, WindowType};
use javascriptcore::{Value, ValueExt};
use webkit2gtk::{
    ColorChooserRequestExt, FileChooserRequestExt, PermissionRequestExt, ScriptDialog,
    ScriptDialogType, SettingsExt, WebView, WebViewExt,
};

use url::Url;
use volt_browser::Cookie;

use super::cookie_store::CookieStore;
use super::load_signals::LoadSignals;
use super::webview_store::WebviewStore;
use crate::WebviewError;
use crate::platform::window_defaults::{BLANK_PAGE_URL, WINDOW_HEIGHT, WINDOW_TITLE, WINDOW_WIDTH};
use crate::platform::{LoadEvent, PageSettings};

/// The failure of a webview without settings, which `WebKitGTK` always gives one.
const NO_SETTINGS: &str = "the webview has no settings";

/// A page's webview with the two windows that may hold it: an offscreen window that gives a
/// hidden page a real size while never reaching the screen, and the window it moves to once
/// shown. Each page's windows form a group of their own, so that no grab elsewhere in the
/// program keeps them from closing.
pub(crate) struct WebviewWindow {
    /// The webview.
    webview: WebView,
    /// The window a shown page sits in; a person's close only hides it.
    window: Window,
    /// The window a page sits in until it is first shown.
    offscreen_window: OffscreenWindow,
    /// The handler that turns a person's close into a hide, removed before the page closes the
    /// window itself.
    close_handler: Option<SignalHandlerId>,
    /// The signals the webview sends about its loads.
    load_signals: Rc<LoadSignals>,
}

impl WebviewWindow {
    /// Opens a webview in the webview store on `about:blank`, in its window when `settings` say
    /// it is shown, in the offscreen window otherwise, whose load events go to `on_load`.
    pub(crate) fn open(
        store: &WebviewStore,
        settings: &PageSettings,
        on_load: impl Fn(LoadEvent) + Clone + 'static,
    ) -> Result<Self, WebviewError> {
        let webview = WebView::with_context(&store.context);
        Self::configure(&webview, settings)?;
        let load_signals = LoadSignals::connect(&webview, on_load);
        let group = WindowGroup::new();
        let window = Self::new_window(&group);
        let close_handler = window.connect_delete_event(|window, _| {
            window.hide();
            Propagation::Stop
        });
        let offscreen_window = OffscreenWindow::new();
        offscreen_window.set_default_size(i32::from(WINDOW_WIDTH), i32::from(WINDOW_HEIGHT));
        group.add_window(&offscreen_window);
        let opened = Self {
            webview,
            window,
            offscreen_window,
            close_handler: Some(close_handler),
            load_signals,
        };
        opened.place_webview(settings.visible);
        opened.webview.load_uri(BLANK_PAGE_URL);
        Ok(opened)
    }

    /// Starts loading `url`. `WebKitGTK` never refuses a load at once, so `_on_refused` is never
    /// called: a URL it cannot load ends as a failed load.
    pub(crate) fn start_load(&self, url: &str, _on_refused: impl FnOnce(WebviewError)) {
        self.load_signals.note_goto();
        self.webview.load_uri(url);
    }

    /// Evaluates `script` in the page's own world, handing `on_answer` its value as JSON text, or
    /// nothing for a script that throws.
    pub(crate) fn evaluate(
        &self,
        script: &str,
        on_answer: impl FnOnce(Result<String, WebviewError>) + Send + 'static,
    ) {
        self.webview
            .evaluate_javascript(script, None, None, None::<&Cancellable>, move |result| {
                on_answer(Ok(Self::script_result_json(result)));
            });
    }

    /// Reads the cookies the cookie store sends to `url`, `HttpOnly` ones included, and hands them
    /// to `on_answer`.
    pub(crate) fn cookies(
        &self,
        url: &Url,
        on_answer: impl FnOnce(Result<Vec<Cookie>, WebviewError>) + 'static,
    ) {
        match CookieStore::of(&self.webview) {
            Some(store) => store.cookies(url, on_answer),
            None => on_answer(Err(WebviewError::Closed)),
        }
    }

    /// Adds `cookie` to the cookie store and tells `on_answer` how that went.
    pub(crate) fn set_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        match CookieStore::of(&self.webview) {
            Some(store) => store.set_cookie(cookie, on_answer),
            None => on_answer(Err(WebviewError::Closed)),
        }
    }

    /// Removes the cookie with `cookie`'s name, domain and path from the cookie store, whatever
    /// its value, and tells `on_answer` how that went.
    pub(crate) fn delete_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        match CookieStore::of(&self.webview) {
            Some(store) => store.delete_cookie(cookie, on_answer),
            None => on_answer(Err(WebviewError::Closed)),
        }
    }

    /// Shows the page in its window in front, with the keyboard focus, moving it there from the
    /// offscreen window the first time; or hides the window.
    pub(crate) fn set_visible(&self, visible: bool) {
        if !visible {
            return self.window.hide();
        }
        if self.is_offscreen() {
            self.offscreen_window.remove(&self.webview);
            self.window.add(&self.webview);
        }
        self.window.show_all();
        self.window.present();
    }

    /// Puts the webview in its window, shown without the keyboard focus, or in the offscreen
    /// window.
    fn place_webview(&self, visible: bool) {
        if visible {
            self.window.add(&self.webview);
            self.window.show_all();
        } else {
            self.offscreen_window.add(&self.webview);
            self.offscreen_window.show_all();
        }
    }

    /// Sets the user agent override and answers in a person's place whatever a page could ask
    /// of one, without showing anything: permissions, files and colours are refused, script
    /// dialogs dismissed and printing dropped.
    fn configure(webview: &WebView, page_settings: &PageSettings) -> Result<(), WebviewError> {
        let settings = WebViewExt::settings(webview)
            .ok_or_else(|| WebviewError::Webview(Box::from(NO_SETTINGS)))?;
        settings.set_enable_developer_extras(false);
        settings.set_user_agent(page_settings.user_agent.as_deref());
        webview.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        webview.connect_run_file_chooser(|_, request| {
            request.cancel();
            true
        });
        webview.connect_run_color_chooser(|_, request| {
            request.cancel();
            true
        });
        webview.connect_script_dialog(|_, dialog| Self::answer_dialog(dialog));
        webview.connect_print(|_, _| true);
        Ok(())
    }

    /// Answers a script dialog in a person's place without showing it: the question before
    /// unloading with "leave", so that a page can always be left, and every other kind with a
    /// dismissal.
    fn answer_dialog(dialog: &ScriptDialog) -> bool {
        if dialog.dialog_type() == ScriptDialogType::BeforeUnloadConfirm {
            dialog.confirm_set_confirmed(true);
        }
        true
    }

    /// Returns a page's window: titled, never focused when it appears, in `group`.
    fn new_window(group: &WindowGroup) -> Window {
        let window = Window::new(WindowType::Toplevel);
        window.set_title(WINDOW_TITLE);
        window.set_default_size(i32::from(WINDOW_WIDTH), i32::from(WINDOW_HEIGHT));
        window.set_focus_on_map(false);
        group.add_window(&window);
        window
    }

    /// Whether the webview still sits in the offscreen window.
    fn is_offscreen(&self) -> bool {
        self.webview.parent().as_ref() == Some(self.offscreen_window.upcast_ref::<Widget>())
    }

    /// Returns a script's value as JSON text, or nothing for a script that threw.
    fn script_result_json(result: Result<Value, glib::Error>) -> String {
        result
            .ok()
            .and_then(|value| value.to_json(0))
            .map(String::from)
            .unwrap_or_default()
    }
}

/// Closes the page's two windows. The shown one leaves the screen first: a window destroyed
/// while it is still on the screen, with a webview that draws through OpenGL, leaves memory
/// corrupted under Wayland with the GTK and Mesa of Ubuntu 26.04, where about one such close in
/// forty then ended the program.
impl Drop for WebviewWindow {
    fn drop(&mut self) {
        if let Some(close_handler) = self.close_handler.take() {
            self.window.disconnect(close_handler);
        }
        self.window.hide();
        if self.is_offscreen() {
            self.offscreen_window.remove(&self.webview);
        } else {
            self.window.remove(&self.webview);
        }
        self.window.realize();
        self.window.close();
        self.offscreen_window.close();
    }
}
