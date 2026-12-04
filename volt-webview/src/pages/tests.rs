use std::rc::Rc;

use serde_json::Value;
use tokio::sync::oneshot::error::TryRecvError;
use tokio::sync::oneshot::{self, Receiver};
use volt_browser::Cookie;

use super::Pages;
use crate::WebviewError;
use crate::platform::{ExamplePage, PageSettings, TestScript, TestUrl, TestUserAgent};
use crate::wrapped_expression::WrappedExpression;

/// Makes the pages of these tests, which live on the test thread, and drives page 1 of them.
struct TestPages;

impl TestPages {
    /// Returns pages with the given user agent, none of them open.
    fn without_open_page(user_agent: Option<&str>) -> Pages {
        Pages::new(PageSettings {
            visible: false,
            user_agent: user_agent.map(str::to_owned),
        })
    }

    /// Returns pages whose page 1 is open.
    fn with_first_page_open() -> Pages {
        let pages = Self::without_open_page(None);
        let mut answer = Self::open_first_page(&pages);
        assert!(matches!(answer.try_recv(), Ok(Ok(()))));
        pages
    }

    /// Opens page 1 and returns where the answer arrives.
    fn open_first_page(pages: &Pages) -> Receiver<Result<(), WebviewError>> {
        let (answer_sender, answer) = oneshot::channel();
        pages.open(1, answer_sender);
        answer
    }

    /// Starts a goto to `url` on page 1 and returns where its answer arrives.
    fn goto(pages: &Pages, url: &str) -> Receiver<Result<(), WebviewError>> {
        let (answer_sender, answer) = oneshot::channel();
        pages.goto(1, url, answer_sender);
        answer
    }

    /// Evaluates `expression` on page 1 and returns where the JSON text of its value arrives.
    fn evaluate(pages: &Pages, expression: &str) -> Receiver<Result<String, WebviewError>> {
        let (answer_sender, answer) = oneshot::channel();
        pages.evaluate(1, expression, answer_sender);
        answer
    }

    /// Reads page 1's cookies for [`ExamplePage::URL`] and returns where they arrive.
    fn cookies(pages: &Pages) -> Receiver<Result<Vec<Cookie>, WebviewError>> {
        let (answer_sender, answer) = oneshot::channel();
        pages.cookies(1, &ExamplePage::url(), answer_sender);
        answer
    }
}

#[test]
fn a_page_that_cannot_open_fails_its_caller() {
    let pages = TestPages::without_open_page(Some(TestUserAgent::REFUSED));

    let refused = TestPages::open_first_page(&pages).try_recv();
    assert!(matches!(refused, Ok(Err(WebviewError::Webview(_)))));
    assert!(pages.page(1).is_none());
}

#[test]
fn a_goto_is_answered_when_its_load_ends() {
    let pages = TestPages::with_first_page_open();

    let mut answer = TestPages::goto(&pages, ExamplePage::URL);
    assert!(matches!(answer.try_recv(), Ok(Ok(()))));
}

#[test]
fn a_goto_that_never_ends_is_replaced_by_the_next() {
    let pages = TestPages::with_first_page_open();
    let mut stuck = TestPages::goto(&pages, TestUrl::STUCK);
    assert!(stuck.try_recv().is_err());

    let mut next = TestPages::goto(&pages, ExamplePage::URL);
    assert!(matches!(stuck.try_recv(), Ok(Err(WebviewError::Replaced))));
    assert!(matches!(next.try_recv(), Ok(Ok(()))));
}

#[test]
fn a_refused_url_fails_its_goto_and_leaves_no_wait_behind() {
    let pages = TestPages::with_first_page_open();

    let refused = TestPages::goto(&pages, TestUrl::REFUSED).try_recv();
    assert!(matches!(refused, Ok(Err(WebviewError::Webview(_)))));
    let mut next = TestPages::goto(&pages, ExamplePage::URL);
    assert!(matches!(next.try_recv(), Ok(Ok(()))));
}

#[test]
fn a_failed_load_fails_its_goto() {
    let pages = TestPages::with_first_page_open();

    let failed = TestPages::goto(&pages, TestUrl::FAILING).try_recv();
    assert!(matches!(failed, Ok(Err(WebviewError::LoadFailed(_)))));
}

#[test]
fn a_goto_whose_load_opens_the_blank_page_fails() {
    let pages = TestPages::with_first_page_open();

    let blank = TestPages::goto(&pages, TestUrl::OPENS_BLANK_PAGE).try_recv();
    assert!(matches!(blank, Ok(Err(WebviewError::LoadFailed(_)))));
}

#[test]
fn a_goto_to_the_blank_page_takes_it_as_its_own() {
    let pages = TestPages::with_first_page_open();

    let mut blank = TestPages::goto(&pages, TestUrl::BLANK_IN_CAPITALS);
    assert!(matches!(blank.try_recv(), Ok(Ok(()))));
}

#[test]
fn the_end_of_the_content_process_fails_the_goto() {
    let pages = TestPages::with_first_page_open();

    let mut crashed = TestPages::goto(&pages, TestUrl::CRASHING);
    assert!(matches!(crashed.try_recv(), Ok(Err(WebviewError::Crashed))));
}

