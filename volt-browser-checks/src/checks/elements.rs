//! The checks of the commands on a page's elements.

use std::time::Duration;

use volt_browser::{
    Blocker, Button, By, Choice, Click, Error, Keystroke, Match, Modifiers, NamedKey, Point,
    Session, State,
};

use super::Checks;
use super::check_result::CheckResult;
use crate::site::Site;

/// The most a command waits where a check expects it to fail.
const FAILING_TIMEOUT: Duration = Duration::from_millis(300);
/// The most a click on a covered element waits. The page first sees the element hold still and
/// only then that it is covered. On a busy machine that takes longer than [`FAILING_TIMEOUT`].
const COVERED_TIMEOUT: Duration = Duration::from_secs(2);
/// The function that lists the values of a `<select>`'s chosen options.
const CHOSEN_VALUES_SCRIPT: &str = include_str!("../javascript/chosen_values.js");
/// The expression that makes the password field refuse Backspace.
const REFUSE_BACKSPACE_SCRIPT: &str = include_str!("../javascript/refuse_backspace.js");

impl Checks {
    /// Every kind of search finds what it should.
    pub(super) async fn check_selectors(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        Self::require_equal("class", &page.find(By::class("tea")).count().await?, &4)?;
        Self::require_equal("tag", &page.find(By::tag("li")).count().await?, &4)?;
        Self::require_equal("id", &page.find(By::id("teas")).tag().await?, "ul")?;
        Self::require_equal(
            "css",
            &page.find(By::css("ul > li.tea[hidden]")).count().await?,
            &1,
        )?;
        let second = page.find(By::xpath("//ul[@id='teas']/li[2]"));
        Self::require_equal("xpath", &second.text().await?, "Black tea")?;
        Self::require_equal("text", &page.find(By::text("Black tea")).tag().await?, "li")?;
        Self::require_equal(
            "innermost text",
            &page.find(By::text("tea")).tag().await?,
            "b",
        )?;
        let green = page.find(By::text_containing("GREEN"));
        Self::require_equal("text containing", &green.tag().await?, "li")?;
        Self::require_equal(
            "button text",
            &page.find(By::text("Brew")).tag().await?,
            "input",
        )?;
        let link = page.find(By::link("Next page"));
        Self::require_equal(
            "link",
            &link.attribute("href").await?.as_deref(),
            &Some(Site::NEXT_PATH),
        )?;
        Self::require_equal(
            "link containing",
            &page.find(By::link_containing("NEXT")).count().await?,
            &1,
        )?;
        Self::require_equal("alt", &page.find(By::alt("cup of")).tag().await?, "img")?;
        Self::require_error(
            "broken selector",
            &page.find(By::css("li[")).count().await,
            |error| matches!(error, Error::InvalidSelector(_, _)),
        )?;
        page.close().await?;

        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let email = page.find(By::label("email ADDRESS"));
        Self::require_equal(
            "label for",
            &email.attribute("name").await?.as_deref(),
            &Some("email"),
        )?;
        let password = page.find(By::label("password"));
        Self::require_equal(
            "wrapping label",
            &password.attribute("name").await?.as_deref(),
            &Some("password"),
        )?;
        Self::require_equal(
            "aria label",
            &page.find(By::label("note for")).tag().await?,
            "textarea",
        )?;
        let hinted = page.find(By::placeholder("you@"));
        Self::require_equal(
            "placeholder",
            &hinted.attribute("id").await?.as_deref(),
            &Some("email"),
        )?;
        Self::require_equal(
            "title",
            &page.find(By::title("counts clicks")).tag().await?,
            "button",
        )?;
        Self::require_equal(
            "test id",
            &page.find(By::test_id("counter")).tag().await?,
            "button",
        )?;
        Self::require_equal(
            "name",
            &page
                .find(By::name("age"))
                .attribute("type")
                .await?
                .as_deref(),
            &Some("number"),
        )?;
        Ok(page.close().await?)
    }

