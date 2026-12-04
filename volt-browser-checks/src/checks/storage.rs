//! The checks of the commands on a page's cookies, storage and caches.

use std::time::{Duration, SystemTime};

use http::StatusCode;
use serde_json::{Value, json};
use volt_browser::{Area, Cookie, SameSite, Session};

use super::Checks;
use super::check_result::{CheckResult, FailureReason};
use crate::site::Site;

/// The function that tells whether the page's own scripts see the cookie it is given, written as
/// `name=value`.
const SEES_COOKIE_SCRIPT: &str = "function (cookie) { return document.cookie.includes(cookie); }";
/// The script that puts one answer into a cache called `pages`.
const FILL_CACHE_SCRIPT: &str = include_str!("../javascript/fill_cache.js");

impl Checks {
    /// Cookies are read with the ones scripts cannot see, and set and removed.
    pub(super) async fn check_cookies(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::STORAGE_PATH).await?;
        let token = page.cookie("token").await?;
        Self::require(
            "an HttpOnly cookie",
            &token,
            token
                .as_ref()
                .is_some_and(|cookie| cookie.http_only && cookie.value == "abc"),
        )?;
        let theme = page.cookie("theme").await?;
        Self::require(
            "a plain cookie",
            &theme,
            theme
                .as_ref()
                .is_some_and(|cookie| !cookie.http_only && cookie.domain == Site::HOST),
        )?;
        let seen: String = page.evaluate("document.cookie").await?;
        Self::require(
            "what scripts see",
            &seen,
            seen.contains("theme=dark") && !seen.contains("token"),
        )?;
        Self::require_equal(
            "cookies for a URL",
            &page.cookies_for(&site.url("/other/path")).await?.len(),
            &2,
        )?;
        Self::require_equal(
            "cookies of another site",
            &page.cookies_for("https://example.com/").await?.len(),
            &0,
        )?;

