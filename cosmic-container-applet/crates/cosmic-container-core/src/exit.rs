//! How a container ended, as a person reads it.

use crate::model::Exit;

/// The signals a container usually ends by.
const SIGINT: i64 = 2;
const SIGKILL: i64 = 9;
const SIGTERM: i64 = 15;
/// Shells exit with 128 plus the signal that ended them.
const BY_SIGNAL: i64 = 128;
const MAX_ERROR: usize = 120;

/// E.g. "Stopped", "Killed", "Ran out of memory" or "Failed with code 3".
pub fn describe(exit: &Exit) -> String {
    if exit.oom {
        return "Ran out of memory".to_owned();
    }
    if !exit.error.trim().is_empty() {
        let error: String = exit.error.trim().chars().take(MAX_ERROR).collect();
        return format!("Could not start: {error}");
    }
    match exit.code {
        0 => "Stopped".to_owned(),
        126 => "Its command cannot run (126)".to_owned(),
        127 => "Its command was not found (127)".to_owned(),
        code if code == BY_SIGNAL + SIGTERM => "Stopped".to_owned(),
        code if code == BY_SIGNAL + SIGKILL => "Killed".to_owned(),
        code if code == BY_SIGNAL + SIGINT => "Interrupted".to_owned(),
        code if code > BY_SIGNAL && code < BY_SIGNAL + 65 => {
            format!("Ended by signal {}", code - BY_SIGNAL)
        }
        code => format!("Failed with code {code}"),
    }
}

/// Whether the container ended on its own because something went wrong, rather than because it
/// finished or someone stopped it.
pub fn is_failure(code: Option<i64>, oom: bool) -> bool {
    oom || code.is_some_and(|code| code != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(code: i64) -> Exit {
        Exit {
            code,
            ..Exit::default()
        }
    }

    #[test]
    fn signals_read_as_what_they_mean() {
        assert_eq!(describe(&code(0)), "Stopped");
        assert_eq!(describe(&code(143)), "Stopped");
        assert_eq!(describe(&code(137)), "Killed");
        assert_eq!(describe(&code(130)), "Interrupted");
        assert_eq!(describe(&code(134)), "Ended by signal 6");
    }

    #[test]
    fn failures_say_why_when_they_can() {
        assert_eq!(describe(&code(3)), "Failed with code 3");
        assert_eq!(describe(&code(127)), "Its command was not found (127)");
        assert_eq!(describe(&code(126)), "Its command cannot run (126)");
        assert_eq!(describe(&code(255)), "Failed with code 255");
        let oom = Exit {
            code: 137,
            oom: true,
            error: String::new(),
        };
        assert_eq!(describe(&oom), "Ran out of memory");
        let error = Exit {
            code: 128,
            oom: false,
            error: " exec: \"nope\": not found ".into(),
        };
        assert_eq!(
            describe(&error),
            "Could not start: exec: \"nope\": not found"
        );
    }

    #[test]
    fn only_unclean_ends_are_failures() {
        assert!(!is_failure(Some(0), false));
        assert!(!is_failure(None, false));
        assert!(is_failure(Some(1), false));
        assert!(is_failure(Some(0), true));
    }
}
