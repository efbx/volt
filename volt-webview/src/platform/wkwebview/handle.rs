//! The two calls of [`NativeWindow`] that need unsafe code on macOS: the window handle wry builds
//! a webview into, and the load state read through a webview's native handle.

#![allow(unsafe_code)]

use std::ptr::NonNull;

use wry::raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use wry::{WebView, WebViewExtMacOS};

use super::native_window::NativeWindow;

impl NativeWindow {
    /// Whether `webview` has a load under way. Asking is sound: it reads one flag of a webview
    /// that is alive, on the main thread, the one thread a `WebView` exists on.
    pub(crate) fn is_webview_loading(webview: &WebView) -> bool {
        unsafe { webview.webview().isLoading() }
    }
}

impl HasWindowHandle for NativeWindow {
    /// Returns an `AppKit` handle to the window's view. Borrowing it is sound: the handle points
    /// to the `NSView` that the window keeps in a `Retained` for as long as `&self` lives, and a
    /// window only exists on the main thread, the one thread where an `AppKit` handle may be used.
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = AppKitWindowHandle::new(NonNull::from(&*self.view).cast());
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(view)) })
    }
}