#[test]
fn load_events_that_arrive_during_a_later_call_still_answer_their_goto() {
    let pages = TestPages::with_first_page_open();
    let mut late = TestPages::goto(&pages, TestUrl::REPORTED_WITH_NEXT_CALL);
    assert!(late.try_recv().is_err());

    let mut cookies = TestPages::cookies(&pages);
    assert!(matches!(late.try_recv(), Ok(Ok(()))));
    let cookies = cookies.try_recv().unwrap().unwrap();
    assert_eq!(cookies, [ExamplePage::cookie()]);
}

#[test]
fn a_start_left_by_a_replaced_load_counts_for_the_goto_that_replaced_it() {
    let pages = TestPages::with_first_page_open();
    let mut late = TestPages::goto(&pages, TestUrl::REPORTED_WITH_NEXT_CALL);

    let mut next = TestPages::goto(&pages, TestUrl::UNREPORTED);
    assert!(matches!(late.try_recv(), Ok(Err(WebviewError::Replaced))));
    assert!(matches!(next.try_recv(), Ok(Ok(()))));
}

#[test]
fn an_expression_is_answered_with_its_value() {
    let pages = TestPages::with_first_page_open();

    let two = TestPages::evaluate(&pages, "2").try_recv().unwrap();
    assert_eq!(WrappedExpression::parse_result(&two.unwrap()).unwrap(), 2);
    let nothing = TestPages::evaluate(&pages, "undefined").try_recv().unwrap();
    let value = WrappedExpression::parse_result(&nothing.unwrap()).unwrap();
    assert_eq!(value, Value::Null);
}

#[test]
fn an_expression_the_webview_drops_drops_its_answer() {
    let pages = TestPages::with_first_page_open();

    let mut answer = TestPages::evaluate(&pages, TestScript::DROPPED);
    assert!(matches!(answer.try_recv(), Err(TryRecvError::Closed)));
}

#[test]
fn an_expression_the_webview_refuses_is_answered_with_its_error() {
    let pages = TestPages::with_first_page_open();

    let refused = TestPages::evaluate(&pages, TestScript::REFUSED).try_recv();
    assert!(matches!(refused, Ok(Err(WebviewError::Webview(_)))));
}

#[test]
fn closing_a_page_fails_its_goto_and_every_later_call() {
    let pages = TestPages::with_first_page_open();
    let mut stuck = TestPages::goto(&pages, TestUrl::STUCK);

    pages.close(1).unwrap();
    assert!(matches!(stuck.try_recv(), Ok(Err(WebviewError::Closed))));
    let mut later = TestPages::goto(&pages, ExamplePage::URL);
    assert!(matches!(later.try_recv(), Ok(Err(WebviewError::Closed))));
    let mut cookies = TestPages::cookies(&pages);
    assert!(matches!(cookies.try_recv(), Ok(Err(WebviewError::Closed))));
    let shown = pages.set_visible(1, true);
    assert!(matches!(shown, Err(WebviewError::Closed)));
    assert!(matches!(pages.close(1), Err(WebviewError::Closed)));
}

#[test]
fn a_page_in_use_outlives_its_removal() {
    let pages = TestPages::with_first_page_open();
    let in_use = pages.page(1).unwrap();

    pages.close(1).unwrap();
    assert_eq!(Rc::strong_count(&in_use), 1);
    in_use.window.set_visible(true);
    assert!(in_use.window.is_visible());
}

#[test]
fn closing_the_session_fails_every_wait_and_refuses_new_pages() {
    let pages = TestPages::with_first_page_open();
    let mut stuck = TestPages::goto(&pages, TestUrl::STUCK);

    pages.close_all();
    assert!(matches!(stuck.try_recv(), Ok(Err(WebviewError::Closed))));
    let (answer_sender, mut answer) = oneshot::channel();
    pages.open(2, answer_sender);
    assert!(matches!(answer.try_recv(), Ok(Err(WebviewError::Closed))));
    assert!(pages.page(2).is_none());
}

#[test]
fn a_hidden_window_can_be_shown_and_hidden_again() {
    let pages = TestPages::with_first_page_open();
    let page = pages.page(1).unwrap();
    assert!(!page.window.is_visible());

    pages.set_visible(1, true).unwrap();
    assert!(page.window.is_visible());
    pages.set_visible(1, false).unwrap();
    assert!(!page.window.is_visible());
}

#[test]
fn a_broken_cookie_store_fails_its_reads() {
    let pages = TestPages::without_open_page(Some(TestUserAgent::FAILS_COOKIE_READS));
    let mut answer = TestPages::open_first_page(&pages);
    assert!(matches!(answer.try_recv(), Ok(Ok(()))));

    let cookies = TestPages::cookies(&pages).try_recv();
    assert!(matches!(cookies, Ok(Err(WebviewError::Webview(_)))));
}

#[test]
fn an_unknown_page_is_closed() {
    let pages = TestPages::with_first_page_open();

    let (answer_sender, mut answer) = oneshot::channel();
    pages.goto(9, ExamplePage::URL, answer_sender);
    assert!(matches!(answer.try_recv(), Ok(Err(WebviewError::Closed))));
    let (answer_sender, mut answer) = oneshot::channel();
    pages.evaluate(9, "2", answer_sender);
    assert!(matches!(answer.try_recv(), Ok(Err(WebviewError::Closed))));
}
