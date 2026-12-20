//! Each engine as the applet runs it: how to reach it, what it knows of it, which containers
//! crashed, and the subscription that follows it.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cosmic::iced::Subscription;
use cosmic_container_core::{Engine, EngineState, Notice, Update, Watchdog};
use cosmic_container_engine::discover::Found;
use cosmic_container_engine::{Api, follow};
use futures::StreamExt as _;

#[derive(Debug, Clone)]
pub struct Runtime {
    pub found: Found,
    pub api: Api,
    pub state: EngineState,
    pub watchdog: Watchdog,
    /// Raised to follow the engine anew at once, e.g. once its socket is started.
    pub generation: u64,
}

impl Runtime {
    pub fn new(found: Found) -> Self {
        Self {
            api: Api::new(found.engine, found.socket.clone()),
            found,
            state: EngineState::default(),
            watchdog: Watchdog::default(),
            generation: 0,
        }
    }

    /// A runtime that only shows `state`, for pictures and tests.
    pub fn showing(engine: Engine, state: EngineState) -> Self {
        let mut runtime = Self::new(Found {
            engine,
            socket: format!("/nowhere/{}.sock", engine.program()).into(),
            installed: true,
        });
        runtime.state = state;
        runtime
    }

    pub fn engine(&self) -> Engine {
        self.found.engine
    }

    /// Takes in `update`, and gives what deserves a notification.
    pub fn apply(&mut self, update: Update) -> Option<Notice> {
        let notice = match &update {
            Update::Event(event) => self.watchdog.event(event),
            _ => None,
        };
        self.state = self.state.apply(update);
        notice
    }

    /// Follows the engine while the subscription lives.
    pub fn watch(&self, looking: &Arc<AtomicBool>) -> Watch {
        Watch {
            api: self.api.clone(),
            generation: self.generation,
            looking: looking.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Watch {
    api: Api,
    generation: u64,
    looking: Arc<AtomicBool>,
}

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.api.engine().hash(state);
        self.api.socket().path().hash(state);
        self.generation.hash(state);
    }
}

impl Watch {
    /// The engine's updates, with the engine they come from.
    pub fn subscription(self) -> Subscription<(Engine, Update)> {
        Subscription::run_with(self, |watch| {
            let engine = watch.api.engine();
            follow(watch.api.clone(), watch.looking.clone()).map(move |update| (engine, update))
        })
    }
}

#[cfg(test)]
mod tests {
    use cosmic_container_core::{Action, Connection, Event};

    use super::*;

    fn event(action: Action) -> Update {
        Update::Event(Event {
            id: "c".into(),
            name: "web".into(),
            action,
            time: 10,
        })
    }

    #[test]
    fn crashes_come_out_of_the_events() {
        let mut runtime = Runtime::showing(Engine::Docker, EngineState::default());
        assert_eq!(runtime.engine(), Engine::Docker);
        assert!(
            runtime
                .apply(Update::Snapshot {
                    version: "1".into(),
                    containers: Vec::new()
                })
                .is_none()
        );
        assert_eq!(runtime.state.connection, Connection::Online);
        let notice = runtime.apply(event(Action::Die { code: Some(2) })).unwrap();
        assert_eq!(notice.name(), "web");
        assert!(runtime.watchdog.has_crashed("c"));
    }

    #[test]
    fn a_new_generation_is_a_new_watch() {
        let looking = Arc::new(AtomicBool::new(false));
        let mut runtime = Runtime::showing(Engine::Podman, EngineState::default());
        let hash = |watch: &Watch| {
            let mut hasher = std::hash::DefaultHasher::new();
            watch.hash(&mut hasher);
            hasher.finish()
        };
        let first = hash(&runtime.watch(&looking));
        assert_eq!(first, hash(&runtime.watch(&looking)));
        runtime.generation += 1;
        assert_ne!(first, hash(&runtime.watch(&looking)));
    }
}
