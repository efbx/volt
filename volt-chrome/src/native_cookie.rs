use std::time::{Duration, SystemTime};

use chromiumoxide::cdp::browser_protocol::network::{
    self, CookieParam, CookieSameSite, TimeSinceEpoch,
};
use volt_browser::{Cookie, SameSite};

/// Chrome's cookies, turned into the shared kind of [`volt_browser`] and back.
pub(super) struct NativeCookie;

impl NativeCookie {
    /// Returns Chrome's `cookie` as the shared kind: without the leading dot of a domain cookie,
    /// and with no end for a session cookie.
    pub(super) fn to_shared(cookie: network::Cookie) -> Cookie {
        let mut domain = cookie.domain;
        if domain.starts_with('.') {
            domain.remove(0);
        }
        let expires = if cookie.session {
            None
        } else {
            Duration::try_from_secs_f64(cookie.expires)
                .ok()
                .and_then(|since| SystemTime::UNIX_EPOCH.checked_add(since))
        };
        Cookie {
            name: cookie.name,
            value: cookie.value,
            domain,
            path: cookie.path,
            secure: cookie.secure,
            http_only: cookie.http_only,
            same_site: cookie.same_site.map(|same_site| match same_site {
                CookieSameSite::Strict => SameSite::Strict,
                CookieSameSite::Lax => SameSite::Lax,
                CookieSameSite::None => SameSite::None,
            }),
            expires,
        }
    }

    /// Returns the shared `cookie` as Chrome takes one to store: under its domain with a leading
    /// dot where hosts can be under it, which is how Chrome keeps a cookie that counts for those
    /// too.
    pub(super) fn from_shared(cookie: &Cookie) -> CookieParam {
        let mut native = CookieParam::new(cookie.name.as_str(), cookie.value.as_str());
        native.domain = Some(if cookie.spans_hosts() {
            format!(".{}", cookie.domain)
        } else {
            cookie.domain.clone()
        });
        if !cookie.path.is_empty() {
            native.path = Some(cookie.path.clone());
        }
        native.secure = Some(cookie.secure);
        native.http_only = Some(cookie.http_only);
        native.same_site = cookie.same_site.map(|same_site| match same_site {
            SameSite::Strict => CookieSameSite::Strict,
            SameSite::Lax => CookieSameSite::Lax,
            SameSite::None => CookieSameSite::None,
        });
        native.expires = cookie
            .expires
            .and_then(|expires| expires.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|since| TimeSinceEpoch::new(since.as_secs_f64()));
        native
    }

    /// The two ways Chrome may keep the domain of the shared `cookie`, which it deletes by only
    /// as it keeps it: plain for a cookie of that host alone, with a leading dot for one of the
    /// whole domain.
    pub(super) fn stored_domains(cookie: &Cookie) -> [String; 2] {
        [cookie.domain.clone(), format!(".{}", cookie.domain)]
    }

    /// The path Chrome keeps the shared `cookie` under: its own, or `/` where it names none.
    pub(super) fn stored_path(cookie: &Cookie) -> &str {
        if cookie.path.is_empty() {
            "/"
        } else {
            cookie.path.as_str()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use chromiumoxide::cdp::browser_protocol::network::{self, CookieSameSite};
    use serde_json::json;
    use volt_browser::{Cookie, SameSite};

    use super::NativeCookie;

    /// A cookie as Chrome reports it.
    struct ReportedCookie;

    impl ReportedCookie {
        /// Returns the cookie `token=abc` of `domain`, which ends at `expires` or, without one, is
        /// a session cookie.
        fn token_cookie(domain: &str, expires: Option<f64>) -> network::Cookie {
            serde_json::from_value(json!({
                "name": "token",
                "value": "abc",
                "domain": domain,
                "path": "/",
                "expires": expires.unwrap_or(-1.0),
                "size": 8,
                "httpOnly": true,
                "secure": true,
                "session": expires.is_none(),
                "sameSite": "Lax",
                "priority": "Medium",
                "sourceScheme": "Secure",
                "sourcePort": 443
            }))
            .unwrap()
        }
    }

    #[test]
    fn a_session_cookie_reads_without_the_leading_dot_and_without_an_end() {
        let reported = ReportedCookie::token_cookie(".example.com", None);
        let shared = NativeCookie::to_shared(reported);
        assert_eq!(shared.domain, "example.com");
        assert!(shared.http_only && shared.secure);
        assert_eq!(shared.same_site, Some(SameSite::Lax));
        assert_eq!(shared.expires, None);
    }

    #[test]
    fn a_lasting_cookie_reads_with_its_end() {
        let reported = ReportedCookie::token_cookie("example.com", Some(784_111_777.0));
        let shared = NativeCookie::to_shared(reported);
        assert_eq!(shared.domain, "example.com");
        assert_eq!(
            shared.expires,
            Some(SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_777))
        );
    }

    #[test]
    fn a_cookie_is_stored_by_its_domain_and_deleted_under_both_spellings_of_it() {
        let reported = ReportedCookie::token_cookie(".example.com", Some(784_111_777.0));
        let lasting = NativeCookie::to_shared(reported);
        let native = NativeCookie::from_shared(&lasting);
        assert_eq!(native.url, None);
        assert_eq!(native.domain.as_deref(), Some(".example.com"));
        assert_eq!(native.path.as_deref(), Some("/"));
        assert_eq!(native.same_site, Some(CookieSameSite::Lax));
        assert_eq!(*native.expires.unwrap().inner(), 784_111_777.0);
        assert_eq!(
            NativeCookie::stored_domains(&lasting),
            ["example.com", ".example.com"]
        );

        let plain = Cookie {
            path: String::new(),
            ..Cookie::new("theme", "dark", "example.com")
        };
        let native = NativeCookie::from_shared(&plain);
        assert_eq!(native.path, None);
        assert!(native.expires.is_none());
        assert_eq!(NativeCookie::stored_path(&plain), "/");
        let local = Cookie::new("theme", "dark", "127.0.0.1");
        let native = NativeCookie::from_shared(&local);
        assert_eq!(native.domain.as_deref(), Some("127.0.0.1"));
    }
}
