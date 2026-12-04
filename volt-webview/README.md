# volt-webview

[![CI](https://github.com/efbx/volt/actions/workflows/ci.yml/badge.svg)](https://github.com/efbx/volt/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](../LICENSE)

The webview the machine already has, WKWebView on macOS, WebView2 on Windows and WebKitGTK on Linux and the BSDs, as a browser for the commands of [volt-browser](../volt-browser): open a page inside the calling program, find elements, click, type and wait, let a page pass a browser challenge, then read its cookies, `HttpOnly` ones such as `cf_clearance` included.

There is no helper process and nothing a program has to call in `main`. Windows and webviews may only be touched from one thread of a program, so the crate hands its window work to that thread and the library works from any thread or tokio task.

## Features

- **`Webview::launch`**: reaches the thread that may touch webviews and returns a `volt_browser::Session`. Its pages take every selector, action, script and storage command of volt-browser.
- **`Webview::host`**: runs the program's work on another thread. On macOS that leaves the main thread of a terminal program to its windows, so a page shown to a person keeps responding the whole time; elsewhere only the thread the work runs on changes.
- **Pages are windows**: each page is a window of its own, hidden unless `Settings::visible` is set; `show` and `hide` act on it, and a person who closes a shown window only hides it.
- **Incognito stores**: on macOS, Linux and the BSDs no cookie outlives its session; on Windows every session of the program shares one store for as long as WebView2's browser process runs, and WebView2's data folder stays in `%TEMP%`. Closing the session closes every page and waits a few seconds at most for their windows to go; dropping it closes them without waiting.
- **Cookies both ways**: the store is read with `HttpOnly` cookies included, and cookies can be set and removed.
- **Prompts**: what these would ask a person is settled without one. A page is given no permission it asks for, downloads are refused, no file or colour picker opens, whether a click or the page's own script asks for it, a dialog is answered as dismissed, a page that asks before it is left is left, and a page that asks for a new window gets none.
- **One error type**: every failure is a `volt_browser::Error`. What only a webview can fail with, a webview thread that cannot be reached, a webview that fails, a failed or replaced load, a page whose process ended, is its `Engine` kind, with the reason as its message. A load that fails says so at once on every system; on Windows a page whose process ended is noticed only at the timeout.

## Installation

```toml
[dependencies]
volt-browser = { git = "https://github.com/efbx/volt", tag = "v0.6.6" }
volt-webview = { git = "https://github.com/efbx/volt", tag = "v0.6.6" }
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time"] }
```

Requires Rust 1.95 or newer. `Webview::launch` must be awaited inside a Tokio runtime with timers; the session's pages then work from any executor while that runtime runs.

## Platform requirements

- **macOS**: the main thread must run an event loop, as every program with a window does, or await the call itself, as a terminal program does in the body of `#[tokio::main]`. Anywhere else `Webview::launch` fails within a second, with the `Engine` kind. A terminal program can show a page to a person too: the window comes in front of the other programs' windows, and it is redrawn and takes the mouse and the keyboard while the main thread awaits a call of this crate. Hand the program's work to `Webview::host` and that is the whole time; without it a wait on the page keeps the window responding in steps of `Settings::poll`, and a wait of the program's own does not.
- **Windows**: Windows 10 or later with the WebView2 Runtime, which Windows 11 includes. Each session runs a window thread of its own. Programs built for a `*-windows-gnu` target need `WebView2Loader.dll` next to the executable.
- **Linux and the BSDs**: WebKitGTK 4.1, version 2.40 or newer, GTK 3 and a display, with `libwebkit2gtk-4.1-dev` and `libgtk-3-dev` to build. A program that runs GTK itself must start it before the first session; otherwise the crate starts a GTK thread of its own.

On every other target `Webview::launch` fails with the `Engine` kind, since there is no system webview to run.

## Example

```rust
use std::time::Duration;

use volt_browser::{By, Error, Settings};
use volt_webview::Webview;

async fn sign_in(user: &str, password: &str) -> Result<Vec<String>, Error> {
    let settings = Settings {
        timeout: Duration::from_secs(30),
        ..Settings::default()
    };
    let session = Webview.launch(settings).await?;
    session
        .run(|page| async move {
            page.goto("https://example.com/login").await?;
            page.find(By::label("Email")).fill(user).await?;
            page.find(By::label("Password")).fill(password).await?;
            page.find(By::text("Sign in")).click().await?;
            page.find(By::link("Sign out")).wait().await?;
            let cookies = page.cookies().await?;
            Ok(cookies
                .iter()
                .map(|cookie| cookie.header().to_string())
                .collect())
        })
        .await
}
```

A terminal program that shows a page to a person hands its work to `Webview::host`, which keeps the window responding on macOS for as long as that work runs:

```rust,no_run
use std::time::Duration;

use volt_browser::{By, Error, Settings};
use volt_webview::Webview;

#[tokio::main]
async fn main() -> Result<(), Error> {
    Webview
        .host(async {
            let settings = Settings {
                visible: true,
                timeout: Duration::from_mins(5),
                ..Settings::default()
            };
            let session = Webview.launch(settings).await?;
            session
                .run(|page| async move {
                    page.goto("https://example.com/login").await?;
                    page.find(By::link("Sign out")).wait().await
                })
                .await
        })
        .await
}
```

## Feature flags

- `webkitgtk` (default): the part for Linux and the BSDs, with its GTK dependencies: the 0.18 generation of the GTK bindings (`gtk` 0.18, `webkit2gtk` 2.0), the one wry 0.53 to 0.57 uses, so a program that also has such a wry shares one copy of them. Cargo allows a program one version of the GTK bindings and checks that on every system, so a program whose other dependencies bring a different one sets `default-features = false`. macOS and Windows keep the webview; on Linux and the BSDs `Webview::launch` then fails with the `Engine` kind.

## Tests

The tests that open real webview windows are ignored by default: `cargo test -p volt-webview -- --ignored` runs them, with a display on Linux and the BSDs, and `--skip shown` keeps every window hidden. Some of the tests with a shown window do what a person would, through the system itself: they click in the window, type into it and close it. On Linux and the BSDs they need `xdotool`, and under Wayland a compositor that shows its screen as a window of an X display, where `xdotool` reaches it, as sway does when it is started in one. On macOS they take over the pointer and the keyboard, so they run only on a GitHub runner, as do the tests that would leave a system panel on the screen or end another program's process if they failed.

## License

[MIT](../LICENSE)
