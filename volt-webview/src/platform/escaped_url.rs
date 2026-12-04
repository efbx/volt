use std::borrow::Cow;
use std::fmt::{self, Display, Formatter, Write as _};
use std::mem;

/// A URL that `NSURL` takes as it is. `NSURL` rewrites a URL that has a character RFC 3986 does
/// not allow, as `|` or `{`, which the `url` crate leaves as they are: it percent-encodes that
/// character and, on macOS 15 and 26, the `%` of every escape the URL came with, so that `%20`
/// reaches the server as `%2520`. A URL without such a character it leaves alone.
pub(crate) struct EscapedUrl;

impl EscapedUrl {
    /// The characters besides letters, digits, `%` and `#` that RFC 3986 allows in a path, a
    /// query and a fragment.
    const ALLOWED_MARKS: &[u8] = b"-._~!$&'()*+,;=:@/?";

    /// Returns `url`, as the `url` crate writes one, with every character after its host
    /// percent-encoded that RFC 3986 does not allow there, which leaves `NSURL` nothing to
    /// rewrite. A URL that has none comes back as it is.
    pub(crate) fn escape(url: &str) -> Cow<'_, str> {
        let (head, tail) = url.split_at(Self::tail_start(url));
        if Self::bytes_with_allowed(tail.as_bytes()).all(|(_, allowed)| allowed) {
            return Cow::Borrowed(url);
        }
        Cow::Owned(format!("{head}{}", EscapedTail(tail)))
    }

    /// Returns where the part of `url` starts that gets escaped: after the host of a URL that has
    /// one, and after the scheme of one that has none.
    fn tail_start(url: &str) -> usize {
        let Some(scheme) = url.find(':') else {
            return 0;
        };
        match url[scheme + 1..].strip_prefix("//") {
            Some(authority) => {
                scheme + 3 + authority.find(['/', '?', '#']).unwrap_or(authority.len())
            }
            None => scheme + 1,
        }
    }

    /// Returns each byte of `tail`, the part of a URL after its host, with whether RFC 3986
    /// allows it where it stands: a `%` only before two hexadecimal digits, and a `#` only as
    /// the first one, which starts the fragment.
    fn bytes_with_allowed(tail: &[u8]) -> impl Iterator<Item = (u8, bool)> {
        let mut in_fragment = false;
        tail.iter().enumerate().map(move |(index, &byte)| {
            let allowed = match byte {
                b'#' => !mem::replace(&mut in_fragment, true),
                b'%' => tail
                    .get(index + 1..index + 3)
                    .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit)),
                _ => byte.is_ascii_alphanumeric() || Self::ALLOWED_MARKS.contains(&byte),
            };
            (byte, allowed)
        })
    }
}

/// The part of a URL after its host, written with every byte percent-encoded that RFC 3986 does
/// not allow where it stands.
struct EscapedTail<'a>(&'a str);

impl Display for EscapedTail<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        EscapedUrl::bytes_with_allowed(self.0.as_bytes()).try_for_each(|(byte, allowed)| {
            if allowed {
                formatter.write_char(char::from(byte))
            } else {
                write!(formatter, "%{byte:02X}")
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    #[cfg(target_os = "macos")]
    use objc2_foundation::{NSString, NSURL};

    use super::EscapedUrl;

    /// URLs as the `url` crate writes them, each with what `NSURL` is handed for it.
    const ESCAPED_URLS: [(&str, &str); 11] = [
        (
            "https://example.com/w/api.php?titles=Main%20Page|Rust",
            "https://example.com/w/api.php?titles=Main%20Page%7CRust",
        ),
        (
            "https://example.com/a%20b?q={%22a%22:1}&n=c%26d",
            "https://example.com/a%20b?q=%7B%22a%22:1%7D&n=c%26d",
        ),
        (
            "https://example.com/p?q=a^b`c\\d[e]&r=%41",
            "https://example.com/p?q=a%5Eb%60c%5Cd%5Be%5D&r=%41",
        ),
        (
            "https://example.com/p#frag{1}%20x#y",
            "https://example.com/p#frag%7B1%7D%20x%23y",
        ),
        (
            "data:text/html,<b>50%25 {x}</b>",
            "data:text/html,%3Cb%3E50%25%20%7Bx%7D%3C/b%3E",
        ),
        (
            "https://example.com/?q=100%",
            "https://example.com/?q=100%25",
        ),
        ("https://example.com/?q=%4", "https://example.com/?q=%254"),
        ("https://example.com/?q=%zz", "https://example.com/?q=%25zz"),
        ("https://[::1]:8080/a|b", "https://[::1]:8080/a%7Cb"),
        ("volt:{opaque}", "volt:%7Bopaque%7D"),
        ("https://example.com/\u{e9}", "https://example.com/%C3%A9"),
    ];

    /// URLs that have nothing for `NSURL` to rewrite.
    const UNCHANGED_URLS: [&str; 6] = [
        "https://example.com/a%20b?q=c%26d#e",
        "https://user:p%40ss@example.com:8080/",
        "https://[::1]:8080/",
        "data:text/html,%3Cb%3Ex%3C/b%3E",
        "about:blank",
        "https://example.com",
    ];

    #[test]
    fn a_url_with_nothing_to_rewrite_comes_back_as_it_is() {
        for url in UNCHANGED_URLS {
            assert!(
                matches!(EscapedUrl::escape(url), Cow::Borrowed(same) if same == url),
                "{url}"
            );
        }
    }

    #[test]
    fn what_nsurl_would_rewrite_is_escaped_and_the_escapes_stay() {
        for (url, escaped) in ESCAPED_URLS {
            assert_eq!(EscapedUrl::escape(url), escaped, "{url}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn nsurl_takes_an_escaped_url_as_it_is() {
        let escaped = ESCAPED_URLS.iter().map(|(_, escaped)| *escaped);
        for url in escaped.chain(UNCHANGED_URLS) {
            let taken = NSURL::URLWithString(&NSString::from_str(url))
                .and_then(|taken| taken.absoluteString())
                .map(|taken| taken.to_string());
            assert_eq!(taken.as_deref(), Some(url));
        }
    }
}
