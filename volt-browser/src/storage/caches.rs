use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::{HeaderName, HeaderValue, Response, StatusCode};
use serde::{Deserialize, Serialize};

use crate::page_script::CommandName;
use crate::{Error, Page};

/// The entry of a cache that a command is about.
#[derive(Serialize)]
struct CacheEntry<'a> {
    /// The cache's name.
    cache: &'a str,
    /// The URL the response is kept for.
    url: &'a str,
}

/// A cached response as the page hands it over.
#[derive(Deserialize)]
struct CachedResponse {
    /// The HTTP status.
    status: u16,
    /// The headers, in order.
    headers: Vec<(String, String)>,
    /// The body in base64.
    body: String,
}

impl CachedResponse {
    /// Returns it as an HTTP response; headers HTTP cannot carry are left out.
    fn into_http(self) -> Result<Response<Bytes>, Error> {
        let status = StatusCode::from_u16(self.status).map_err(|_| {
            Error::Unsupported("reading a cached answer the page may not look into")
        })?;
        let body = STANDARD
            .decode(self.body)
            .map_err(|error| Error::Script(error.to_string()))?;
        let mut response = Response::new(Bytes::from(body));
        *response.status_mut() = status;
        for (name, value) in self.headers {
            if let (Ok(name), Ok(value)) =
                (HeaderName::try_from(name), HeaderValue::try_from(value))
            {
                response.headers_mut().append(name, value);
            }
        }
        Ok(response)
    }
}

/// The caches a page's site keeps through the browser's Cache Storage, where service workers
/// and pages put responses to requests. Browsers offer it on HTTPS pages and on this machine's
/// own addresses only; elsewhere its commands fail with [`Error::Script`].
#[derive(Clone, Debug)]
pub struct Caches {
    /// The page whose site the caches belong to.
    page: Page,
}

impl Caches {
    /// Returns the caches of `page`'s site.
    pub(crate) fn new(page: Page) -> Self {
        Self { page }
    }

    /// The names of the site's caches.
    pub async fn names(&self) -> Result<Vec<String>, Error> {
        self.page.run_once(CommandName::CacheNames, &()).await
    }

    /// The URLs the cache called `cache` holds responses for; none when there is no such cache.
    pub async fn urls(&self, cache: &str) -> Result<Vec<String>, Error> {
        self.page.run_once(CommandName::CachedUrls, cache).await
    }

    /// The response the cache called `cache` holds for `url`, with its status, headers and body.
    pub async fn get(&self, cache: &str, url: &str) -> Result<Option<Response<Bytes>>, Error> {
        let entry = CacheEntry { cache, url };
        let name = CommandName::CachedResponse;
        let cached: Option<CachedResponse> = self.page.run_once(name, &entry).await?;
        cached.map(CachedResponse::into_http).transpose()
    }

    /// Removes the cache called `cache`; `false` when there was none.
    pub async fn delete(&self, cache: &str) -> Result<bool, Error> {
        self.page.run_once(CommandName::DeleteCache, cache).await
    }

    /// Removes the response the cache called `cache` holds for `url`; `false` when there was none.
    pub async fn remove(&self, cache: &str, url: &str) -> Result<bool, Error> {
        let entry = CacheEntry { cache, url };
        self.page
            .run_once(CommandName::DeleteCachedResponse, &entry)
            .await
    }
}

#[cfg(test)]
mod tests {
    use http::StatusCode;
    use serde_json::json;

    use crate::Error;
    use crate::test_engine::{ScriptAnswer, TestEngine};

    #[tokio::test]
    async fn a_cached_response_comes_back_as_an_http_response() {
        let cached = json!({
            "status": 200,
            "headers": [["content-type", "text/plain"], ["bad name", "x"], ["x-two", "a"], ["x-two", "b"]],
            "body": "aGVsbG8="
        });
        let engine =
            TestEngine::with_answers([ScriptAnswer::pending(), ScriptAnswer::done_with(&cached)]);
        let response = engine
            .new_page()
            .caches()
            .get("pages", "https://example.com/a")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "text/plain");
        assert_eq!(response.headers().get_all("x-two").iter().count(), 2);
        assert_eq!(response.headers().len(), 3);
        assert_eq!(response.body().as_ref(), b"hello");
        assert_eq!(
            engine.received_commands()[0]["arg"],
            json!({"cache": "pages", "url": "https://example.com/a"})
        );
    }

    #[tokio::test]
    async fn nothing_cached_is_none_and_an_unreadable_response_fails() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with(&()),
            ScriptAnswer::done_with(&json!({"status": 0, "headers": [], "body": ""})),
            ScriptAnswer::done_with(&json!({"status": 200, "headers": [], "body": "***"})),
        ]);
        let caches = engine.new_page().caches();
        assert!(
            caches
                .get("pages", "https://example.com/a")
                .await
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            caches.get("pages", "https://example.com/b").await,
            Err(Error::Unsupported(_))
        ));
        assert!(matches!(
            caches.get("pages", "https://example.com/c").await,
            Err(Error::Script(_))
        ));
    }

    #[tokio::test]
    async fn listing_and_removing_name_the_cache_and_the_url() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with(&["pages", "images"]),
            ScriptAnswer::done_with(&["https://example.com/a"]),
            ScriptAnswer::done_with(&true),
            ScriptAnswer::done_with(&false),
        ]);
        let caches = engine.new_page().caches();
        assert_eq!(caches.names().await.unwrap(), ["pages", "images"]);
        assert_eq!(
            caches.urls("pages").await.unwrap(),
            ["https://example.com/a"]
        );
        assert!(
            caches
                .remove("pages", "https://example.com/a")
                .await
                .unwrap()
        );
        assert!(!caches.delete("gone").await.unwrap());
        assert_eq!(
            engine.received_command_names(),
            [
                "cache_names",
                "cached_urls",
                "delete_cached_response",
                "delete_cache"
            ]
        );
        assert_eq!(engine.received_commands()[3]["arg"], "gone");
    }
}