    /// Narrowing steps keep, pick and move between matches, and one match is expected.
    pub(super) async fn check_narrowing(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        let teas = page.find(By::class("tea"));
        Self::require_equal("visible", &teas.clone().visible().count().await?, &3)?;
        Self::require_equal("first", &teas.clone().first().text().await?, "Green tea")?;
        Self::require_equal("nth", &teas.clone().nth(1).text().await?, "Black tea")?;
        Self::require_equal("last", &teas.clone().last().text().await?, "Next page")?;
        Self::require_equal(
            "with text",
            &teas.clone().with_text("BLACK").count().await?,
            &1,
        )?;
        Self::require_equal(
            "without text",
            &teas.clone().without_text("tea").text().await?,
            "Next page",
        )?;
        Self::require_equal(
            "having",
            &teas.clone().having(By::tag("b")).text().await?,
            "Green tea",
        )?;
        Self::require_equal(
            "not having",
            &teas.clone().not_having(By::tag("a")).count().await?,
            &3,
        )?;
        Self::require_equal(
            "inside",
            &teas.clone().find(By::tag("a")).text().await?,
            "Next page",
        )?;
        Self::require_equal(
            "parent",
            &page.find(By::tag("b")).parent().tag().await?,
            "li",
        )?;
        let list = page.find(By::tag("b")).closest(By::tag("ul"));
        Self::require_equal(
            "closest",
            &list.attribute("id").await?.as_deref(),
            &Some("teas"),
        )?;
        let item = page.find(By::tag("b")).closest(By::css("li.tea"));
        Self::require_equal("closest css", &item.text().await?, "Green tea")?;
        let heading_or_bold = page.find(By::tag("h1")).or(page.find(By::tag("b")));
        Self::require_equal("or", &heading_or_bold.texts().await?, &["Teas", "tea"][..])?;
        Self::require_equal(
            "texts",
            &teas.clone().visible().texts().await?,
            &["Green tea", "Black tea", "Next page"][..],
        )?;
        let each = teas.all().await?;
        Self::require_equal("all", &each.len(), &4)?;
        Self::require_equal("each of all", &each[1].text().await?, "Black tea")?;
        Self::require_equal("hidden", &teas.clone().nth(2).is_visible().await?, &false)?;
        Self::require_equal(
            "raw text",
            &teas.clone().nth(2).text_content().await?,
            "Hidden tea",
        )?;
        Self::require_error("several matches", &teas.text().await, |error| {
            matches!(error, Error::Ambiguous(_, 4))
        })?;
        let missing = page.find(By::id("nope"));
        Self::require_equal("missing", &missing.exists().await?, &false)?;
        Self::require_equal(
            "missing is not visible",
            &missing.is_visible().await?,
            &false,
        )?;
        Self::require_error(
            "never found",
            &missing.timeout(FAILING_TIMEOUT).text().await,
            |error| matches!(error, Error::NotFound(_)),
        )?;
        Ok(page.close().await?)
    }

    /// Commands that go by an element's text go by its visible text, not by a hidden part.
    pub(super) async fn check_visible_text(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        let note = page.find(By::id("note"));
        Self::require_equal("text", &note.text().await?, "Fresh")?;
        Self::require_equal(
            "with text, a hidden part",
            &note.clone().with_text("stale").count().await?,
            &0,
        )?;
        Self::require_equal(
            "without text, a hidden part",
            &note.clone().without_text("stale").count().await?,
            &1,
        )?;
        Self::require_error(
            "waiting for a hidden part",
            &note.timeout(FAILING_TIMEOUT).wait_for_text("stale").await,
            |error| matches!(error, Error::Timeout(_)),
        )?;
        let brew = page.find(By::tag("input"));
        Self::require_equal("a button's value is no text", &brew.text().await?, "")?;
        Self::require_equal(
            "with text, a button's value",
            &brew.with_text("Brew").count().await?,
            &0,
        )?;
        Ok(page.close().await?)
    }

