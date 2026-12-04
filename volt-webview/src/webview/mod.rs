#[cfg(test)]
mod tests;

use std::future::Future;
use std::panic;

use tokio::runtime::{Handle, RuntimeFlavor};
use tokio::task::JoinHandle;
use volt_browser::{Error, Session, Settings};

use crate::launched_webview::LaunchedWebview;
use crate::platform::CallerThread;

/// The system webview as a browser for the commands of [`volt_browser`]: launch it and get a
/// [`Session`], whose pages take every selector, action and storage command.
///
/// Each page is a window of its own inside this program, opened from any thread or tokio task
/// and hidden unless [`Settings::visible`] is set. Every page opens in an incognito store. On
/// macOS each page has a store of its own and on Linux and the BSDs the session's pages share one,
/// so no cookie outlives the session there; on Windows every session of the program shares one
/// for as long as `WebView2`'s browser process runs, so a cookie can outlive its session, and
/// `WebView2`'s data folder, named after the program, stays in `%TEMP%` for its next run.
/// Dropping the session closes its pages without waiting.
///
/// On macOS every window lives on the main thread, so a call from another task is served only
/// while the main thread runs an event loop or is itself inside one of this crate's awaits. A
/// program that runs no event loop there, as a terminal program is, can show a page to a person
/// all the same: its first shown window makes it an accessory program, without a Dock icon or a
/// menu bar, and comes in front of the other programs' windows. Such a window is redrawn and
/// takes the mouse and the keyboard only while the main thread is inside one of this crate's
/// awaits. [`host`](Self::host) keeps it there for the whole of the program's work, which then
/// runs on another thread; without it a wait on the page keeps the window responding in steps of
/// [`Settings::poll`], and a wait of the program's own does not.
///
/// What a page would ask a person is settled without one:
///
/// - A page is given no permission it asks for, by a refusal or, where the webview offers none,
///   by no answer.
/// - Downloads are refused.
/// - No file or colour picker opens, whether a click or the page's own script asks for it.
/// - A dialog is answered as dismissed, and a page that asks before it is left is left.
/// - A page that asks for a new window gets none.
///
/// Every failure is a [`volt_browser::Error`]; what only a webview can fail with is its
/// [`Engine`](volt_browser::Error::Engine) kind, with the reason as its message. A failed load
/// fails its `goto` with that kind at once on every system:
///
/// - On Linux and the BSDs `WebKitGTK` reports the failure.
/// - On macOS `WKWebView` gives the load up without a word, and the waiting `goto` looks for that.
/// - On Windows `WebView2` shows its own error page, which the `goto` finds, and the failure names
///   the page's error code.
///
/// A later `goto` on the same page replaces one still waiting, which then fails with the `Engine`
/// kind as well. So does, on macOS, Linux and the BSDs, a `goto` whose page loses its web content
/// process; on Windows that `goto` ends at its timeout. The page loads again afterwards on every
/// system.
#[derive(Clone, Copy, Debug, Default)]
pub struct Webview;

impl Webview {
    /// Reaches the thread that may touch webviews here and returns the session over it, waiting
    /// at most [`Settings::timeout`]; on macOS a launch from another thread can take up to a
    /// second longer, because it first looks for the main thread's event loop for up to a second.
    /// It must be awaited inside a Tokio runtime with timers; the session's pages then work from
    /// any executor while that runtime runs.
    ///
    /// # Errors
    ///
    /// A launch fails with one of these kinds:
    ///
    /// - [`volt_browser::Error::NoRuntime`] outside a Tokio runtime.
    /// - [`volt_browser::Error::Timeout`] when the thread that may touch webviews does not answer
    ///   in time.
    /// - [`volt_browser::Error::Engine`], with the reason as its message, when the webview itself
    ///   cannot run here or that thread cannot be reached:
    ///   - on a target without a system webview, which Linux and the BSDs are without the
    ///     `webkitgtk` feature;
    ///   - on macOS when the main thread runs no event loop and the call is not awaited there, as
    ///     in a terminal program's tasks or a test under the default harness;
    ///   - on macOS when the call blocks the main thread from inside its event loop;
    ///   - on Linux and the BSDs without a display.
    ///
    /// On Windows a missing `WebView2` Runtime shows only when opening a page fails.
    pub async fn launch(self, settings: Settings) -> Result<Session, Error> {
        let browser = LaunchedWebview::launch(&settings).await?;
        Session::new(browser, settings)
    }

    /// Runs `job` on another thread of the runtime and returns what it returns, so that the thread
    /// awaiting this call serves the session's windows for as long as the job runs.
    ///
    /// It is for a macOS program without an event loop on its main thread, as a terminal program
    /// is: awaited on the main thread, as in the body of `#[tokio::main]`, it keeps every window
    /// served the whole time, also while the job waits for something of its own. On other systems
    /// only the thread the job runs on changes. On a runtime with a single thread, and outside a
    /// runtime, the job runs in place. A job that panics panics here, and a job still running when
    /// this call is dropped is stopped.
    pub async fn host<F>(self, job: F) -> F::Output
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        if !Self::has_other_threads() {
            return job.await;
        }
        let mut hosted = HostedJob(tokio::spawn(job));
        match CallerThread::wait_serving_windows(&mut hosted.0).await {
            Ok(output) => output,
            Err(join_error) => panic::resume_unwind(join_error.into_panic()),
        }
    }

    /// Whether this runs inside a runtime that has another thread to run a job on.
    fn has_other_threads() -> bool {
        Handle::try_current()
            .is_ok_and(|runtime| !matches!(runtime.runtime_flavor(), RuntimeFlavor::CurrentThread))
    }
}

/// A job on the runtime's other threads, stopped when dropped.
struct HostedJob<T>(JoinHandle<T>);

impl<T> Drop for HostedJob<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}
