//! What differs between the systems: each one brings a [`UiThread`], a [`CallerThread`], a
//! [`WebviewStore`] and a [`WebviewWindow`]. Unit tests run on the test webview, and no system
//! webview is compiled for them. A part of one system that has unit tests therefore sits here,
//! outside that system's folder.

#[cfg(any(test, target_os = "windows"))]
mod error_page;
#[cfg(any(test, target_os = "macos"))]
mod escaped_url;
mod load_event;
mod page_settings;
#[cfg(all(
    feature = "webkitgtk",
    any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    )
))]
mod soup_cookie;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod wry_cookie;

#[cfg(any(test, target_os = "windows"))]
pub(crate) use error_page::ErrorPage;
pub(crate) use load_event::LoadEvent;
pub(crate) use page_settings::PageSettings;

cfg_select! {
    test => {
        mod caller_thread;
        mod empty_webview_store;
        mod job;
        mod test_webview;
        pub(crate) use caller_thread::CallerThread;
        pub(crate) use empty_webview_store::WebviewStore;
        pub(crate) use test_webview::{ExamplePage, TestScript, TestUrl, TestUserAgent};
        pub(crate) use test_webview::{UiThread, WebviewWindow};
    }
    target_os = "macos" => {
        mod empty_webview_store;
        mod window_defaults;
        mod wkwebview;
        mod wry_webview;
        pub(crate) use empty_webview_store::WebviewStore;
        pub(crate) use wkwebview::{CallerThread, NativeWindow, UiThread};
        pub(crate) use wry_webview::WebviewWindow;
    }
    target_os = "windows" => {
        mod caller_thread;
        mod job;
        mod webview2;
        mod window_defaults;
        mod wry_webview;
        pub(crate) use caller_thread::CallerThread;
        pub(crate) use webview2::{NativeWindow, UiThread, WebviewStore};
        pub(crate) use wry_webview::WebviewWindow;
    }
    all(
        feature = "webkitgtk",
        any(
            target_os = "linux",
            target_os = "dragonfly",
            target_os = "freebsd",
            target_os = "netbsd",
            target_os = "openbsd"
        )
    ) => {
        mod caller_thread;
        mod job;
        mod webkitgtk;
        mod window_defaults;
        pub(crate) use caller_thread::CallerThread;
        pub(crate) use webkitgtk::{UiThread, WebviewStore, WebviewWindow};
    }
    _ => {
        mod caller_thread;
        mod empty_webview_store;
        mod unsupported;
        pub(crate) use caller_thread::CallerThread;
        pub(crate) use empty_webview_store::WebviewStore;
        pub(crate) use unsupported::{UiThread, WebviewWindow};
    }
}
