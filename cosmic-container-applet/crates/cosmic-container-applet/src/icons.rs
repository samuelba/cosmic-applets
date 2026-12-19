//! The applet's own icons: a shipping container in the panel, and a dot for each container.

use cosmic::widget::icon;
use cosmic_container_core::{Container, Health, State};

const IDLE: &[u8] = include_bytes!("../icons/idle-symbolic.svg");
const RUNNING: &[u8] = include_bytes!("../icons/running-symbolic.svg");
const PROBLEM: &[u8] = include_bytes!("../icons/problem-symbolic.svg");
const OFFLINE: &[u8] = include_bytes!("../icons/offline-symbolic.svg");
const UP: &[u8] = include_bytes!("../icons/up-symbolic.svg");
const DOWN: &[u8] = include_bytes!("../icons/down-symbolic.svg");

/// How the panel's icon looks, from the worst to the best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Look {
    /// A container crashed or is unhealthy.
    Problem,
    /// No engine answers.
    Offline,
    Running,
    /// The engines answer, and nothing runs.
    Idle,
}

fn svg(look: Look) -> &'static [u8] {
    match look {
        Look::Idle => IDLE,
        Look::Running => RUNNING,
        Look::Problem => PROBLEM,
        Look::Offline => OFFLINE,
    }
}

pub fn panel(look: Look) -> icon::Handle {
    icon::from_svg_bytes(svg(look)).symbolic(true)
}

/// Which of the theme's colors a state is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Success,
    Warning,
    Destructive,
}

/// The panel's color for `look`, or none for one that needs nothing from the user.
pub fn panel_tint(look: Look) -> Option<Tint> {
    match look {
        Look::Problem => Some(Tint::Destructive),
        Look::Offline => Some(Tint::Warning),
        Look::Running | Look::Idle => None,
    }
}

/// A filled dot for a container or stack that is up, a ring for one that is not.
pub fn dot(up: bool) -> icon::Handle {
    let svg = if up { UP } else { DOWN };
    icon::from_svg_bytes(svg).symbolic(true)
}

/// The dot's color: green while it runs well, red when it is unhealthy or crashed, yellow while
/// it is between states.
pub fn dot_tint(container: &Container, crashed: bool) -> Option<Tint> {
    if crashed || container.is_unhealthy() {
        return Some(Tint::Destructive);
    }
    match container.state {
        State::Running if container.health == Health::Starting => Some(Tint::Warning),
        State::Running => Some(Tint::Success),
        State::Paused | State::Restarting | State::Stopping => Some(Tint::Warning),
        State::Created | State::Exited | State::Dead => None,
    }
}

/// The theme's version of the color that reads well on its background.
pub fn color(theme: &cosmic::Theme, tint: Tint) -> cosmic::iced::Color {
    let cosmic = theme.cosmic();
    match tint {
        Tint::Success => cosmic.success_text_color(),
        Tint::Warning => cosmic.warning_text_color(),
        Tint::Destructive => cosmic.destructive_text_color(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use cosmic_container_core::{Engine, Exit, Kind};

    use super::*;

    fn container(state: State, health: Health) -> Container {
        Container {
            engine: Engine::Docker,
            id: "id".into(),
            name: "web".into(),
            image: "img".into(),
            kind: Kind::Plain,
            state,
            health,
            exit: Exit::default(),
            ports: Vec::new(),
            addresses: Vec::new(),
            created: None,
            started: None,
            finished: None,
        }
    }

    #[test]
    fn each_look_has_its_own_icon() {
        let looks = [Look::Idle, Look::Running, Look::Problem, Look::Offline];
        for (i, a) in looks.iter().enumerate() {
            assert!(std::str::from_utf8(svg(*a)).unwrap().starts_with("<svg"));
            for b in &looks[i + 1..] {
                assert_ne!(svg(*a), svg(*b));
            }
        }
        assert!(Look::Problem < Look::Offline && Look::Running < Look::Idle);
        assert_eq!(panel_tint(Look::Problem), Some(Tint::Destructive));
        assert_eq!(panel_tint(Look::Offline), Some(Tint::Warning));
        assert_eq!(panel_tint(Look::Running), None);
    }

    #[test]
    fn dots_are_colored_by_how_the_container_is() {
        let running = container(State::Running, Health::Healthy);
        assert_eq!(dot_tint(&running, false), Some(Tint::Success));
        assert_eq!(dot_tint(&running, true), Some(Tint::Destructive));
        let sick = container(State::Running, Health::Unhealthy);
        assert_eq!(dot_tint(&sick, false), Some(Tint::Destructive));
        let starting = container(State::Running, Health::Starting);
        assert_eq!(dot_tint(&starting, false), Some(Tint::Warning));
        let paused = container(State::Paused, Health::None);
        assert_eq!(dot_tint(&paused, false), Some(Tint::Warning));
        let stopped = container(State::Exited, Health::None);
        assert_eq!(dot_tint(&stopped, false), None);
    }
}
