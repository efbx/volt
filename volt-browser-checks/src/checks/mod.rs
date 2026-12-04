mod check_result;
mod elements;
mod pages;
mod storage;

use std::fmt;

use volt_browser::{Error, Page, Session};

use super::site::Site;
use check_result::FailureReason;

/// One check that did not hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The name of the check.
    pub check: &'static str,
    /// What went wrong in it.
    pub reason: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.check, self.reason)
    }
}

/// The checks every engine has to pass.
#[derive(Clone, Copy, Debug)]
pub struct Checks;

impl Checks {
    /// Runs every check on pages of `session` and returns the ones that did not hold; an engine
    /// passes when there are none. Each check opens a page of its own and closes it.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Engine`], holding the I/O error, when the local site cannot be
    /// started.
    pub async fn run(session: &Session) -> Result<Vec<Failure>, Error> {
        let site = Site::start()
            .await
            .map_err(|error| Error::Engine(Box::new(error)))?;
        let results = [
            ("selectors", Self::check_selectors(session, &site).await),
            ("narrowing", Self::check_narrowing(session, &site).await),
            (
                "visible text",
                Self::check_visible_text(session, &site).await,
            ),
            ("reading", Self::check_reading(session, &site).await),
            ("forms", Self::check_forms(session, &site).await),
            (
                "refused commands",
                Self::check_refused_commands(session, &site).await,
            ),
            ("clicks", Self::check_clicks(session, &site).await),
            ("keys", Self::check_keys(session, &site).await),
            (
                "editing keys",
                Self::check_editing_keys(session, &site).await,
            ),
            (
                "default buttons",
                Self::check_default_buttons(session, &site).await,
            ),
            ("waiting", Self::check_waiting(session, &site).await),
            (
                "element states",
                Self::check_element_states(session, &site).await,
            ),
            ("frames", Self::check_frames(session, &site).await),
            ("scripts", Self::check_scripts(session, &site).await),
            ("dialogs", Self::check_dialogs(session, &site).await),
            (
                "fragment navigation",
                Self::check_fragment_navigation(session, &site).await,
            ),
            ("navigation", Self::check_navigation(session, &site).await),
            (
                "reload with a random time origin",
                Self::check_reload_with_random_time_origin(session, &site).await,
            ),
            ("closing", Self::check_closing(session, &site).await),
            ("cookies", Self::check_cookies(session, &site).await),
            (
                "domain cookies",
                Self::check_domain_cookies(session, &site).await,
            ),
            ("storage", Self::check_storage(session, &site).await),
            ("caches", Self::check_caches(session, &site).await),
        ];
        Ok(results
            .into_iter()
            .filter_map(|(check, result)| {
                let FailureReason(reason) = result.err()?;
                Some(Failure { check, reason })
            })
            .collect())
    }

    /// Opens a new page of `session` on `path` of `site`.
    async fn open_page(session: &Session, site: &Site, path: &str) -> Result<Page, Error> {
        let page = session.new_page().await?;
        page.goto(&site.url(path)).await?;
        Ok(page)
    }
}
