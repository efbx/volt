use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use volt_browser::{Browser, Engine, Error, Settings};

use crate::WebviewError;
use crate::pages_handle::PagesHandle;
use crate::tab::Tab;

/// The most closing waits for the session's windows to close.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

/// A launched webview: one session's pages, on the thread that may touch their windows.
#[derive(Debug)]
pub(crate) struct LaunchedWebview {
    /// The handle to the session's pages, shared with every page.
    pages: Arc<PagesHandle>,
    /// The id the next page gets.
    next_page_id: AtomicU64,
}

impl LaunchedWebview {
    /// Reaches the thread that may touch webviews and puts the session's pages there, waiting at
    /// most `settings.timeout`.
    pub(crate) async fn launch(settings: &Settings) -> Result<Self, WebviewError> {
        let pages = PagesHandle::start(settings).await?;
        Ok(Self {
            pages: Arc::new(pages),
            next_page_id: AtomicU64::new(1),
        })
    }
}

#[async_trait]
impl Browser for LaunchedWebview {
    async fn open(&self) -> Result<Arc<dyn Engine>, Error> {
        let id = self.next_page_id.fetch_add(1, Ordering::Relaxed);
        self.pages
            .call(move |pages, answer_sender| pages.open(id, answer_sender))
            .await?;
        Ok(Arc::new(Tab::new(Arc::clone(&self.pages), id)))
    }

    /// Closes every page of the session and waits, a few seconds at most, until their windows are
    /// gone; calls through its pages then fail with [`Error::Closed`].
    async fn close(&self) {
        let _ = self
            .pages
            .call_with_timeout(CLOSE_TIMEOUT, |pages, answer_sender| {
                pages.close_all();
                let _ = answer_sender.send(Ok(()));
            })
            .await;
    }
}

impl Drop for LaunchedWebview {
    fn drop(&mut self) {
        self.pages.close_all();
    }
}

#[cfg(test)]
mod tests {
    use futures::executor;
    use tokio::runtime::Builder;
    use volt_browser::{Browser, Error};

    use crate::platform::{ExamplePage, TestScript};
    use crate::test_session::TestSession;

    #[tokio::test]
    async fn a_launched_webview_opens_a_page_that_has_loaded() {
        let (browser, engine) = TestSession::launch_webview_with_engine().await;

        engine.goto(&ExamplePage::url()).await.unwrap();
        browser.close().await;
    }

    #[tokio::test]
    async fn dropping_the_launched_webview_closes_its_pages() {
        let (browser, engine) = TestSession::launch_webview_with_engine().await;

        drop(browser);
        let goto = engine.goto(&ExamplePage::url()).await;
        assert!(matches!(goto, Err(Error::Closed)));
    }

    #[tokio::test]
    async fn closing_fails_a_goto_still_waiting() {
        let (browser, engine) = TestSession::launch_webview_with_engine().await;
        let stuck_goto = TestSession::start_stuck_goto(&engine).await;

        browser.close().await;
        let closed = stuck_goto.await.unwrap();
        assert!(matches!(closed, Err(Error::Closed)));
    }

    #[test]
    fn a_page_works_from_another_executor_while_its_runtime_runs() {
        let runtime = Builder::new_multi_thread().enable_all().build().unwrap();
        let (_browser, engine) = runtime.block_on(TestSession::launch_webview_with_engine());

        assert_eq!(executor::block_on(engine.evaluate("2")).unwrap(), 2);
        assert!(matches!(
            executor::block_on(engine.evaluate(TestScript::NEVER_ANSWERED)),
            Err(Error::Timeout(_))
        ));
    }
}
