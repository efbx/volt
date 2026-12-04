mod act;
mod read;
mod wait;

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::page::{Attempts, Page};
use crate::page_script::{Command, CommandName, ElementPath, Step};
use crate::{By, Error};
pub use wait::State;

/// A description of an element in a page: how to find it, not a handle on it. Every command
/// finds the element afresh when it runs, so an `Element` never goes stale, and it can be made
/// before the element exists.
///
/// The narrowing methods cost no trip to the page. Commands that act wait until the element is
/// ready for them; commands that read wait until it exists. A command for one element fails
/// with [`Error::Ambiguous`] when several match, unless the description ends in
/// [`first`](Self::first), [`last`](Self::last) or [`nth`](Self::nth).
#[derive(Clone, Debug)]
pub struct Element {
    /// The page the element is looked for in.
    page: Page,
    /// The steps that lead to the element.
    path: Arc<ElementPath>,
    /// The most a command on this element waits, where it differs from the session's.
    timeout: Option<Duration>,
}

impl Element {
    /// Returns the element `step` leads to from the top of `page`.
    pub(crate) fn new(page: Page, step: Step) -> Self {
        Self {
            page,
            path: Arc::new(ElementPath {
                previous: None,
                step,
            }),
            timeout: None,
        }
    }

    /// The elements `by` finds inside this one.
    #[must_use]
    pub fn find(self, by: By) -> Self {
        self.with_step(Step::Find(by))
    }

    /// The match at `index`, counting from zero in document order.
    #[must_use]
    pub fn nth(self, index: usize) -> Self {
        self.with_step(Step::Nth(index))
    }

    /// The first match in document order.
    #[must_use]
    pub fn first(self) -> Self {
        self.with_step(Step::First)
    }

    /// The last match in document order.
    #[must_use]
    pub fn last(self) -> Self {
        self.with_step(Step::Last)
    }

    /// Only the matches whose visible text, as [`text`](Self::text) gives it, contains `text`,
    /// whatever its case.
    #[must_use]
    pub fn with_text(self, text: impl Into<Cow<'static, str>>) -> Self {
        self.with_step(Step::WithText(text.into()))
    }

    /// Only the matches whose visible text, as [`text`](Self::text) gives it, does not contain
    /// `text`, whatever its case.
    #[must_use]
    pub fn without_text(self, text: impl Into<Cow<'static, str>>) -> Self {
        self.with_step(Step::WithoutText(text.into()))
    }

    /// Only the matches that have something `by` finds inside them.
    #[must_use]
    pub fn having(self, by: By) -> Self {
        self.with_step(Step::Having(by))
    }

    /// Only the matches that have nothing `by` finds inside them.
    #[must_use]
    pub fn not_having(self, by: By) -> Self {
        self.with_step(Step::NotHaving(by))
    }

    /// Only the matches that are visible.
    #[must_use]
    pub fn visible(self) -> Self {
        self.with_step(Step::Visible)
    }

    /// The matches of this description and of `other` together.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        self.with_step(Step::Or(other.path))
    }

    /// The parent of each match.
    #[must_use]
    pub fn parent(self) -> Self {
        self.with_step(Step::Parent)
    }

    /// For each match, the nearest of itself and its ancestors that `by` finds.
    #[must_use]
    pub fn closest(self, by: By) -> Self {
        self.with_step(Step::Closest(by))
    }

    /// The document inside each matching `<iframe>`, to go on finding in. Only a frame from the
    /// page's own site can be entered; another fails with [`Error::NoSuchFrame`].
    #[must_use]
    pub fn frame(self) -> Self {
        self.with_step(Step::Frame)
    }

    /// The open shadow root of each match, to go on finding in.
    #[must_use]
    pub fn shadow(self) -> Self {
        self.with_step(Step::Shadow)
    }

    /// The same element, with `timeout` as the most its commands wait.
    #[must_use]
    pub fn timeout(self, timeout: Duration) -> Self {
        Self {
            timeout: Some(timeout),
            ..self
        }
    }

    /// Returns the description with `step` added at its end.
    fn with_step(self, step: Step) -> Self {
        Self {
            path: Arc::new(ElementPath {
                previous: Some(self.path),
                step,
            }),
            ..self
        }
    }

    /// Runs the command `name` on the element once and reads its answer.
    async fn run_once<T, A>(&self, name: CommandName, arg: &A) -> Result<T, Error>
    where
        T: DeserializeOwned,
        A: Serialize + ?Sized,
    {
        self.run_command(Command::new(name, arg), Attempts::Once)
            .await
    }

    /// Runs the command `name` on the element, again and again until the element is ready for it,
    /// and reads its answer.
    async fn run_until_ready<T, A>(&self, name: CommandName, arg: &A) -> Result<T, Error>
    where
        T: DeserializeOwned,
        A: Serialize + ?Sized,
    {
        self.run_command(Command::new(name, arg), Attempts::UntilReady)
            .await
    }

    /// Runs `command` on the element and reads its answer.
    async fn run_command<T, A>(
        &self,
        command: Command<'_, A>,
        attempts: Attempts,
    ) -> Result<T, Error>
    where
        T: DeserializeOwned,
        A: Serialize + ?Sized,
    {
        let command = Command {
            path: Some(&self.path),
            ..command
        };
        self.page.run_command(command, self.timeout, attempts).await
    }
}

impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.path.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use crate::test_engine::{ScriptAnswer, TestEngine};
    use crate::{By, Error};

    #[tokio::test]
    async fn the_steps_reach_the_page_in_the_order_they_were_added() {
        let engine = TestEngine::with_answers([ScriptAnswer::done_with(&true)]);
        let element = engine
            .new_page()
            .find(By::css("form"))
            .find(By::name("email"))
            .with_text("Mail")
            .having(By::tag("b"))
            .nth(2)
            .visible()
            .parent()
            .closest(By::css("section"))
            .frame()
            .shadow()
            .first();

        assert!(element.exists().await.unwrap());
        assert_eq!(
            engine.received_commands()[0]["path"],
            json!([
                {"find": {"strategy": "css", "value": "form"}},
                {"find": {"strategy": "name", "value": "email"}},
                {"with_text": "Mail"},
                {"having": {"strategy": "tag", "value": "b"}},
                {"nth": 2},
                "visible",
                "parent",
                {"closest": {"strategy": "css", "value": "section"}},
                "frame",
                "shadow",
                "first"
            ])
        );
    }

    #[tokio::test]
    async fn another_description_travels_inside_its_step() {
        let engine = TestEngine::with_answers([ScriptAnswer::done_with(&2)]);
        let page = engine.new_page();
        let either = page
            .find(By::id("a"))
            .or(page.find(By::id("b")).last())
            .without_text("x")
            .not_having(By::tag("i"));

        assert_eq!(either.count().await.unwrap(), 2);
        assert_eq!(
            engine.received_commands()[0]["path"],
            json!([
                {"find": {"strategy": "id", "value": "a"}},
                {"or": [{"find": {"strategy": "id", "value": "b"}}, "last"]},
                {"without_text": "x"},
                {"not_having": {"strategy": "tag", "value": "i"}}
            ])
        );
    }

    #[tokio::test]
    async fn a_description_shows_as_its_steps() {
        let engine = TestEngine::with_answers([]);
        let page = engine.new_page();
        let element = page
            .find(By::css("ul"))
            .find(By::tag("li"))
            .with_text("Tea")
            .or(page.focused())
            .first();
        assert_eq!(
            element.to_string(),
            "css \"ul\" > tag \"li\" > with text \"Tea\" > or (the focused element) > first"
        );
    }

    #[tokio::test]
    async fn a_shared_start_is_not_changed_by_what_is_built_on_it() {
        let engine = TestEngine::with_answers([]);
        let shared_start = engine.new_page().find(By::tag("ul"));
        let first = shared_start.clone().first();
        let last = shared_start.clone().last();
        assert_eq!(shared_start.to_string(), "tag \"ul\"");
        assert_eq!(first.to_string(), "tag \"ul\" > first");
        assert_eq!(last.to_string(), "tag \"ul\" > last");
    }

    #[tokio::test]
    async fn an_elements_own_timeout_replaces_the_sessions() {
        let engine = TestEngine::with_answers([]);
        let element = engine
            .new_page()
            .find(By::id("late"))
            .timeout(Duration::from_millis(30));
        assert!(matches!(
            element.text().await,
            Err(Error::NotFound(selector)) if selector == "id \"late\""
        ));
    }
}
