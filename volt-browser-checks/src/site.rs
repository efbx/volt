use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time;

/// The headers of the cookies the storage page sets: one a script cannot read, one it can.
const STORAGE_COOKIE_HEADERS: &str = "Set-Cookie: token=abc; HttpOnly; Path=/\r\n\
    Set-Cookie: theme=dark; Path=/\r\n";
/// The headers of the cookies the domain cookies page sets: one for its host alone, one for its
/// whole domain.
const DOMAIN_COOKIE_HEADERS: &str = "Set-Cookie: one_host=1; Path=/\r\n\
    Set-Cookie: whole_domain=2; Domain=app.localhost; Path=/\r\n";

/// The small site on this machine that the checks' pages come from, served until dropped.
#[derive(Debug)]
pub(super) struct Site {
    /// Where the site listens.
    address: SocketAddr,
    /// The task that answers requests.
    server_task: JoinHandle<()>,
}

impl Site {
    /// The host name of the site, which its cookies belong to.
    pub(super) const HOST: &str = "127.0.0.1";
    /// Another name of this machine, which a browser takes for another site.
    pub(super) const OTHER_HOST: &str = "localhost";
    /// A name of this machine that a cookie can be set for as a domain.
    pub(super) const DOMAIN: &str = "app.localhost";
    /// A name of this machine under [`Site::DOMAIN`], which gets the cookies of that domain too.
    pub(super) const SUBDOMAIN: &str = "sub.app.localhost";
    /// The page with a login form, which logs the events of its fields.
    pub(super) const FORM_PATH: &str = "/form";
    /// The page a submitted form lands on, which shows its query.
    pub(super) const SUBMITTED_PATH: &str = "/submitted";
    /// The page with a list of teas, which is taller than a window.
    pub(super) const LIST_PATH: &str = "/list";
    /// The page a link of the list page leads to.
    pub(super) const NEXT_PATH: &str = "/next";
    /// The page of [`Site::NEXT_PATH`], which takes [`Site::SLOW_PAGE_DELAY`] to arrive here.
    pub(super) const SLOW_PATH: &str = "/slow";
    /// The page that enables, adds and removes elements a moment after it arrived.
    pub(super) const CHANGING_PATH: &str = "/changing";
    /// The page with a frame and an open shadow root.
    pub(super) const FRAME_AND_SHADOW_ROOT_PATH: &str = "/frame-and-shadow-root";
    /// The page inside that frame.
    const FRAME_CONTENT_PATH: &str = "/frame-content";
    /// The page with functions for the scripts of a check to call.
    pub(super) const SCRIPTS_PATH: &str = "/scripts";
    /// The page that sets cookies and fills the local and the session storage.
    pub(super) const STORAGE_PATH: &str = "/storage";
    /// The page of [`Site::NEXT_PATH`], which comes with two cookies here: one for its host alone,
    /// one for its whole domain.
    pub(super) const DOMAIN_COOKIES_PATH: &str = "/domain-cookies";
    /// How long the slow page takes to arrive.
    const SLOW_PAGE_DELAY: Duration = Duration::from_millis(300);

    /// Starts the site on a free port of this machine.
    pub(super) async fn start() -> io::Result<Self> {
        let listener = TcpListener::bind((Self::HOST, 0)).await?;
        let address = listener.local_addr()?;
        let server_task = tokio::spawn(Self::accept_connections(listener));
        Ok(Self {
            address,
            server_task,
        })
    }

    /// The URL of `path` on the site.
    pub(super) fn url(&self, path: &str) -> String {
        self.url_on(Self::HOST, path)
    }

    /// The URL of `path` on the site under the name `host`, one of this machine's.
    pub(super) fn url_on(&self, host: &str, path: &str) -> String {
        format!("http://{host}:{}{path}", self.address.port())
    }

