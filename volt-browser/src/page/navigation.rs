use serde::{Deserialize, Serialize};
use url::Url;

use super::Page;
use crate::Error;
use crate::page_script::CommandName;

/// How far a document has loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Load {
    /// The HTML is read and the page's scripts can run; images may still be loading.
    Interactive,
    /// Everything the document asked for has loaded.
    Complete,
}

/// A way to recognise the page's URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Match<'a> {
    /// The URL is exactly this.
    Exact(&'a str),
    /// The URL starts with this.
    Prefix(&'a str),
    /// The URL contains this.
    Containing(&'a str),
}

/// What tells one document of a page from the next.
#[derive(Debug, Serialize, Deserialize)]
struct DocumentMark {
    /// The number the page keeps on the marked document, and on no other.
    number: u64,
    /// The document's URL.
    url: String,
}

impl Page {
    /// Loads `url` and returns once that load has ended. A URL that names another place in the
    /// document the page is on, the same up to its fragment, loads nothing: the page moves there
    /// at once, as it does for a person who types it.
    pub async fn goto(&self, url: &str) -> Result<(), Error> {
        let url = Url::parse(url).map_err(|_| Error::InvalidUrl)?;
        if self.try_move_to_fragment(&url).await {
            return Ok(());
        }
        self.engine().goto(&url).await
    }

    /// Reloads the page and returns once it has loaded again.
    pub async fn reload(&self) -> Result<(), Error> {
        self.run_navigation(CommandName::Reload).await
    }

    /// Goes one step back in the history and returns once the page it leads to has loaded. From
    /// the first page a new page loaded, that is `about:blank`. Where the page can see that there
    /// is no step, as on a new page that has loaded nothing, nothing happens. A page cannot see
    /// the history of other sites, so elsewhere the step is taken. A step that does not change
    /// the page, because it led nowhere or only moved a frame, ends with [`Error::Timeout`].
    pub async fn back(&self) -> Result<(), Error> {
        self.run_navigation(CommandName::Back).await
    }

    /// Goes one step forward in the history and returns once the page it leads to has loaded.
    /// A step that cannot be taken, or that does not change the page, ends as
    /// [`back`](Self::back) says.
    pub async fn forward(&self) -> Result<(), Error> {
        self.run_navigation(CommandName::Forward).await
    }

    /// Stops the load under way.
    pub async fn stop(&self) -> Result<(), Error> {
        self.run_once(CommandName::Stop, &()).await
    }

    /// The page's current URL.
    pub async fn url(&self) -> Result<Url, Error> {
        let url: String = self.run_once(CommandName::Url, &()).await?;
        Url::parse(&url).map_err(|_| Error::InvalidUrl)
    }

    /// The page's title.
    pub async fn title(&self) -> Result<String, Error> {
        self.run_once(CommandName::Title, &()).await
    }

    /// The page's HTML as it stands now.
    pub async fn html(&self) -> Result<String, Error> {
        self.run_once(CommandName::Html, &()).await
    }

    /// Replaces the page's document with `html` and returns once it has loaded.
    pub async fn set_html(&self, html: &str) -> Result<(), Error> {
        let () = self.run_once(CommandName::ReplaceDocument, html).await?;
        self.wait_for_load(Load::Complete).await
    }

    /// Waits until the document has loaded as far as `state`.
    pub async fn wait_for_load(&self, state: Load) -> Result<(), Error> {
        self.run_until_ready(CommandName::WaitForLoad, &state).await
    }

    /// Waits until the page's URL fits `url`, as after a click that leads somewhere.
    pub async fn wait_for_url(&self, url: Match<'_>) -> Result<(), Error> {
        self.run_until_ready(CommandName::WaitForUrl, &url).await
    }

    /// Moves to the fragment of `url` when the page is already on that document, and tells whether
    /// it moved. It did not when `url` has no fragment, when the page is elsewhere, or when the
    /// page does not answer.
    async fn try_move_to_fragment(&self, url: &Url) -> bool {
        let name = CommandName::MoveToFragment;
        url.fragment().is_some() && self.run_once(name, url.as_str()).await.unwrap_or(false)
    }

    /// Runs the command `name`, which reloads the page or moves it in its history, and waits
    /// until that is done. A call that is cut off counts as the start of the navigation.
    async fn run_navigation(&self, name: CommandName) -> Result<(), Error> {
        let mark: DocumentMark = self.run_once(CommandName::MarkDocument, &()).await?;
        let has_started = match self.run_once(name, &()).await {
            Ok(has_started) => has_started,
            Err(Error::Engine(_) | Error::Detached) => true,
            Err(error) => return Err(error),
        };
        if has_started {
            self.run_until_ready(CommandName::WaitForNavigation, &mark)
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Load, Match};
    use crate::Error;
    use crate::test_engine::{ScriptAnswer, TestEngine};

    #[tokio::test]
    async fn a_url_that_does_not_parse_fails_without_reaching_the_engine() {
        let engine = TestEngine::with_answers([]);
        let page = engine.new_page();
        assert!(matches!(
            page.goto("example.com").await,
            Err(Error::InvalidUrl)
        ));
        assert_eq!(engine.loaded_urls(), [""; 0]);
        page.goto("https://example.com/a?b=c").await.unwrap();
        assert_eq!(engine.loaded_urls(), ["https://example.com/a?b=c"]);
    }

    #[tokio::test]
    async fn a_goto_to_a_fragment_of_the_same_document_does_not_reach_the_engine() {
        let engine = TestEngine::with_answers([ScriptAnswer::done_with(&true)]);
        let page = engine.new_page();
        page.goto("https://example.com/a#low").await.unwrap();
        assert_eq!(engine.loaded_urls(), [""; 0]);
        let commands = engine.received_commands();
        assert_eq!(commands[0]["name"], "move_to_fragment");
        assert_eq!(commands[0]["arg"], "https://example.com/a#low");
    }

    #[tokio::test]
    async fn a_goto_with_a_fragment_is_loaded_unless_the_page_says_it_moved() {
        let elsewhere = TestEngine::with_answers([ScriptAnswer::done_with(&false)]);
        let page = elsewhere.new_page();
        page.goto("https://example.com/b#low").await.unwrap();
        assert_eq!(elsewhere.loaded_urls(), ["https://example.com/b#low"]);

        let silent = TestEngine::with_answers([Value::Null]);
        let page = silent.new_page();
        page.goto("https://example.com/b#low").await.unwrap();
        assert_eq!(silent.loaded_urls(), ["https://example.com/b#low"]);
    }

    #[tokio::test]
    async fn the_pages_own_facts_are_read_by_their_commands() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with("https://example.com/shelf"),
            ScriptAnswer::done_with("Shelf"),
            ScriptAnswer::done_with("<html></html>"),
        ]);
        let page = engine.new_page();
        assert_eq!(page.url().await.unwrap().path(), "/shelf");
        assert_eq!(page.title().await.unwrap(), "Shelf");
        assert_eq!(page.html().await.unwrap(), "<html></html>");
        assert_eq!(engine.received_command_names(), ["url", "title", "html"]);
    }

    #[tokio::test]
    async fn a_reload_waits_until_the_marked_document_is_left() {
        let mark = json!({"number": 3, "url": "https://example.com/"});
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with(&mark),
            ScriptAnswer::done_with(&true),
            ScriptAnswer::wait("unmet"),
            Value::Null,
            ScriptAnswer::done(),
        ]);
        engine.new_page().reload().await.unwrap();
        assert_eq!(
            engine.received_command_names(),
            [
                "mark_document",
                "reload",
                "wait_for_navigation",
                "wait_for_navigation",
                "wait_for_navigation"
            ]
        );
        assert_eq!(engine.received_commands()[2]["arg"], mark);
    }

    #[tokio::test]
    async fn going_back_with_nowhere_to_go_does_not_wait() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with(&json!({"number": 1, "url": "about:blank"})),
            ScriptAnswer::done_with(&false),
        ]);
        engine.new_page().back().await.unwrap();
        assert_eq!(engine.received_commands().len(), 2);
    }

    #[tokio::test]
    async fn a_navigation_call_that_was_cut_off_still_waits_for_the_next_document() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with(&json!({"number": 1, "url": "https://example.com/b"})),
            Value::Null,
            ScriptAnswer::done(),
        ]);
        engine.new_page().forward().await.unwrap();
        assert_eq!(
            engine.received_command_names(),
            ["mark_document", "forward", "wait_for_navigation"]
        );
    }

    #[tokio::test]
    async fn new_html_is_written_and_its_load_awaited() {
        let engine = TestEngine::with_answers([ScriptAnswer::done(), ScriptAnswer::done()]);
        engine.new_page().set_html("<p>hi</p>").await.unwrap();
        assert_eq!(
            engine.received_command_names(),
            ["replace_document", "wait_for_load"]
        );
        let commands = engine.received_commands();
        assert_eq!(commands[0]["arg"], "<p>hi</p>");
        assert_eq!(commands[1]["arg"], "complete");
    }

    #[tokio::test]
    async fn waits_send_the_state_and_the_url_to_recognise() {
        let engine = TestEngine::with_answers([ScriptAnswer::done(), ScriptAnswer::done()]);
        let page = engine.new_page();
        page.wait_for_load(Load::Interactive).await.unwrap();
        page.wait_for_url(Match::Prefix("https://example.com/in"))
            .await
            .unwrap();
        let commands = engine.received_commands();
        assert_eq!(commands[0]["arg"], "interactive");
        assert_eq!(
            commands[1]["arg"],
            json!({"prefix": "https://example.com/in"})
        );
    }
}
