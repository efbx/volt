use std::panic::{self, AssertUnwindSafe};

/// A panic, caught before it ends the thread or the program.
pub(crate) struct Panic;

impl Panic {
    /// Runs `work` and returns what it returns, or nothing when it panics.
    pub(crate) fn catch<T>(work: impl FnOnce() -> T) -> Option<T> {
        panic::catch_unwind(AssertUnwindSafe(work)).ok()
    }
}