    /// Reading commands give what the page holds.
    pub(super) async fn check_reading(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let counter = page.find(By::id("counter"));
        Self::require_equal("text", &counter.text().await?, "Clicked 0 times")?;
        Self::require_equal("inner html", &counter.html().await?, "Clicked 0 times")?;
        let outer = counter.outer_html().await?;
        Self::require(
            "outer html",
            &outer,
            outer.starts_with("<button") && outer.ends_with("</button>"),
        )?;
        Self::require_equal("tag", &counter.tag().await?, "button")?;
        Self::require_equal(
            "attribute",
            &counter.attribute("type").await?.as_deref(),
            &Some("button"),
        )?;
        Self::require_equal("no attribute", &counter.attribute("href").await?, &None)?;
        let rect = counter.rect().await?;
        Self::require("rect", &rect, rect.width > 0.0 && rect.height > 0.0)?;
        Self::require_equal(
            "style",
            &page.find(By::id("log")).style("color").await?,
            "rgb(1, 2, 3)",
        )?;
        let locked = page.find(By::name("locked"));
        Self::require_equal("value", &locked.value().await?, "fixed")?;
        Self::require_equal(
            "property",
            &locked.property::<bool>("readOnly").await?,
            &true,
        )?;
        Self::require_equal(
            "read-only is not editable",
            &locked.is_editable().await?,
            &false,
        )?;
        Self::require_equal(
            "disabled",
            &page.find(By::name("disabled")).is_enabled().await?,
            &false,
        )?;
        Self::require_equal(
            "editable",
            &page.find(By::id("email")).is_editable().await?,
            &true,
        )?;
        Self::require_equal(
            "checked",
            &page.find(By::css("input[value=free]")).is_checked().await?,
            &true,
        )?;
        let english = page.find(By::css("select[name=language] option")).first();
        Self::require_equal("selected", &english.is_selected().await?, &true)?;
        Self::require_error(
            "no value",
            &page.find(By::id("log")).value().await,
            |error| matches!(error, Error::WrongElement(_, _)),
        )?;
        Ok(page.close().await?)
    }

    /// Form fields take values the way a person gives them.
    pub(super) async fn check_forms(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let email = page.find(By::id("email"));
        email.fill("ada@example.com").await?;
        Self::require_equal("fill", &email.value().await?, "ada@example.com")?;
        let events = page.find(By::id("log")).text().await?;
        Self::require(
            "fill events",
            &events,
            events.contains("focus") && events.contains("input") && events.contains("change"),
        )?;
        email.clear().await?;
        Self::require_equal("clear", &email.value().await?, "")?;
        let password = page.find(By::name("password"));
        password.type_text("s3cret").await?;
        Self::require_equal("type", &password.value().await?, "s3cret")?;
        let age = page.find(By::name("age"));
        age.type_text("42").await?;
        Self::require_equal("type a number", &age.value().await?, "42")?;
        let note = page.find(By::name("note"));
        note.type_text("a\nb").await?;
        Self::require_equal("type lines", &note.value().await?, "a\nb")?;
        let rich = page.find(By::id("rich"));
        rich.fill("Hello").await?;
        rich.type_text(" world").await?;
        let written = rich.text_content().await?.replace('\u{a0}', " ");
        Self::require_equal("rich text", &written, "Hello world")?;

        let news = page.find(By::name("news"));
        news.check().await?;
        Self::require_equal("check", &news.is_checked().await?, &true)?;
        news.check().await?;
        Self::require_equal("check again", &news.is_checked().await?, &true)?;
        news.uncheck().await?;
        Self::require_equal("uncheck", &news.is_checked().await?, &false)?;
        news.set_checked(true).await?;
        Self::require_equal("set checked", &news.is_checked().await?, &true)?;
        news.set_checked(false).await?;
        Self::require_equal("set unchecked", &news.is_checked().await?, &false)?;
        let paid = page.find(By::css("input[value=paid]"));
        paid.check().await?;
        Self::require_equal("radio", &paid.is_checked().await?, &true)?;
        Self::require_equal(
            "other radio",
            &page.find(By::css("input[value=free]")).is_checked().await?,
            &false,
        )?;

        let language = page.find(By::name("language"));
        language.select(Choice::Label("German")).await?;
        Self::require_equal("select by label", &language.value().await?, "de")?;
        language.select(Choice::Value("fr")).await?;
        Self::require_equal("select by value", &language.value().await?, "fr")?;
        language.select(Choice::Index(0)).await?;
        Self::require_equal("select by index", &language.value().await?, "en")?;
        let toppings = page.find(By::name("toppings"));
        toppings
            .select_all(&[Choice::Value("a"), Choice::Index(2)])
            .await?;
        let chosen: Vec<String> = toppings.call(CHOSEN_VALUES_SCRIPT, &()).await?;
        Self::require_equal("select several", &chosen, &["a", "c"][..])?;

        page.find(By::id("login")).submit().await?;
        page.wait_for_url(Match::Containing(Site::SUBMITTED_PATH))
            .await?;
        let query = page.find(By::id("query")).text().await?;
        Self::require(
            "submit",
            &query,
            query.contains("language=en") && query.contains("toppings=c"),
        )?;
        Ok(page.close().await?)
    }

