use std::time::{Duration, SystemTime};

use gtk::glib::DateTime;
use soup::SameSitePolicy;
use volt_browser::{Cookie, SameSite};

/// The cookies `WebKitGTK` stores, turned into the [`Cookie`] all engines share and back.
pub(crate) struct NativeCookie;

impl NativeCookie {
    /// Returns the cookie store's `cookie` as the shared kind, without the leading dot of a domain
    /// cookie.
    pub(crate) fn to_shared(mut cookie: soup::Cookie) -> Cookie {
        let domain = cookie.domain().unwrap_or_default();
        let expires = cookie
            .expires()
            .and_then(|expires| u64::try_from(expires.to_unix()).ok())
            .and_then(|seconds| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds)));
        Cookie {
            name: cookie.name().map(String::from).unwrap_or_default(),
            value: cookie.value().map(String::from).unwrap_or_default(),
            domain: Self::without_dot(&domain).to_owned(),
            path: cookie.path().map(String::from).unwrap_or_default(),
            secure: cookie.is_secure(),
            http_only: cookie.is_http_only(),
            same_site: match cookie.same_site_policy() {
                SameSitePolicy::Strict => Some(SameSite::Strict),
                SameSitePolicy::Lax => Some(SameSite::Lax),
                SameSitePolicy::None => Some(SameSite::None),
                _ => None,
            },
            expires,
        }
    }

    /// Returns the shared `cookie` as the cookie store is to keep it: under its domain with a
    /// leading dot where hosts can be under that, which makes it count for them too, and for its
    /// host alone otherwise.
    pub(crate) fn from_shared(cookie: &Cookie) -> soup::Cookie {
        let mut native = Self::from_shared_for_host(cookie);
        if cookie.spans_hosts() {
            native.set_domain(&format!(".{}", cookie.domain));
        }
        native
    }

    /// Returns the shared `cookie` as the cookie store keeps one that counts for its host alone;
    /// an empty path means every path.
    pub(crate) fn from_shared_for_host(cookie: &Cookie) -> soup::Cookie {
        let path = if cookie.path.is_empty() {
            "/"
        } else {
            cookie.path.as_str()
        };
        let mut native = soup::Cookie::new(&cookie.name, &cookie.value, &cookie.domain, path, -1);
        native.set_secure(cookie.secure);
        native.set_http_only(cookie.http_only);
        if let Some(same_site) = cookie.same_site {
            native.set_same_site_policy(match same_site {
                SameSite::Strict => SameSitePolicy::Strict,
                SameSite::Lax => SameSitePolicy::Lax,
                SameSite::None => SameSitePolicy::None,
            });
        }
        let ends = cookie
            .expires
            .and_then(|expires| expires.duration_since(SystemTime::UNIX_EPOCH).ok())
            .and_then(|since| i64::try_from(since.as_secs()).ok())
            .and_then(|seconds| DateTime::from_unix_utc(seconds).ok());
        if let Some(ends) = ends {
            native.set_expires(&ends);
        }
        native
    }

    /// Returns `domain` without the leading dot the cookie store gives a cookie for a whole domain.
    pub(crate) fn without_dot(domain: &str) -> &str {
        domain.strip_prefix('.').unwrap_or(domain)
    }
}

#[cfg(test)]
mod tests {
    use volt_browser::Cookie;

    use super::NativeCookie;
    use crate::platform::ExamplePage;

    #[test]
    fn a_soup_cookie_keeps_its_parts_and_flags_without_the_leading_dot() {
        let mut cookie = soup::Cookie::new("cf_clearance", "abc", ".example.com", "/", -1);
        cookie.set_secure(true);
        cookie.set_http_only(true);

        let shared = NativeCookie::to_shared(cookie);
        assert_eq!(
            Cookie {
                same_site: None,
                ..shared
            },
            ExamplePage::cookie()
        );
    }

    #[test]
    fn a_shared_cookie_becomes_a_soup_cookie_with_its_flags() {
        let mut native = NativeCookie::from_shared_for_host(&ExamplePage::cookie());
        assert_eq!(native.domain().as_deref(), Some("example.com"));
        assert!(native.is_secure() && native.is_http_only());
    }

    #[test]
    fn a_cookie_is_kept_for_its_whole_domain_where_hosts_can_be_under_it() {
        let mut whole = NativeCookie::from_shared(&ExamplePage::cookie());
        assert_eq!(whole.domain().as_deref(), Some(".example.com"));
        let mut local = NativeCookie::from_shared(&Cookie::new("id", "1", "127.0.0.1"));
        assert_eq!(local.domain().as_deref(), Some("127.0.0.1"));
    }
}
