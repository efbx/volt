use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{Deserializer, Value, json};
use tokio::runtime::Handle;
use url::Url;

use crate::page_script::PAGE_SCRIPT;
use crate::{Cookie, Engine, Error, Page, Settings};

/// What the engine gives back for one script.
type EvaluateResult = Result<Value, Error>;

/// The engine unit tests drive pages through. It runs no browser: it answers scripts from a
/// list, keeps a plain cookie store, and remembers everything it was asked.
pub(crate) struct TestEngine {
    /// The results still to give, in order.
    results_left: Mutex<VecDeque<EvaluateResult>>,
    /// Makes the result once the list is used up. Without it the engine gives null.
    fallback: Option<Box<dyn Fn() -> EvaluateResult + Send + Sync>>,
    /// Every script received.
    scripts: Mutex<Vec<String>>,
    /// Every URL loaded.
    loaded_urls: Mutex<Vec<String>>,
    /// The cookie store.
    cookies: Mutex<Vec<Cookie>>,
    /// Whether the window is shown.
    visible: AtomicBool,
    /// Whether the page was closed.
    closed: AtomicBool,
}

impl TestEngine {
    /// The timeout the engine's pages give their commands.
    pub(crate) const TIMEOUT: Duration = Duration::from_secs(1);

    /// Returns an engine that gives `answers` in order, then none.
    pub(crate) fn with_answers(answers: impl IntoIterator<Item = Value>) -> Arc<Self> {
        Self::with_results(answers.into_iter().map(Ok))
    }

    /// Returns an engine that gives `answer` every time.
    pub(crate) fn always_answering(answer: Value) -> Arc<Self> {
        Self::build(VecDeque::new(), Some(Box::new(move || Ok(answer.clone()))))
    }

    /// Returns an engine that gives `results` in order, errors among them, then no answer.
    pub(crate) fn with_results(results: impl IntoIterator<Item = EvaluateResult>) -> Arc<Self> {
        Self::build(results.into_iter().collect(), None)
    }

    /// Returns an engine that fails every time with the error `failure` makes.
    pub(crate) fn always_failing(failure: impl Fn() -> Error + Send + Sync + 'static) -> Arc<Self> {
        Self::build(VecDeque::new(), Some(Box::new(move || Err(failure()))))
    }

    /// Returns the error of an engine that fails with `message`.
    pub(crate) fn engine_error(message: &'static str) -> Error {
        Error::Engine(Box::new(io::Error::other(message)))
    }

    /// Returns a new page on this engine with a short timeout and a quick poll; it has to be made
    /// inside a Tokio runtime.
    pub(crate) fn new_page(self: &Arc<Self>) -> Page {
        let settings = Settings {
            timeout: Self::TIMEOUT,
            poll: Duration::from_millis(5),
            ..Settings::default()
        };
        let engine: Arc<dyn Engine> = Arc::<Self>::clone(self);
        Page::new(engine, Arc::new(settings), Handle::current())
    }

    /// The commands inside the scripts received, in order.
    pub(crate) fn received_commands(&self) -> Vec<Value> {
        Self::lock(&self.scripts)
            .iter()
            .map(|script| SentScript::parse(script).command)
            .collect()
    }

    /// The names of the commands inside the scripts received, in order.
    pub(crate) fn received_command_names(&self) -> Vec<Value> {
        self.received_commands()
            .into_iter()
            .map(|mut command| command["name"].take())
            .collect()
    }

    /// The caller's script and the closing bracket in the script received `index`th.
    pub(crate) fn text_after_command(&self, index: usize) -> String {
        SentScript::parse(&Self::lock(&self.scripts)[index])
            .text_after_command
            .to_owned()
    }

    /// The URLs loaded, in order.
    pub(crate) fn loaded_urls(&self) -> Vec<String> {
        Self::lock(&self.loaded_urls).clone()
    }

    /// Puts `cookie` into the cookie store before the test starts.
    pub(crate) fn preload_cookie(&self, cookie: Cookie) {
        Self::lock(&self.cookies).push(cookie);
    }

    /// The cookies in the cookie store.
    pub(crate) fn stored_cookies(&self) -> Vec<Cookie> {
        Self::lock(&self.cookies).clone()
    }

    /// Whether the window is shown.
    pub(crate) fn is_visible(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }

