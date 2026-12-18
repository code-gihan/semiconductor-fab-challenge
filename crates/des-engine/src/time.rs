//! Simulation clock values (SharpSim `SimTime`).

use std::fmt;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Rem, Sub, SubAssign};
use std::time::Duration;

const MS_PER_SECOND: i64 = 1_000;
const MS_PER_MINUTE: i64 = 60 * MS_PER_SECOND;
const MS_PER_HOUR: i64 = 60 * MS_PER_MINUTE;
const MS_PER_DAY: i64 = 24 * MS_PER_HOUR;

/// A point on, or a span of, the simulation clock, kept as whole milliseconds.
///
/// Plain numbers convert as seconds, as in SharpSim: `SimTime::from(5)` and `SimTime::from(2.5)`
/// are five and two and a half seconds, so `sim.delay(5, ...)` waits five seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimTime(i64);

impl SimTime {
    pub const ZERO: Self = Self(0);
    /// One week: the period of [`History::report_weekly`](crate::History::report_weekly).
    pub const WEEK: Self = Self::from_days(7);

    pub const fn from_days(days: i64) -> Self {
        Self(days * MS_PER_DAY)
    }

    pub const fn from_hours(hours: i64) -> Self {
        Self(hours * MS_PER_HOUR)
    }

    pub const fn from_minutes(minutes: i64) -> Self {
        Self(minutes * MS_PER_MINUTE)
    }

    pub const fn from_seconds(seconds: i64) -> Self {
        Self(seconds * MS_PER_SECOND)
    }

    pub const fn from_milliseconds(milliseconds: i64) -> Self {
        Self(milliseconds)
    }

    /// Fractional seconds, rounded to the nearest millisecond.
    pub fn from_seconds_f64(seconds: f64) -> Self {
        Self((seconds * MS_PER_SECOND as f64).round() as i64)
    }

    pub const fn as_milliseconds(self) -> i64 {
        self.0
    }

    /// Whole days, truncated toward zero.
    pub const fn to_day(self) -> i64 {
        self.0 / MS_PER_DAY
    }

    /// Whole hours, truncated toward zero.
    pub const fn to_hours(self) -> i64 {
        self.0 / MS_PER_HOUR
    }

    /// Whole minutes, truncated toward zero.
    pub const fn to_minutes(self) -> i64 {
        self.0 / MS_PER_MINUTE
    }

    pub fn to_second(self) -> f64 {
        self.0 as f64 / MS_PER_SECOND as f64
    }

    pub fn total_days(self) -> f64 {
        self.0 as f64 / MS_PER_DAY as f64
    }

    pub fn total_hours(self) -> f64 {
        self.0 as f64 / MS_PER_HOUR as f64
    }

    pub fn total_minutes(self) -> f64 {
        self.0 as f64 / MS_PER_MINUTE as f64
    }

    pub fn total_seconds(self) -> f64 {
        self.to_second()
    }

    pub const fn abs(self) -> Self {
        Self(self.0.abs())
    }

    pub fn add_seconds(&mut self, seconds: f64) {
        *self += Self::from_seconds_f64(seconds);
    }

    pub fn add_minutes(&mut self, minutes: f64) {
        self.add_seconds(minutes * 60.0);
    }
}

impl From<i32> for SimTime {
    fn from(seconds: i32) -> Self {
        Self::from_seconds(i64::from(seconds))
    }
}

impl From<i64> for SimTime {
    fn from(seconds: i64) -> Self {
        Self::from_seconds(seconds)
    }
}

impl From<f32> for SimTime {
    fn from(seconds: f32) -> Self {
        Self::from_seconds_f64(f64::from(seconds))
    }
}

impl From<f64> for SimTime {
    fn from(seconds: f64) -> Self {
        Self::from_seconds_f64(seconds)
    }
}

impl From<Duration> for SimTime {
    /// Saturates at the largest representable time.
    fn from(duration: Duration) -> Self {
        Self(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
    }
}

impl From<SimTime> for f64 {
    /// Seconds.
    fn from(time: SimTime) -> Self {
        time.to_second()
    }
}

impl TryFrom<SimTime> for Duration {
    type Error = std::num::TryFromIntError;

    /// Fails for negative times.
    fn try_from(time: SimTime) -> Result<Self, Self::Error> {
        u64::try_from(time.0).map(Duration::from_millis)
    }
}

impl Neg for SimTime {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl Add for SimTime {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl Sub for SimTime {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl AddAssign for SimTime {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl SubAssign for SimTime {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

impl Mul<f64> for SimTime {
    type Output = Self;

    /// Scales the span, rounding to the nearest millisecond.
    fn mul(self, factor: f64) -> Self {
        Self((self.0 as f64 * factor).round() as i64)
    }
}

impl Mul<SimTime> for f64 {
    type Output = SimTime;

    fn mul(self, time: SimTime) -> SimTime {
        time * self
    }
}

impl Div<f64> for SimTime {
    type Output = Self;

    /// Divides the span, rounding to the nearest millisecond.
    fn div(self, divisor: f64) -> Self {
        Self((self.0 as f64 / divisor).round() as i64)
    }
}

impl Div for SimTime {
    type Output = f64;

    /// The ratio of two spans.
    fn div(self, rhs: Self) -> f64 {
        self.0 as f64 / rhs.0 as f64
    }
}

impl Rem for SimTime {
    type Output = Self;

    fn rem(self, rhs: Self) -> Self {
        Self(self.0 % rhs.0)
    }
}

impl fmt::Display for SimTime {
    /// Seconds, accepting the usual float options: `{:.3}`, `{:<7}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.to_second(), f)
    }
}
