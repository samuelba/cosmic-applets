//! Draws the popup and the panel button without a window or a network, from made-up connections,
//! and saves them as pictures to look at:
//!
//! ```sh
//! cargo run -p cosmic-network-applet --example snapshot -- /tmp/network-snapshots
//! ```

use std::path::Path;

use cosmic::Application as _;
use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_applet_update::InstallKind;
use cosmic_network_applet::app::{App, Fold, Message, Page};
use cosmic_network_applet::config::Config;
use cosmic_network_applet::forms::{JoinForm, PromptForm, Typed};
use cosmic_network_applet::view;
use cosmic_network_core::{
    Addresses, Choice, Field, Interface, InterfaceKind, Network, Overview, Radios, Security, Ssid,
    Status, Vpn, Wanted, panel,
};
use cosmic_network_manager::Prompt;

/// The width libcosmic gives an applet's popup, and the tallest it lets one grow.
const POPUP_WIDTH: f32 = 360.0;
const MAX_HEIGHT: f32 = 1000.0;
const SCALE: f32 = 2.0;

const DOCK: &str = "/device/dock";
const WIFI: &str = "/device/wifi";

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

/// The content as the panel frames it.
fn framed(content: Element<'_>, width: Length) -> Element<'_> {
    widget::container(content)
        .width(width)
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

fn choice(name: &str, active: bool) -> Choice {
    Choice {
        profile: format!("/profile/{name}"),
        uuid: name.to_owned(),
        name: name.to_owned(),
        active,
        usable: true,
    }
}

fn network(ssid: &str, security: Security, strength: u8, saved: &[&str]) -> Network {
    Network {
        ssid: Ssid::from(ssid),
        security,
        access_point: format!("/ap/{ssid}"),
        strength,
        active: false,
        saved: saved.iter().map(|name| choice(name, false)).collect(),
    }
}

fn addresses(ip4: &str, gateway: &str) -> Addresses {
    Addresses {
        ip4: vec![ip4.to_owned()],
        ip6: vec![
            "2001:db8:a903:8162:9d1f:ced9:39ff:7bda".to_owned(),
            "fe80::c635:34bc:309a:7026".to_owned(),
        ],
        gateway: Some(gateway.to_owned()),
        dns: vec![gateway.to_owned()],
    }
}

fn dock() -> Interface {
    Interface {
        device: DOCK.to_owned(),
        name: "enp5s0".to_owned(),
        kind: InterfaceKind::Wired,
        physical: true,
        status: Status::Connected,
        connection: Some("Office".to_owned()),
        profiles: vec![
            choice("Office", true),
            choice("Lab, fixed address", false),
            choice("Share to other devices", false),
        ],
        networks: Vec::new(),
        speed_mbps: 2500,
        strength: None,
        hw_address: "02:00:5E:10:00:24".to_owned(),
        addresses: addresses("10.20.0.24", "10.20.0.1"),
        primary: true,
    }
}

fn wifi() -> Interface {
    let home = Network {
        active: true,
        saved: vec![choice("Birdsong", true)],
        ..network("Birdsong", Security::Psk, 88, &[])
    };
    Interface {
        device: WIFI.to_owned(),
        name: "wlp2s0".to_owned(),
        kind: InterfaceKind::Wifi,
        physical: true,
        status: Status::Connected,
        connection: Some("Birdsong".to_owned()),
        profiles: vec![choice("Birdsong", true), choice("Phone", false)],
        networks: vec![
            home,
            network("Phone", Security::Psk, 71, &["Phone"]),
            network("Campus", Security::Enterprise, 64, &[]),
            network("Corner Café", Security::Open, 52, &[]),
            network("Upstairs", Security::Sae, 33, &[]),
        ],
        speed_mbps: 866,
        strength: Some(88),
        hw_address: "02:00:5E:10:00:25".to_owned(),
        addresses: addresses("192.168.7.12", "192.168.7.1"),
        primary: false,
    }
}

fn vpn(name: &str, address: Option<&str>) -> Vpn {
    Vpn {
        profile: format!("/profile/{name}"),
        uuid: name.to_owned(),
        name: name.to_owned(),
        status: address.map_or(Status::Disconnected, |_| Status::Connected),
        active: address.map(|_| format!("/active/{name}")),
        addresses: Addresses {
            ip4: address.map(str::to_owned).into_iter().collect(),
            ..Addresses::default()
        },
        primary: false,
    }
}

fn overview() -> Overview {
    Overview {
        running: true,
        has_wifi: true,
        wifi_enabled: true,
        wifi_hardware_enabled: true,
        radios: Radios {
            wifi: Some(true),
            bluetooth: Some(true),
            wwan: None,
        },
        interfaces: vec![dock(), wifi()],
        vpns: vec![vpn("Work VPN", Some("10.8.0.6")), vpn("Home", None)],
        ..Overview::default()
    }
}

/// The applet with made-up connections. Its first tasks are dropped, so it asks no one.
fn app(open: &[Fold]) -> App {
    let (mut app, _) = App::init(cosmic::app::Core::default(), ());
    app.config = Config::default();
    app.update.kind = InstallKind::Other;
    app.overview = Some(overview());
    app.open = open.iter().cloned().collect();
    app
}

fn unplugged() -> App {
    let mut app = app(&[Fold::Interface(DOCK.to_owned())]);
    let mut dock = dock();
    dock.status = Status::Unplugged;
    dock.connection = None;
    dock.addresses = Addresses::default();
    dock.speed_mbps = 0;
    for profile in &mut dock.profiles {
        profile.active = false;
        profile.usable = false;
    }
    if let Some(overview) = &mut app.overview {
        overview.interfaces[0] = dock;
    }
    app
}

/// A cable straight to another device, with no router to give an address.
fn direct() -> App {
    let mut app = app(&[Fold::Interface(DOCK.to_owned())]);
    if let Some(overview) = &mut app.overview {
        overview.interfaces[0].addresses = Addresses {
            ip6: vec!["fe80::c635:34bc:309a:7026".to_owned()],
            ..Addresses::default()
        };
    }
    app
}

fn joining(ssid: &str) -> App {
    let mut app = app(&[Fold::Others(WIFI.to_owned())]);
    app.join = wifi()
        .networks
        .into_iter()
        .find(|network| network.ssid == Ssid::from(ssid))
        .map(|network| JoinForm::new(WIFI.to_owned(), network));
    app
}

fn asked() -> App {
    let mut app = app(&[]);
    let mut form = PromptForm::new(Prompt {
        id: 1,
        profile: "/profile/Home".to_owned(),
        uuid: "Home".to_owned(),
        name: "Home".to_owned(),
        wanted: Wanted {
            fields: vec![Field {
                key: "password".to_owned(),
                label: "Password".to_owned(),
                hidden: true,
            }],
            message: None,
        },
        user: None,
        rejected: true,
    });
    form.values
        .insert("password".to_owned(), Typed("made-up".to_owned()));
    app.prompts.push(form);
    app
}

fn settings() -> App {
    let mut app = app(&[]);
    app.page = Page::Settings;
    app
}

fn bar(overview: &Overview) -> Element<'static> {
    let core = cosmic::app::Core::default();
    let button = view::panel::button(&panel::glyphs(overview), None, &core.applet);
    framed(button.into(), Length::Shrink)
}

/// The panel button with everything up, and with less and less.
fn bars() -> Element<'static> {
    let everything = overview();
    let without_vpn = Overview {
        vpns: Vec::new(),
        ..overview()
    };
    let only = |interface| Overview {
        interfaces: vec![interface],
        vpns: Vec::new(),
        ..overview()
    };
    let nothing = Overview {
        interfaces: Vec::new(),
        vpns: Vec::new(),
        ..overview()
    };
    widget::Column::with_children([
        bar(&everything),
        bar(&without_vpn),
        bar(&only(dock())),
        bar(&only(wifi())),
        bar(&nothing),
    ])
    .into()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;

    let pictures = [
        ("main", app(&[])),
        ("profiles", app(&[Fold::Interface(DOCK.to_owned())])),
        ("unplugged", unplugged()),
        ("direct", direct()),
        ("wifi", app(&[Fold::Interface(WIFI.to_owned())])),
        ("networks", app(&[Fold::Others(WIFI.to_owned())])),
        ("password", joining("Upstairs")),
        ("enterprise", joining("Campus")),
        ("vpn-password", asked()),
        ("settings", settings()),
    ];
    for (shade, theme) in [
        ("dark", cosmic::Theme::dark()),
        ("light", cosmic::Theme::light()),
    ] {
        for (name, app) in &pictures {
            save(
                &folder.join(format!("{name}-{shade}.png")),
                &draw(framed(view::popup(app), Length::Fixed(POPUP_WIDTH)), &theme),
            )?;
        }
        save(
            &folder.join(format!("panel-{shade}.png")),
            &draw(bars(), &theme),
        )?;
    }
    println!("saved to {}", folder.display());
    Ok(())
}
