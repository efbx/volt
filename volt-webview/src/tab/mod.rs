#[cfg(test)]
mod tests;

use std::sync::Arc;
#[cfg(any(test, target_os = "macos"))]
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use url::Url;
use volt_browser::{Cookie, Engine, Error};

use crate::WebviewError;
use crate::pages_handle::PagesHandle;
#[cfg(any(test, target_os = "windows"))]
use crate::platform::ErrorPage;
use crate::wrapped_expression::WrappedExpression;

/// One page of a session, driven from any thread: a window in the system webview and what it
/// shows. Dropping it leaves the window open until [`close`](Engine::close) or the end of the
/// session. A person who closes a shown window only hides it: the page goes on, and showing it
/// brings it back.
#[derive(Debug)]
pub(crate) struct Tab {
    /// The handle to the session's pages.
    pages: Arc<PagesHandle>,
    /// The session's id for the page.
    id: u64,
}

impl Tab {
    /// The pause between two looks whether the webview gave up the load a goto waits for.
    #[cfg(any(test, target_os = "macos"))]
    const LOAD_CHECK_PAUSE: Duration = Duration::from_millis(50);

    /// Returns the page the session knows as `id`.
    pub(crate) fn new(pages: Arc<PagesHandle>, id: u64) -> Self {
        Self { pages, id }
    }

    /// Starts loading `url` and waits for the end of that load, having the page look after every
    /// [`Tab::LOAD_CHECK_PAUSE`] whether its webview gave the load up.
    #[cfg(any(test, target_os = "macos"))]
    async fn load(&self, url: String) -> Result<(), WebviewError> {
        let id = self.id;
        self.pages
            .call_with_checks(
                Self::LOAD_CHECK_PAUSE,
                move |pages, answer_sender| pages.goto(id, &url, answer_sender),
                move |pages| pages.end_given_up_load(id),
            )
            .await
    }

    /// Starts loading `url` and waits for the end of that load.
    #[cfg(not(any(test, target_os = "macos")))]
    async fn load(&self, url: String) -> Result<(), WebviewError> {
        let id = self.id;
        self.pages
            .call(move |pages, answer_sender| pages.goto(id, &url, answer_sender))
            .await
    }

    /// Fails with the load's failure when the page a load just ended on is the error page
    /// `WebView2` shows in place of one it could not load.
    #[cfg(any(test, target_os = "windows"))]
    async fn check_for_error_page(&self) -> Result<(), WebviewError> {
        let id = self.id;
        let json = self
            .pages
            .call(move |pages, answer_sender| {
                pages.evaluate(id, ErrorPage::ERROR_CODE_SCRIPT, answer_sender);
            })
            .await?;
        ErrorPage::check_error_code(&json)
    }
}

#[async_trait]
impl Engine for Tab {
    /// Loads `url` and waits for the end of that load. `WKWebView` reports no load it gave up
    /// before a page came, so on macOS the page looks for one while the goto waits. `WebView2`
    /// ends a load it could not make as a finished one, on its own error page, so on Windows the
    /// page is then asked whether it is that page.
    async fn goto(&self, url: &Url) -> Result<(), Error> {
        self.load(url.as_str().to_owned()).await?;
        #[cfg(any(test, target_os = "windows"))]
        self.check_for_error_page().await?;
        Ok(())
    }

    /// Evaluates the expression `script` and returns its value as JSON, as the page's own
    /// `JSON.stringify` makes it: `undefined`, a function, a value JSON cannot hold and an
    /// expression that throws give [`Value::Null`].
    async fn evaluate(&self, script: &str) -> Result<Value, Error> {
        let id = self.id;
        let script = WrappedExpression::wrap(script);
        let json = self
            .pages
            .call(move |pages, answer_sender| pages.evaluate(id, &script, answer_sender))
            .await?;
        Ok(WrappedExpression::parse_result(&json)?)
    }

    async fn cookies(&self, url: &Url) -> Result<Vec<Cookie>, Error> {
        let id = self.id;
        let url = url.clone();
        Ok(self
            .pages
            .call(move |pages, answer_sender| pages.cookies(id, &url, answer_sender))
            .await?)
    }

    async fn set_cookie(&self, cookie: &Cookie) -> Result<(), Error> {
        let id = self.id;
        let cookie = cookie.clone();
        Ok(self
            .pages
            .call(move |pages, answer_sender| pages.set_cookie(id, &cookie, answer_sender))
            .await?)
    }

    async fn delete_cookie(&self, cookie: &Cookie) -> Result<(), Error> {
        let id = self.id;
        let cookie = cookie.clone();
        Ok(self
            .pages
            .call(move |pages, answer_sender| pages.delete_cookie(id, &cookie, answer_sender))
            .await?)
    }

    async fn set_visible(&self, visible: bool) -> Result<(), Error> {
        let id = self.id;
        Ok(self
            .pages
            .call_answered_at_once(move |pages| pages.set_visible(id, visible))
            .await?)
    }

    async fn close(&self) -> Result<(), Error> {
        let id = self.id;
        Ok(self
            .pages
            .call_answered_at_once(move |pages| pages.close(id))
            .await?)
    }
}
