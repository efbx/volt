use super::{Micro, Milli, Nano, Seconds, Timestamp};
use serde::de::Error;
use std::fmt;
use volt_coerce::Coerce;

/// Implements what every unit shares: [`Timestamp`], display, the `i64` conversions and
/// the lenient reading.
macro_rules! impl_unit {
    ($($unit:ident),+) => {$(
        impl Timestamp for $unit {}

        impl fmt::Display for $unit {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl From<i64> for $unit {
            fn from(value: i64) -> Self {
                Self(value)
            }
        }

        impl From<$unit> for i64 {
            fn from(value: $unit) -> Self {
                value.0
            }
        }

        impl Coerce<'_> for $unit {
            fn read_i64<E: Error>(value: i64) -> Result<Option<Self>, E> {
                Ok(Some(Self(value)))
            }

            fn read_u64<E: Error>(value: u64) -> Result<Option<Self>, E> {
                Ok(i64::read_u64(value)?.map(Self))
            }

            fn read_f64<E: Error>(value: f64) -> Result<Option<Self>, E> {
                Ok(i64::read_f64(value)?.map(Self))
            }

            fn read_str<E: Error>(value: &str) -> Result<Option<Self>, E> {
                Ok(i64::read_str(value)?.map(Self))
            }
        }
    )+};
}

impl_unit!(Nano, Micro, Milli, Seconds);