    /// Commands that cannot work say why instead of acting.
    pub(super) async fn check_refused_commands(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let locked = page.find(By::name("locked")).timeout(FAILING_TIMEOUT);
        Self::require_error("read-only", &locked.fill("x").await, |error| {
            matches!(error, Error::NotActionable(_, Blocker::ReadOnly))
        })?;
        let disabled = page.find(By::name("disabled")).timeout(FAILING_TIMEOUT);
        Self::require_error("disabled", &disabled.fill("x").await, |error| {
            matches!(error, Error::NotActionable(_, Blocker::Disabled))
        })?;
        Self::require_error(
            "typing into a disabled field",
            &disabled.type_text("x").await,
            |error| matches!(error, Error::NotActionable(_, Blocker::Disabled)),
        )?;
        Self::require_error(
            "a key on a disabled field",
            &disabled.press('x').await,
            |error| matches!(error, Error::NotActionable(_, Blocker::Disabled)),
        )?;
        Self::require_error(
            "fill a button",
            &page.find(By::id("counter")).fill("x").await,
            |error| matches!(error, Error::WrongElement(_, _)),
        )?;
        Self::require_error(
            "uncheck a radio",
            &page.find(By::css("input[value=free]")).uncheck().await,
            |error| matches!(error, Error::WrongElement(_, _)),
        )?;
        Self::require_error(
            "select in a field",
            &page.find(By::id("email")).select(Choice::Index(0)).await,
            |error| matches!(error, Error::WrongElement(_, _)),
        )?;
        let language = page.find(By::name("language"));
        Self::require_error(
            "no such option",
            &language.select(Choice::Value("xx")).await,
            |error| matches!(error, Error::WrongElement(_, _)),
        )?;
        Self::require_error(
            "submit outside a form",
            &page.find(By::id("log")).submit().await,
            |error| matches!(error, Error::WrongElement(_, _)),
        )?;
        page.close().await?;

        let page = Self::open_page(session, site, Site::CHANGING_PATH).await?;
        let covered = page.find(By::id("covered")).timeout(COVERED_TIMEOUT);
        Self::require_error("covered", &covered.click().await, |error| {
            matches!(error, Error::NotActionable(_, Blocker::Covered))
        })?;
        let hidden = page.find(By::id("hidden")).timeout(FAILING_TIMEOUT);
        Self::require_error("hidden", &hidden.click().await, |error| {
            matches!(error, Error::NotActionable(_, Blocker::Hidden))
        })?;
        Ok(page.close().await?)
    }

