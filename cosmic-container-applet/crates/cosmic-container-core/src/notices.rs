//! Which events deserve a notification: a container that dies on its own, or turns unhealthy.
//!
//! Someone who stops a container sends it a signal first, so the engine tells `kill` or `stop`
//! before `die`. A `die` without one, with a code other than 0, is a crash.

use std::collections::{BTreeMap, BTreeSet};

use crate::exit;
use crate::model::{Action, Event, Exit, Health};

/// How long after a signal its container's end counts as asked for, in seconds. `docker stop`
/// waits 10 s before it kills; distrobox waits longer.
const EXPECTED_FOR: i64 = 120;
/// How long a container that keeps crashing stays quiet after its last notification.
const QUIET_FOR: i64 = 600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Crashed {
        id: String,
        name: String,
        why: String,
    },
    Unhealthy {
        id: String,
        name: String,
    },
}

impl Notice {
    pub fn id(&self) -> &str {
        match self {
            Self::Crashed { id, .. } | Self::Unhealthy { id, .. } => id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Crashed { name, .. } | Self::Unhealthy { name, .. } => name,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Crashed { name, .. } => format!("{name} stopped unexpectedly"),
            Self::Unhealthy { name, .. } => format!("{name} is unhealthy"),
        }
    }

    pub fn body(&self) -> String {
        match self {
            Self::Crashed { why, .. } => format!("{why}. Its logs may tell why."),
            Self::Unhealthy { .. } => "Its health check fails.".to_owned(),
        }
    }
}

/// Follows one engine's events and remembers which containers crashed or are unhealthy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watchdog {
    /// Until when each container's end is expected, by ID.
    expected: BTreeMap<String, i64>,
    out_of_memory: BTreeSet<String>,
    crashed: BTreeSet<String>,
    unhealthy: BTreeSet<String>,
    /// When each container was last told about.
    told: BTreeMap<String, i64>,
}

impl Watchdog {
    /// The applet is about to stop or restart the container: its end is no crash.
    pub fn expect(&mut self, id: &str, now: i64) {
        self.expected.insert(id.to_owned(), now + EXPECTED_FOR);
    }

    /// The stop or restart the applet asked for did not happen.
    pub fn unexpect(&mut self, id: &str) {
        self.expected.remove(id);
    }

    /// What `event` tells, if anything. Events of containers the user hid are best kept from
    /// here by the caller, which knows their names.
    pub fn event(&mut self, event: &Event) -> Option<Notice> {
        let id = &event.id;
        match &event.action {
            Action::Kill | Action::Stop => self.expect(id, event.time),
            Action::Oom => {
                self.out_of_memory.insert(id.clone());
            }
            Action::Start | Action::Unpause => {
                // Docker tells `stop` after `die`, which would excuse the next crash.
                self.expected.remove(id);
                self.crashed.remove(id);
                self.out_of_memory.remove(id);
            }
            Action::Destroy => self.forget(id),
            Action::Die { code } => {
                self.unhealthy.remove(id);
                let expected = self
                    .expected
                    .remove(id)
                    .is_some_and(|until| until >= event.time);
                let oom = self.out_of_memory.remove(id);
                if expected || !exit::is_failure(*code, oom) {
                    return None;
                }
                self.crashed.insert(id.clone());
                let why = exit::describe(&Exit {
                    code: code.unwrap_or_default(),
                    oom,
                    error: String::new(),
                });
                return self.quiet_enough(id, event.time).then(|| Notice::Crashed {
                    id: id.clone(),
                    name: event.name.clone(),
                    why,
                });
            }
            Action::Health(Health::Unhealthy) => {
                if self.unhealthy.insert(id.clone()) && self.quiet_enough(id, event.time) {
                    return Some(Notice::Unhealthy {
                        id: id.clone(),
                        name: event.name.clone(),
                    });
                }
            }
            Action::Health(_) => {
                self.unhealthy.remove(id);
            }
            Action::Create | Action::Pause | Action::Rename | Action::Other => {}
        }
        None
    }

    fn quiet_enough(&mut self, id: &str, now: i64) -> bool {
        let quiet = self.told.get(id).is_none_or(|last| now - last >= QUIET_FOR);
        if quiet {
            self.told.insert(id.to_owned(), now);
        }
        quiet
    }

