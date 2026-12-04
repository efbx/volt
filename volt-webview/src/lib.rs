//! The webview the system already has, `WKWebView` on macOS, `WebView2` on Windows and
//! `WebKitGTK` on Linux and the BSDs, as a browser for the commands of [`volt_browser`], opened
//! inside the calling program and driven from any thread or tokio task.
//!
//! [`Webview::launch`] reaches the one thread of the program that may touch windows and returns
//! a [`volt_browser::Session`]. Its pages are windows in the system webview, hidden unless asked
//! otherwise, and take every selector, action and storage command of that crate, cookies with
//! `HttpOnly` ones included. Every failure is a [`volt_browser::Error`]; what only a webview can
//! fail with, as a display that is missing or a page whose process ended, is its
//! [`Engine`](volt_browser::Error::Engine) kind.
//!
//! [`Webview::host`] runs a program's work on another thread, which on macOS leaves the main
//! thread of a terminal program to its windows, so that a page shown to a person keeps responding
//! the whole time.
//!
//! The `webkitgtk` feature, on by default, holds the part for Linux and the BSDs with its GTK
//! dependencies. A program whose other dependencies bring an older version of those turns it
//! off: macOS and Windows keep the webview, and a launch on Linux and the BSDs fails with the
//! `Engine` kind.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]
#![cfg_attr(
    not(any(
        test,
        target_os = "macos",
        target_os = "windows",
        all(
            feature = "webkitgtk",
            any(
                target_os = "linux",
                target_os = "dragonfly",
                target_os = "freebsd",
                target_os = "netbsd",
                target_os = "openbsd"
            )
        )
    )),
    expect(dead_code)
)]
#![warn(missing_docs)]

mod error;
mod launched_webview;
mod pages;
mod pages_handle;
mod panic;
mod platform;
mod tab;
#[cfg(test)]
mod test_session;
mod webview;
mod wrapped_expression;

pub(crate) use error::WebviewError;
pub use webview::Webview;
