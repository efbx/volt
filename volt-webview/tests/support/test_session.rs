//! The sessions whose pages a test drives.

use std::time::Duration;

use volt_browser::{Page, Session, Settings};
use volt_webview::Webview;

/// Makes the settings of the tests, launches their sessions and opens their pages.
pub struct TestSession;

impl TestSession {
    /// The most the launch and each call of a session with
    /// [`TestSession::short_timeout_settings`] wait.
    pub const SHORT_TIMEOUT: Duration = Duration::from_secs(5);

    /// Returns the settings of a session that waits [`TestSession::SHORT_TIMEOUT`] at most.
    pub fn short_timeout_settings() -> Settings {
        Settings {
            timeout: Self::SHORT_TIMEOUT,
            ..Settings::default()
        }
    }

    /// Returns the settings of a session whose pages are shown.
    pub fn shown_settings() -> Settings {
        Settings {
            visible: true,
            ..Settings::default()
        }
    }

    /// Launches a session as `settings` say.
    pub async fn launch(settings: Settings) -> Session {
        Webview.launch(settings).await.unwrap()
    }

    /// Launches a session as `settings` say and opens its first page.
    pub async fn launch_with_page(settings: Settings) -> (Session, Page) {
        let session = Self::launch(settings).await;
        let page = session.new_page().await.unwrap();
        (session, page)
    }
}
