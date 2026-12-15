//! Draws the popup without a window or a VPN, from made-up devices, and saves it as pictures to
//! look at:
//!
//! ```sh
//! cargo run -p cosmic-vpn-applet --example snapshot -- /tmp/vpn-snapshots
//! ```

use std::path::Path;

use cosmic::Application as _;
use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_applet_update::InstallKind;
use cosmic_vpn_applet::app::{App, Message, Page, Section, Taildrop};
use cosmic_vpn_applet::config::Config;
use cosmic_vpn_applet::view;
use cosmic_vpn_core::{
    Connection, Device, ExitNode, Network, Peer, Profile, Status, Toggle, ToggleKey, VpnKind,
};
use cosmic_vpn_tailscale::{FileTarget, WaitingFile};

/// The width libcosmic gives an applet's popup, and the tallest it lets one grow.
const POPUP_WIDTH: f32 = 360.0;
const MAX_HEIGHT: f32 = 1000.0;
const SCALE: f32 = 2.0;

type Element<'a> = cosmic::Element<'a, Message>;

/// Draws an element at twice its size, as tall as it needs to be, and returns the pixels with
/// their width and height.
fn draw(element: Element<'_>, theme: &cosmic::Theme) -> (Vec<u8>, u32, u32) {
    let mut renderer = futures::executor::block_on(<cosmic::Renderer as Headless>::new(
        cosmic::font::default(),
        14.0.into(),
        None,
    ))
    .expect("a renderer that needs no window");
    let mut interface = UserInterface::build(
        element,
        Size::new(POPUP_WIDTH, MAX_HEIGHT),
        Cache::default(),
        &mut renderer,
    );
    let mut messages: Vec<Message> = Vec::new();
    let redraw = Event::Window(window::Event::RedrawRequested(std::time::Instant::now()));
    let _ = interface.update(
        &[redraw],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let ink: Color = theme.cosmic().on_bg_color().into();
    interface.draw(
        &mut renderer,
        theme,
        &Style {
            icon_color: ink,
            text_color: ink,
            scale_factor: f64::from(SCALE),
        },
        mouse::Cursor::Unavailable,
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (width, height) = (
        (POPUP_WIDTH * SCALE).round() as u32,
        (MAX_HEIGHT * SCALE).round() as u32,
    );
    let pixels = renderer.screenshot(Size::new(width, height), SCALE, Color::TRANSPARENT);
    let drawn: Vec<u8> = pixels
        .chunks_exact(width as usize * 4)
        .take_while(|row| row.iter().skip(3).step_by(4).any(|alpha| *alpha > 0))
        .flatten()
        .copied()
        .collect();
    let height = u32::try_from(drawn.len() / (width as usize * 4)).unwrap_or(height);
    (drawn, width, height)
}

fn save(path: &Path, (pixels, width, height): &(Vec<u8>, u32, u32)) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, *width, *height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(())
}

/// The popup as the panel frames it.
fn framed(content: Element<'_>) -> Element<'_> {
    widget::container(content)
        .width(Length::Fixed(POPUP_WIDTH))
        .style(|theme: &cosmic::Theme| {
            let cosmic = theme.cosmic();
            widget::container::Style {
                text_color: Some(cosmic.on_bg_color().into()),
                icon_color: Some(cosmic.on_bg_color().into()),
                background: Some(Background::Color(cosmic.bg_color().into())),
                border: Border {
                    radius: cosmic.corner_radii.radius_m.into(),
                    width: 1.0,
                    color: cosmic.bg_divider().into(),
                },
                ..widget::container::Style::default()
            }
        })
        .into()
}

fn peer(name: &str, ip: &str, os: Option<&str>, detail: Option<&str>, online: bool) -> Peer {
    Peer {
        id: name.to_owned(),
        name: name.to_owned(),
        ips: vec![ip.to_owned()],
        os: os.map(str::to_owned),
        detail: detail.map(str::to_owned),
        online,
        ..Peer::default()
    }
}

fn exit_node(name: &str, online: bool, selected: bool) -> ExitNode {
    ExitNode {
        id: name.to_owned(),
        name: name.to_owned(),
        online,
        selected,
    }
}

fn profile(name: &str, detail: Option<&str>, active: bool) -> Profile {
    Profile {
        id: name.to_owned(),
        name: name.to_owned(),
        detail: detail.map(str::to_owned),
        active,
    }
}

fn network(id: &str, range: &str, selected: bool) -> Network {
    Network {
        id: id.to_owned(),
        range: range.to_owned(),
        selected,
    }
}

fn toggles(keys: &[(ToggleKey, bool)]) -> Vec<Toggle> {
    keys.iter().map(|&(key, on)| Toggle { key, on }).collect()
}

fn this_device(ip: &str) -> Device {
    Device {
        name: "laptop".to_owned(),
        dns_name: None,
        ips: vec![ip.to_owned()],
    }
}

fn tailscale() -> Status {
    let linux = Some("linux");
    let home_server = Peer {
        is_exit_node: true,
        ..peer("home-server", "100.101.12.4", linux, Some("Direct"), true)
    };
    let relayed = Some("Relayed (fra)");
    Status {
        connection: Connection::Connected,
        network_name: Some("alex@example.com".to_owned()),
        device: Some(this_device("100.101.12.1")),
        peers: vec![
            home_server,
            peer("nas", "100.101.12.7", linux, Some("Direct"), true),
            peer("phone", "100.101.12.9", Some("android"), relayed, true),
            peer("desktop", "100.101.12.2", Some("windows"), None, false),
            peer("tablet", "100.101.12.11", Some("iOS"), None, false),
        ],
        exit_nodes: vec![
            exit_node("home-server", true, true),
            exit_node("office-gateway", true, false),
            exit_node("travel-router", false, false),
        ],
        profiles: vec![
            profile("alex@example.com", None, true),
            profile("alex@example.org", Some("example.org"), false),
        ],
        toggles: toggles(&[
            (ToggleKey::AcceptRoutes, true),
            (ToggleKey::AcceptDns, true),
            (ToggleKey::Ssh, false),
            (ToggleKey::BlockIncoming, false),
            (ToggleKey::ExitNodeAllowLan, true),
        ]),
        ..Status::new(VpnKind::Tailscale)
    }
}

fn netbird() -> Status {
    Status {
        connection: Connection::Connected,
        network_name: Some("netbird.example.com".to_owned()),
        device: Some(this_device("100.92.40.3")),
        peers: vec![
            peer(
                "build-runner",
                "100.92.40.21",
                None,
                Some("P2P, 9 ms"),
                true,
            ),
            peer("staging", "100.92.40.30", None, Some("P2P, 14 ms"), true),
            peer("test-bench", "100.92.40.44", None, None, false),
        ],
        networks: vec![
            network("office-lan", "10.20.0.0/16", true),
            network("lab", "10.30.8.0/24", true),
            network("intranet", "intranet.example.com", false),
        ],
        toggles: toggles(&[
            (ToggleKey::AcceptRoutes, true),
            (ToggleKey::AcceptDns, true),
            (ToggleKey::Ssh, false),
            (ToggleKey::BlockIncoming, false),
            (ToggleKey::BlockLan, true),
            (ToggleKey::LazyConnections, false),
        ]),
        ..Status::new(VpnKind::NetBird)
    }
}

fn taildrop() -> Taildrop {
    let file = |name: &str, size| WaitingFile {
        name: name.to_owned(),
        size,
    };
    let target = |name: &str, online| FileTarget {
        id: name.to_owned(),
        name: name.to_owned(),
        online,
    };
    Taildrop {
        files: vec![
            file("holiday-photos.zip", 48_200_000),
            file("boarding-pass.pdf", 214_000),
        ],
        targets: vec![
            target("home-server", true),
            target("nas", true),
            target("phone", true),
            target("desktop", false),
        ],
        loaded: true,
        ..Taildrop::default()
    }
}

/// The applet with both VPNs connected. Its first tasks are dropped, so it asks no daemon.
fn app(page: Page, open: &[(VpnKind, Section)]) -> App {
    let (mut app, _) = App::init(cosmic::app::Core::default(), ());
    app.page = page;
    app.open = open.iter().copied().collect();
    app.config = Config {
        taildrop_dir: "/home/alex/Downloads".to_owned(),
        ..Config::default()
    };
    app.update.kind = InstallKind::Other;
    app.taildrop = taildrop();
    for status in [tailscale(), netbird()] {
        if let Some(vpn) = app.vpns.get_mut(&status.kind) {
            vpn.installed = true;
            vpn.status = Some(status);
        }
    }
    app
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    use VpnKind::{NetBird, Tailscale};

    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;

    let account_and_options = [
        (Tailscale, Section::Profiles),
        (Tailscale, Section::Settings),
    ];
    let pictures = [
        ("devices", app(Page::Main, &[(Tailscale, Section::Devices)])),
        (
            "exit-nodes",
            app(Page::Main, &[(Tailscale, Section::ExitNodes)]),
        ),
        ("networks", app(Page::Main, &[(NetBird, Section::Networks)])),
        ("options", app(Page::Main, &account_and_options)),
        ("taildrop", app(Page::Taildrop, &[])),
        ("settings", app(Page::Settings, &[])),
    ];
    for (shade, theme) in [
        ("dark", cosmic::Theme::dark()),
        ("light", cosmic::Theme::light()),
    ] {
        for (name, app) in &pictures {
            save(
                &folder.join(format!("{name}-{shade}.png")),
                &draw(framed(view::popup(app)), &theme),
            )?;
        }
    }
    println!("saved to {}", folder.display());
    Ok(())
}
