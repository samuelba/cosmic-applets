//! What came of running an item's command.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How much of each stream is kept, from its end.
pub const TAIL: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum Outcome {
    Exited(i32),
    /// Ended by this signal, which the applet did not send.
    Signal(i32),
    TimedOut,
    Cancelled,
    /// It did not start, for this reason.
    NotStarted(String),
    /// It was handed to a terminal, a browser or another program, which tells nothing back.
    Handed,
}

impl Outcome {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Exited(0) | Self::Handed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub item_id: String,
    pub label: String,
    /// When it started, in milliseconds since 1970.
    pub started_ms: i64,
    pub duration_ms: u64,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stdout: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stderr: String,
}

impl Run {
    pub fn duration(&self) -> Duration {
        Duration::from_millis(self.duration_ms)
    }

    /// One line on how it went, like “Failed with 1 · 0.4 s”.
    pub fn summary(&self) -> String {
        let took = format_duration(self.duration());
        match &self.outcome {
            Outcome::Exited(0) => format!("Done · {took}"),
            Outcome::Exited(code) => format!("Failed with {code} · {took}"),
            Outcome::Signal(signal) => format!("Ended by signal {signal} · {took}"),
            Outcome::TimedOut => format!("Stopped after {took}, as it took too long"),
            Outcome::Cancelled => format!("Cancelled after {took}"),
            Outcome::NotStarted(reason) => reason.clone(),
            Outcome::Handed => "Started".to_owned(),
        }
    }

    /// The last line it wrote, the error stream first, for a notification.
    pub fn last_line(&self) -> Option<&str> {
        [&self.stderr, &self.stdout].into_iter().find_map(|text| {
            text.lines()
                .rev()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })
    }

    /// The first line of its output, for a live label.
    pub fn first_line(&self) -> Option<&str> {
        self.stdout
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
    }

    pub fn has_output(&self) -> bool {
        !self.stdout.trim().is_empty() || !self.stderr.trim().is_empty()
    }
}

/// “0.4 s”, “12 s”, “3 min 5 s” or “2 h 1 min”.
pub fn format_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 10_000 {
        let tenths = (millis + 50) / 100;
        return format!("{}.{} s", tenths / 10, tenths % 10);
    }
    let seconds = duration.as_secs();
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds / 60 % 60),
    }
}

/// The end of `bytes` as text, at most `TAIL` bytes, starting at a whole line when it was cut.
pub fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    if text.len() <= TAIL {
        return text.into_owned();
    }
    let mut start = text.len() - TAIL;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let cut = &text[start..];
    let cut = cut.split_once('\n').map_or(cut, |(_, rest)| rest);
    format!("…\n{cut}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(outcome: Outcome, ms: u64) -> Run {
        Run {
            item_id: "a".into(),
            label: "A".into(),
            started_ms: 0,
            duration_ms: ms,
            outcome,
            stdout: String::new(),
            stderr: String::new(),
        }
    }

    #[test]
    fn summaries() {
        assert_eq!(run(Outcome::Exited(0), 420).summary(), "Done · 0.4 s");
        assert_eq!(
            run(Outcome::Exited(2), 1960).summary(),
            "Failed with 2 · 2.0 s"
        );
        assert_eq!(
            run(Outcome::Signal(9), 0).summary(),
            "Ended by signal 9 · 0.0 s"
        );
        assert_eq!(
            run(Outcome::TimedOut, 30_000).summary(),
            "Stopped after 30 s, as it took too long"
        );
        assert_eq!(
            run(Outcome::Cancelled, 65_000).summary(),
            "Cancelled after 1 min 5 s"
        );
        assert_eq!(
            run(Outcome::NotStarted("No sh".into()), 0).summary(),
            "No sh"
        );
        assert_eq!(run(Outcome::Handed, 0).summary(), "Started");
        assert_eq!(format_duration(Duration::from_secs(7260)), "2 h 1 min");
        assert!(run(Outcome::Handed, 0).outcome.is_ok());
        assert!(!run(Outcome::Exited(1), 0).outcome.is_ok());
    }

    #[test]
    fn lines_of_output() {
        let mut r = run(Outcome::Exited(1), 0);
        assert_eq!(r.last_line(), None);
        assert!(!r.has_output());
        r.stdout = "\n first \nsecond\n\n".into();
        assert_eq!(r.first_line(), Some("first"));
        assert_eq!(r.last_line(), Some("second"));
        r.stderr = "oops\n".into();
        assert_eq!(r.last_line(), Some("oops"));
        assert!(r.has_output());
    }

    #[test]
    fn long_output_keeps_its_end() {
        assert_eq!(tail(b"short"), "short");
        let mut long = "ä".repeat(TAIL);
        long.push_str("\nlast line");
        let kept = tail(long.as_bytes());
        assert!(kept.starts_with("…\n"));
        assert!(kept.ends_with("last line"));
        assert!(kept.len() <= TAIL + 4);
    }

    #[test]
    fn runs_round_trip_as_json() {
        let mut r = run(Outcome::NotStarted("x".into()), 5);
        r.stderr = "e".into();
        let line = serde_json::to_string(&r).unwrap();
        assert!(!line.contains("stdout"));
        assert_eq!(serde_json::from_str::<Run>(&line).unwrap(), r);
    }
}
