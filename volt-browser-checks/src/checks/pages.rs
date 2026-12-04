//! The checks of the commands on a whole page.

use serde_json::{Value, json};
use volt_browser::{By, Error, Load, Match, Session};

use super::Checks;
use super::check_result::CheckResult;
use crate::site::Site;

/// The script that leaves a mark in the document, which goes away with it.
const MARK_DOCUMENT_SCRIPT: &str = "void (window.marked = true)";
/// The script that tells whether the document still holds the mark
/// [`MARK_DOCUMENT_SCRIPT`] left.
const DOCUMENT_IS_MARKED_SCRIPT: &str = "window.marked === true";
/// The script that makes `performance.timeOrigin` read differently each time, as it does within
/// one document of a newer `WebKit`.
const RANDOM_TIME_ORIGIN_SCRIPT: &str = include_str!("../javascript/random_time_origin.js");
/// The script that has the page ask, once this call has returned, everything a page can ask a
/// person in a dialog, and keep the answers.
const OPEN_DIALOGS_SCRIPT: &str = include_str!("../javascript/open_dialogs.js");
/// The function that gives the answers to the dialogs [`OPEN_DIALOGS_SCRIPT`] opens, once there
/// are any.
const DIALOG_ANSWERS_SCRIPT: &str = "function () { return window.dialogAnswers; }";
/// The script that makes the page one that asks before it is left.
const ASK_BEFORE_LEAVING_SCRIPT: &str = include_str!("../javascript/ask_before_leaving.js");