    /// Clicks of every kind reach the page as a person's would.
    pub(super) async fn check_clicks(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let counter = page.find(By::id("counter"));
        let log = page.find(By::id("log"));
        counter.hover().await?;
        Self::require_equal("hover", &log.text().await?, "over")?;
        counter.click().await?;
        Self::require_equal("click", &counter.text().await?, "Clicked 1 times")?;
        counter.double_click().await?;
        Self::require_equal("double click", &counter.text().await?, "Clicked 3 times")?;
        let events = log.text().await?;
        Self::require(
            "double click event",
            &events,
            events.ends_with("click:1 click:2 dblclick"),
        )?;
        counter.right_click().await?;
        Self::require_equal(
            "right click leaves the count",
            &counter.text().await?,
            "Clicked 3 times",
        )?;
        let events = log.text().await?;
        Self::require("context menu", &events, events.ends_with("contextmenu"))?;
        let middle_click = Click {
            button: Button::Middle,
            ..Click::default()
        };
        counter.click_with(middle_click).await?;
        let events = log.text().await?;
        Self::require("the wheel button", &events, events.ends_with("auxclick:1"))?;
        let shift_click = Click {
            modifiers: Modifiers::SHIFT,
            offset: Some(Point { x: 2.0, y: 2.0 }),
            ..Click::default()
        };
        counter.click_with(shift_click).await?;
        let events = log.text().await?;
        Self::require("held shift", &events, events.ends_with("click:1:shift"))?;
        page.find(By::text("Sign in")).click().await?;
        page.wait_for_url(Match::Containing(Site::SUBMITTED_PATH))
            .await?;
        Self::require_equal("a click submits", &page.title().await?, "Submitted")?;
        page.close().await?;

        let page = Self::open_page(session, site, Site::LIST_PATH).await?;
        page.find(By::id("below-fold")).click().await?;
        Self::require_equal(
            "click below the fold",
            &page.find(By::id("output")).text().await?,
            "reached",
        )?;
        page.find(By::tag("html"))
            .scroll_to(Point { x: 0.0, y: 400.0 })
            .await?;
        Self::require_equal(
            "scroll to",
            &page.evaluate::<f64>("window.scrollY").await?,
            &400.0,
        )?;
        page.find(By::tag("html"))
            .scroll_by(Point { x: 0.0, y: 50.0 })
            .await?;
        Self::require_equal(
            "scroll by",
            &page.evaluate::<f64>("window.scrollY").await?,
            &450.0,
        )?;
        page.find(By::tag("h1")).scroll_into_view().await?;
        let heading = page.find(By::tag("h1")).rect().await?;
        Self::require("scroll into view", &heading, heading.y >= 0.0)?;
        Ok(page.close().await?)
    }

