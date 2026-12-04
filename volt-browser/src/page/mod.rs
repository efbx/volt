mod command_run;
mod cookies;
mod navigation;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::runtime::Handle;

use crate::page_script::{CallerScript, Command, CommandName, Step};
use crate::{By, Element, Engine, Error, Settings};
pub(crate) use command_run::Attempts;
pub use navigation::{Load, Match};

/// One page of a browser, the same whichever engine drives it. Clones drive the same page.
#[derive(Clone, Debug)]
pub struct Page {
    /// What the clones share.
    inner: Arc<Inner>,
}

/// What the clones of a page share.
#[derive(Debug)]
struct Inner {
    /// The engine's side of the page.
    engine: Arc<dyn Engine>,
    /// The settings of the session.
    settings: Arc<Settings>,
    /// The runtime whose timers waiting commands use, so that a page works from any executor
    /// while that runtime runs.
    runtime: Handle,
    /// The number of the next command.
    next_command_number: AtomicU64,
}

impl Page {
    /// Returns the page `engine` drives, whose commands follow `settings` and wait on
    /// `runtime`'s timers.
    pub(crate) fn new(engine: Arc<dyn Engine>, settings: Arc<Settings>, runtime: Handle) -> Self {
        Self {
            inner: Arc::new(Inner {
                engine,
                settings,
                runtime,
                next_command_number: AtomicU64::new(0),
            }),
        }
    }

    /// Describes the elements `by` finds in the page. Nothing is looked up until a command runs.
    #[must_use]
    pub fn find(&self, by: By) -> Element {
        Element::new(self.clone(), Step::Find(by))
    }

    /// Describes the element that has the keyboard focus.
    #[must_use]
    pub fn focused(&self) -> Element {
        Element::new(self.clone(), Step::Focused)
    }

    /// Evaluates the JavaScript `expression` in the page and reads its value as `T`, waiting
    /// for a promise. A script that throws fails with [`Error::Script`], and so does one that
    /// does not parse on Chrome; on the web view that one gives no answer, [`Error::Detached`].
    pub async fn evaluate<T: DeserializeOwned>(&self, expression: &str) -> Result<T, Error> {
        let command = Command {
            caller_script: CallerScript::Expression(expression),
            ..Command::new(CommandName::Evaluate, &())
        };
        self.run_command(command, None, Attempts::Once).await
    }

    /// Calls the JavaScript `function` with `arg` and reads what it returns as `T`, waiting for
    /// a promise. The argument reaches the page as JSON, never as script text. A function that
    /// throws or does not parse fails as [`evaluate`](Self::evaluate) says.
    pub async fn call<T, A>(&self, function: &str, arg: &A) -> Result<T, Error>
    where
        T: DeserializeOwned,
        A: Serialize + ?Sized,
    {
        let command = Command {
            caller_script: CallerScript::Function(function),
            ..Command::new(CommandName::Call, arg)
        };
        self.run_command(command, None, Attempts::Once).await
    }

    /// Waits until the JavaScript function `predicate`, called with `arg`, returns something
    /// true. It has to answer at once: a promise counts as true.
    pub async fn wait_until<A: Serialize + ?Sized>(
        &self,
        predicate: &str,
        arg: &A,
    ) -> Result<(), Error> {
        let command = Command {
            caller_script: CallerScript::Function(predicate),
            ..Command::new(CommandName::WaitUntil, arg)
        };
        self.run_command(command, None, Attempts::UntilReady).await
    }

    /// The user agent the page reports.
    pub async fn user_agent(&self) -> Result<String, Error> {
        self.run_once(CommandName::UserAgent, &()).await
    }

    /// Shows the page's window in front. Chrome cannot show a browser launched hidden, and fails
    /// with [`Error::Unsupported`].
    pub async fn show(&self) -> Result<(), Error> {
        self.engine().set_visible(true).await
    }

    /// Hides the page's window. Chrome cannot hide a browser launched shown, and fails with
    /// [`Error::Unsupported`].
    pub async fn hide(&self) -> Result<(), Error> {
        self.engine().set_visible(false).await
    }

    /// Closes the page; commands through its other clones then fail with [`Error::Closed`].
    pub async fn close(self) -> Result<(), Error> {
        self.engine().close().await
    }

    /// The settings of the session.
    pub(crate) fn settings(&self) -> &Settings {
        &self.inner.settings
    }

    /// The engine's side of the page.
    pub(crate) fn engine(&self) -> &dyn Engine {
        self.inner.engine.as_ref()
    }
}