impl Checks {
    /// The caller's own scripts run with their arguments, and promises are waited for.
    pub(super) async fn check_scripts(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::SCRIPTS_PATH).await?;
        Self::require_equal("a number", &page.evaluate::<u32>("20 + 22").await?, &42)?;
        Self::require_equal(
            "a text",
            &page.evaluate::<String>("document.title").await?,
            "Scripts",
        )?;
        Self::require_equal(
            "nothing",
            &page.evaluate::<Option<u8>>("undefined").await?,
            &None,
        )?;
        Self::require_equal(
            "a promise",
            &page.evaluate::<u32>("later(150, 7)").await?,
            &7,
        )?;
        Self::require_error(
            "a rejected promise",
            &page.evaluate::<Value>("refuse()").await,
            |error| matches!(error, Error::Script(reason) if reason.contains("refused")),
        )?;
        Self::require_error(
            "a thrown error",
            &page.evaluate::<Value>("nowhere.nothing").await,
            |error| matches!(error, Error::Script(_)),
        )?;
        Self::require_error(
            "a value JSON cannot hold",
            &page.evaluate::<Value>("window").await,
            |error| matches!(error, Error::Script(_)),
        )?;
        let product: u32 = page
            .call("function (pair) { return pair[0] * pair[1]; }", &[6, 7])
            .await?;
        Self::require_equal("a function", &product, &42)?;
        let quoted: String = page
            .call("function (text) { return text; }", "it's \"quoted\"\n")
            .await?;
        Self::require_equal("an argument with quotes", &quoted, "it's \"quoted\"\n")?;
        let greeting: String = page
            .call(
                "async function (word) { await later(50); return word + '!'; }",
                "hi",
            )
            .await?;
        Self::require_equal("an async function", &greeting, "hi!")?;
        let named: String = page
            .find(By::id("start"))
            .call(
                "function (button, suffix) { return button.id + suffix; }",
                "-x",
            )
            .await?;
        Self::require_equal("a function on an element", &named, "start-x")?;
        page.find(By::tag("body"))
            .dispatch("ping", &json!({"detail": 3}))
            .await?;
        Self::require_equal("a sent event", &page.title().await?, "ping 3")?;
        let agent = page.user_agent().await?;
        Self::require("user agent", &agent, agent.contains("Mozilla"))?;
        Ok(page.close().await?)
    }

    /// A page's dialogs are answered in a person's place, at once and without showing: an alert
    /// is closed, a question gets a no, a request for text gets none, and a page that asks before
    /// it is left is left all the same.
    pub(super) async fn check_dialogs(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        page.evaluate::<()>(OPEN_DIALOGS_SCRIPT).await?;
        page.wait_until(DIALOG_ANSWERS_SCRIPT, &()).await?;
        let answers: (bool, bool, Option<String>) = page.call(DIALOG_ANSWERS_SCRIPT, &()).await?;
        Self::require_equal("what the dialogs were told", &answers, &(true, false, None))?;
        page.evaluate::<()>(ASK_BEFORE_LEAVING_SCRIPT).await?;
        page.goto(&site.url(Site::NEXT_PATH)).await?;
        let title = page.title().await?;
        Self::require_equal("a page that asks before it is left", &title, "Next")?;
        Ok(page.close().await?)
    }

    /// A goto to a fragment of the document the page is on moves there without a load, and the
    /// goto after it loads again.
    pub(super) async fn check_fragment_navigation(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        page.evaluate::<()>(MARK_DOCUMENT_SCRIPT).await?;
        let list_url = site.url(Site::LIST_PATH);
        for fragment in ["below-fold", "note"] {
            page.goto(&format!("{list_url}#{fragment}")).await?;
            Self::require_equal(
                "a fragment of the document",
                &page.url().await?.fragment(),
                &Some(fragment),
            )?;
        }
        let marked: bool = page.evaluate(DOCUMENT_IS_MARKED_SCRIPT).await?;
        Self::require("the document stays", &marked, marked)?;
        page.goto(&site.url(Site::NEXT_PATH)).await?;
        Self::require_equal("a load after the fragments", &page.title().await?, "Next")?;
        Ok(page.close().await?)
    }

    /// Pages load, go back and forth, reload and take new HTML.
    pub(super) async fn check_navigation(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        Self::require_equal("title", &page.title().await?, "List")?;
        Self::require_equal("url", page.url().await?.path(), Site::LIST_PATH)?;
        let source = page.html().await?;
        Self::require(
            "html",
            &source.len(),
            source.contains("<title>List</title>"),
        )?;
        page.find(By::link("Next page")).click().await?;
        page.wait_for_url(Match::Exact(&site.url(Site::NEXT_PATH)))
            .await?;
        page.wait_for_load(Load::Complete).await?;
        Self::require_equal("a followed link", &page.title().await?, "Next")?;
        page.back().await?;
        Self::require_equal("back", &page.title().await?, "List")?;
        page.forward().await?;
        Self::require_equal("forward", &page.title().await?, "Next")?;
        page.evaluate::<()>(MARK_DOCUMENT_SCRIPT).await?;
        page.reload().await?;
        let marked: bool = page.evaluate(DOCUMENT_IS_MARKED_SCRIPT).await?;
        Self::require("reload", &marked, !marked)?;
        Self::require_equal("reloaded page", &page.title().await?, "Next")?;
        page.goto(&site.url_on(Site::OTHER_HOST, Site::LIST_PATH))
            .await?;
        page.back().await?;
        Self::require_equal("back from another site", &page.title().await?, "Next")?;
        page.forward().await?;
        Self::require_equal("forward to another site", &page.title().await?, "List")?;
        page.wait_for_url(Match::Prefix("http://")).await?;
        page.wait_for_load(Load::Interactive).await?;
        page.stop().await?;
        Self::require_error(
            "a URL that does not parse",
            &page.goto("nowhere").await,
            |error| matches!(error, Error::InvalidUrl),
        )?;
        page.set_html("<title>Fresh</title><p id=\"new\">written</p>")
            .await?;
        Self::require_equal("new html title", &page.title().await?, "Fresh")?;
        Self::require_equal(
            "new html",
            &page.find(By::id("new")).text().await?,
            "written",
        )?;
        page.close().await?;
        let first_page = Self::open_page(session, site, Site::LIST_PATH).await?;
        first_page.back().await?;
        Self::require_equal(
            "back from the first page",
            first_page.url().await?.as_str(),
            "about:blank",
        )?;
        Ok(first_page.close().await?)
    }

    /// A reload returns with the new document even where the old one's `performance.timeOrigin`
    /// reads differently each time and the new one is slow to arrive.
    pub(super) async fn check_reload_with_random_time_origin(
        session: &Session,
        site: &Site,
    ) -> CheckResult {
        let page = Self::open_page(session, site, Site::SLOW_PATH).await?;
        page.evaluate::<()>(MARK_DOCUMENT_SCRIPT).await?;
        page.evaluate::<()>(RANDOM_TIME_ORIGIN_SCRIPT).await?;
        page.reload().await?;
        let marked: bool = page.evaluate(DOCUMENT_IS_MARKED_SCRIPT).await?;
        Self::require("reload", &marked, !marked)?;
        Ok(page.close().await?)
    }

    /// A page closed through one clone fails at once through another.
    pub(super) async fn check_closing(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        let page_clone = page.clone();
        page.close().await?;
        Self::require_error(
            "a goto on a closed page",
            &page_clone.goto(&site.url(Site::NEXT_PATH)).await,
            |error| matches!(error, Error::Closed),
        )?;
        Self::require_error(
            "a read on a closed page",
            &page_clone.find(By::tag("h1")).text().await,
            |error| matches!(error, Error::Closed),
        )
    }
}
