use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinHandle;
use volt_browser::{Browser, Engine, Error, Session, Settings};

use crate::Webview;
use crate::launched_webview::LaunchedWebview;
use crate::platform::TestUrl;

/// Launches sessions on the test webview for the unit tests.
pub(crate) struct TestSession;

impl TestSession {
    /// The most a call waits in a session with [`TestSession::short_timeout_settings`].
    pub(crate) const SHORT_TIMEOUT: Duration = Duration::from_secs(1);
    /// The pause that lets a call made in another task reach the UI thread.
    pub(crate) const CALL_START_PAUSE: Duration = Duration::from_millis(20);

    /// Returns the settings of a session that waits [`TestSession::SHORT_TIMEOUT`] at most.
    pub(crate) fn short_timeout_settings() -> Settings {
        Settings {
            timeout: Self::SHORT_TIMEOUT,
            ..Settings::default()
        }
    }

    /// Launches a session from `settings`.
    pub(crate) async fn launch(settings: Settings) -> Session {
        Webview.launch(settings).await.unwrap()
    }

    /// Launches the webview below a session, with the short timeout, and opens its first engine.
    pub(crate) async fn launch_webview_with_engine() -> (LaunchedWebview, Arc<dyn Engine>) {
        Self::launch_webview_with_engine_and_timeout(Self::SHORT_TIMEOUT).await
    }

    /// Launches the webview below a session, with `timeout`, and opens its first engine.
    pub(crate) async fn launch_webview_with_engine_and_timeout(
        timeout: Duration,
    ) -> (LaunchedWebview, Arc<dyn Engine>) {
        let settings = Settings {
            timeout,
            ..Settings::default()
        };
        let browser = LaunchedWebview::launch(&settings).await.unwrap();
        let engine = browser.open().await.unwrap();
        (browser, engine)
    }

    /// Starts a goto that never ends in another task and returns once it has reached the page.
    pub(crate) async fn start_stuck_goto(
        engine: &Arc<dyn Engine>,
    ) -> JoinHandle<Result<(), Error>> {
        let engine = Arc::clone(engine);
        let goto = tokio::spawn(async move { engine.goto(&TestUrl::parse(TestUrl::STUCK)).await });
        tokio::time::sleep(Self::CALL_START_PAUSE).await;
        goto
    }
}
