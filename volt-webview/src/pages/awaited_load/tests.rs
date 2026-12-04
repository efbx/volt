use super::{AwaitedLoad, GotoTarget, LoadEnd};
use crate::WebviewError;
use crate::platform::LoadEvent;

/// What stands for the answer sender of a goto.
const GOTO: u8 = 1;
/// What stands for the answer sender of the goto after it.
const NEXT_GOTO: u8 = 2;
/// What stands for the answer sender of a new page.
const NEW_PAGE: u8 = 3;

/// Makes the awaited loads of these tests and ends them.
struct TestLoad;

impl TestLoad {
    /// Returns the load a goto to `target` waits for, which has not started.
    fn goto(target: GotoTarget) -> AwaitedLoad<u8> {
        let mut load = AwaitedLoad::None;
        assert_eq!(load.begin_goto(GOTO, target), None);
        load
    }

    /// Reports a finished load and returns the answer sender whose load it ends as loaded.
    fn finish(load: &mut AwaitedLoad<u8>) -> Option<u8> {
        load.apply_event(LoadEvent::Ended(Ok(())))
            .map(|(answer_sender, end)| {
                assert!(matches!(end, LoadEnd::Loaded), "{end:?}");
                answer_sender
            })
    }

    /// Returns the event of a load that failed.
    fn failed() -> LoadEvent {
        LoadEvent::Ended(Err(Box::from("unreachable")))
    }
}

#[test]
fn a_goto_ends_when_a_load_starts_then_finishes() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(GOTO));
    assert_eq!(load, AwaitedLoad::None);
}

#[test]
fn an_end_before_the_start_belongs_to_an_earlier_load() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert_eq!(TestLoad::finish(&mut load), None);
    assert!(load.apply_event(TestLoad::failed()).is_none());
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(GOTO));
}

#[test]
fn a_redirect_keeps_the_goto_waiting_for_the_next_end() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(GOTO));
    assert_eq!(TestLoad::finish(&mut load), None);
}

#[test]
fn a_failed_load_ends_its_goto_and_its_own_finish_ends_nothing() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    load.apply_event(LoadEvent::Started);
    assert!(matches!(
        load.apply_event(TestLoad::failed()),
        Some((GOTO, LoadEnd::Failed(_)))
    ));
    assert_eq!(TestLoad::finish(&mut load), None);
}

#[test]
fn a_goto_whose_load_opens_the_blank_page_ends_as_opened_blank() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert!(load.apply_event(LoadEvent::OpenedBlank).is_none());
    assert!(matches!(
        load.apply_event(LoadEvent::Ended(Ok(()))),
        Some((GOTO, LoadEnd::OpenedBlank))
    ));
    assert_eq!(load, AwaitedLoad::None);
}

#[test]
fn a_goto_to_an_about_page_takes_the_blank_page_as_its_own() {
    let mut load = TestLoad::goto(GotoTarget::AboutPage);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert!(load.apply_event(LoadEvent::OpenedBlank).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(GOTO));
}

#[test]
fn a_blank_page_before_the_start_belongs_to_an_earlier_load() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert!(load.apply_event(LoadEvent::OpenedBlank).is_none());
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(GOTO));
}

#[test]
fn a_new_page_takes_the_blank_page_as_its_own() {
    let mut load = AwaitedLoad::NewPage(NEW_PAGE);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert!(load.apply_event(LoadEvent::OpenedBlank).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(NEW_PAGE));
}

#[test]
fn the_end_of_the_content_process_ends_any_wait() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert!(matches!(
        load.apply_event(LoadEvent::Crashed),
        Some((GOTO, LoadEnd::Crashed))
    ));
    let mut new_page = AwaitedLoad::NewPage(NEW_PAGE);
    assert!(matches!(
        new_page.apply_event(LoadEvent::Crashed),
        Some((NEW_PAGE, LoadEnd::Crashed))
    ));
    let mut none = AwaitedLoad::<u8>::None;
    assert!(none.apply_event(LoadEvent::Crashed).is_none());
}

#[test]
fn a_load_given_up_ends_only_a_goto_whose_load_has_not_started() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert!(matches!(
        load.apply_event(LoadEvent::GivenUp),
        Some((GOTO, LoadEnd::GivenUp))
    ));
    assert_eq!(load, AwaitedLoad::None);

    load.begin_goto(NEXT_GOTO, GotoTarget::OtherPage);
    load.apply_event(LoadEvent::Started);
    assert!(load.apply_event(LoadEvent::GivenUp).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(NEXT_GOTO));
    let mut new_page = AwaitedLoad::NewPage(NEW_PAGE);
    assert!(new_page.apply_event(LoadEvent::GivenUp).is_none());
    let mut none = AwaitedLoad::<u8>::None;
    assert!(none.apply_event(LoadEvent::GivenUp).is_none());
}

#[test]
fn a_new_page_waits_until_the_first_load_ends() {
    let mut load = AwaitedLoad::NewPage(NEW_PAGE);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(NEW_PAGE));
    assert_eq!(load, AwaitedLoad::None);
}

#[test]
fn an_idle_page_ignores_its_own_reloads() {
    let mut load = AwaitedLoad::<u8>::None;
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), None);
    assert!(load.apply_event(TestLoad::failed()).is_none());
    assert_eq!(load, AwaitedLoad::None);
}

#[test]
fn a_goto_replaces_the_wait_still_pending_and_waits_for_its_own_start() {
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    load.apply_event(LoadEvent::Started);
    let replaced = load.begin_goto(NEXT_GOTO, GotoTarget::OtherPage);
    assert_eq!(replaced, Some(GOTO));
    assert_eq!(TestLoad::finish(&mut load), None);
    assert!(load.apply_event(LoadEvent::Started).is_none());
    assert_eq!(TestLoad::finish(&mut load), Some(NEXT_GOTO));
}

#[test]
fn abandoning_returns_the_answer_sender_still_owed_an_answer() {
    assert_eq!(AwaitedLoad::<u8>::None.abandon(), None);
    assert_eq!(AwaitedLoad::NewPage(NEW_PAGE).abandon(), Some(NEW_PAGE));
    let mut load = TestLoad::goto(GotoTarget::OtherPage);
    assert_eq!(load.abandon(), Some(GOTO));
    assert_eq!(load, AwaitedLoad::None);
}

#[test]
fn each_end_tells_its_caller_its_outcome() {
    assert!(LoadEnd::Loaded.outcome().is_ok());
    let failed = LoadEnd::Failed(Box::from("unreachable"));
    for end in [failed, LoadEnd::OpenedBlank, LoadEnd::GivenUp] {
        assert!(matches!(end.outcome(), Err(WebviewError::LoadFailed(_))));
    }
    let crashed = LoadEnd::Crashed.outcome();
    assert!(matches!(crashed, Err(WebviewError::Crashed)));
}
