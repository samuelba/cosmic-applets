//! Icons for connections: from the icon theme, except for the lock, the profile's and the VPN's,
//! which has a state for each [`Link`] that COSMIC's key lacks.

use cosmic::widget::icon;
use cosmic_network_core::panel::{Glyph, Link, Signal};

const LOCK: &[u8] = include_bytes!("../icons/lock-symbolic.svg");
const PROFILE: &[u8] = include_bytes!("../icons/profile-symbolic.svg");
const VPN: &[u8] = include_bytes!("../icons/vpn-symbolic.svg");
const VPN_CONNECTING: &[u8] = include_bytes!("../icons/vpn-connecting-symbolic.svg");
const VPN_NO_INTERNET: &[u8] = include_bytes!("../icons/vpn-no-internet-symbolic.svg");

pub fn signal(strength: u8) -> &'static str {
    match Signal::from(strength) {
        Signal::Weak => "network-wireless-signal-weak-symbolic",
        Signal::Ok => "network-wireless-signal-ok-symbolic",
        Signal::Good => "network-wireless-signal-good-symbolic",
        Signal::Excellent => "network-wireless-signal-excellent-symbolic",
    }
}

fn name(glyph: Glyph) -> Option<&'static str> {
    Some(match glyph {
        Glyph::Wired(Link::Up) => "network-wired-symbolic",
        Glyph::Wired(Link::Connecting) => "network-wired-acquiring-symbolic",
        Glyph::Wired(Link::NoInternet) => "network-wired-no-route-symbolic",
        Glyph::Wifi(strength, Link::Up) => match strength {
            Signal::Weak => "network-wireless-signal-weak-symbolic",
            Signal::Ok => "network-wireless-signal-ok-symbolic",
            Signal::Good => "network-wireless-signal-good-symbolic",
            Signal::Excellent => "network-wireless-signal-excellent-symbolic",
        },
        Glyph::Wifi(_, Link::Connecting) => "network-wireless-acquiring-symbolic",
        Glyph::Wifi(_, Link::NoInternet) => "network-wireless-no-route-symbolic",
        Glyph::Airplane => "airplane-mode-symbolic",
        Glyph::Disconnected => "network-wired-disconnected-symbolic",
        Glyph::Vpn(_) => return None,
    })
}

/// A padlock, for a Wi-Fi network that asks for a password or a login.
pub fn lock() -> icon::Handle {
    icon::from_svg_bytes(LOCK).symbolic(true)
}

/// A card with sliders, for a set of settings to choose.
pub fn profile() -> icon::Handle {
    icon::from_svg_bytes(PROFILE).symbolic(true)
}

/// A key, as COSMIC Settings shows for VPNs.
pub fn vpn(link: Link) -> icon::Handle {
    icon::from_svg_bytes(match link {
        Link::Up => VPN,
        Link::Connecting => VPN_CONNECTING,
        Link::NoInternet => VPN_NO_INTERNET,
    })
    .symbolic(true)
}

pub fn glyph(glyph: Glyph, size: u16) -> icon::Handle {
    match (name(glyph), glyph) {
        (Some(name), _) => icon::from_name(name).size(size).symbolic(true).handle(),
        (None, Glyph::Vpn(link)) => vpn(link),
        (None, _) => vpn(Link::Up),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signal_has_one_icon_for_the_panel_and_the_popup() {
        for strength in [0_u8, 30, 60, 90] {
            let glyph = Glyph::Wifi(Signal::from(strength), Link::Up);
            assert_eq!(name(glyph), Some(signal(strength)));
        }
    }

    #[test]
    fn only_the_vpn_icon_is_built_in() {
        assert_eq!(name(Glyph::Vpn(Link::Up)), None);
        assert_eq!(
            name(Glyph::Wired(Link::NoInternet)),
            Some("network-wired-no-route-symbolic")
        );
    }
}
