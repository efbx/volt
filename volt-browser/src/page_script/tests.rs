use serde_json::{Value, json};

use super::answer::FailureKind;
use super::{Answer, CallerScript, Command, CommandName, PAGE_SCRIPT, WaitReason};
use crate::test_engine::SentScript;
use crate::{Blocker, Error, Rect};

#[test]
fn the_page_script_is_sent_as_one_line_without_indentation() {
    assert!(!PAGE_SCRIPT.contains('\n'));
    assert!(!PAGE_SCRIPT.contains("  "));
}

#[test]
fn a_command_enters_the_script_as_json_after_the_page_script() {
    let command = Command {
        number: 7,
        ..Command::new(CommandName::StorageGet, "it's \"quoted\"\u{2028}")
    };
    let script = command.script().unwrap();
    let sent = SentScript::parse(&script);
    assert_eq!(
        sent.command,
        json!({"name": "storage_get", "path": null, "arg": "it's \"quoted\"\u{2028}", "previous_rect": null, "number": 7})
    );
    assert_eq!(sent.text_after_command, ")");
}

#[test]
fn the_callers_script_follows_the_command_on_lines_of_its_own() {
    let function = Command {
        caller_script: CallerScript::Function(
            "function (pair) { return pair[0] + pair[1]; } // sum",
        ),
        ..Command::new(CommandName::Call, &[1, 2])
    };
    assert_eq!(
        SentScript::parse(&function.script().unwrap()).text_after_command,
        ",(\nfunction (pair) { return pair[0] + pair[1]; } // sum\n))"
    );
    let expression = Command {
        caller_script: CallerScript::Expression("document.title // the title"),
        ..Command::new(CommandName::Evaluate, &())
    };
    assert_eq!(
        SentScript::parse(&expression.script().unwrap()).text_after_command,
        ",function(){return (\ndocument.title // the title\n)})"
    );
}

#[test]
fn one_trailing_semicolon_and_trailing_white_space_are_left_out_of_an_expression() {
    let expression = Command {
        caller_script: CallerScript::Expression("document.title; \n"),
        ..Command::new(CommandName::Evaluate, &())
    };
    assert_eq!(
        SentScript::parse(&expression.script().unwrap()).text_after_command,
        ",function(){return (\ndocument.title\n)})"
    );
    assert_eq!(CallerScript::without_semicolon("a;;"), "a;");
}

#[test]
fn the_previous_rect_travels_with_the_command() {
    let command = Command {
        previous_rect: Some(Rect {
            x: 1.0,
            y: 2.0,
            width: 30.0,
            height: 4.5,
        }),
        ..Command::new(CommandName::Click, &())
    };
    assert_eq!(
        SentScript::parse(&command.script().unwrap()).command["previous_rect"],
        json!({"x": 1.0, "y": 2.0, "width": 30.0, "height": 4.5})
    );
}

#[test]
fn each_answer_reads_as_its_kind() {
    let done = Answer::read(json!({"status": "done", "json": "[1,2]"})).unwrap();
    assert!(matches!(done, Some(Answer::Done { json: Some(json) }) if json == "[1,2]"));
    let empty = Answer::read(json!({"status": "done", "json": null})).unwrap();
    assert!(matches!(empty, Some(Answer::Done { json: None })));
    let waiting =
        Answer::read(json!({"status": "wait", "reason": "read_only", "rect": null})).unwrap();
    assert!(matches!(
        waiting,
        Some(Answer::Wait {
            reason: WaitReason::ReadOnly,
            rect: None
        })
    ));
    let pending = Answer::read(json!({"status": "pending"})).unwrap();
    assert!(matches!(pending, Some(Answer::Pending)));
    let failed =
        Answer::read(json!({"status": "failed", "kind": "ambiguous", "message": "", "count": 3}))
            .unwrap();
    assert!(matches!(
        failed,
        Some(Answer::Failed {
            kind: FailureKind::Ambiguous,
            count: 3,
            ..
        })
    ));
}

#[test]
fn no_answer_is_none_and_a_strange_one_fails() {
    assert!(Answer::read(Value::Null).unwrap().is_none());
    assert!(matches!(
        Answer::read(json!({"status": "unheard of"})),
        Err(Error::Json(_))
    ));
}

#[test]
fn a_value_is_read_from_its_json_text() {
    assert_eq!(
        Answer::parse_value::<Vec<u8>>(Some("[1,2]")).unwrap(),
        [1, 2]
    );
    assert_eq!(Answer::parse_value::<Option<String>>(None).unwrap(), None);
    Answer::parse_value::<()>(None).unwrap();
    assert!(matches!(
        Answer::parse_value::<bool>(Some("{")),
        Err(Error::Json(_))
    ));
}

#[test]
fn wait_reasons_and_failures_become_the_callers_errors() {
    assert_eq!(WaitReason::Covered.blocker(), Some(Blocker::Covered));
    assert_eq!(WaitReason::Missing.blocker(), None);
    assert_eq!(WaitReason::Unmet.blocker(), None);
    assert!(matches!(
        FailureKind::Ambiguous.to_error(None, String::new(), 2),
        Error::Ambiguous(selector, 2) if selector == "the page"
    ));
    assert!(matches!(
        FailureKind::Script.to_error(None, "boom".to_owned(), 0),
        Error::Script(message) if message == "boom"
    ));
    assert!(matches!(
        FailureKind::DocumentGone.to_error(None, String::new(), 0),
        Error::Detached
    ));
}
