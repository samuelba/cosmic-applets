//! One engine's state, and how each piece of news changes it.

use std::collections::BTreeMap;

use crate::model::Event;
use crate::{Container, Disk, Error, Sample, Usage};

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Connection {
    #[default]
    Connecting,
    Online,
    Down(Error),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// Everything, read when the engine is (re)connected.
    Snapshot {
        version: String,
        containers: Vec<Container>,
    },
    /// One container, read again after an event.
    Changed(Box<Container>),
    Removed(String),
    /// An event as it came, for the notifications.
    Event(Event),
    /// A reading of the containers that run, by ID.
    Samples(Vec<(String, Sample)>),
    Disk(Disk),
    Down(Error),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EngineState {
    pub connection: Connection,
    pub version: String,
    /// By name.
    pub containers: Vec<Container>,
    /// The last reading of each running container, by ID.
    samples: BTreeMap<String, Sample>,
    pub usage: BTreeMap<String, Usage>,
    pub disk: Option<Disk>,
}

impl EngineState {
    /// The state after `update`.
    #[must_use]
    pub fn apply(&self, update: Update) -> Self {
        let mut next = self.clone();
        match update {
            Update::Snapshot {
                version,
                mut containers,
            } => {
                containers.sort_by(|a, b| a.name.cmp(&b.name));
                next.connection = Connection::Online;
                next.version = version;
                next.containers = containers;
                next.forget_stopped();
            }
            Update::Changed(container) => {
                next.containers.retain(|known| known.id != container.id);
                next.containers.push(*container);
                next.containers.sort_by(|a, b| a.name.cmp(&b.name));
                next.forget_stopped();
            }
            Update::Removed(id) => {
                next.containers.retain(|container| container.id != id);
                next.forget_stopped();
            }
            Update::Event(_) => {}
            Update::Samples(samples) => {
                for (id, sample) in samples {
                    let usage = Usage::between(next.samples.get(&id), &sample);
                    next.usage.insert(id.clone(), usage);
                    next.samples.insert(id, sample);
                }
                next.forget_stopped();
            }
            Update::Disk(disk) => next.disk = Some(disk),
            Update::Down(error) => {
                next = Self {
                    connection: Connection::Down(error),
                    ..Self::default()
                };
            }
        }
        next
    }

    /// Readings of containers that no longer run would show old numbers when they start again.
    fn forget_stopped(&mut self) {
        let up = |id: &String| {
            self.containers
                .iter()
                .any(|container| &container.id == id && container.is_up())
        };
        let samples = std::mem::take(&mut self.samples);
        self.samples = samples.into_iter().filter(|(id, _)| up(id)).collect();
        let usage = std::mem::take(&mut self.usage);
        self.usage = usage.into_iter().filter(|(id, _)| up(id)).collect();
    }

    pub fn is_online(&self) -> bool {
        self.connection == Connection::Online
    }

    pub fn container(&self, id: &str) -> Option<&Container> {
        self.containers.iter().find(|container| container.id == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&Container> {
        self.containers
            .iter()
            .find(|container| container.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, Exit, Health, Kind, State};
    use crate::{Engine, Size};

    fn container(id: &str, state: State) -> Container {
        Container {
            engine: Engine::Podman,
            id: id.to_owned(),
            name: format!("name-{id}"),
            image: "img".into(),
            kind: Kind::Plain,
            state,
            health: Health::None,
            exit: Exit::default(),
            ports: Vec::new(),
            addresses: Vec::new(),
            created: None,
            started: None,
            finished: None,
        }
    }

    fn sample(cpu_total: u64, system: u64) -> Sample {
        Sample {
            cpu_total,
            system,
            cpus: 1,
            memory: 7,
            memory_limit: 0,
        }
    }

    fn changed(container: Container) -> Update {
        Update::Changed(Box::new(container))
    }

    fn online(containers: Vec<Container>) -> EngineState {
        EngineState::default().apply(Update::Snapshot {
            version: "5.8".into(),
            containers,
        })
    }

    #[test]
    fn a_snapshot_brings_it_online_sorted_by_name() {
        let state = online(vec![
            container("b", State::Exited),
            container("a", State::Running),
        ]);
        assert!(state.is_online());
        assert_eq!(state.version, "5.8");
        assert_eq!(state.containers[0].id, "a");
        assert_eq!(state.by_name("name-b").unwrap().id, "b");
        assert!(state.container("c").is_none());
    }

    #[test]
    fn changes_replace_add_and_remove() {
        let state = online(vec![container("a", State::Running)]);
        let state = state.apply(changed(container("a", State::Exited)));
        assert_eq!(state.containers[0].state, State::Exited);
        let state = state.apply(changed(container("0", State::Created)));
        assert_eq!(state.containers[0].id, "0");
        let state = state.apply(Update::Removed("a".into()));
        assert_eq!(state.containers.len(), 1);
        let event = Event {
            id: "0".into(),
            name: String::new(),
            action: Action::Other,
            time: 0,
        };
        assert_eq!(state.apply(Update::Event(event)), state);
    }

    #[test]
    fn usage_follows_readings_and_ends_with_the_container() {
        let state = online(vec![container("a", State::Running)]);
        let state = state.apply(Update::Samples(vec![("a".into(), sample(0, 0))]));
        assert_eq!(state.usage["a"].cpu, None);
        let state = state.apply(Update::Samples(vec![("a".into(), sample(50, 100))]));
        assert!((state.usage["a"].cpu.unwrap() - 50.0).abs() < 1e-9);
        let state = state.apply(changed(container("a", State::Exited)));
        assert!(state.usage.is_empty());
        let state = state.apply(changed(container("a", State::Running)));
        let state = state.apply(Update::Samples(vec![("a".into(), sample(60, 200))]));
        assert_eq!(state.usage["a"].cpu, None);
    }

    #[test]
    fn going_down_forgets_everything() {
        let disk = Disk {
            images: Size {
                count: 1,
                total: 2,
                reclaimable: 0,
            },
            ..Disk::default()
        };
        let state = online(vec![container("a", State::Running)]).apply(Update::Disk(disk));
        assert_eq!(state.disk, Some(disk));
        let down = state.apply(Update::Down(Error::Missing("off".into())));
        assert_eq!(
            down.connection,
            Connection::Down(Error::Missing("off".into()))
        );
        assert!(down.containers.is_empty() && down.disk.is_none());
    }
}
