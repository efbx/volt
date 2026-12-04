use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::ElementPath;
use crate::{Blocker, Error, Rect};

/// What the page script answered.
#[derive(Debug, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum Answer {
    /// The command is done; its value is JSON text, or absent.
    Done {
        /// The value.
        json: Option<String>,
    },
    /// The page is not ready for the command yet.
    Wait {
        /// What the command waits for.
        reason: WaitReason,
        /// The element's rect now, when the command needs it to hold still.
        rect: Option<Rect>,
    },
    /// The command left a promise that has not settled yet.
    Pending,
    /// The command failed for good.
    Failed {
        /// The kind of failure.
        kind: FailureKind,
        /// The page's words for it.
        message: String,
        /// How many elements matched, for an ambiguous selector.
        count: usize,
    },
}

impl Answer {
    /// Reads the engine's value as an answer; `None` where the page gave none, as during a
    /// navigation.
    pub(crate) fn read(value: Value) -> Result<Option<Self>, Error> {
        if value.is_null() {
            return Ok(None);
        }
        Ok(Some(serde_json::from_value(value)?))
    }

    /// Reads the value an answer carries as JSON text, `null` where it carries none.
    pub(crate) fn parse_value<T: DeserializeOwned>(json: Option<&str>) -> Result<T, Error> {
        Ok(serde_json::from_str(json.unwrap_or("null"))?)
    }
}

/// Why a command has to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WaitReason {
    /// Nothing matches yet.
    Missing,
    /// The element is not visible.
    Hidden,
    /// The element is not where it was a moment ago.
    Moving,
    /// The element is disabled.
    Disabled,
    /// The element cannot be edited.
    ReadOnly,
    /// Another element lies over it.
    Covered,
    /// The awaited condition does not hold yet.
    Unmet,
}

impl WaitReason {
    /// The blocker a caller is told when the reason outlasts the timeout. `None` for `Missing`
    /// and `Unmet`, which are not a state of an element.
    pub(crate) fn blocker(self) -> Option<Blocker> {
        match self {
            Self::Missing | Self::Unmet => None,
            Self::Hidden => Some(Blocker::Hidden),
            Self::Moving => Some(Blocker::Moving),
            Self::Disabled => Some(Blocker::Disabled),
            Self::ReadOnly => Some(Blocker::ReadOnly),
            Self::Covered => Some(Blocker::Covered),
        }
    }
}

/// The kinds of failure the page script reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FailureKind {
    /// Several elements match a command for one.
    Ambiguous,
    /// The page rejected the selector.
    InvalidSelector,
    /// A frame or shadow root cannot be entered.
    NoSuchFrame,
    /// The command does not fit the element.
    WrongElement,
    /// A script threw or a promise was rejected.
    Script,
    /// The document a promise was pending in is gone.
    DocumentGone,
}

impl FailureKind {
    /// Returns the error for a failure of this kind on the element `path` leads to.
    pub(crate) fn to_error(
        self,
        path: Option<&ElementPath>,
        message: String,
        count: usize,
    ) -> Error {
        match self {
            Self::Ambiguous => Error::Ambiguous(ElementPath::describe(path), count),
            Self::InvalidSelector => Error::InvalidSelector(ElementPath::describe(path), message),
            Self::NoSuchFrame => Error::NoSuchFrame(ElementPath::describe(path), message),
            Self::WrongElement => Error::WrongElement(ElementPath::describe(path), message),
            Self::Script => Error::Script(message),
            Self::DocumentGone => Error::Detached,
        }
    }
}