    /// Keys move the focus, edit text and submit forms.
    pub(super) async fn check_keys(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let email = page.find(By::id("email"));
        let password = page.find(By::name("password"));
        email.focus().await?;
        Self::require_equal("focus", &email.is_focused().await?, &true)?;
        email.press(NamedKey::Tab).await?;
        Self::require_equal(
            "tab",
            &page.focused().attribute("name").await?.as_deref(),
            &Some("password"),
        )?;
        password
            .press(Keystroke::with(Modifiers::SHIFT, NamedKey::Tab))
            .await?;
        Self::require_equal(
            "shift tab",
            &page.focused().attribute("name").await?.as_deref(),
            &Some("email"),
        )?;
        email.blur().await?;
        Self::require_equal("blur", &email.is_focused().await?, &false)?;

        password.fill("abc").await?;
        password.press(NamedKey::Backspace).await?;
        Self::require_equal("backspace", &password.value().await?, "ab")?;
        password.press(NamedKey::Home).await?;
        password.press('z').await?;
        Self::require_equal("home then a letter", &password.value().await?, "zab")?;
        password.press(NamedKey::Delete).await?;
        Self::require_equal("delete", &password.value().await?, "zb")?;
        password.press(NamedKey::End).await?;
        password.press(NamedKey::ArrowLeft).await?;
        password.press('-').await?;
        Self::require_equal("arrow then a letter", &password.value().await?, "z-b")?;
        password
            .press(Keystroke::with(Modifiers::CONTROL, 'a'))
            .await?;
        password.press(NamedKey::Backspace).await?;
        Self::require_equal("select all then erase", &password.value().await?, "")?;
        password.fill("old").await?;
        password.select_text().await?;
        password.press('q').await?;
        Self::require_equal("typing over a selection", &password.value().await?, "q")?;
        password.fill("ab").await?;
        password.press(NamedKey::Home).await?;
        password.press(NamedKey::ArrowRight).await?;
        password.press('-').await?;
        Self::require_equal("arrow right then a letter", &password.value().await?, "a-b")?;
        for key in [NamedKey::ArrowUp, NamedKey::ArrowDown, NamedKey::Escape] {
            email.press(key).await?;
        }
        let events = page.find(By::id("log")).text().await?;
        Self::require(
            "keys that only send their events",
            &events,
            events.contains("keydown:ArrowUp")
                && events.contains("keydown:ArrowDown")
                && events.contains("keydown:Escape"),
        )?;
        Self::require_equal("those keys change nothing", &email.value().await?, "")?;

        let news = page.find(By::name("news"));
        news.press(' ').await?;
        Self::require_equal("space checks a box", &news.is_checked().await?, &true)?;
        email.fill("ada@example.com").await?;
        let events = page.find(By::id("log")).text().await?;
        email.press(NamedKey::Enter).await?;
        page.wait_for_url(Match::Containing(Site::SUBMITTED_PATH))
            .await?;
        let query = page.find(By::id("query")).text().await?;
        Self::require(
            "enter submits",
            &query,
            query.contains("email=ada%40example.com") && query.contains("news=yes"),
        )?;
        Self::require("key events", &events, events.contains("keydown:Tab"))?;
        Ok(page.close().await?)
    }

    /// Keys that edit text take a whole character at a time, and a page can refuse them.
    pub(super) async fn check_editing_keys(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let password = page.find(By::name("password"));
        password.fill("a\u{1F600}").await?;
        password.press(NamedKey::Backspace).await?;
        Self::require_equal("backspace after an emoji", &password.value().await?, "a")?;
        password.fill("a\u{1F600}").await?;
        password.press(NamedKey::ArrowLeft).await?;
        password.press('-').await?;
        Self::require_equal(
            "arrow left over an emoji then a letter",
            &password.value().await?,
            "a-\u{1F600}",
        )?;
        password.press(NamedKey::ArrowRight).await?;
        password.press('+').await?;
        Self::require_equal(
            "arrow right over an emoji then a letter",
            &password.value().await?,
            "a-\u{1F600}+",
        )?;
        password.fill("\u{1F600}a").await?;
        password.press(NamedKey::Home).await?;
        password.press(NamedKey::Delete).await?;
        Self::require_equal("delete before an emoji", &password.value().await?, "a")?;

        password.fill("ab").await?;
        page.evaluate::<()>(REFUSE_BACKSPACE_SCRIPT).await?;
        password.press(NamedKey::Backspace).await?;
        Self::require_equal("a refused backspace", &password.value().await?, "ab")?;
        password.press(NamedKey::Home).await?;
        password.press(NamedKey::Delete).await?;
        Self::require_equal("a delete not refused", &password.value().await?, "b")?;
        Ok(page.close().await?)
    }

    /// Enter in a field clicks its form's default button, also outside the form, and does nothing
    /// where that button is disabled.
    pub(super) async fn check_default_buttons(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        let log = page.find(By::id("log"));
        page.find(By::name("blocked-field"))
            .press(NamedKey::Enter)
            .await?;
        let events = log.text().await?;
        Self::require(
            "a disabled button blocks enter",
            &events,
            !events.contains("submit:blocked"),
        )?;
        page.find(By::name("remote-field"))
            .press(NamedKey::Enter)
            .await?;
        let events = log.text().await?;
        Self::require(
            "enter clicks a button outside the form",
            &events,
            events.contains("click:remote-button submit:remote"),
        )?;
        Ok(page.close().await?)
    }

