use std::future;
use std::thread;
use std::time::{Duration, Instant};

use futures::executor;
use tokio::sync::oneshot;
use volt_browser::{Error, Settings};

use super::Webview;
use crate::WebviewError;
use crate::launched_webview::LaunchedWebview;
use crate::platform::{ExamplePage, TestUrl, TestUserAgent};
use crate::test_session::TestSession;

#[tokio::test(flavor = "multi_thread")]
async fn a_hosted_job_runs_on_another_thread_and_returns_its_value() {
    let ran_on = Webview.host(async { thread::current().id() }).await;
    assert_ne!(ran_on, thread::current().id());
}

#[tokio::test]
async fn a_hosted_job_runs_in_place_on_a_runtime_with_one_thread() {
    let ran_on = Webview.host(async { thread::current().id() }).await;
    assert_eq!(ran_on, thread::current().id());
}

#[test]
fn a_hosted_job_runs_in_place_outside_a_runtime() {
    let ran_on = executor::block_on(Webview.host(async { thread::current().id() }));
    assert_eq!(ran_on, thread::current().id());
}

#[tokio::test(flavor = "multi_thread")]
#[should_panic(expected = "from the job")]
async fn a_hosted_job_that_panics_panics_at_the_call() {
    Webview.host(async { panic!("from the job") }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hosted_job_is_stopped_when_the_call_is_dropped() {
    let (held_by_job, job_dropped) = oneshot::channel::<()>();
    let call = Webview.host(async move {
        let _held_by_job = held_by_job;
        future::pending::<()>().await;
    });

    assert!(
        tokio::time::timeout(Duration::from_millis(50), call)
            .await
            .is_err()
    );
    assert!(matches!(
        tokio::time::timeout(TestSession::SHORT_TIMEOUT, job_dropped).await,
        Ok(Err(_))
    ));
}

#[test]
fn a_webview_outside_a_tokio_runtime_fails_to_launch() {
    let settings = TestSession::short_timeout_settings();
    let browser = executor::block_on(LaunchedWebview::launch(&settings));
    assert!(matches!(browser, Err(WebviewError::NoRuntime)));

    let session = executor::block_on(Webview.launch(settings));
    assert!(matches!(session, Err(Error::NoRuntime)));
}

#[tokio::test]
async fn a_page_that_cannot_open_fails_with_the_webviews_reason() {
    let settings = Settings {
        user_agent: Some(TestUserAgent::REFUSED.to_owned()),
        ..TestSession::short_timeout_settings()
    };
    let session = TestSession::launch(settings).await;
    let page = session.new_page().await;
    let error = WebviewError::inside_engine_error(&page);
    assert!(matches!(error, Some(WebviewError::Webview(_))));
}

#[tokio::test]
async fn a_session_drives_its_pages_through_the_shared_commands() {
    let session = TestSession::launch(TestSession::short_timeout_settings()).await;
    let page = session.new_page().await.unwrap();

    page.goto(ExamplePage::URL).await.unwrap();
    let cookies = page.cookies_for(ExamplePage::URL).await.unwrap();
    assert_eq!(cookies, [ExamplePage::cookie()]);
    page.show().await.unwrap();
    page.hide().await.unwrap();
    session.close().await;
    let goto = page.goto(ExamplePage::URL).await;
    assert!(matches!(goto, Err(Error::Closed)));
}

#[tokio::test]
async fn run_hands_its_job_a_page_and_returns_the_result() {
    let session = TestSession::launch(TestSession::short_timeout_settings()).await;
    let cookies = session
        .run(|page| async move {
            page.goto(ExamplePage::URL).await?;
            page.cookies_for(ExamplePage::URL).await
        })
        .await;

    assert_eq!(cookies.unwrap(), [ExamplePage::cookie()]);
}

#[tokio::test]
async fn a_job_that_outlasts_the_timeout_fails_and_closes_the_session() {
    let (page_sender, page_receiver) = oneshot::channel();
    let session = TestSession::launch(TestSession::short_timeout_settings()).await;
    let result = session
        .run(|page| async move {
            let _ = page_sender.send(page);
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(())
        })
        .await;

    assert!(matches!(
        result,
        Err(Error::Timeout(timeout)) if timeout == TestSession::SHORT_TIMEOUT
    ));
    let page = page_receiver.await.unwrap();
    let goto = page.goto(ExamplePage::URL).await;
    assert!(matches!(goto, Err(Error::Closed)));
}

#[tokio::test]
async fn run_returns_at_its_timeout_while_the_ui_thread_is_busy() {
    let start = Instant::now();
    let session = TestSession::launch(TestSession::short_timeout_settings()).await;
    let result = session
        .run(|page| async move { page.goto(TestUrl::BUSY).await })
        .await;

    assert!(matches!(result, Err(Error::Timeout(_))));
    let elapsed = start.elapsed();
    assert!(elapsed < TestUrl::BUSY_DURATION, "{elapsed:?}");
}
