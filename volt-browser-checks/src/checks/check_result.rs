use std::fmt::Debug;

use volt_browser::Error;

use super::Checks;

/// What a check gives: nothing, or why it did not hold.
pub(super) type CheckResult = Result<(), FailureReason>;

/// Why a check did not hold, which becomes the reason of its [`Failure`](super::Failure).
#[derive(Debug)]
pub(super) struct FailureReason(pub(super) String);

impl FailureReason {
    /// Returns the reason that `what` gave the unexpected value `got`.
    pub(super) fn unexpected<T: Debug + ?Sized>(what: &str, got: &T) -> Self {
        Self(format!("{what}: got {got:?}"))
    }
}

impl From<Error> for FailureReason {
    fn from(error: Error) -> Self {
        Self(format!("a command failed: {error}"))
    }
}

impl Checks {
    /// Fails with `what` and both values unless `got` equals `want`.
    pub(super) fn require_equal<T, U>(what: &str, got: &T, want: &U) -> CheckResult
    where
        T: PartialEq<U> + Debug + ?Sized,
        U: Debug + ?Sized,
    {
        if got == want {
            Ok(())
        } else {
            Err(FailureReason(format!(
                "{what}: got {got:?}, wanted {want:?}"
            )))
        }
    }

    /// Fails with `what` and the value `got` unless `holds`.
    pub(super) fn require<T: Debug + ?Sized>(what: &str, got: &T, holds: bool) -> CheckResult {
        if holds {
            Ok(())
        } else {
            Err(FailureReason::unexpected(what, got))
        }
    }

    /// Fails with `what` and the value `got` unless `got` is an error that `is_expected`.
    pub(super) fn require_error<T: Debug>(
        what: &str,
        got: &Result<T, Error>,
        is_expected: impl FnOnce(&Error) -> bool,
    ) -> CheckResult {
        Self::require(what, got, got.as_ref().is_err_and(is_expected))
    }
}
