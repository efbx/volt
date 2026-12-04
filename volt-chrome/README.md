# volt-chrome

[![CI](https://github.com/efbx/volt/actions/workflows/ci.yml/badge.svg)](https://github.com/efbx/volt/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](../LICENSE)

Chrome, over [chromiumoxide](https://crates.io/crates/chromiumoxide), as a browser for the commands of [volt-browser](../volt-browser): launch a browser that does not announce itself as automated, find elements, click, type and wait, let a page pass a browser challenge, then read its cookies, `HttpOnly` ones included.

The commands are the same ones [volt-webview](../volt-webview) takes, so code written for one engine runs on the other.

## Features

- **`Chrome`**: the binary to run, or the one chromiumoxide finds, and extra command-line switches. `Chrome::default().launch(settings)` returns a `volt_browser::Session`, whose pages take every selector, action, script and storage command of volt-browser.
- **Quiet switches**: chromiumoxide's defaults are replaced with a set that omits `--enable-automation` and disables the automation-controlled blink feature, so challenge pages see an ordinary browser.
- **A profile that goes away**: each session runs in a temporary profile, removed when the browser has quit.
- **Window or none**: `Settings::visible` decides at launch. `Page::show` fails with `Error::Unsupported` for a browser launched without a window, and `Page::hide` for one launched with a window.
- **Timeouts**: `Settings::timeout` is the most the launch, a load and every other call wait; a call that runs out of it fails with `Error::Timeout`, also on a page too busy to answer. A page whose load ran out may hold back its next load for up to 30 seconds, chromiumoxide's own limit; another page loads at once.
- **Dialogs**: an `alert`, `confirm` or `prompt` is dismissed at once, and a page that asks before it is left is left, so no dialog holds a page's scripts.
- **One error type**: every failure is a `volt_browser::Error`. A failure only Chrome can have is `Error::Engine`, with the reason as its message: no binary found, a launch that runs out of time, a DevTools protocol call Chrome refuses. Once the Chrome process has died, every call fails with `Error::Closed`.

## Installation

```toml
[dependencies]
volt-browser = { git = "https://github.com/efbx/volt", tag = "v0.6.6" }
volt-chrome = { git = "https://github.com/efbx/volt", tag = "v0.6.6" }
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time"] }
```

Requires Rust 1.95 or newer and a Chrome or Chromium binary on the machine. `Chrome::launch` must be awaited inside a Tokio runtime with timers.

## Example

```rust
use std::time::Duration;

use volt_browser::{By, Error, Settings};
use volt_chrome::Chrome;

async fn sign_in(user: &str, password: &str) -> Result<Vec<String>, Error> {
    let settings = Settings {
        timeout: Duration::from_secs(30),
        ..Settings::default()
    };
    let session = Chrome::default().launch(settings).await?;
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

## Tests

The tests that drive a real Chrome are ignored by default: `cargo test -p volt-chrome -- --ignored` runs them on the Chrome or Chromium that chromiumoxide finds, and `--skip shown` leaves out the two that open a window.

## License

[MIT](../LICENSE)
