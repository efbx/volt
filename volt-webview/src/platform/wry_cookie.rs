use std::time::{Duration, SystemTime};

use volt_browser::{Cookie, SameSite};
use wry::cookie::{self, CookieBuilder, time::OffsetDateTime};

/// The cookies a wry webview stores, turned into the [`Cookie`] all engines share and back.
pub(crate) struct NativeCookie;

impl NativeCookie {
    /// The last second the cookie type holds, the end of the year 9999, since the Unix epoch.
    const LATEST_EXPIRY: Duration = Duration::from_secs(253_402_300_799);

    /// Returns the cookie store's `cookie` as the shared kind; an attribute that store does not
    /// report is empty or false.
    pub(crate) fn to_shared(cookie: &cookie::Cookie<'_>) -> Cookie {
        Cookie {
            name: cookie.name().to_owned(),
            value: cookie.value().to_owned(),
            domain: cookie.domain().unwrap_or_default().to_owned(),
            path: cookie.path().unwrap_or_default().to_owned(),
            secure: cookie.secure().unwrap_or_default(),
            http_only: cookie.http_only().unwrap_or_default(),
            same_site: cookie.same_site().map(|same_site| match same_site {
                cookie::SameSite::Strict => SameSite::Strict,
                cookie::SameSite::Lax => SameSite::Lax,
                cookie::SameSite::None => SameSite::None,
            }),
            expires: cookie.expires_datetime().map(SystemTime::from),
        }
    }

    /// Returns the shared `cookie` as the cookie store is to keep it: for its whole domain where
    /// hosts can be under that, for its host alone otherwise.
    pub(crate) fn from_shared(cookie: &Cookie) -> cookie::Cookie<'_> {
        if cookie.spans_hosts() {
            Self::from_shared_for_domain(cookie)
        } else {
            Self::from_shared_for_host(cookie)
        }
    }

    /// Returns the shared `cookie` as the cookie store keeps one that counts for its host alone;
    /// an empty path means every path, and an expiry past the last date the cookie type holds
    /// becomes that date. A flag that is off is left out, since `WKWebView`'s cookie store reads a
    /// flag that is merely present as on.
    pub(crate) fn from_shared_for_host(cookie: &Cookie) -> cookie::Cookie<'_> {
        let path = if cookie.path.is_empty() {
            "/"
        } else {
            cookie.path.as_str()
        };
        let mut native = CookieBuilder::new(cookie.name.as_str(), cookie.value.as_str())
            .domain(cookie.domain.as_str())
            .path(path);
        if cookie.secure {
            native = native.secure(true);
        }
        if cookie.http_only {
            native = native.http_only(true);
        }
        if let Some(same_site) = cookie.same_site {
            native = native.same_site(match same_site {
                SameSite::Strict => cookie::SameSite::Strict,
                SameSite::Lax => cookie::SameSite::Lax,
                SameSite::None => cookie::SameSite::None,
            });
        }
        if let Some(expires) = cookie.expires {
            let latest = SystemTime::UNIX_EPOCH + Self::LATEST_EXPIRY;
            native = native.expires(OffsetDateTime::from(expires.min(latest)));
        }
        native.build()
    }

    /// Returns the shared `cookie` as the cookie store keeps one that counts for its whole domain:
    /// under the domain with a leading dot. The cookie type drops one leading dot from a domain it
    /// hands out, so the domain is written with two.
    pub(crate) fn from_shared_for_domain(cookie: &Cookie) -> cookie::Cookie<'_> {
        let mut native = Self::from_shared_for_host(cookie);
        native.set_domain(format!("..{}", cookie.domain));
        native
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use volt_browser::{Cookie, SameSite};
    use wry::cookie;

    use super::NativeCookie;
    use crate::platform::ExamplePage;

    #[test]
    fn a_wry_cookie_keeps_its_parts_and_flags_without_the_leading_dot() {
        let cookie = cookie::Cookie::build(("cf_clearance", "abc"))
            .domain(".example.com")
            .path("/")
            .secure(true)
            .http_only(true)
            .build();

        assert_eq!(NativeCookie::to_shared(&cookie), ExamplePage::cookie());
    }

    #[test]
    fn an_attribute_the_cookie_store_does_not_report_is_empty_or_false() {
        let cookie = NativeCookie::to_shared(&cookie::Cookie::new("bare", "1"));

        assert_eq!(
            cookie,
            Cookie {
                path: String::new(),
                ..Cookie::new("bare", "1", "")
            }
        );
    }

    #[test]
    fn a_shared_cookie_survives_the_trip_into_the_cookie_store_and_back() {
        let lasting = Cookie {
            same_site: Some(SameSite::Strict),
            expires: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_777)),
            ..ExamplePage::cookie()
        };
        for cookie in [lasting, ExamplePage::cookie()] {
            let native = NativeCookie::from_shared_for_host(&cookie);
            assert_eq!(NativeCookie::to_shared(&native), cookie);
        }
    }

    #[test]
    fn an_expiry_past_the_last_date_of_the_cookie_store_becomes_that_date() {
        let far_future = Cookie {
            expires: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(300_000_000_001)),
            ..ExamplePage::cookie()
        };
        let native = NativeCookie::from_shared_for_host(&far_future);
        assert_eq!(
            native.expires_datetime().map(SystemTime::from),
            Some(SystemTime::UNIX_EPOCH + NativeCookie::LATEST_EXPIRY)
        );
    }

    #[test]
    fn an_empty_path_is_stored_as_every_path() {
        let pathless = Cookie {
            path: String::new(),
            ..ExamplePage::cookie()
        };
        let native = NativeCookie::from_shared_for_host(&pathless);
        assert_eq!(native.path(), Some("/"));
    }

    #[test]
    fn a_cookie_of_a_whole_domain_goes_to_the_cookie_store_under_a_leading_dot() {
        let cookie = ExamplePage::cookie();
        let for_domain = NativeCookie::from_shared_for_domain(&cookie);
        assert_eq!(for_domain.domain(), Some(".example.com"));
        assert_eq!(for_domain.name(), "cf_clearance");
        assert_eq!(for_domain.path(), Some("/"));
        let for_host = NativeCookie::from_shared_for_host(&cookie);
        assert_eq!(for_host.domain(), Some("example.com"));
        let kept = NativeCookie::from_shared(&cookie);
        assert_eq!(kept.domain(), Some(".example.com"));
        let local = Cookie::new("id", "1", "127.0.0.1");
        let kept = NativeCookie::from_shared(&local);
        assert_eq!(kept.domain(), Some("127.0.0.1"));
    }
}
