use std::fmt::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

type Handler = dyn Fn(usize, &str) -> Reply + Send + Sync;

pub struct Reply {
    status: u16,
    headers: String,
    body: String,
    delay: Duration,
}

impl Reply {
    pub fn status(status: u16) -> Self {
        Self {
            status,
            headers: String::new(),
            body: String::new(),
            delay: Duration::ZERO,
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        let _ = write!(self.headers, "{name}: {value}\r\n");
        self
    }

    pub fn body(mut self, body: &str) -> Self {
        self.body = body.to_owned();
        self
    }

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    fn render(&self) -> String {
        format!(
            "HTTP/1.1 {} X\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.status,
            self.headers,
            self.body.len(),
            self.body
        )
    }
}

/// A server that answers through a handler and keeps every request it reads.
pub struct MockServer {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MockServer {
    /// Starts a server whose `handler` gets the number of each request, from 1, and its text.
    pub async fn start<F>(handler: F) -> Self
    where
        F: Fn(usize, &str) -> Reply + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::default();
        tokio::spawn(Self::serve(
            listener,
            Arc::new(handler),
            Arc::clone(&requests),
        ));
        Self { url, requests }
    }

    /// Starts a server that redirects the first request to `location` and answers the others.
    pub async fn redirecting(status: u16, location: &str) -> Self {
        let location = location.to_owned();
        Self::start(move |hit, _| match hit {
            1 => Reply::status(status).header("Location", &location),
            _ => Reply::status(200).body("landed"),
        })
        .await
    }

    /// Starts a server that accepts connections and never reads or answers.
    pub async fn silent() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(Self::hold(listener));
        Self {
            url,
            requests: Arc::default(),
        }
    }

    async fn hold(listener: TcpListener) {
        let mut open = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            open.push(stream);
        }
    }

    async fn serve(
        listener: TcpListener,
        handler: Arc<Handler>,
        requests: Arc<Mutex<Vec<String>>>,
    ) {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(Self::answer(stream, handler.clone(), requests.clone()));
        }
    }

    async fn answer(
        mut stream: TcpStream,
        handler: Arc<Handler>,
        requests: Arc<Mutex<Vec<String>>>,
    ) {
        let mut buffer = vec![0u8; 8192];
        let read = stream.read(&mut buffer).await.unwrap_or(0);
        let request = String::from_utf8_lossy(&buffer[..read]);
        let hit = Self::record(&requests, &request);
        let reply = handler(hit, &request);
        tokio::time::sleep(reply.delay).await;
        stream.write_all(reply.render().as_bytes()).await.ok();
    }

    /// Adds `request` to `requests` and returns its number, from 1.
    fn record(requests: &Mutex<Vec<String>>, request: &str) -> usize {
        let mut requests = requests.lock().unwrap();
        requests.push(request.to_owned());
        requests.len()
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn hits(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    /// Returns the text of the request at `index`, from 0.
    pub fn request(&self, index: usize) -> String {
        self.requests.lock().unwrap()[index].clone()
    }

    /// Returns the `Authorization` value of the request at `index`, empty when it carries none.
    pub fn authorization(&self, index: usize) -> String {
        self.requests.lock().unwrap()[index]
            .lines()
            .find(|line| line.to_lowercase().starts_with("authorization:"))
            .and_then(|line| line.split_once(':'))
            .map(|(_, value)| value.trim().to_owned())
            .unwrap_or_default()
    }
}