    /// Answers every connection `listener` takes.
    async fn accept_connections(listener: TcpListener) {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(Self::answer_request(stream));
        }
    }

    /// Reads one request from `stream` and writes the page it asks for.
    async fn answer_request(mut stream: TcpStream) {
        let mut request = Vec::with_capacity(1024);
        let mut chunk = [0_u8; 1024];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(read) => request.extend_from_slice(&chunk[..read]),
            }
        }
        let path = Self::requested_path(&request);
        if path == Self::SLOW_PATH {
            time::sleep(Self::SLOW_PAGE_DELAY).await;
        }
        let response = Self::response(path);
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
    }

    /// The path `request` asks for, without its query.
    fn requested_path(request: &[u8]) -> &str {
        let line = request
            .split(|byte| *byte == b'\r')
            .next()
            .unwrap_or_default();
        let target = line.split(|byte| *byte == b' ').nth(1).unwrap_or_default();
        let path = target
            .split(|byte| *byte == b'?')
            .next()
            .unwrap_or_default();
        str::from_utf8(path).unwrap_or_default()
    }

    /// The whole HTTP answer for `path`: its page with its cookies, or nothing found.
    fn response(path: &str) -> String {
        let (status, page) = match path {
            Self::FORM_PATH => ("200 OK", include_str!("html/form.html")),
            Self::SUBMITTED_PATH => ("200 OK", include_str!("html/submitted.html")),
            Self::LIST_PATH => ("200 OK", include_str!("html/list.html")),
            Self::NEXT_PATH | Self::SLOW_PATH | Self::DOMAIN_COOKIES_PATH => {
                ("200 OK", include_str!("html/next.html"))
            }
            Self::CHANGING_PATH => ("200 OK", include_str!("html/changing.html")),
            Self::FRAME_AND_SHADOW_ROOT_PATH => {
                ("200 OK", include_str!("html/frame_and_shadow_root.html"))
            }
            Self::FRAME_CONTENT_PATH => ("200 OK", include_str!("html/frame_content.html")),
            Self::SCRIPTS_PATH => ("200 OK", include_str!("html/scripts.html")),
            Self::STORAGE_PATH => ("200 OK", include_str!("html/storage.html")),
            _ => ("404 Not Found", ""),
        };
        let cookie_headers = match path {
            Self::STORAGE_PATH => STORAGE_COOKIE_HEADERS,
            Self::DOMAIN_COOKIES_PATH => DOMAIN_COOKIE_HEADERS,
            _ => "",
        };
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n{cookie_headers}\r\n{page}",
            page.len()
        )
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.server_task.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    use super::Site;

    /// A plain HTTP client for the site.
    struct HttpClient;

    impl HttpClient {
        /// Returns the whole answer to a GET of `target`.
        async fn get(site: &Site, target: &str) -> String {
            let mut stream = TcpStream::connect(site.address).await.unwrap();
            let request = format!("GET {target} HTTP/1.1\r\nHost: {}\r\n\r\n", site.address);
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).await.unwrap();
            answer
        }
    }

    #[tokio::test]
    async fn each_path_serves_its_page_whatever_the_query() {
        let site = Site::start().await.unwrap();
        let form = HttpClient::get(&site, Site::FORM_PATH).await;
        assert!(form.starts_with("HTTP/1.1 200 OK\r\n"), "{form}");
        assert!(form.contains("<title>Form</title>"), "{form}");
        let submitted = HttpClient::get(&site, "/submitted?email=a%40b.c").await;
        assert!(
            submitted.contains("<title>Submitted</title>"),
            "{submitted}"
        );
        assert!(site.url(Site::LIST_PATH).starts_with("http://127.0.0.1:"));
    }

    #[tokio::test]
    async fn the_storage_page_sets_its_two_cookies() {
        let site = Site::start().await.unwrap();
        let storage = HttpClient::get(&site, Site::STORAGE_PATH).await;
        assert!(
            storage.contains("Set-Cookie: token=abc; HttpOnly; Path=/\r\n"),
            "{storage}"
        );
        assert!(
            storage.contains("Set-Cookie: theme=dark; Path=/\r\n"),
            "{storage}"
        );
    }

    #[tokio::test]
    async fn the_domain_cookies_page_sets_one_cookie_for_its_host_and_one_for_its_domain() {
        let site = Site::start().await.unwrap();
        let answer = HttpClient::get(&site, Site::DOMAIN_COOKIES_PATH).await;
        assert!(
            answer.contains("Set-Cookie: one_host=1; Path=/\r\n"),
            "{answer}"
        );
        assert!(
            answer.contains("Set-Cookie: whole_domain=2; Domain=app.localhost; Path=/\r\n"),
            "{answer}"
        );
        let url = site.url_on(Site::SUBDOMAIN, Site::DOMAIN_COOKIES_PATH);
        assert!(url.starts_with("http://sub.app.localhost:"), "{url}");
        assert!(url.ends_with("/domain-cookies"), "{url}");
    }

    #[tokio::test]
    async fn the_slow_page_takes_its_time() {
        let site = Site::start().await.unwrap();
        let asked = Instant::now();
        let slow = HttpClient::get(&site, Site::SLOW_PATH).await;
        let elapsed = asked.elapsed();
        assert!(elapsed >= Site::SLOW_PAGE_DELAY, "{elapsed:?}");
        assert!(slow.contains("<title>Next</title>"), "{slow}");
    }

    #[tokio::test]
    async fn an_unknown_path_is_not_found() {
        let site = Site::start().await.unwrap();
        let missing = HttpClient::get(&site, "/favicon.ico").await;
        assert!(
            missing.starts_with("HTTP/1.1 404 Not Found\r\n"),
            "{missing}"
        );
        assert!(
            missing.ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n"),
            "{missing}"
        );
    }
}