        page.set_cookie(&Cookie::new("added", "1", Site::HOST))
            .await?;
        let wait_result = page.wait_until(SEES_COOKIE_SCRIPT, "added=1").await;
        Self::require("a set cookie", &wait_result, wait_result.is_ok())?;
        let lasting = Cookie {
            http_only: true,
            expires: Some(SystemTime::now() + Duration::from_secs(3600)),
            ..Cookie::new("lasting", "2", Site::HOST)
        };
        page.set_cookie(&lasting).await?;
        let read = page.cookie("lasting").await?;
        Self::require(
            "a lasting cookie",
            &read,
            read.as_ref().is_some_and(|cookie| {
                cookie.http_only && cookie.expires.is_some() && cookie.value == "2"
            }),
        )?;
        page.set_cookie(&Cookie::new("added", "2", Site::HOST))
            .await?;
        Self::require_equal(
            "a replaced cookie",
            &page
                .cookie("added")
                .await?
                .map(|cookie| cookie.value)
                .as_deref(),
            &Some("2"),
        )?;
        Self::require_equal("all cookies", &page.cookies().await?.len(), &4)?;
        page.delete_cookie("theme").await?;
        Self::require_equal("a deleted cookie", &page.cookie("theme").await?, &None)?;
        Self::require_equal("the others stay", &page.cookies().await?.len(), &3)?;
        let under_list = Cookie {
            path: Site::LIST_PATH.to_owned(),
            ..Cookie::new("pair", "2", Site::HOST)
        };
        page.set_cookie(&Cookie::new("pair", "1", Site::HOST))
            .await?;
        page.set_cookie(&under_list).await?;
        page.delete_cookie("pair").await?;
        let list_url = site.url(Site::LIST_PATH);
        let left = page.cookies_for(&list_url).await?;
        Self::require_equal(
            "one of two cookies of a name, deleted by its path",
            &left
                .iter()
                .find(|cookie| cookie.name == "pair")
                .map(|cookie| cookie.value.as_str()),
            &Some("2"),
        )?;
        page.goto(&list_url).await?;
        page.clear_cookies().await?;
        Self::require_equal("cleared cookies", &page.cookies().await?.len(), &0)?;
        Ok(page.close().await?)
    }

    /// A cookie a site sets for its whole domain is read, deleted by its name and cleared with
    /// the others.
    pub(super) async fn check_domain_cookies(session: &Session, site: &Site) -> CheckResult {
        let page = session.new_page().await?;
        let domain_cookies_url = site.url_on(Site::DOMAIN, Site::DOMAIN_COOKIES_PATH);
        page.goto(&domain_cookies_url).await?;
        let stored = page.cookie("whole_domain").await?;
        Self::require(
            "a domain cookie",
            &stored,
            stored
                .as_ref()
                .is_some_and(|cookie| cookie.domain == Site::DOMAIN && cookie.value == "2"),
        )?;
        page.delete_cookie("whole_domain").await?;
        Self::require_equal(
            "a deleted domain cookie",
            &page.cookie("whole_domain").await?,
            &None,
        )?;
        Self::require_equal(
            "the host's own cookie stays",
            &page.cookies().await?.len(),
            &1,
        )?;
        for (name, same_site) in [("strict", SameSite::Strict), ("lax", SameSite::Lax)] {
            let same_site_cookie = Cookie {
                same_site: Some(same_site),
                ..Cookie::new(name, "1", Site::DOMAIN)
            };
            page.set_cookie(&same_site_cookie).await?;
            Self::require_equal(
                "a cookie's rule for other sites",
                &page.cookie(name).await?.and_then(|cookie| cookie.same_site),
                &Some(same_site),
            )?;
        }
        page.set_cookie(&Cookie::new("one_host", "9", Site::DOMAIN))
            .await?;
        let values: Vec<String> = page
            .cookies()
            .await?
            .into_iter()
            .filter(|cookie| cookie.name == "one_host")
            .map(|cookie| cookie.value)
            .collect();
        Self::require_equal(
            "a set cookie in place of the site's own",
            &values,
            &["9"][..],
        )?;
        page.goto(&site.url_on(Site::SUBDOMAIN, Site::NEXT_PATH))
            .await?;
        let wait_result = page.wait_until(SEES_COOKIE_SCRIPT, "one_host=9").await;
        Self::require(
            "a set cookie on a host under its domain",
            &wait_result,
            wait_result.is_ok(),
        )?;
        page.goto(&domain_cookies_url).await?;
        page.clear_cookies().await?;
        Self::require_equal("cleared domain cookies", &page.cookies().await?.len(), &0)?;
        Ok(page.close().await?)
    }

    /// Both stores are read and written, and a snapshot carries everything out and back.
    pub(super) async fn check_storage(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::STORAGE_PATH).await?;
        let local_storage = page.storage(Area::Local);
        let session_storage = page.storage(Area::Session);
        Self::require_equal(
            "stored json",
            &local_storage.get_json::<Value>("user").await?,
            &Some(json!({"name": "ada"})),
        )?;
        Self::require_equal(
            "session value",
            &session_storage.get("step").await?.as_deref(),
            &Some("1"),
        )?;
        Self::require_equal("missing key", &local_storage.get("absent").await?, &None)?;
        local_storage.set("theme", "dark").await?;
        local_storage.set_json("visits", &[1, 2]).await?;
        Self::require_equal(
            "set then get",
            &local_storage.get("theme").await?.as_deref(),
            &Some("dark"),
        )?;
        Self::require_equal(
            "json round trip",
            &local_storage.get_json::<Vec<u8>>("visits").await?,
            &Some(vec![1, 2]),
        )?;
        Self::require_equal("entries", &local_storage.entries().await?.len(), &3)?;
        local_storage.remove("visits").await?;
        Self::require_equal("removed", &local_storage.get("visits").await?, &None)?;

        let snapshot = page.snapshot().await?;
        Self::require_equal(
            "snapshot url",
            snapshot.url.as_str(),
            site.url(Site::STORAGE_PATH).as_str(),
        )?;
        Self::require_equal("snapshot cookies", &snapshot.cookies.len(), &2)?;
        Self::require_equal("snapshot local", &snapshot.local.len(), &2)?;
        Self::require_equal(
            "snapshot session",
            &snapshot.session,
            &[("step".to_owned(), "1".to_owned())][..],
        )?;
        local_storage.clear().await?;
        session_storage.clear().await?;
        page.clear_cookies().await?;
        Self::require_equal("cleared store", &local_storage.entries().await?.len(), &0)?;
        page.restore(&snapshot).await?;
        Self::require_equal(
            "restored local",
            &local_storage.get("theme").await?.as_deref(),
            &Some("dark"),
        )?;
        Self::require_equal(
            "restored session",
            &session_storage.get("step").await?.as_deref(),
            &Some("1"),
        )?;
        let token = page.cookie("token").await?;
        Self::require(
            "restored cookie",
            &token,
            token.as_ref().is_some_and(|cookie| cookie.http_only),
        )?;
        Ok(page.close().await?)
    }

    /// The site's caches are listed, read and removed.
    pub(super) async fn check_caches(session: &Session, site: &Site) -> CheckResult {
        let page = Self::open_page(session, site, Site::STORAGE_PATH).await?;
        let caches = page.caches();
        Self::require_equal("no caches yet", &caches.names().await?.len(), &0)?;
        page.evaluate::<()>(FILL_CACHE_SCRIPT).await?;
        Self::require_equal("names", &caches.names().await?, &["pages"][..])?;
        let cached_url = site.url("/cached");
        Self::require_equal(
            "urls",
            &caches.urls("pages").await?,
            &[cached_url.as_str()][..],
        )?;
        Self::require_equal("urls of no cache", &caches.urls("absent").await?.len(), &0)?;
        let answer = caches
            .get("pages", &cached_url)
            .await?
            .ok_or_else(|| FailureReason::unexpected("a cached answer", "none"))?;
        Self::require_equal("cached status", &answer.status(), &StatusCode::OK)?;
        Self::require_equal(
            "cached header",
            &answer
                .headers()
                .get("content-type")
                .and_then(|kind| kind.to_str().ok()),
            &Some("text/plain"),
        )?;
        Self::require_equal("cached body", answer.body().as_ref(), &b"hello"[..])?;
        Self::require_equal(
            "nothing cached",
            &caches.get("pages", &site.url("/other")).await?.is_none(),
            &true,
        )?;
        Self::require_equal(
            "nothing in no cache",
            &caches.get("absent", &cached_url).await?.is_none(),
            &true,
        )?;
        Self::require_equal("remove", &caches.remove("pages", &cached_url).await?, &true)?;
        Self::require_equal(
            "remove again",
            &caches.remove("pages", &cached_url).await?,
            &false,
        )?;
        Self::require_equal("delete", &caches.delete("pages").await?, &true)?;
        Self::require_equal("delete again", &caches.delete("pages").await?, &false)?;
        Ok(page.close().await?)
    }
}
