//! Chrome as an engine of [`volt_browser`], over chromiumoxide and launched without announcing
//! itself as automated.
//!
//! [`Chrome`] launches the browser and returns a [`volt_browser::Session`], whose pages take
//! every selector, action and storage command of that crate. Every failure is a
//! [`volt_browser::Error`], as [`Chrome`] describes.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]
#![warn(missing_docs)]

mod chrome;
mod chrome_process;
mod error;
mod launch_options;
mod launched_chrome;
mod native_cookie;
mod profile;
#[cfg(test)]
mod profile_marker;
mod tab;

pub use chrome::Chrome;
