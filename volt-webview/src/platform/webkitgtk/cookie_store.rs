use gtk::gio::Cancellable;
use gtk::glib;
use url::Url;
use volt_browser::Cookie;
use webkit2gtk::{CookieManager, CookieManagerExt, WebContextExt, WebView, WebViewExt};

use crate::WebviewError;
use crate::platform::soup_cookie::NativeCookie;

/// The cookie store of a session's pages.
pub(super) struct CookieStore(CookieManager);

impl CookieStore {
    /// Returns the cookie store `webview` uses.
    pub(super) fn of(webview: &WebView) -> Option<Self> {
        webview.context()?.cookie_manager().map(Self)
    }

    /// Reads the cookies the cookie store sends to `url`, `HttpOnly` ones included, and hands them
    /// to `on_answer`.
    pub(super) fn cookies(
        &self,
        url: &Url,
        on_answer: impl FnOnce(Result<Vec<Cookie>, WebviewError>) + 'static,
    ) {
        self.0
            .cookies(url.as_str(), None::<&Cancellable>, move |found| {
                let cookies =
                    found.map(|found| found.into_iter().map(NativeCookie::to_shared).collect());
                on_answer(cookies.map_err(WebviewError::from));
            });
    }

    /// Adds `cookie` to the cookie store and tells `on_answer` how that went.
    pub(super) fn set_cookie(
        &self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        let mut native = NativeCookie::from_shared(cookie);
        self.0
            .add_cookie(&mut native, None::<&Cancellable>, move |added| {
                on_answer(added.map_err(WebviewError::from));
            });
    }

    /// Removes the cookie with `cookie`'s name, domain and path from the cookie store, whatever
    /// its value, and tells `on_answer` how that went. The store only removes a cookie shown to it
    /// exactly as it holds it, value and spelling of the domain included, so the stored one is
    /// looked up first.
    pub(super) fn delete_cookie(
        self,
        cookie: &Cookie,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        let mut wanted = NativeCookie::from_shared_for_host(cookie);
        let url = Self::cookie_url(&mut wanted);
        let manager = self.0.clone();
        manager.cookies(&url, None::<&Cancellable>, move |found| match found {
            Ok(found) => self.delete_each(Self::stored_copies(found, wanted), on_answer),
            Err(error) => on_answer(Err(error.into())),
        });
    }

    /// Returns a URL the cookie store sends `cookie` to: its host and path over HTTPS, which a
    /// secure cookie needs.
    fn cookie_url(cookie: &mut soup::Cookie) -> String {
        let domain = cookie.domain();
        let path = cookie.path();
        format!(
            "https://{}{}",
            NativeCookie::without_dot(domain.as_deref().unwrap_or_default()),
            path.as_deref().unwrap_or("/")
        )
    }

    /// Returns those of `found` that are the `wanted` cookie: the same name and path, and the same
    /// domain whichever way the cookie store spells it.
    fn stored_copies(
        found: Vec<soup::Cookie>,
        mut wanted: soup::Cookie,
    ) -> impl Iterator<Item = soup::Cookie> {
        let (name, path) = (wanted.name(), wanted.path());
        let domain = wanted.domain().unwrap_or_default();
        found.into_iter().filter_map(move |mut stored| {
            let is_wanted = stored.name() == name
                && stored.path() == path
                && NativeCookie::without_dot(stored.domain().as_deref().unwrap_or_default())
                    == NativeCookie::without_dot(&domain);
            is_wanted.then_some(stored)
        })
    }

    /// Removes `cookies` from the cookie store one by one and tells `on_answer` how that went.
    fn delete_each(
        self,
        mut cookies: impl Iterator<Item = soup::Cookie> + 'static,
        on_answer: impl FnOnce(Result<(), WebviewError>) + 'static,
    ) {
        let Some(mut cookie) = cookies.next() else {
            return on_answer(Ok(()));
        };
        let manager = self.0.clone();
        manager.delete_cookie(
            &mut cookie,
            None::<&Cancellable>,
            move |removed| match removed {
                Ok(()) => self.delete_each(cookies, on_answer),
                Err(error) => on_answer(Err(error.into())),
            },
        );
    }
}

impl From<glib::Error> for WebviewError {
    fn from(error: glib::Error) -> Self {
        Self::Webview(Box::new(error))
    }
}
