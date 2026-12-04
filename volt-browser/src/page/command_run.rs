use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::time::{self, Instant, Sleep};

use super::Page;
use crate::page_script::{Answer, Command, CommandName, ElementPath, WaitReason};
use crate::{Error, Rect};

/// The pause between the two looks that show an element holds still.
const HOLD_STILL_PAUSE: Duration = Duration::from_millis(20);

impl Page {
    /// Runs the page command `name` once and reads its answer.
    pub(crate) async fn run_once<T, A>(&self, name: CommandName, arg: &A) -> Result<T, Error>
    where
        T: DeserializeOwned,
        A: Serialize + ?Sized,
    {
        self.run_command(Command::new(name, arg), None, Attempts::Once)
            .await
    }

    /// Runs the page command `name` again and again until the page is ready for it.
    pub(super) async fn run_until_ready<A: Serialize + ?Sized>(
        &self,
        name: CommandName,
        arg: &A,
    ) -> Result<(), Error> {
        self.run_command(Command::new(name, arg), None, Attempts::UntilReady)
            .await
    }

    /// Runs `command` in the page and reads its answer as `T`. With [`Attempts::UntilReady`] it
    /// is tried again every [`Settings::poll`](crate::Settings::poll) while the page is not ready
    /// or a navigation cuts it off. It ends at `timeout`, or at the session's where there is none.
    /// A promise the command leaves pending is awaited either way.
    pub(crate) async fn run_command<T, A>(
        &self,
        mut command: Command<'_, A>,
        timeout: Option<Duration>,
        attempts: Attempts,
    ) -> Result<T, Error>
    where
        T: DeserializeOwned,
        A: Serialize + ?Sized,
    {
        let timeout = timeout.unwrap_or_else(|| self.settings().timeout);
        let deadline = Instant::now() + timeout;
        let next_number = &self.inner.next_command_number;
        command.number = next_number.fetch_add(1, Ordering::Relaxed);
        let mut script = command.script()?;
        loop {
            let reason = match self.attempt(&script, command.path).await? {
                AttemptOutcome::Value(value) => return Ok(value),
                AttemptOutcome::PromisePending => {
                    return self.await_promise(command.number, deadline, timeout).await;
                }
                AttemptOutcome::Retry(reason) => reason,
            };
            let mut pause = self.settings().poll;
            if let Some(rect) = reason.moving_rect() {
                pause = pause.min(HOLD_STILL_PAUSE);
                command.previous_rect = Some(rect);
                script = command.script()?;
            }
            if attempts == Attempts::Once || Instant::now() >= deadline {
                return Err(reason.into_error(command.path, timeout));
            }
            self.sleep(pause).await;
        }
    }

    /// Waits for the promise kept under `number` to settle and reads its value as `T`.
    async fn await_promise<T: DeserializeOwned>(
        &self,
        number: u64,
        deadline: Instant,
        timeout: Duration,
    ) -> Result<T, Error> {
        let command = Command {
            number,
            ..Command::new(CommandName::TakePromiseAnswer, &())
        };
        let script = command.script()?;
        loop {
            if let AttemptOutcome::Value(value) = self.attempt(&script, None).await? {
                return Ok(value);
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout(timeout));
            }
            self.sleep(self.settings().poll).await;
        }
    }

    /// Evaluates `script`, a command for the element `path` leads to, in the page once. `Err`
    /// means that trying again cannot help.
    async fn attempt<T: DeserializeOwned>(
        &self,
        script: &str,
        path: Option<&ElementPath>,
    ) -> Result<AttemptOutcome<T>, Error> {
        let answer = self.engine().evaluate(script).await.and_then(Answer::read);
        let retry_reason = match answer {
            Ok(Some(Answer::Done { json })) => {
                return Answer::parse_value(json.as_deref()).map(AttemptOutcome::Value);
            }
            Ok(Some(Answer::Failed {
                kind,
                message,
                count,
            })) => return Err(kind.to_error(path, message, count)),
            Ok(Some(Answer::Pending)) => return Ok(AttemptOutcome::PromisePending),
            Ok(Some(Answer::Wait { reason, rect })) => RetryReason::NotReady(reason, rect),
            Ok(None) => RetryReason::NoAnswer,
            Err(error) if error.is_final() => return Err(error),
            Err(error) => RetryReason::EngineFailed(error),
        };
        Ok(AttemptOutcome::Retry(retry_reason))
    }

    /// Returns a sleep of `duration` on the session's runtime, whichever executor polls it.
    fn sleep(&self, duration: Duration) -> Sleep {
        let _entered = self.inner.runtime.enter();
        time::sleep(duration)
    }
}

/// How often the page is asked to carry out a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attempts {
    /// Once, whether it is ready for the command or not.
    Once,
    /// Again and again, until it is ready for the command or the timeout passes.
    UntilReady,
}

/// What one attempt at a command led to.
enum AttemptOutcome<T> {
    /// The command is done and gave this value.
    Value(T),
    /// The command left a promise that has not settled yet.
    PromisePending,
    /// The attempt failed, and another one may succeed.
    Retry(RetryReason),
}

/// Why an attempt at a command failed that another one may succeed at.
enum RetryReason {
    /// The page said what is in the way, and the element's rect when it has to hold still.
    NotReady(WaitReason, Option<Rect>),
    /// The page gave no answer, as during a navigation.
    NoAnswer,
    /// The engine failed, as when a navigation cuts a call off.
    EngineFailed(Error),
}

impl RetryReason {
    /// The rect a moving element has to keep until the next attempt, where the page gave one.
    fn moving_rect(&self) -> Option<Rect> {
        match self {
            Self::NotReady(WaitReason::Moving, rect) => *rect,
            _ => None,
        }
    }

    /// Returns the error for a command whose last attempt failed for this reason.
    fn into_error(self, path: Option<&ElementPath>, timeout: Duration) -> Error {
        match self {
            Self::NotReady(WaitReason::Unmet, _) => Error::Timeout(timeout),
            Self::NotReady(reason, _) => match reason.blocker() {
                Some(blocker) => Error::NotActionable(ElementPath::describe(path), blocker),
                None => Error::NotFound(ElementPath::describe(path)),
            },
            Self::NoAnswer if path.is_some() => Error::NotFound(ElementPath::describe(path)),
            Self::NoAnswer => Error::Detached,
            Self::EngineFailed(error) => error,
        }
    }
}
