use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSView, NSViewController, NSWindow, NSWindowStyleMask, NSWindowTabbingMode};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL, ns_string};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtDarwin};

use super::application::Application;
use super::main_thread::NO_EVENT_LOOP;
use crate::WebviewError;
use crate::platform::WebviewStore;
use crate::platform::escaped_url::EscapedUrl;
use crate::platform::window_defaults::{WINDOW_HEIGHT, WINDOW_TITLE, WINDOW_WIDTH};

/// The size a page's window opens with, in points.
const WINDOW_SIZE: NSSize = NSSize::new(WINDOW_WIDTH as f64, WINDOW_HEIGHT as f64);

/// A page's `AppKit` window: titled, closable and resizable, kept out of the Window menu, the Dock
/// and tab groups, never restored, hidden until shown, and closed when dropped. A person's click on
/// its close button only hides it, since the window is never released on close.
pub(crate) struct NativeWindow {
    /// The `AppKit` window.
    window: Retained<NSWindow>,
    /// The view wry builds the webview into, kept for the window handle wry asks for.
    pub(super) view: Retained<NSView>,
    /// The controller the window was made from, kept with its window.
    _controller: Retained<NSViewController>,
    /// The id wry keys the webview's state by, unique in the process and never a number, so that
    /// it meets no id of the program's own webviews.
    id: String,
}

impl NativeWindow {
    /// Creates the hidden window around a new view. It comes from
    /// `windowWithContentViewController`, which leaves `releasedWhenClosed` off, so that closing
    /// it never frees it under its owner.
    pub(crate) fn new() -> Result<Self, WebviewError> {
        let mtm =
            MainThreadMarker::new().ok_or_else(|| WebviewError::unavailable(NO_EVENT_LOOP))?;
        Application::ensure_exists(mtm);
        let frame = NSRect::new(NSPoint::ZERO, WINDOW_SIZE);
        let view = NSView::initWithFrame(NSView::alloc(mtm), frame);
        let controller = NSViewController::new(mtm);
        controller.setView(&view);
        controller.setTitle(Some(ns_string!(WINDOW_TITLE)));
        let window = NSWindow::windowWithContentViewController(&controller);
        window.setStyleMask(
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable,
        );
        window.setContentSize(WINDOW_SIZE);
        window.setExcludedFromWindowsMenu(true);
        window.setTabbingMode(NSWindowTabbingMode::Disallowed);
        window.setRestorable(false);
        window.center();
        let id = format!("volt-webview-{:p}", Retained::as_ptr(&window));
        Ok(Self {
            window,
            view,
            _controller: controller,
            id,
        })
    }

    /// Builds the webview `configure` describes into the window, under the window's own id, and
    /// has `on_crash` called when its web content process ends.
    pub(crate) fn build_webview(
        &self,
        _store: &WebviewStore,
        on_crash: impl Fn() + 'static,
        configure: impl FnOnce(WebViewBuilder<'_>) -> WebViewBuilder<'_>,
    ) -> Result<WebView, WebviewError> {
        let builder = WebViewBuilder::new()
            .with_id(&self.id)
            .with_on_web_content_process_terminate_handler(on_crash);
        Ok(configure(builder).build(self)?)
    }

    /// Starts loading `url` in `webview`, escaped so that `NSURL` has nothing in it to rewrite.
    /// Fails with [`WebviewError::InvalidUrl`] on a URL `NSURL` rejects, because wry would panic.
    pub(crate) fn start_load(webview: &WebView, url: &str) -> Result<(), WebviewError> {
        let url = EscapedUrl::escape(url);
        if NSURL::URLWithString(&NSString::from_str(&url)).is_none() {
            return Err(WebviewError::InvalidUrl);
        }
        Ok(webview.load_url(&url)?)
    }

    /// Puts the window in front of the program's other windows without making it key, so that
    /// the keyboard focus stays where it is. In a program without an event loop of its own the
    /// window also comes in front of the other programs' windows.
    pub(crate) fn show_without_focus(&self) {
        let application = Application::new(self.window.mtm());
        application.allow_showing_windows();
        self.window.orderFront(None);
        application.put_in_front(&self.window);
    }

    /// Puts the window in front of the program's other windows and makes it key, without
    /// activating the program. In a program without an event loop of its own the window also
    /// comes in front of the other programs' windows.
    pub(crate) fn show_with_focus(&self) {
        let application = Application::new(self.window.mtm());
        application.allow_showing_windows();
        self.window.makeKeyAndOrderFront(None);
        application.put_in_front(&self.window);
    }

    /// Takes the window off the screen.
    pub(crate) fn hide(&self) {
        self.window.orderOut(None);
    }
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        self.window.close();
    }
}
