//! Numbers and times as a person reads them, in the decimal units that `docker` shows.

use jiff::Timestamp;

const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];

#[allow(clippy::cast_precision_loss)]
pub fn bytes(count: u64) -> String {
    let mut value = count as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{count} B")
    } else if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// E.g. "0.4 %" or "120 %".
pub fn percent(value: f64) -> String {
    let value = value.max(0.0);
    if value < 10.0 {
        format!("{value:.1} %")
    } else {
        format!("{value:.0} %")
    }
}

/// How long it is from `then` to `now`, e.g. "5 min" or "3 weeks".
pub fn span(then: Timestamp, now: Timestamp) -> String {
    let seconds = (now.as_second() - then.as_second()).max(0);
    let plural = |count: i64, unit: &str| {
        if count == 1 {
            format!("1 {unit}")
        } else {
            format!("{count} {unit}s")
        }
    };
    match seconds {
        ..60 => "a moment".to_owned(),
        60..3600 => format!("{} min", seconds / 60),
        3600..86_400 => format!("{} h", seconds / 3600),
        86_400..1_209_600 => plural(seconds / 86_400, "day"),
        1_209_600..5_184_000 => plural(seconds / 604_800, "week"),
        5_184_000..63_072_000 => plural(seconds / 2_592_000, "month"),
        _ => plural(seconds / 31_536_000, "year"),
    }
}

/// E.g. "5 min ago".
pub fn ago(then: Timestamp, now: Timestamp) -> String {
    if now.as_second() - then.as_second() < 60 {
        return "just now".to_owned();
    }
    format!("{} ago", span(then, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    #[test]
    fn sizes_are_decimal_like_dockers() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500), "1.5 kB");
        assert_eq!(bytes(82_071_552), "82 MB");
        assert_eq!(bytes(144_950_016_170), "145 GB");
        assert_eq!(bytes(u64::MAX), "18446744 TB");
    }

    #[test]
    fn percents_keep_a_digit_while_small() {
        assert_eq!(percent(0.04), "0.0 %");
        assert_eq!(percent(3.25), "3.2 %");
        assert_eq!(percent(250.4), "250 %");
        assert_eq!(percent(-1.0), "0.0 %");
    }

    #[test]
    fn spans_round_down_to_their_largest_unit() {
        let now = at(100_000_000);
        let before = |seconds: i64| at(100_000_000 - seconds);
        assert_eq!(span(before(30), now), "a moment");
        assert_eq!(span(before(-30), now), "a moment");
        assert_eq!(span(before(150), now), "2 min");
        assert_eq!(span(before(7_300), now), "2 h");
        assert_eq!(span(before(86_400), now), "1 day");
        assert_eq!(span(before(1_123_200), now), "13 days");
        assert_eq!(span(before(2_419_200), now), "4 weeks");
        assert_eq!(span(before(7_776_000), now), "3 months");
        assert_eq!(span(before(31_536_000), now), "12 months");
        assert_eq!(span(before(94_608_000), now), "3 years");
        assert_eq!(ago(before(10), now), "just now");
        assert_eq!(ago(before(7_300), now), "2 h ago");
    }
}
