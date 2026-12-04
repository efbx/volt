//! A web content process that dies while a page loads.

use std::time::Duration;

use tokio::time;
use volt_browser::Error;

use super::site::SilentSite;
use super::test_session::TestSession;
use super::titled_page::TITLED_PAGE_URL;

/// How long a goto has been waiting when its web content process is killed.
const WAIT_BEFORE_KILL: Duration = Duration::from_millis(500);

/// The death of a page's web content process while a goto waits on it.
pub struct WebProcessCrash;

impl WebProcessCrash {
    /// Opens a page, has `kill_process` kill its web content process while a goto waits on a site
    /// that never answers, and checks that the goto ends as `is_expected` says and that the page
    /// loads the next one.
    pub async fn check(kill_process: impl FnOnce(), is_expected: fn(&Result<(), Error>) -> bool) {
        let silent_site = SilentSite::start();
        let silent_url = silent_site.url();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        let stuck_page = page.clone();
        let pending_goto = tokio::spawn(async move { stuck_page.goto(&silent_url).await });
        time::sleep(WAIT_BEFORE_KILL).await;

        kill_process();
        let cut_off = pending_goto.await.unwrap();
        assert!(is_expected(&cut_off), "{cut_off:?}");
        page.goto(TITLED_PAGE_URL).await.unwrap();
        assert_eq!(page.title().await.unwrap(), "volt");
        session.close().await;
    }
}