    /// The user saw it: the container no longer counts as crashed.
    pub fn dismiss(&mut self, id: &str) {
        self.crashed.remove(id);
    }

    pub fn forget(&mut self, id: &str) {
        self.expected.remove(id);
        self.out_of_memory.remove(id);
        self.crashed.remove(id);
        self.unhealthy.remove(id);
        self.told.remove(id);
    }

    /// Whether the container crashed since it last started.
    pub fn has_crashed(&self, id: &str) -> bool {
        self.crashed.contains(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(action: Action, time: i64) -> Event {
        Event {
            id: "c1".into(),
            name: "web".into(),
            action,
            time,
        }
    }

    fn die(code: i64, time: i64) -> Event {
        event(Action::Die { code: Some(code) }, time)
    }

    #[test]
    fn a_stop_is_no_crash() {
        let mut dog = Watchdog::default();
        assert_eq!(dog.event(&event(Action::Kill, 100)), None);
        assert_eq!(dog.event(&die(143, 105)), None);
        assert!(!dog.has_crashed("c1"));
        dog.expect("c1", 200);
        assert_eq!(dog.event(&die(137, 210)), None);
    }

    #[test]
    fn a_start_ends_what_a_stop_excused() {
        let mut watchdog = Watchdog::default();
        for action in [Action::Kill, Action::Die { code: Some(143) }, Action::Stop] {
            assert!(watchdog.event(&event(action, 10)).is_none());
        }
        watchdog.event(&event(Action::Start, 20));
        assert!(watchdog.event(&die(1, 30)).is_some());
        watchdog.event(&event(Action::Start, 35));
        watchdog.expect("c1", 40);
        watchdog.unexpect("c1");
        watchdog.event(&die(1, 50));
        assert!(watchdog.has_crashed("c1"));
    }

    #[test]
    fn a_signal_long_ago_does_not_excuse_a_crash() {
        let mut dog = Watchdog::default();
        dog.event(&event(Action::Stop, 100));
        let notice = dog.event(&die(1, 100 + EXPECTED_FOR + 1)).unwrap();
        assert_eq!(notice.summary(), "web stopped unexpectedly");
        assert_eq!(notice.body(), "Failed with code 1. Its logs may tell why.");
        assert_eq!((notice.id(), notice.name()), ("c1", "web"));
        assert!(dog.has_crashed("c1"));
    }

    #[test]
    fn finishing_cleanly_is_no_crash() {
        let mut dog = Watchdog::default();
        assert_eq!(dog.event(&die(0, 1)), None);
        assert_eq!(dog.event(&event(Action::Die { code: None }, 2)), None);
    }

    #[test]
    fn running_out_of_memory_says_so() {
        let mut dog = Watchdog::default();
        dog.event(&event(Action::Oom, 1));
        let notice = dog.event(&die(137, 2)).unwrap();
        assert!(matches!(&notice, Notice::Crashed { why, .. } if why == "Ran out of memory"));
    }

    #[test]
    fn a_crash_loop_is_told_once_in_a_while() {
        let mut dog = Watchdog::default();
        assert!(dog.event(&die(1, 0)).is_some());
        dog.event(&event(Action::Start, 1));
        assert!(!dog.has_crashed("c1"));
        assert!(dog.event(&die(1, 30)).is_none());
        assert!(dog.has_crashed("c1"));
        assert!(dog.event(&die(1, QUIET_FOR + 1)).is_some());
        dog.dismiss("c1");
        assert!(!dog.has_crashed("c1"));
    }

    #[test]
    fn unhealthy_is_told_when_it_turns() {
        let mut dog = Watchdog::default();
        let unhealthy = event(Action::Health(Health::Unhealthy), 0);
        let notice = dog.event(&unhealthy).unwrap();
        assert_eq!(notice.summary(), "web is unhealthy");
        assert_eq!(notice.body(), "Its health check fails.");
        assert!(dog.event(&unhealthy).is_none());
        dog.event(&event(Action::Health(Health::Healthy), 10));
        assert!(
            dog.event(&event(Action::Health(Health::Unhealthy), 20))
                .is_none()
        );
        dog.event(&event(Action::Destroy, 30));
        assert_eq!(dog, Watchdog::default());
    }
}
