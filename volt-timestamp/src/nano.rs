use super::{Micro, Milli, Seconds};
use chrono::Utc;
use serde::{Deserialize, Serialize};

/// A count of nanoseconds since the Unix epoch, serialised as the plain integer.
///
/// Converting from a finer unit truncates toward zero; converting from a coarser unit
/// saturates at the `i64` bounds instead of overflowing.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Nano(pub i64);

impl Nano {
    /// Whether the timestamp is zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Returns the current time, or zero when it falls outside the range `i64`
    /// nanoseconds can hold.
    #[must_use]
    pub fn now() -> Self {
        Self(Utc::now().timestamp_nanos_opt().unwrap_or_default())
    }
}

impl From<Micro> for Nano {
    fn from(value: Micro) -> Self {
        Self(value.0.saturating_mul(1_000))
    }
}

impl From<Milli> for Nano {
    fn from(value: Milli) -> Self {
        Self(value.0.saturating_mul(1_000_000))
    }
}

impl From<Seconds> for Nano {
    fn from(value: Seconds) -> Self {
        Self(value.0.saturating_mul(1_000_000_000))
    }
}
