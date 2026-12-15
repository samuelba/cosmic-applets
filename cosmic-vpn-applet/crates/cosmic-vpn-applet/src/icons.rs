//! The panel icon for each state, built in so it shows whatever the icon theme has.

use cosmic::widget::icon;

const CONNECTED: &[u8] = include_bytes!("../icons/connected-symbolic.svg");
const CONNECTING: &[u8] = include_bytes!("../icons/connecting-symbolic.svg");
const DISCONNECTED: &[u8] = include_bytes!("../icons/disconnected-symbolic.svg");
const ERROR: &[u8] = include_bytes!("../icons/error-symbolic.svg");

/// What the panel icon shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelState {
    Connected,
    Connecting,
    Disconnected,
    /// Something needs the user: a sign-in, an approval, access, or a daemon that is down.
    Attention,
}

pub fn handle(state: PanelState) -> icon::Handle {
    let bytes = match state {
        PanelState::Connected => CONNECTED,
        PanelState::Connecting => CONNECTING,
        PanelState::Disconnected => DISCONNECTED,
        PanelState::Attention => ERROR,
    };
    icon::from_svg_bytes(bytes).symbolic(true)
}
