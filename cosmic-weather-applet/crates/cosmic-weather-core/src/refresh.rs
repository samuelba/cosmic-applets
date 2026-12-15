//! When to fetch a forecast again.

use std::time::Duration;

use crate::{Forecast, UnixTime};

/// How often the user wants a fresh forecast, within what makes sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refresh {
    interval: UnixTime,
}

/// The wait after the first failure; it doubles with every further one.
const FIRST_RETRY: UnixTime = 2 * 60;
const LONGEST_RETRY: UnixTime = 30 * 60;
/// A source cannot ask to be left alone for longer than this.
const LONGEST_VALID: UnixTime = 3 * 3600;

impl Refresh {
    pub const MIN_MINUTES: u32 = 5;
    pub const MAX_MINUTES: u32 = 180;
    pub const DEFAULT_MINUTES: u32 = 15;

    pub fn every_minutes(minutes: u32) -> Self {
        let minutes = minutes.clamp(Self::MIN_MINUTES, Self::MAX_MINUTES);
        Self {
            interval: UnixTime::from(minutes) * 60,
        }
    }

    pub fn interval(self) -> Duration {
        Duration::from_secs(self.interval.unsigned_abs())
    }

    /// When to fetch again after this forecast came in: after the interval, and not before the
    /// source says it has something new.
    pub fn after_success(self, forecast: &Forecast) -> UnixTime {
        let fetched = forecast.fetched_at;
        let valid = forecast
            .valid_until
            .map_or(fetched, |valid| valid.min(fetched + LONGEST_VALID));
        valid.max(fetched + self.interval)
    }

    /// When to try again after `failures` fetches in a row failed, the last one at `attempted`.
    pub fn after_failure(self, attempted: UnixTime, failures: u32) -> UnixTime {
        let doublings = failures.saturating_sub(1).min(8);
        let wait = (FIRST_RETRY << doublings).min(LONGEST_RETRY);
        attempted + wait
    }
}

impl Default for Refresh {
    fn default() -> Self {
        Self::every_minutes(Self::DEFAULT_MINUTES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    fn forecast(fetched_at: UnixTime, valid_until: Option<UnixTime>) -> Forecast {
        Forecast {
            valid_until,
            ..Forecast::empty(Source::MeteoSwiss, fetched_at, "Europe/Zurich")
        }
    }

    #[test]
    fn a_fresh_forecast_is_fetched_again_after_the_interval() {
        let refresh = Refresh::every_minutes(15);
        assert_eq!(refresh.interval(), Duration::from_secs(900));
        assert_eq!(refresh.after_success(&forecast(1000, None)), 1900);
        assert_eq!(refresh.after_success(&forecast(1000, Some(1400))), 1900);
        assert_eq!(refresh.after_success(&forecast(1000, Some(500))), 1900);
    }

    #[test]
    fn a_source_can_ask_for_patience_but_not_for_ever() {
        let refresh = Refresh::every_minutes(15);
        assert_eq!(refresh.after_success(&forecast(1000, Some(4000))), 4000);
        assert_eq!(
            refresh.after_success(&forecast(1000, Some(i64::MAX))),
            1000 + LONGEST_VALID
        );
    }

    #[test]
    fn failures_back_off() {
        let refresh = Refresh::default();
        assert_eq!(refresh.after_failure(0, 0), 120);
        assert_eq!(refresh.after_failure(0, 1), 120);
        assert_eq!(refresh.after_failure(0, 2), 240);
        assert_eq!(refresh.after_failure(0, 3), 480);
        assert_eq!(refresh.after_failure(0, 5), 1800);
        assert_eq!(refresh.after_failure(100, 1000), 1900);
    }

    #[test]
    fn the_interval_stays_within_reason() {
        assert_eq!(
            Refresh::every_minutes(0).interval(),
            Duration::from_secs(300)
        );
        assert_eq!(
            Refresh::every_minutes(100_000).interval(),
            Duration::from_secs(180 * 60)
        );
    }
}
