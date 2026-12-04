use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use chromiumoxide::Page;
use chromiumoxide::cdp::browser_protocol::network::{
    DeleteCookiesParams, GetCookiesParams, SetCookiesParams,
};
use chromiumoxide::cdp::browser_protocol::page::{
    DialogType, EventJavascriptDialogOpening, HandleJavaScriptDialogParams,
};
use chromiumoxide::cdp::js_protocol::runtime::EvaluateParams;
use chromiumoxide::error::CdpError;
use chromiumoxide::listeners::EventStream;
use futures::StreamExt;
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio::time;
use url::Url;
use volt_browser::{Cookie, Engine, Error};

use super::error::ChromeError;
use super::native_cookie::NativeCookie;

/// One Chrome tab as a page of [`volt_browser`]. Its dialogs are answered in a person's place
/// for as long as it lives.
#[derive(Debug)]
pub(super) struct Tab {
    /// The chromiumoxide page.
    page: Page,
    /// Whether the browser has a window to bring forward.
    has_window: bool,
    /// The most a call waits for Chrome's answer.
    timeout: Duration,
    /// The runtime that times the calls, which may come from another executor.
    runtime: Handle,
    /// The task that answers the page's dialogs, stopped with the tab.
    dialog_task: JoinHandle<()>,
    /// Whether this tab was closed. Chrome itself fails the calls to a closed tab only a moment
    /// later, once the tab is gone.
    closed: AtomicBool,
}

impl Tab {
    /// Returns the tab around `page`, whose calls wait `timeout` at most, and starts answering the
    /// page's dialogs. `has_window` says whether its browser has a window. `runtime` times the
    /// calls and answers the dialogs.
    pub(super) async fn new(
        page: Page,
        has_window: bool,
        timeout: Duration,
        runtime: Handle,
    ) -> Result<Self, ChromeError> {
        let dialogs = page
            .event_listener::<EventJavascriptDialogOpening>()
            .await?;
        let dialog_task = runtime.spawn(Self::answer_dialogs(page.clone(), dialogs));
        Ok(Self {
            page,
            has_window,
            timeout,
            runtime,
            dialog_task,
            closed: AtomicBool::new(false),
        })
    }

    /// Answers every dialog `page` opens, since Chrome holds a page's scripts until its dialog
    /// is answered: a page that asks before it is left is left, and an alert, a question or a
    /// request for text is dismissed.
    async fn answer_dialogs(page: Page, mut dialogs: EventStream<EventJavascriptDialogOpening>) {
        while let Some(dialog) = dialogs.next().await {
            let accept = dialog.r#type == DialogType::Beforeunload;
            let _ = page
                .execute(HandleJavaScriptDialogParams::new(accept))
                .await;
        }
    }

    /// The chromiumoxide page. Fails with [`Error::Closed`] once this tab was closed.
    fn page(&self) -> Result<&Page, Error> {
        if self.closed.load(Ordering::Relaxed) {
            Err(Error::Closed)
        } else {
            Ok(&self.page)
        }
    }

    /// Waits for Chrome's answer to `call`, the tab's timeout at most. chromiumoxide looks for
    /// calls that have run out of time only when something else wakes it, so a page too busy to
    /// answer would otherwise hold a call for good.
    async fn wait_for_answer<T>(
        &self,
        call: impl Future<Output = Result<T, CdpError>>,
    ) -> Result<T, Error> {
        let call_with_timeout = {
            let _entered = self.runtime.enter();
            time::timeout(self.timeout, call)
        };
        match call_with_timeout.await {
            Ok(answer) => Ok(answer.map_err(ChromeError::Cdp)?),
            Err(_) => Err(Error::Timeout(self.timeout)),
        }
    }
}

#[async_trait]
impl Engine for Tab {
    async fn goto(&self, url: &Url) -> Result<(), Error> {
        self.wait_for_answer(self.page()?.goto(url.as_str()))
            .await?;
        Ok(())
    }

    async fn evaluate(&self, script: &str) -> Result<Value, Error> {
        let mut params = EvaluateParams::new(script);
        params.await_promise = Some(false);
        let answer = self
            .wait_for_answer(self.page()?.evaluate_expression(params))
            .await?;
        Ok(answer.into_value().unwrap_or(Value::Null))
    }

    async fn cookies(&self, url: &Url) -> Result<Vec<Cookie>, Error> {
        let params = GetCookiesParams {
            urls: Some(vec![url.as_str().to_owned()]),
        };
        let found = self.wait_for_answer(self.page()?.execute(params)).await?;
        let cookies = found.result.cookies.into_iter();
        Ok(cookies.map(NativeCookie::to_shared).collect())
    }

    async fn set_cookie(&self, cookie: &Cookie) -> Result<(), Error> {
        let params = SetCookiesParams::new(vec![NativeCookie::from_shared(cookie)]);
        self.wait_for_answer(self.page()?.execute(params)).await?;
        Ok(())
    }

    async fn delete_cookie(&self, cookie: &Cookie) -> Result<(), Error> {
        let page = self.page()?;
        for domain in NativeCookie::stored_domains(cookie) {
            let mut params = DeleteCookiesParams::new(cookie.name.as_str());
            params.domain = Some(domain);
            params.path = Some(NativeCookie::stored_path(cookie).to_owned());
            self.wait_for_answer(page.execute(params)).await?;
        }
        Ok(())
    }

    async fn set_visible(&self, visible: bool) -> Result<(), Error> {
        let page = self.page()?;
        match (visible, self.has_window) {
            (true, true) => {
                self.wait_for_answer(page.bring_to_front()).await?;
                Ok(())
            }
            (false, false) => Ok(()),
            (true, false) => Err(Error::Unsupported(
                "showing a Chrome that runs without a window",
            )),
            (false, true) => Err(Error::Unsupported("hiding a Chrome window")),
        }
    }

    async fn close(&self) -> Result<(), Error> {
        self.wait_for_answer(self.page()?.clone().close()).await?;
        self.closed.store(true, Ordering::Relaxed);
        Ok(())
    }
}

impl Drop for Tab {
    fn drop(&mut self) {
        self.dialog_task.abort();
    }
}
