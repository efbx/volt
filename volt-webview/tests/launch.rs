//! What holds of a launch before any window opens: the launcher and a job cross threads, and where
//! no webview can run, a session fails at once with a clear error. Under the default harness every
//! test runs on a thread of its own while the main thread waits for the results, so on macOS no
//! event loop serves the main thread.

mod support {
    #[cfg(any(
        target_os = "windows",
        all(feature = "webkitgtk", not(target_os = "macos"))
    ))]
    pub mod child_test;
    #[cfg(not(target_os = "windows"))]
    pub mod engine_error;
}

#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

#[cfg(not(target_os = "windows"))]
use support::engine_error::EngineError;
use volt_browser::Settings;
use volt_webview::Webview;

/// How the message of a launch that finds no webview to run starts.
#[cfg(not(target_os = "windows"))]
const UNAVAILABLE: &str = "the system webview cannot run here";

/// The compiler's checks on what crosses threads.
struct ThreadSafety;

impl ThreadSafety {
    /// Compiles only when a `T` can be sent to and shared between threads.
    fn check_type<T: Send + Sync>() {}

    /// Compiles only when `future` can move between threads.
    fn check_future<T: Future + Send>(future: T) -> T {
        future
    }
}

#[test]
fn the_launcher_and_a_jobs_future_cross_threads() {
    ThreadSafety::check_type::<Webview>();
    drop(ThreadSafety::check_future(async {
        let session = Webview.launch(Settings::default()).await?;
        session
            .run(|page| async move {
                page.goto("about:blank").await?;
                page.title().await?;
                page.cookies().await
            })
            .await
    }));
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_session_without_an_event_loop_on_the_main_thread_is_unavailable_after_a_second() {
    let start = Instant::now();
    let launched = Webview.launch(Settings::default()).await;

    assert!(
        EngineError::message_starts_with(&launched, UNAVAILABLE),
        "{launched:?}"
    );
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
}

#[cfg(all(
    not(feature = "webkitgtk"),
    not(any(target_os = "macos", target_os = "windows"))
))]
#[tokio::test]
async fn a_session_built_without_the_webkitgtk_feature_is_unavailable_and_says_so() {
    let launched = Webview.launch(Settings::default()).await;

    assert!(
        EngineError::message_starts_with(&launched, UNAVAILABLE),
        "{launched:?}"
    );
    let reason = launched.unwrap_err().to_string();
    assert!(
        reason.ends_with("built without its `webkitgtk` feature"),
        "{reason}"
    );
}

#[cfg(target_os = "windows")]
mod without_the_runtime {
    use std::time::{Duration, Instant};

    use volt_browser::{Error, Settings};
    use volt_webview::Webview;

    use super::support::child_test::ChildTest;

    /// The environment variable that tells `WebView2` where its runtime is.
    const RUNTIME_FOLDER_VARIABLE: &str = "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER";

    #[test]
    fn a_page_in_a_process_that_finds_no_webview2_runtime_fails_instead_of_waiting() {
        ChildTest::run(
            "without_the_runtime::child_a_page_without_the_webview2_runtime",
            &[(RUNTIME_FOLDER_VARIABLE, Some("C:\\nowhere\\webview2"))],
        );
    }

    #[tokio::test]
    #[ignore = "runs in the process its parent test starts"]
    async fn child_a_page_without_the_webview2_runtime() {
        if !ChildTest::is_this_process() {
            return;
        }
        let settings = Settings {
            timeout: Duration::from_secs(5),
            ..Settings::default()
        };
        let start = Instant::now();
        let opened = match Webview.launch(settings).await {
            Ok(session) => session.new_page().await.map(drop),
            Err(error) => Err(error),
        };
        assert!(matches!(opened, Err(Error::Engine(_))), "{opened:?}");
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "{:?}",
            start.elapsed()
        );
    }
}

#[cfg(all(
    feature = "webkitgtk",
    not(any(target_os = "macos", target_os = "windows"))
))]
mod without_a_display {
    use std::time::{Duration, Instant};

    use volt_browser::Settings;
    use volt_webview::Webview;

    use super::support::child_test::ChildTest;
    use super::{EngineError, UNAVAILABLE};

    #[test]
    fn a_session_in_a_process_without_a_display_is_unavailable_at_once() {
        ChildTest::run(
            "without_a_display::child_a_session_without_a_display",
            &[("DISPLAY", None), ("WAYLAND_DISPLAY", None)],
        );
    }

    #[tokio::test]
    #[ignore = "runs in the process its parent test starts"]
    async fn child_a_session_without_a_display() {
        if !ChildTest::is_this_process() {
            return;
        }
        let start = Instant::now();
        let launched = Webview.launch(Settings::default()).await;
        assert!(
            EngineError::message_starts_with(&launched, UNAVAILABLE),
            "{launched:?}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }
}
