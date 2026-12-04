use super::{Milli, Nano, Seconds};
use chrono::Utc;
use serde::{Deserialize, Serialize};

/// A count of microseconds since the Unix epoch, serialised as the plain integer.
///
/// Converting from a finer unit truncates toward zero; converting from a coarser unit
/// saturates at the `i64` bounds instead of overflowing.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Micro(pub i64);

impl Micro {
    /// Whether the timestamp is zero, the value a missing or junk field reads as.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Returns the current time.
    #[must_use]
    pub fn now() -> Self {
        Self(Utc::now().timestamp_micros())
    }
}

impl From<Nano> for Micro {
    fn from(value: Nano) -> Self {
        Self(value.0 / 1_000)
    }
}

impl From<Milli> for Micro {
    fn from(value: Milli) -> Self {
        Self(value.0.saturating_mul(1_000))
    }
}

impl From<Seconds> for Micro {
    fn from(value: Seconds) -> Self {
        Self(value.0.saturating_mul(1_000_000))
    }
}