    /// Whether the page was closed.
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    /// Returns an engine that gives `results`, then what `fallback` makes.
    fn build(
        results: VecDeque<EvaluateResult>,
        fallback: Option<Box<dyn Fn() -> EvaluateResult + Send + Sync>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            results_left: Mutex::new(results),
            fallback,
            scripts: Mutex::new(Vec::new()),
            loaded_urls: Mutex::new(Vec::new()),
            cookies: Mutex::new(Vec::new()),
            visible: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        })
    }

    /// Locks `mutex`, whatever a panicking test left it as.
    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `one` and `other` name the same cookie of the cookie store.
    fn is_same_cookie(one: &Cookie, other: &Cookie) -> bool {
        one.name == other.name && one.domain == other.domain && one.path == other.path
    }
}

impl fmt::Debug for TestEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestEngine").finish_non_exhaustive()
    }
}

#[async_trait]
impl Engine for TestEngine {
    async fn goto(&self, url: &Url) -> Result<(), Error> {
        Self::lock(&self.loaded_urls).push(url.as_str().to_owned());
        Ok(())
    }

    async fn evaluate(&self, script: &str) -> Result<Value, Error> {
        Self::lock(&self.scripts).push(script.to_owned());
        let next_result = Self::lock(&self.results_left).pop_front();
        match (next_result, &self.fallback) {
            (Some(result), _) => result,
            (None, Some(fallback)) => fallback(),
            (None, None) => Ok(Value::Null),
        }
    }

    async fn cookies(&self, url: &Url) -> Result<Vec<Cookie>, Error> {
        let cookies = Self::lock(&self.cookies);
        Ok(cookies
            .iter()
            .filter(|cookie| cookie.applies_to(url))
            .cloned()
            .collect())
    }

    async fn set_cookie(&self, cookie: &Cookie) -> Result<(), Error> {
        let mut cookies = Self::lock(&self.cookies);
        cookies.retain(|stored| !Self::is_same_cookie(stored, cookie));
        cookies.push(cookie.clone());
        Ok(())
    }

    async fn delete_cookie(&self, cookie: &Cookie) -> Result<(), Error> {
        Self::lock(&self.cookies).retain(|stored| !Self::is_same_cookie(stored, cookie));
        Ok(())
    }

    async fn set_visible(&self, visible: bool) -> Result<(), Error> {
        self.visible.store(visible, Ordering::Relaxed);
        Ok(())
    }

    async fn close(&self) -> Result<(), Error> {
        self.closed.store(true, Ordering::Relaxed);
        Ok(())
    }
}

/// The page script's answers, as an engine gives them back.
pub(crate) struct ScriptAnswer;

impl ScriptAnswer {
    /// The command is done and gives `value`.
    pub(crate) fn done_with(value: &(impl Serialize + ?Sized)) -> Value {
        json!({"status": "done", "json": serde_json::to_string(value).unwrap()})
    }

    /// The command is done and gives nothing.
    pub(crate) fn done() -> Value {
        json!({"status": "done", "json": null})
    }

    /// The command has to wait, and why.
    pub(crate) fn wait(reason: &str) -> Value {
        json!({"status": "wait", "reason": reason, "rect": null})
    }

    /// A promise has not settled yet.
    pub(crate) fn pending() -> Value {
        json!({"status": "pending"})
    }

    /// The command failed: how, in which words, and how many elements matched.
    pub(crate) fn failed(kind: &str, message: &str, count: usize) -> Value {
        json!({"status": "failed", "kind": kind, "message": message, "count": count})
    }
}

/// A script sent to the page, taken apart again.
pub(crate) struct SentScript<'a> {
    /// The command, as the page script reads it.
    pub(crate) command: Value,
    /// The text after the command: the caller's script and the closing bracket.
    pub(crate) text_after_command: &'a str,
}

impl<'a> SentScript<'a> {
    /// Takes `script` apart.
    pub(crate) fn parse(script: &'a str) -> Self {
        let call = script
            .strip_prefix(PAGE_SCRIPT)
            .unwrap()
            .strip_prefix('(')
            .unwrap();
        let mut values = Deserializer::from_str(call).into_iter();
        let command = values.next().unwrap().unwrap();
        Self {
            command,
            text_after_command: &call[values.byte_offset()..],
        }
    }
}
