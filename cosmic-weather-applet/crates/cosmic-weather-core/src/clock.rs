//! The wall clock of the place a forecast is for.

use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use crate::UnixTime;

/// Turns the model's times into the days and hours of one time zone.
#[derive(Debug, Clone)]
pub struct Clock {
    zone: TimeZone,
}

impl Clock {
    /// The clock of an IANA time zone such as `Europe/Zurich`; this machine's when the name is
    /// empty or unknown.
    pub fn new(timezone: &str) -> Self {
        let zone = TimeZone::get(timezone).unwrap_or_else(|_| TimeZone::system());
        Self { zone }
    }

    pub fn utc() -> Self {
        Self {
            zone: TimeZone::UTC,
        }
    }

    fn zoned(&self, time: UnixTime) -> ZonedDateTime {
        Timestamp::from_second(time)
            .unwrap_or(Timestamp::UNIX_EPOCH)
            .to_zoned_datetime(self.zone.clone())
    }

    /// When the day that holds `time` began.
    pub fn midnight(&self, time: UnixTime) -> UnixTime {
        let zoned = self.zoned(time);
        zoned
            .start_of_day()
            .map_or(time, |start| start.timestamp().as_second())
    }

    /// When the day after the one that holds `time` begins: 23 or 25 hours after its midnight
    /// when the clocks change.
    pub fn next_midnight(&self, time: UnixTime) -> UnixTime {
        let zoned = self.zoned(time);
        zoned
            .tomorrow()
            .and_then(|tomorrow| tomorrow.start_of_day())
            .map_or(time + 24 * crate::HOUR, |start| {
                start.timestamp().as_second()
            })
    }

    /// When a calendar day given as `2026-12-15` begins here.
    pub fn midnight_of(&self, date: &str) -> Option<UnixTime> {
        let date: jiff::civil::Date = date.parse().ok()?;
        let start = date.to_zoned_datetime(self.zone.clone()).ok()?;
        Some(start.timestamp().as_second())
    }

    /// The hour of the day, 0 to 23.
    pub fn hour(&self, time: UnixTime) -> u8 {
        u8::try_from(self.zoned(time).hour()).unwrap_or(0)
    }

    /// `Mon` to `Sun`.
    pub fn weekday(&self, time: UnixTime) -> &'static str {
        match self.zoned(time).weekday() {
            Weekday::Monday => "Mon",
            Weekday::Tuesday => "Tue",
            Weekday::Wednesday => "Wed",
            Weekday::Thursday => "Thu",
            Weekday::Friday => "Fri",
            Weekday::Saturday => "Sat",
            Weekday::Sunday => "Sun",
        }
    }

    /// The day and the month, e.g. `15 Dec`.
    pub fn date(&self, time: UnixTime) -> String {
        self.zoned(time).strftime("%-d %b").to_string()
    }

    /// The time of day, as `16:35` or `4:35 PM`.
    pub fn time(&self, time: UnixTime, twenty_four_hours: bool) -> String {
        let format = if twenty_four_hours {
            "%H:%M"
        } else {
            "%-I:%M %p"
        };
        self.zoned(time).strftime(format).to_string()
    }

    /// The hour alone, as `16` or `4 PM`, for the chart's axis.
    pub fn hour_label(&self, time: UnixTime, twenty_four_hours: bool) -> String {
        let format = if twenty_four_hours { "%H" } else { "%-I %p" };
        self.zoned(time).strftime(format).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-15 16:15 in Zürich.
    const AFTERNOON: UnixTime = 1_797_347_700;

    #[test]
    fn days_begin_at_local_midnight() {
        let zurich = Clock::new("Europe/Zurich");
        assert_eq!(zurich.midnight(AFTERNOON), 1_797_289_200);
        assert_eq!(zurich.next_midnight(AFTERNOON), 1_797_289_200 + 24 * 3600);
        assert_eq!(zurich.midnight_of("2026-12-15"), Some(1_797_289_200));
        assert_eq!(zurich.midnight_of("15.12.2026"), None);
        let new_york = Clock::new("America/New_York");
        assert_eq!(new_york.midnight(AFTERNOON), 1_797_310_800);
        assert_eq!(Clock::utc().midnight(AFTERNOON), 1_797_292_800);
    }

    #[test]
    fn a_day_the_clocks_change_is_not_24_hours() {
        let zurich = Clock::new("Europe/Zurich");
        let spring = zurich.midnight_of("2026-03-29").unwrap();
        assert_eq!(zurich.next_midnight(spring) - spring, 23 * 3600);
        let autumn = zurich.midnight_of("2026-10-25").unwrap();
        assert_eq!(zurich.next_midnight(autumn + 3600) - autumn, 25 * 3600);
    }

    #[test]
    fn times_read_in_the_places_zone() {
        let zurich = Clock::new("Europe/Zurich");
        assert_eq!(zurich.hour(AFTERNOON), 16);
        assert_eq!(zurich.weekday(AFTERNOON), "Tue");
        assert_eq!(zurich.date(AFTERNOON), "15 Dec");
        assert_eq!(zurich.time(AFTERNOON, true), "16:15");
        assert_eq!(zurich.time(AFTERNOON, false), "4:15 PM");
        assert_eq!(zurich.hour_label(AFTERNOON, true), "16");
        assert_eq!(zurich.hour_label(AFTERNOON, false), "4 PM");
        let new_york = Clock::new("America/New_York");
        assert_eq!(new_york.time(AFTERNOON, true), "10:15");
        let days: Vec<_> = (0..7)
            .map(|day| zurich.weekday(AFTERNOON + day * 24 * 3600))
            .collect();
        assert_eq!(days, ["Tue", "Wed", "Thu", "Fri", "Sat", "Sun", "Mon"]);
    }

    #[test]
    fn an_unknown_zone_falls_back_to_this_machines() {
        let clock = Clock::new("Nowhere/Nothing");
        assert!(clock.hour(AFTERNOON) < 24);
        assert!(Clock::new("").midnight(AFTERNOON) <= AFTERNOON);
        assert_eq!(Clock::utc().hour(i64::MAX), 0);
    }
}
