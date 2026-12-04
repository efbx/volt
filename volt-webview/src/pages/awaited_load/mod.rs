#[cfg(test)]
mod tests;

use std::mem;

use volt_browser::Cause;

use crate::WebviewError;
use crate::platform::LoadEvent;

/// The load a page's caller waits for, holding the answer sender `S` its end is told to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AwaitedLoad<S> {
    /// No caller waits for a load.
    None,
    /// The new page waits for `about:blank` to finish loading.
    NewPage(S),
    /// A goto to a target waits for a load that starts after it, then ends; with what a load has
    /// done since.
    Goto(S, GotoTarget, LoadProgress),
}

impl<S> AwaitedLoad<S> {
    /// Waits for the load a goto to `target` starts next, returning the answer sender of the wait
    /// it replaces.
    pub(super) fn begin_goto(&mut self, answer_sender: S, target: GotoTarget) -> Option<S> {
        let goto = Self::Goto(answer_sender, target, LoadProgress::NotStarted);
        mem::replace(self, goto).into_answer_sender()
    }

    /// Applies `event`, returning the answer sender whose load it ends and how that load ended:
    ///
    /// - A new page's load ends when a load finishes or fails.
    /// - A goto's load ends when a load that started after the goto finishes or fails. An end
    ///   before that start belongs to an earlier load.
    /// - A goto whose load opened the blank page ends as [`LoadEnd::OpenedBlank`], unless it asked
    ///   for an about page.
    /// - A goto whose load has not started ends when the load is given up.
    /// - Any wait ends with the web content process.
    ///
    /// Every other event ends nothing, as does any event nobody waits for.
    pub(super) fn apply_event(&mut self, event: LoadEvent) -> Option<(S, LoadEnd)> {
        match (mem::replace(self, Self::None), event) {
            #[cfg(any(test, target_os = "macos"))]
            (Self::Goto(answer_sender, _, LoadProgress::NotStarted), LoadEvent::GivenUp) => {
                Some((answer_sender, LoadEnd::GivenUp))
            }
            (Self::Goto(answer_sender, target, LoadProgress::NotStarted), LoadEvent::Started) => {
                *self = Self::Goto(answer_sender, target, LoadProgress::Started);
                None
            }
            (
                Self::Goto(answer_sender, target @ GotoTarget::OtherPage, LoadProgress::Started),
                LoadEvent::OpenedBlank,
            ) => {
                *self = Self::Goto(answer_sender, target, LoadProgress::OpenedBlank);
                None
            }
            (Self::Goto(answer_sender, _, LoadProgress::OpenedBlank), LoadEvent::Ended(_)) => {
                Some((answer_sender, LoadEnd::OpenedBlank))
            }
            (
                Self::NewPage(answer_sender) | Self::Goto(answer_sender, _, LoadProgress::Started),
                LoadEvent::Ended(outcome),
            ) => {
                let end = outcome.map_or_else(LoadEnd::Failed, |()| LoadEnd::Loaded);
                Some((answer_sender, end))
            }
            (Self::NewPage(answer_sender) | Self::Goto(answer_sender, ..), LoadEvent::Crashed) => {
                Some((answer_sender, LoadEnd::Crashed))
            }
            (unchanged, _) => {
                *self = unchanged;
                None
            }
        }
    }

    /// Ends the wait, returning the answer sender it still owes an answer.
    pub(super) fn abandon(&mut self) -> Option<S> {
        mem::replace(self, Self::None).into_answer_sender()
    }

    /// Returns the answer sender this wait owes an answer.
    fn into_answer_sender(self) -> Option<S> {
        match self {
            Self::None => None,
            Self::NewPage(answer_sender) | Self::Goto(answer_sender, ..) => Some(answer_sender),
        }
    }
}

/// What a goto asked for.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum GotoTarget {
    /// A page of the webview's own, as `about:blank` is.
    AboutPage,
    /// Any other page.
    OtherPage,
}

impl GotoTarget {
    /// What the URL of a page of the webview's own starts with.
    const ABOUT_SCHEME: &str = "about:";

    /// Returns what a goto to `url` asks for.
    pub(super) fn of(url: &str) -> Self {
        match url.get(..Self::ABOUT_SCHEME.len()) {
            Some(start) if start.eq_ignore_ascii_case(Self::ABOUT_SCHEME) => Self::AboutPage,
            _ => Self::OtherPage,
        }
    }
}

/// What a load has done since the goto that waits for it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LoadProgress {
    /// No load has started.
    NotStarted,
    /// It has started.
    Started,
    /// It has started and opened `about:blank`, where the goto asked for another URL.
    OpenedBlank,
}

/// How the load a caller waits for ended.
#[derive(Debug)]
pub(super) enum LoadEnd {
    /// It finished.
    Loaded,
    /// It failed, for this reason.
    Failed(Cause),
    /// The webview opened `about:blank` in place of the URL the goto asked for.
    OpenedBlank,
    /// The page's web content process ended.
    Crashed,
    /// The webview gave the load up before a page came.
    #[cfg(any(test, target_os = "macos"))]
    GivenUp,
}

impl LoadEnd {
    /// Returns what the caller who waited for the load is told.
    pub(super) fn outcome(self) -> Result<(), WebviewError> {
        match self {
            Self::Loaded => Ok(()),
            Self::Failed(cause) => Err(WebviewError::LoadFailed(cause)),
            Self::OpenedBlank => Err(WebviewError::LoadFailed(Cause::from(
                "the webview refused the address and opened a blank page",
            ))),
            Self::Crashed => Err(WebviewError::Crashed),
            #[cfg(any(test, target_os = "macos"))]
            Self::GivenUp => Err(WebviewError::LoadFailed(Cause::from(
                "the webview gave the load up before a page came",
            ))),
        }
    }
}
