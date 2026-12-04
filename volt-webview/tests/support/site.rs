//! Web sites on this machine.

use std::borrow::Cow;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

/// A web site on a free port, which answers until the program ends.
pub struct Site {
    /// Where the site listens.
    address: SocketAddr,
}

impl Site {
    /// The host name of the sites.
    const HOST: &str = "127.0.0.1";
    /// The page that takes [`Site::SLOW_PAGE_DELAY`] to arrive.
    pub const SLOW_PATH: &str = "/slow";
    /// The page that asks for a password.
    pub const LOCKED_PATH: &str = "/locked";
    /// A page that asks for no password.
    pub const UNLOCKED_PATH: &str = "/unlocked";
    /// The page that sets the cookie `token=abc`, hidden from scripts.
    pub const COOKIE_PATH: &str = "/cookie";
    /// The page that sets the cookie `one_host` for its host alone and the cookie `whole_domain`
    /// for the whole domain `app.localhost`.
    pub const DOMAIN_COOKIES_PATH: &str = "/domain-cookies";
    /// The page with a link called `blank` that asks for a new window.
    pub const LINK_PATH: &str = "/link";
    /// The page with the paragraphs `top` and `low` to go to.
    pub const ANCHORS_PATH: &str = "/anchors";
    /// The page with a file field called `file` and a colour field called `colour`, which counts
    /// in `cancelled` how often the file field was told that a choice was cancelled.
    pub const PICKERS_PATH: &str = "/pickers";
    /// The page that fills its window, has a text box called `box`, and counts in `clicks` and
    /// `keys` the presses of the mouse and of the keyboard it gets.
    pub const INPUT_COUNTER_PATH: &str = "/input-counter";
    /// The page that asks the person to stay before it is left.
    pub const ASKS_BEFORE_LEAVING_PATH: &str = "/asks-before-leaving";
    /// How long the slow page takes to arrive.
    const SLOW_PAGE_DELAY: Duration = Duration::from_millis(400);

    /// Starts the site of the tests. Every path is a page titled by that path. The pages that have
    /// more than their title have a constant each.
    pub fn start() -> Self {
        Self::start_with_answers(Self::answer_by_path)
    }

    /// Starts a site that answers each request with what `answer` gives for its request line and
    /// headers.
    pub fn start_with_answers(answer: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind((Self::HOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || Self::accept_connections(&listener, &answer));
        Self { address }
    }

    /// Returns the URL of `path` on the site.
    pub fn url(&self, path: &str) -> String {
        self.url_on(Self::HOST, path)
    }

    /// Returns the URL of `path` on the site under the name `host`, one of this machine's.
    pub fn url_on(&self, host: &str, path: &str) -> String {
        format!("http://{host}:{}{path}", self.address.port())
    }

    /// Returns a response with the status `status` and the header lines `headers` that carries
    /// `body` as an HTML page.
    pub fn response(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// Answers every connection `listener` takes with what `answer` gives.
    fn accept_connections(listener: &TcpListener, answer: &(impl Fn(&str) -> String + Sync)) {
        thread::scope(|connections| {
            for stream in listener.incoming().map_while(Result::ok) {
                connections.spawn(move || Self::answer_request(stream, answer));
            }
        });
    }

    /// Reads the request `stream` brings and writes what `answer` gives for it; a connection a
    /// webview opened ahead of need brings none.
    fn answer_request(mut stream: TcpStream, answer: impl Fn(&str) -> String) {
        let mut request = String::new();
        let lines = BufReader::new(&stream).lines().map_while(Result::ok);
        for line in lines.take_while(|line| !line.is_empty()) {
            request.push_str(&line);
            request.push('\n');
        }
        if !request.is_empty() {
            let _ = stream.write_all(answer(&request).as_bytes());
        }
    }

    /// Returns the response of the tests' site to `request`.
    fn answer_by_path(request: &str) -> String {
        let path = request.split(' ').nth(1).unwrap_or("/");
        if path == Self::SLOW_PATH {
            thread::sleep(Self::SLOW_PAGE_DELAY);
        }
        let (status, headers) = Self::status_and_headers(path);
        Self::response(status, headers, &Self::page(path))
    }

    /// Returns the status and the header lines the tests' site answers with at `path`.
    fn status_and_headers(path: &str) -> (&'static str, &'static str) {
        match path {
            Self::LOCKED_PATH => (
                "401 Unauthorized",
                "WWW-Authenticate: Basic realm=\"volt\"\r\n",
            ),
            Self::COOKIE_PATH => ("200 OK", "Set-Cookie: token=abc; HttpOnly; Path=/\r\n"),
            Self::DOMAIN_COOKIES_PATH => (
                "200 OK",
                "Set-Cookie: one_host=1; Path=/\r\nSet-Cookie: whole_domain=2; Domain=app.localhost; Path=/\r\n",
            ),
            _ => ("200 OK", ""),
        }
    }

    /// Returns the page of the tests' site at `path`.
    fn page(path: &str) -> Cow<'static, str> {
        let page = match path {
            Self::LINK_PATH => "<title>link</title><a id=blank href=/plain target=_blank>blank</a>",
            Self::ANCHORS_PATH => "<title>anchors</title><p id=top>top</p><p id=low>low</p>",
            Self::PICKERS_PATH => include_str!("pages/pickers.html"),
            Self::INPUT_COUNTER_PATH => include_str!("pages/input_counter.html"),
            Self::ASKS_BEFORE_LEAVING_PATH => include_str!("pages/asks_before_leaving.html"),
            _ => {
                let title = path.trim_start_matches('/');
                return Cow::Owned(format!("<title>{title}</title>"));
            }
        };
        Cow::Borrowed(page)
    }
}

/// A web site on a free port that takes connections and never answers, until it is dropped.
pub struct SilentSite {
    /// The listener that takes the connections.
    listener: TcpListener,
}

impl SilentSite {
    /// Starts the site.
    pub fn start() -> Self {
        let listener = TcpListener::bind((Site::HOST, 0)).unwrap();
        Self { listener }
    }

    /// Returns the URL of the site.
    pub fn url(&self) -> String {
        format!("http://{}/", self.listener.local_addr().unwrap())
    }
}
