//! The errors that only an engine can have.

use volt_browser::Error;

/// An error of the engine's own kind, [`Error::Engine`].
pub struct EngineError;

impl EngineError {
    /// Whether `result` is such an error, with a message that starts with `text`.
    pub fn message_starts_with<T>(result: &Result<T, Error>, text: &str) -> bool {
        matches!(result, Err(Error::Engine(cause)) if cause.to_string().starts_with(text))
    }
}