    /// Commands wait for the page to be ready, and waits end when their state is reached.
    pub(super) async fn check_waiting(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::CHANGING_PATH).await?;
        let added_late = page.find(By::id("added-late"));
        Self::require_equal("a late element", &added_late.text().await?, "Added late")?;
        let enabled_late = page.find(By::id("enabled-late"));
        enabled_late.click().await?;
        let output = page.find(By::id("output"));
        Self::require_equal("a late click", &output.text().await?, "clicked")?;
        output.wait_for_text("CLICK").await?;
        page.find(By::id("cover-removed-late"))
            .wait_for(State::Detached)
            .await?;
        enabled_late.wait_for(State::Enabled).await?;
        let hidden = page.find(By::id("hidden"));
        hidden.wait_for(State::Hidden).await?;
        page.find(By::id("covered"))
            .wait_for(State::Visible)
            .await?;
        added_late.wait().await?;
        page.wait_until(
            "function (id) { return !!document.getElementById(id); }",
            "added-late",
        )
        .await?;
        let hidden = hidden.timeout(FAILING_TIMEOUT);
        Self::require_error(
            "a state never reached",
            &hidden.wait_for(State::Visible).await,
            |error| matches!(error, Error::Timeout(_)),
        )?;
        let output = output.timeout(FAILING_TIMEOUT);
        Self::require_error(
            "text never shown",
            &output.wait_for_text("never").await,
            |error| matches!(error, Error::Timeout(_)),
        )?;
        Ok(page.close().await?)
    }

    /// Each state an element can be waited for is reached by an element that is in it, and not
    /// by one that is not.
    pub(super) async fn check_element_states(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FORM_PATH).await?;
        page.find(By::name("disabled"))
            .wait_for(State::Disabled)
            .await?;
        let email = page.find(By::id("email"));
        email.wait_for(State::Editable).await?;
        let locked = page.find(By::name("locked")).timeout(FAILING_TIMEOUT);
        Self::require_error(
            "a field that takes no text",
            &locked.wait_for(State::Editable).await,
            |error| matches!(error, Error::Timeout(_)),
        )?;
        let news = page.find(By::name("news"));
        news.wait_for(State::Unchecked).await?;
        news.check().await?;
        news.wait_for(State::Checked).await?;
        email.focus().await?;
        email.wait_for(State::Focused).await?;
        let news = news.timeout(FAILING_TIMEOUT);
        Self::require_error(
            "an element without the focus",
            &news.wait_for(State::Focused).await,
            |error| matches!(error, Error::Timeout(_)),
        )?;
        Ok(page.close().await?)
    }

    /// Frames of the same site and open shadow roots can be entered.
    pub(super) async fn check_frames(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::FRAME_AND_SHADOW_ROOT_PATH).await?;
        let frame = page.find(By::id("frame"));
        let frame_content = frame.clone().frame();
        let original = frame_content.clone().find(By::name("original"));
        original.fill("text").await?;
        frame_content.clone().find(By::id("copy")).click().await?;
        Self::require_equal(
            "inside a frame",
            &frame_content.find(By::id("output")).text().await?,
            "text",
        )?;
        let host = page.find(By::id("shadow-host"));
        let root = host.clone().shadow();
        root.clone().find(By::id("press")).click().await?;
        Self::require_equal(
            "inside a shadow root",
            &root.find(By::id("output")).text().await?,
            "pressed",
        )?;
        Self::require_error(
            "not a frame",
            &host.frame().find(By::tag("p")).count().await,
            |error| matches!(error, Error::NoSuchFrame(_, _)),
        )?;
        Self::require_error(
            "no shadow root",
            &frame.shadow().find(By::tag("p")).count().await,
            |error| matches!(error, Error::NoSuchFrame(_, _)),
        )?;
        Ok(page.close().await?)
    }
}
