//! A person who clicks and types in a shown page.

use volt_browser::{By, Settings};

#[cfg(not(target_os = "windows"))]
use super::linux_screen::Screen;
use super::site::Site;
use super::test_session::TestSession;
#[cfg(target_os = "windows")]
use super::windows_screen::Screen;

/// A click in a shown page and the typing that follows it, both made on the screen.
pub struct ClickAndTyping;

impl ClickAndTyping {
    /// Shows a page, clicks in its window and types into its text box, and checks that the page
    /// got the click and the letters. On Windows the typing may press the lock keys as well, so
    /// only elsewhere the page must have got three keys.
    pub async fn check() {
        let site = Site::start();
        let settings = Settings {
            timeout: TestSession::SHORT_TIMEOUT,
            ..TestSession::shown_settings()
        };
        let (session, page) = TestSession::launch_with_page(settings).await;
        page.goto(&site.url(Site::INPUT_COUNTER_PATH))
            .await
            .unwrap();

        Screen::click_page_window().await;
        page.wait_until("function () { return window.clicks === 1; }", &())
            .await
            .unwrap();
        page.find(By::id("box")).focus().await.unwrap();
        Screen::type_abc().await;
        page.wait_until(
            "function () { return document.getElementById('box').value === 'abc'; }",
            &(),
        )
        .await
        .unwrap();
        if !cfg!(target_os = "windows") {
            assert_eq!(page.evaluate::<u8>("window.keys").await.unwrap(), 3);
        }
        session.close().await;
    }
}
