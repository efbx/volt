use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use url::Url;
use volt_browser::{Browser, Cookie, Error};

use crate::WebviewError;
use crate::platform::{ExamplePage, TestScript, TestUrl};
use crate::test_session::TestSession;

#[tokio::test]
async fn each_call_reaches_the_page_and_reads_its_answer() {
    let (browser, engine) = TestSession::launch_webview_with_engine().await;
    let url = ExamplePage::url();

    engine.goto(&url).await.unwrap();
    assert_eq!(engine.evaluate("2").await.unwrap(), 2);
    assert_eq!(
        engine.evaluate(r#"{"title":"volt"}"#).await.unwrap(),
        json!({"title": "volt"})
    );
    assert_eq!(engine.evaluate("undefined").await.unwrap(), Value::Null);
    assert_eq!(engine.cookies(&url).await.unwrap(), [ExamplePage::cookie()]);
    engine.set_visible(true).await.unwrap();
    engine.set_visible(false).await.unwrap();
    browser.close().await;
}

#[tokio::test]
async fn the_cookie_store_gives_the_cookies_of_a_url_and_takes_and_drops_them() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;
    let elsewhere = Url::parse("https://example.org/").unwrap();
    assert_eq!(engine.cookies(&elsewhere).await.unwrap().len(), 0);

    let added = Cookie::new("theme", "dark", "example.org");
    engine.set_cookie(&added).await.unwrap();
    let stored = engine.cookies(&elsewhere).await.unwrap();
    assert_eq!(stored, std::slice::from_ref(&added));
    engine.delete_cookie(&added).await.unwrap();
    assert_eq!(engine.cookies(&elsewhere).await.unwrap().len(), 0);
    let kept = engine.cookies(&ExamplePage::url()).await.unwrap();
    assert_eq!(kept, [ExamplePage::cookie()]);
}

#[tokio::test]
async fn a_goto_that_never_ends_times_out_and_the_next_one_works() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    assert!(matches!(
        engine.goto(&TestUrl::parse(TestUrl::STUCK)).await,
        Err(Error::Timeout(timeout)) if timeout == TestSession::SHORT_TIMEOUT
    ));
    engine.goto(&ExamplePage::url()).await.unwrap();
}

#[tokio::test]
async fn a_goto_whose_load_the_webview_gave_up_fails_at_once_and_the_next_one_works() {
    let timeout = Duration::from_secs(5);
    let (_browser, engine) = TestSession::launch_webview_with_engine_and_timeout(timeout).await;
    let start = Instant::now();

    let given_up = engine.goto(&TestUrl::parse(TestUrl::GIVEN_UP)).await;
    let error = WebviewError::inside_engine_error(&given_up);
    assert!(matches!(error, Some(WebviewError::LoadFailed(_))));
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
    engine.goto(&ExamplePage::url()).await.unwrap();
}

#[tokio::test]
async fn a_goto_still_waiting_fails_when_another_replaces_it() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;
    let stuck_goto = TestSession::start_stuck_goto(&engine).await;

    engine.goto(&ExamplePage::url()).await.unwrap();
    let replaced = stuck_goto.await.unwrap();
    let error = WebviewError::inside_engine_error(&replaced);
    assert!(matches!(error, Some(WebviewError::Replaced)));
}

#[tokio::test]
async fn a_refused_url_fails_the_goto_and_leaves_the_page_usable() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    let refused = engine.goto(&TestUrl::parse(TestUrl::REFUSED)).await;
    let error = WebviewError::inside_engine_error(&refused);
    assert!(matches!(error, Some(WebviewError::Webview(_))));
    engine.goto(&ExamplePage::url()).await.unwrap();
}

#[tokio::test]
async fn a_goto_that_ends_on_the_webviews_error_page_fails_with_its_error_code() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    let failed = engine.goto(&TestUrl::parse(TestUrl::ERROR_PAGE)).await;
    assert!(matches!(
        WebviewError::inside_engine_error(&failed),
        Some(WebviewError::LoadFailed(code)) if code.to_string() == TestUrl::ERROR_CODE
    ));
    engine.goto(&ExamplePage::url()).await.unwrap();
}

#[tokio::test]
async fn an_expression_never_answered_times_out() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    assert!(matches!(
        engine.evaluate(TestScript::NEVER_ANSWERED).await,
        Err(Error::Timeout(_))
    ));
    assert_eq!(engine.evaluate("2").await.unwrap(), 2);
}

#[tokio::test]
async fn a_value_that_is_not_json_fails() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    assert!(matches!(engine.evaluate("{").await, Err(Error::Json(_))));
}

#[tokio::test]
async fn a_panicking_webview_call_fails_and_the_page_keeps_working() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    assert!(matches!(
        engine.evaluate(TestScript::PANICKING).await,
        Err(Error::Closed)
    ));
    assert_eq!(engine.evaluate("2").await.unwrap(), 2);
}

#[tokio::test]
async fn a_closed_page_fails_every_later_call_through_its_clones() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;
    let same_engine = Arc::clone(&engine);
    let url = ExamplePage::url();

    engine.close().await.unwrap();
    let goto = same_engine.goto(&url).await;
    assert!(matches!(goto, Err(Error::Closed)));
    let cookies = same_engine.cookies(&url).await;
    assert!(matches!(cookies, Err(Error::Closed)));
    let close = same_engine.close().await;
    assert!(matches!(close, Err(Error::Closed)));
}

#[tokio::test]
async fn a_cancelled_goto_leaves_the_page_usable() {
    let (_browser, engine) = TestSession::launch_webview_with_engine().await;

    let stuck = TestUrl::parse(TestUrl::STUCK);
    let cancelled = tokio::time::timeout(Duration::from_millis(10), engine.goto(&stuck)).await;
    assert!(cancelled.is_err());
    engine.goto(&ExamplePage::url()).await.unwrap();
}

#[tokio::test]
async fn a_goto_whose_caller_gave_up_before_its_turn_never_replaces_a_live_one() {
    let timeout = Duration::from_secs(10);
    let (browser, engine) = TestSession::launch_webview_with_engine_and_timeout(timeout).await;
    let live_goto = TestSession::start_stuck_goto(&engine).await;
    let busy_engine = Arc::clone(&engine);
    let busy_script = tokio::spawn(async move { busy_engine.evaluate(TestScript::BUSY).await });
    tokio::time::sleep(TestSession::CALL_START_PAUSE).await;

    let url = ExamplePage::url();
    let abandoned = tokio::time::timeout(Duration::from_millis(50), engine.goto(&url)).await;
    assert!(abandoned.is_err());
    assert_eq!(busy_script.await.unwrap().unwrap(), 1);
    browser.close().await;
    let closed = live_goto.await.unwrap();
    assert!(matches!(closed, Err(Error::Closed)));
}
