//! The popup's sections: boxes one works in, compose stacks, and the other containers.

use std::collections::BTreeMap;

use crate::{Container, Engine};

/// The containers of one compose project on one engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stack<'a> {
    pub engine: Engine,
    pub project: String,
    pub members: Vec<&'a Container>,
}

impl Stack<'_> {
    pub fn up(&self) -> usize {
        self.members.iter().filter(|member| member.is_up()).count()
    }

    pub fn is_unhealthy(&self) -> bool {
        self.members.iter().any(|member| member.is_unhealthy())
    }

    /// The members in the order to start them: each after the services it waits for. A
    /// dependency in a loop or outside the stack is ignored.
    pub fn start_order(&self) -> Vec<&Container> {
        let mut order: Vec<&Container> = Vec::new();
        let mut left: Vec<&Container> = self.members.clone();
        while !left.is_empty() {
            let started = |service: &String| {
                order
                    .iter()
                    .any(|member| member.service().is_some_and(|(name, _)| name == service))
            };
            let in_stack = |service: &String| {
                self.members
                    .iter()
                    .any(|member| member.service().is_some_and(|(name, _)| name == service))
            };
            let ready = left.iter().position(|member| {
                member.service().is_none_or(|(_, depends_on)| {
                    depends_on
                        .iter()
                        .all(|service| started(service) || !in_stack(service))
                })
            });
            // A loop: the first one left goes next.
            order.push(left.remove(ready.unwrap_or(0)));
        }
        order
    }

    /// E.g. "2 of 3 running".
    pub fn summary(&self) -> String {
        let up = self.up();
        match (up, self.members.len()) {
            (0, _) => "Stopped".to_owned(),
            (up, all) if up == all => "Running".to_owned(),
            (up, all) => format!("{up} of {all} running"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Grouped<'a> {
    /// Distroboxes and toolboxes.
    pub boxes: Vec<&'a Container>,
    pub stacks: Vec<Stack<'a>>,
    pub others: Vec<&'a Container>,
}

impl Grouped<'_> {
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.stacks.is_empty() && self.others.is_empty()
    }
}

/// Sorts each section: the pinned first, then those that run, then by name. A stack is pinned
/// by its project's name.
pub fn group<'a>(
    containers: impl IntoIterator<Item = &'a Container>,
    pinned: &[String],
) -> Grouped<'a> {
    let is_pinned = |name: &str| pinned.iter().any(|pin| pin == name);
    let mut grouped = Grouped::default();
    let mut stacks: BTreeMap<(Engine, String), Vec<&'a Container>> = BTreeMap::new();
    for container in containers {
        if container.kind.is_box() {
            grouped.boxes.push(container);
        } else if let Some(project) = container.project() {
            stacks
                .entry((container.engine, project.to_owned()))
                .or_default()
                .push(container);
        } else {
            grouped.others.push(container);
        }
    }
    let order = |container: &&Container| {
        (
            !is_pinned(&container.name),
            !container.is_up(),
            container.name.to_lowercase(),
        )
    };
    grouped.boxes.sort_by_cached_key(order);
    grouped.others.sort_by_cached_key(order);
    grouped.stacks = stacks
        .into_iter()
        .map(|((engine, project), mut members)| {
            members.sort_by_cached_key(|member| member.name.to_lowercase());
            Stack {
                engine,
                project,
                members,
            }
        })
        .collect();
    grouped.stacks.sort_by_cached_key(|stack| {
        (
            !is_pinned(&stack.project),
            stack.up() == 0,
            stack.project.to_lowercase(),
        )
    });
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Exit, Health, Kind, State};

    fn container(name: &str, kind: Kind, state: State) -> Container {
        Container {
            engine: Engine::Docker,
            id: format!("id-{name}"),
            name: name.to_owned(),
            image: "img".into(),
            kind,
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

    fn compose(project: &str) -> Kind {
        service(project, "svc", &[])
    }

    fn service(project: &str, name: &str, depends_on: &[&str]) -> Kind {
        Kind::Compose {
            project: project.into(),
            service: name.into(),
            depends_on: depends_on.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn sections_keep_pinned_then_running_first() {
        let all = [
            container("zeta", Kind::Distrobox, State::Running),
            container("alpha", Kind::Distrobox, State::Exited),
            container("beta", Kind::Toolbox, State::Exited),
            container("web", compose("shop"), State::Running),
            container("db", compose("shop"), State::Exited),
            container("cache", compose("blog"), State::Exited),
            container("one-off", Kind::Plain, State::Exited),
        ];
        let pinned = ["beta".to_owned(), "blog".to_owned()];
        let grouped = group(&all, &pinned);
        let names = |list: &[&Container]| list.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&grouped.boxes), ["beta", "zeta", "alpha"]);
        assert_eq!(names(&grouped.others), ["one-off"]);
        let projects: Vec<_> = grouped.stacks.iter().map(|s| s.project.as_str()).collect();
        assert_eq!(projects, ["blog", "shop"]);
        assert_eq!(names(&grouped.stacks[1].members), ["db", "web"]);
        assert!(!grouped.is_empty());
        assert!(group(&[], &[]).is_empty());
    }

    fn stack(members: Vec<&Container>) -> Stack<'_> {
        Stack {
            engine: Engine::Docker,
            project: "shop".into(),
            members,
        }
    }

    #[test]
    fn services_start_after_those_they_wait_for() {
        let web = container(
            "a-web",
            service("shop", "web", &["db", "cache"]),
            State::Exited,
        );
        let db = container("b-db", service("shop", "db", &["elsewhere"]), State::Exited);
        let cache = container("c-cache", service("shop", "cache", &["db"]), State::Exited);
        let names = |stack: &Stack| -> Vec<String> {
            stack.start_order().iter().map(|c| c.name.clone()).collect()
        };
        assert_eq!(
            names(&stack(vec![&web, &db, &cache])),
            ["b-db", "c-cache", "a-web"]
        );
        let ping = container("ping", service("loop", "ping", &["pong"]), State::Exited);
        let pong = container("pong", service("loop", "pong", &["ping"]), State::Exited);
        assert_eq!(names(&stack(vec![&ping, &pong])), ["ping", "pong"]);
    }

    #[test]
    fn stacks_tell_how_many_run() {
        let web = container("web", compose("shop"), State::Running);
        let mut db = container("db", compose("shop"), State::Exited);
        assert_eq!(stack(vec![&web, &db]).summary(), "1 of 2 running");
        assert_eq!(stack(vec![&db]).summary(), "Stopped");
        db.state = State::Running;
        db.health = Health::Unhealthy;
        let both = stack(vec![&web, &db]);
        assert_eq!(both.summary(), "Running");
        assert!(both.is_unhealthy());
    }
}
