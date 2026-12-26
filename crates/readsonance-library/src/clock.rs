//! A hybrid logical clock: 48 bits of milliseconds and a counter of 15 bits, in one number.
//!
//! It follows the time of the device, but it never goes back, and it is always later than every
//! change that the device has seen. One bit stays free, because SQLite stores signed numbers.

use serde::{Deserialize, Serialize};

const COUNTER_BITS: u32 = 15;
const MAX_MILLISECONDS: u64 = (1 << 48) - 1;

/// The moment of a change. Later changes compare as greater.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(try_from = "u64", into = "u64")]
pub struct Clock(u64);

impl Clock {
    /// The next clock of a device that knows `last` and whose time is `now`, in milliseconds since
    /// 1970.
    #[must_use]
    pub fn after(last: Self, now: u64) -> Self {
        let time = Self(now.min(MAX_MILLISECONDS) << COUNTER_BITS);
        time.max(Self(last.0 + 1))
    }

    /// Milliseconds since 1970.
    pub fn milliseconds(self) -> u64 {
        self.0 >> COUNTER_BITS
    }

    pub(crate) fn to_sql(self) -> i64 {
        self.0.cast_signed()
    }

    pub(crate) fn from_sql(value: i64) -> Self {
        Self(value.cast_unsigned() & (i64::MAX.cast_unsigned()))
    }
}

/// The number is larger than a clock can be.
#[derive(Debug, thiserror::Error)]
#[error("the clock is out of range")]
pub struct ClockRange;

impl TryFrom<u64> for Clock {
    type Error = ClockRange;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        // The last value has no next one, so it is not a valid clock.
        if value < i64::MAX.cast_unsigned() {
            Ok(Self(value))
        } else {
            Err(ClockRange)
        }
    }
}

impl From<Clock> for u64 {
    fn from(clock: Clock) -> Self {
        clock.0
    }
}

/// Says what time it is.
pub trait TimeSource: Send + Sync + 'static {
    /// Milliseconds since 1970.
    fn now(&self) -> u64;
}

/// The time of the device.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemTime;

impl TimeSource for SystemTime {
    fn now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| {
                u64::try_from(time.as_millis()).unwrap_or(MAX_MILLISECONDS)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_goes_back() {
        let first = Clock::after(Clock::default(), 5_000);
        let same_time = Clock::after(first, 5_000);
        let earlier_time = Clock::after(same_time, 1_000);
        assert!(first < same_time && same_time < earlier_time);
        assert_eq!(first.milliseconds(), 5_000);
        assert_eq!(Clock::after(earlier_time, 6_000).milliseconds(), 6_000);
    }

    #[test]
    fn refuses_a_clock_without_a_next_one() {
        assert!(Clock::try_from(i64::MAX.cast_unsigned()).is_err());
        assert!(Clock::try_from(u64::MAX).is_err());
        assert!(Clock::try_from(i64::MAX.cast_unsigned() - 1).is_ok());
    }
}
