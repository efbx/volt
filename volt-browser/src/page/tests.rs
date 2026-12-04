use std::time::Duration;

use futures::executor;
use serde_json::{Value, json};
use tokio::runtime::Builder;

use crate::test_engine::{ScriptAnswer, TestEngine};
use crate::{By, Error};

#[tokio::test]
async fn an_expression_travels_as_script_text_and_its_value_comes_back_typed() {
    let engine = TestEngine::with_answers([ScriptAnswer::done_with(&42)]);
    let answer: u32 = engine.new_page().evaluate("20 + 22").await.unwrap();
    assert_eq!(answer, 42);
    assert_eq!(engine.received_commands()[0]["name"], "evaluate");
    assert_eq!(
        engine.text_after_command(0),
        ",function(){return (\n20 + 22\n)})"
    );
}

#[tokio::test]
async fn a_function_gets_its_argument_as_json() {
    let engine = TestEngine::with_answers([ScriptAnswer::done_with("tea, milk")]);
    let answer: String = engine
        .new_page()
        .call(
            "function (words) { return words.join(', '); }",
            &["tea", "milk"],
        )
        .await
        .unwrap();
    assert_eq!(answer, "tea, milk");
    assert_eq!(engine.received_commands()[0]["arg"], json!(["tea", "milk"]));
}

#[tokio::test]
async fn a_thrown_script_is_an_error_and_not_null() {
    let engine =
        TestEngine::with_answers([ScriptAnswer::failed("script", "nope is not defined", 0)]);
    let outcome = engine.new_page().evaluate::<Value>("nope").await;
    assert!(matches!(outcome, Err(Error::Script(message)) if message == "nope is not defined"));
}

#[tokio::test]
async fn a_pending_promise_is_asked_for_until_it_settles() {
    let engine = TestEngine::with_answers([
        ScriptAnswer::pending(),
        ScriptAnswer::pending(),
        ScriptAnswer::done_with("late"),
    ]);
    let answer: String = engine.new_page().evaluate("later()").await.unwrap();
    assert_eq!(answer, "late");
    assert_eq!(
        engine.received_command_names(),
        ["evaluate", "take_promise_answer", "take_promise_answer"]
    );
    let commands = engine.received_commands();
    assert_eq!(commands[0]["number"], commands[2]["number"]);
}

#[tokio::test]
async fn each_command_keeps_its_promise_under_its_own_number() {
    let engine =
        TestEngine::with_answers([ScriptAnswer::done_with(&1), ScriptAnswer::done_with(&2)]);
    let page = engine.new_page();
    page.evaluate::<u8>("1").await.unwrap();
    page.clone().evaluate::<u8>("2").await.unwrap();
    let commands = engine.received_commands();
    assert_ne!(commands[0]["number"], commands[1]["number"]);
}

#[tokio::test]
async fn a_rejected_promise_and_a_lost_document_fail_the_wait() {
    let rejected = TestEngine::with_answers([
        ScriptAnswer::pending(),
        ScriptAnswer::failed("script", "refused", 0),
    ]);
    assert!(matches!(
        rejected.new_page().evaluate::<Value>("later()").await,
        Err(Error::Script(message)) if message == "refused"
    ));
    let lost = TestEngine::with_answers([
        ScriptAnswer::pending(),
        ScriptAnswer::failed("document_gone", "", 0),
    ]);
    assert!(matches!(
        lost.new_page().evaluate::<Value>("later()").await,
        Err(Error::Detached)
    ));
}

#[tokio::test]
async fn a_promise_that_never_settles_times_out() {
    let engine = TestEngine::always_answering(ScriptAnswer::pending());
    let outcome = engine
        .new_page()
        .evaluate::<Value>("new Promise(function () {})")
        .await;
    assert!(matches!(outcome, Err(Error::Timeout(timeout)) if timeout == TestEngine::TIMEOUT));
}

#[tokio::test]
async fn a_call_a_navigation_cut_off_counts_as_not_ready() {
    let engine = TestEngine::with_results([
        Err(TestEngine::engine_error("context destroyed")),
        Ok(Value::Null),
        Ok(ScriptAnswer::done_with("Welcome")),
    ]);
    let text = engine.new_page().find(By::tag("h1")).text().await.unwrap();
    assert_eq!(text, "Welcome");
    assert_eq!(engine.received_commands().len(), 3);
}

#[tokio::test]
async fn an_engine_that_keeps_failing_gives_its_error_at_the_timeout() {
    let engine = TestEngine::always_failing(|| TestEngine::engine_error("no connection"));
    let outcome = engine.new_page().find(By::tag("h1")).text().await;
    assert!(matches!(outcome, Err(Error::Engine(cause)) if cause.to_string() == "no connection"));
}

#[tokio::test]
async fn a_closed_page_fails_without_waiting() {
    let engine = TestEngine::always_failing(|| Error::Closed);
    let outcome = engine.new_page().find(By::tag("h1")).text().await;
    assert!(matches!(outcome, Err(Error::Closed)));
    assert_eq!(engine.received_commands().len(), 1);
}

#[tokio::test]
async fn a_page_command_with_no_answer_reports_the_lost_document() {
    let engine = TestEngine::with_answers([Value::Null]);
    assert!(matches!(
        engine.new_page().evaluate::<Value>("1").await,
        Err(Error::Detached)
    ));
}

#[tokio::test]
async fn waiting_for_a_condition_asks_until_it_holds() {
    let engine = TestEngine::with_answers([ScriptAnswer::wait("unmet"), ScriptAnswer::done()]);
    engine
        .new_page()
        .wait_until("function (n) { return window.ready >= n; }", &3)
        .await
        .unwrap();
    let commands = engine.received_commands();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0]["name"], "wait_until");
    assert_eq!(commands[0]["arg"], 3);
}

#[tokio::test]
async fn showing_hiding_and_closing_reach_the_engine() {
    let engine = TestEngine::with_answers([]);
    let page = engine.new_page();
    page.show().await.unwrap();
    assert!(engine.is_visible());
    page.hide().await.unwrap();
    assert!(!engine.is_visible());
    page.close().await.unwrap();
    assert!(engine.is_closed());
}

#[test]
fn a_page_works_from_another_executor_while_its_runtime_runs() {
    let runtime = Builder::new_multi_thread()
        .worker_threads(1)
        .enable_time()
        .build()
        .unwrap();
    let engine = TestEngine::with_answers([
        ScriptAnswer::wait("missing"),
        ScriptAnswer::done_with("here"),
    ]);
    let page = runtime.block_on(async { engine.new_page() });
    let text = executor::block_on(page.find(By::id("late")).text()).unwrap();
    assert_eq!(text, "here");
    runtime.shutdown_timeout(Duration::from_secs(1));
}
