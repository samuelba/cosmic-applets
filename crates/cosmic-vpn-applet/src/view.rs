//! What the popup shows: the VPNs, Taildrop, and the applet's settings.

use cosmic::Element;
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};
use cosmic_vpn_core::{Command, Connection, Error, Status, ToggleKey, VpnKind};
use cosmic_vpn_update::InstallKind;

use crate::app::{App, Message, PROJECT_URL, Page, Section, Vpn};

/// The tallest the device list grows before it scrolls.
const DEVICES_HEIGHT: f32 = 260.0;
/// How far list entries sit in from their heading.
const INDENT: f32 = 16.0;

type El<'a> = Element<'a, Message>;
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;

pub fn popup(app: &App) -> El<'_> {
    let page = match app.page {
        Page::Main => main_page(app),
        Page::Taildrop => taildrop_page(app),
        Page::Settings => settings_page(app),
    };
    widget::container(page).padding([8, 0]).into()
}

fn column(children: Vec<El<'_>>) -> El<'_> {
    widget::Column::with_children(children).into()
}

fn row(children: Vec<El<'_>>) -> Row<'_> {
    Row::with_children(children)
        .spacing(8)
        .align_y(Alignment::Center)
}

fn named_icon(name: &str) -> El<'static> {
    icon::from_name(name.to_owned()).size(16).icon().into()
}

fn heading_row<'a>(title: &'a str, back: bool, trailing: Option<El<'a>>) -> El<'a> {
    let mut parts: Vec<El<'a>> = Vec::new();
    if back {
        parts.push(
            widget::button::icon(icon::from_name("go-previous-symbolic"))
                .on_press(Message::Page(Page::Main))
                .into(),
        );
    }
    parts.push(text::heading(title).width(Length::Fill).into());
    if let Some(trailing) = trailing {
        parts.push(trailing);
    }
    padded_control(row(parts)).into()
}

fn caption_line(message: impl Into<String>) -> El<'static> {
    padded_control(text::caption(message.into()).width(Length::Fill)).into()
}

fn indented<'a>(content: impl Into<El<'a>>) -> El<'a> {
    row(vec![
        space::horizontal().width(INDENT).into(),
        content.into(),
    ])
    .into()
}

/// A row that folds a list open: a label, what is chosen, and an arrow.
fn expander(label: &str, value: String, open: bool, message: Message) -> El<'_> {
    menu_button(row(vec![
        text::body(label).into(),
        text::caption(value)
            .width(Length::Fill)
            .align_x(Alignment::End)
            .into(),
        named_icon(if open {
            "go-down-symbolic"
        } else {
            "go-next-symbolic"
        }),
    ]))
    .on_press(message)
    .into()
}

/// A choice in an unfolded list, with a check mark on the chosen one.
fn choice<'a>(
    label: String,
    detail: Option<String>,
    chosen: bool,
    message: Option<Message>,
) -> El<'a> {
    let mut parts: Vec<El<'a>> = vec![
        space::horizontal().width(INDENT).into(),
        text::body(label).width(Length::Fill).into(),
    ];
    if let Some(detail) = detail {
        parts.push(text::caption(detail).into());
    }
    parts.push(if chosen {
        named_icon("object-select-symbolic")
    } else {
        space::horizontal().width(16).into()
    });
    menu_button(row(parts)).on_press_maybe(message).into()
}

type OnToggle<'a> = Box<dyn Fn(bool) -> Message + 'a>;

fn toggle_line<'a>(label: &'a str, on: bool, message: Option<OnToggle<'a>>) -> El<'a> {
    padded_control(row(vec![
        text::body(label).width(Length::Fill).into(),
        toggler(on).on_toggle_maybe(message).into(),
    ]))
    .into()
}

fn main_page(app: &App) -> El<'_> {
    let settings = widget::button::icon(icon::from_name("emblem-system-symbolic"))
        .on_press(Message::Page(Page::Settings))
        .into();
    let mut items: Vec<El<'_>> = vec![heading_row("VPN", false, Some(settings))];
    items.extend(update_rows(app));

    let vpns = app.visible();
    if vpns.is_empty() {
        items.push(padded_control(divider::horizontal::default()).into());
        items.push(caption_line(nothing_to_show(app)));
    }
    for vpn in vpns {
        items.push(padded_control(divider::horizontal::default()).into());
        items.extend(vpn_section(app, vpn));
    }
    if let Some(copied) = &app.copied {
        items.push(padded_control(divider::horizontal::default()).into());
        items.push(caption_line(format!("Copied {copied}")));
    }
    column(items)
}

fn nothing_to_show(app: &App) -> &'static str {
    if app.vpns.values().any(|vpn| vpn.installed) {
        "Every VPN is hidden. Show them again in the settings."
    } else {
        "Neither Tailscale nor NetBird is installed. Install one, then open this again."
    }
}

fn update_rows(app: &App) -> Vec<El<'_>> {
    let update = &app.update;
    let mut rows = Vec::new();
    if let Some(version) = app.restart_pending() {
        rows.push(
            padded_control(row(vec![
                text::body(format!("Version {version} is installed."))
                    .width(Length::Fill)
                    .into(),
                widget::button::suggested("Restart")
                    .on_press(Message::Restart)
                    .into(),
            ]))
            .into(),
        );
        return rows;
    }
    let Some(release) = &update.available else {
        return rows;
    };
    let title = format!("Version {} is available", release.version);
    match &update.kind {
        InstallKind::Script { .. } => {
            let label = if update.installing {
                "Updating…"
            } else {
                "Update"
            };
            rows.push(
                padded_control(row(vec![
                    text::body(title).width(Length::Fill).into(),
                    widget::button::suggested(label)
                        .on_press_maybe((!update.installing).then_some(Message::InstallUpdate))
                        .into(),
                ]))
                .into(),
            );
        }
        InstallKind::Repository { command } => {
            rows.push(caption_line(title));
            rows.push(caption_line(format!(
                "Your package manager brings it: {command}"
            )));
        }
        InstallKind::Other => {
            rows.push(
                padded_control(row(vec![
                    text::body(title).width(Length::Fill).into(),
                    widget::button::standard("Release notes")
                        .on_press(Message::OpenUrl(release.url.clone()))
                        .into(),
                ]))
                .into(),
            );
        }
    }
    if let Some(error) = &update.error {
        rows.push(caption_line(format!("The update failed: {error}")));
    }
    rows
}

fn subtitle(vpn: &Vpn) -> String {
    if vpn.unavailable.is_some() {
        return "Not running".to_owned();
    }
    let Some(status) = &vpn.status else {
        return "…".to_owned();
    };
    match &status.network_name {
        Some(network) if status.connection.is_on() => {
            format!("{} · {network}", status.connection.label())
        }
        _ => status.connection.label().to_owned(),
    }
}

fn vpn_section<'a>(app: &'a App, vpn: &'a Vpn) -> Vec<El<'a>> {
    let kind = vpn.kind;
    let on = vpn.connection().is_some_and(Connection::is_on);
    let can_toggle = !vpn.busy && vpn.status.is_some();
    let toggle = toggler(on).on_toggle_maybe(can_toggle.then_some(move |on: bool| {
        Message::Run(
            kind,
            if on {
                Command::Connect
            } else {
                Command::Disconnect
            },
        )
    }));
    let mut items: Vec<El<'a>> = vec![
        padded_control(row(vec![
            column(vec![
                text::heading(kind.name()).into(),
                text::caption(subtitle(vpn)).into(),
            ]),
            space::horizontal().width(Length::Fill).into(),
            toggle.into(),
        ]))
        .into(),
    ];

    if let Some(error) = &vpn.unavailable {
        items.push(caption_line(error.to_string()));
        return items;
    }
    if let Some(error) = &vpn.notice {
        items.push(problem(kind, error, true));
    }
    let Some(status) = &vpn.status else {
        return items;
    };
    if vpn.notice.is_none()
        && let Some(limited) = &status.limited
    {
        items.push(problem(kind, limited, false));
    }

    match &status.connection {
        Connection::NeedsLogin { url } => {
            let message = url
                .clone()
                .map_or(Message::Run(kind, Command::Login), Message::OpenUrl);
            items.push(
                menu_button(text::body("Sign in…"))
                    .on_press_maybe((!vpn.busy).then_some(message))
                    .into(),
            );
        }
        Connection::NeedsApproval => {
            items.push(caption_line(
                "An admin of your network has to approve this device.",
            ));
        }
        _ => {}
    }
    for warning in &status.warnings {
        items.push(caption_line(warning.clone()));
    }

    if status.connection == Connection::Connected {
        if let Some(device) = &status.device {
            let ip = device.ips.first().cloned();
            items.push(
                menu_button(row(vec![
                    text::body("This device").into(),
                    text::caption(ip.clone().unwrap_or_else(|| device.name.clone()))
                        .width(Length::Fill)
                        .align_x(Alignment::End)
                        .into(),
                    named_icon("edit-copy-symbolic"),
                ]))
                .on_press_maybe(ip.map(Message::Copy))
                .into(),
            );
        }
        items.extend(exit_nodes(app, vpn, status));
        items.extend(networks(app, vpn, status));
        items.extend(devices(app, kind, status));
        if kind == VpnKind::Tailscale {
            items.push(
                menu_button(row(vec![
                    text::body("Taildrop").width(Length::Fill).into(),
                    named_icon("go-next-symbolic"),
                ]))
                .on_press(Message::Page(Page::Taildrop))
                .into(),
            );
        }
    }
    items.extend(profiles(app, vpn, status));
    items.extend(options(app, vpn, status));
    items
}

/// A refusal or failure, with the fix when there is one.
fn problem(kind: VpnKind, error: &Error, dismissable: bool) -> El<'static> {
    let mut buttons: Vec<El<'static>> = Vec::new();
    if let Error::PermissionDenied { fix: Some(fix), .. } = error {
        buttons.push(
            widget::button::suggested(fix.label.clone())
                .on_press(Message::Fix(kind, fix.clone()))
                .into(),
        );
    }
    if dismissable {
        buttons.push(
            widget::button::standard("Dismiss")
                .on_press(Message::Dismiss(kind))
                .into(),
        );
    }
    let mut parts: Vec<El<'static>> = vec![
        row(vec![
            named_icon("dialog-warning-symbolic"),
            text::caption(error.to_string()).width(Length::Fill).into(),
        ])
        .into(),
    ];
    if !buttons.is_empty() {
        parts.push(row(buttons).into());
    }
    padded_control(widget::Column::with_children(parts).spacing(8)).into()
}

fn exit_nodes<'a>(app: &'a App, vpn: &'a Vpn, status: &'a Status) -> Vec<El<'a>> {
    if status.exit_nodes.is_empty() {
        return Vec::new();
    }
    let kind = vpn.kind;
    let open = app.open.contains(&(kind, Section::ExitNodes));
    let chosen = status.selected_exit_node();
    let mut items = vec![expander(
        "Exit node",
        chosen.map_or_else(|| "None".to_owned(), |node| node.name.clone()),
        open,
        Message::Toggle(kind, Section::ExitNodes),
    )];
    if !open {
        return items;
    }
    let busy = vpn.busy;
    items.push(choice(
        "None".to_owned(),
        None,
        chosen.is_none(),
        (!busy).then_some(Message::Run(kind, Command::SetExitNode(None))),
    ));
    for node in &status.exit_nodes {
        items.push(choice(
            node.name.clone(),
            (!node.online).then(|| "Offline".to_owned()),
            node.selected,
            (!busy && !node.selected)
                .then(|| Message::Run(kind, Command::SetExitNode(Some(node.id.clone())))),
        ));
    }
    if let Some(on) = status.toggle(ToggleKey::ExitNodeAllowLan) {
        let message = (!busy).then(|| -> OnToggle<'a> {
            Box::new(move |on| {
                Message::Run(kind, Command::SetToggle(ToggleKey::ExitNodeAllowLan, on))
            })
        });
        items.push(indented(toggle_line(
            ToggleKey::ExitNodeAllowLan.label(),
            on,
            message,
        )));
    }
    items
}

fn networks<'a>(app: &'a App, vpn: &'a Vpn, status: &'a Status) -> Vec<El<'a>> {
    if status.networks.is_empty() {
        return Vec::new();
    }
    let kind = vpn.kind;
    let open = app.open.contains(&(kind, Section::Networks));
    let on = status
        .networks
        .iter()
        .filter(|network| network.selected)
        .count();
    let mut items = vec![expander(
        "Networks",
        format!("{on} of {}", status.networks.len()),
        open,
        Message::Toggle(kind, Section::Networks),
    )];
    if !open {
        return items;
    }
    for network in &status.networks {
        let id = network.id.clone();
        let on_toggle = (!vpn.busy).then_some(move |selected| {
            Message::Run(
                kind,
                Command::SetNetwork {
                    id: id.clone(),
                    selected,
                },
            )
        });
        items.push(indented(padded_control(row(vec![
            column(vec![
                text::body(network.id.clone()).into(),
                text::caption(network.range.clone()).into(),
            ]),
            space::horizontal().width(Length::Fill).into(),
            toggler(network.selected).on_toggle_maybe(on_toggle).into(),
        ]))));
    }
    items
}

fn devices<'a>(app: &'a App, kind: VpnKind, status: &'a Status) -> Vec<El<'a>> {
    if status.peers.is_empty() {
        return Vec::new();
    }
    let open = app.open.contains(&(kind, Section::Devices));
    let mut items = vec![expander(
        "Devices",
        format!("{} of {} online", status.online_peers(), status.peers.len()),
        open,
        Message::Toggle(kind, Section::Devices),
    )];
    if !open {
        return items;
    }
    let rows: Vec<El<'a>> = status
        .peers
        .iter()
        .map(|peer| {
            let ip = peer.ips.first().cloned();
            let detail = [
                peer.detail.clone(),
                peer.is_exit_node.then(|| "exit node".to_owned()),
                peer.os.clone(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            let mut name: Vec<El<'a>> = vec![text::body(peer.name.clone()).into()];
            if !detail.is_empty() {
                name.push(text::caption(detail).into());
            }
            menu_button(row(vec![
                space::horizontal().width(INDENT).into(),
                text::body(if peer.online { "●" } else { "○" }).into(),
                widget::Column::with_children(name)
                    .width(Length::Fill)
                    .into(),
                text::caption(ip.clone().unwrap_or_default()).into(),
            ]))
            .on_press_maybe(ip.map(Message::Copy))
            .into()
        })
        .collect();
    let count = u16::try_from(rows.len()).unwrap_or(u16::MAX);
    let height = DEVICES_HEIGHT.min(48.0 * f32::from(count));
    items.push(
        widget::scrollable(widget::Column::with_children(rows))
            .height(Length::Fixed(height))
            .into(),
    );
    items
}

fn profiles<'a>(app: &'a App, vpn: &'a Vpn, status: &'a Status) -> Vec<El<'a>> {
    if status.profiles.len() < 2 {
        return Vec::new();
    }
    let kind = vpn.kind;
    let open = app.open.contains(&(kind, Section::Profiles));
    let label = match kind {
        VpnKind::Tailscale => "Account",
        VpnKind::NetBird => "Profile",
    };
    let active = status
        .profiles
        .iter()
        .find(|profile| profile.active)
        .map_or_else(String::new, |profile| profile.name.clone());
    let mut items = vec![expander(
        label,
        active,
        open,
        Message::Toggle(kind, Section::Profiles),
    )];
    if !open {
        return items;
    }
    for profile in &status.profiles {
        items.push(choice(
            profile.name.clone(),
            profile.detail.clone(),
            profile.active,
            (!vpn.busy && !profile.active)
                .then(|| Message::Run(kind, Command::SwitchProfile(profile.id.clone()))),
        ));
    }
    items
}

fn options<'a>(app: &'a App, vpn: &'a Vpn, status: &'a Status) -> Vec<El<'a>> {
    let toggles: Vec<_> = status
        .toggles
        .iter()
        // Shown with the exit nodes.
        .filter(|toggle| toggle.key != ToggleKey::ExitNodeAllowLan)
        .collect();
    if toggles.is_empty() {
        return Vec::new();
    }
    let kind = vpn.kind;
    let open = app.open.contains(&(kind, Section::Settings));
    let mut items = vec![expander(
        "Options",
        String::new(),
        open,
        Message::Toggle(kind, Section::Settings),
    )];
    if !open {
        return items;
    }
    if kind == VpnKind::NetBird && status.connection.is_on() {
        items.push(indented(caption_line(
            "NetBird reconnects to apply a change.",
        )));
    }
    for toggle in toggles {
        let key = toggle.key;
        let message = (!vpn.busy).then(|| -> OnToggle<'a> {
            Box::new(move |on| Message::Run(kind, Command::SetToggle(key, on)))
        });
        items.push(indented(toggle_line(key.label(), toggle.on, message)));
    }
    items
}

fn taildrop_page(app: &App) -> El<'_> {
    let drop = &app.taildrop;
    let refresh = widget::button::icon(icon::from_name("view-refresh-symbolic"))
        .on_press(Message::TaildropLoad)
        .into();
    let mut items: Vec<El<'_>> = vec![heading_row("Taildrop", true, Some(refresh))];
    if let Some(message) = &drop.message {
        items.push(caption_line(message.clone()));
    }

    items.push(padded_control(divider::horizontal::default()).into());
    let mut inbox: Vec<El<'_>> = vec![text::body("Received").width(Length::Fill).into()];
    if drop.files.len() > 1 {
        inbox.push(
            widget::button::standard("Save all")
                .on_press_maybe((!drop.working).then_some(Message::TaildropSave(None)))
                .into(),
        );
    }
    items.push(padded_control(row(inbox)).into());
    if drop.files.is_empty() {
        let empty = if drop.loaded {
            "No files are waiting."
        } else {
            "…"
        };
        items.push(indented(caption_line(empty)));
    }
    for file in &drop.files {
        let idle = !drop.working;
        items.push(indented(padded_control(row(vec![
            column(vec![
                text::body(file.name.clone()).into(),
                text::caption(human_size(file.size)).into(),
            ]),
            space::horizontal().width(Length::Fill).into(),
            widget::button::icon(icon::from_name("user-trash-symbolic"))
                .on_press_maybe(idle.then(|| Message::TaildropDelete(file.name.clone())))
                .into(),
            widget::button::standard("Save")
                .on_press_maybe(idle.then(|| Message::TaildropSave(Some(file.name.clone()))))
                .into(),
        ]))));
    }
    items.push(
        menu_button(row(vec![
            text::caption(format!("Saves to {}", app.config.taildrop_dir().display()))
                .width(Length::Fill)
                .into(),
            named_icon("folder-open-symbolic"),
        ]))
        .on_press(Message::TaildropOpenFolder)
        .into(),
    );

    items.push(padded_control(divider::horizontal::default()).into());
    items.push(padded_control(text::body("Send to")).into());
    if drop.targets.is_empty() {
        let empty = if drop.loaded {
            "None of your devices takes files right now."
        } else {
            "…"
        };
        items.push(indented(caption_line(empty)));
    }
    for target in &drop.targets {
        items.push(choice(
            target.name.clone(),
            (!target.online).then(|| "Offline".to_owned()),
            false,
            (!drop.working).then(|| Message::TaildropPick {
                target: target.id.clone(),
                name: target.name.clone(),
            }),
        ));
    }
    column(items)
}

fn settings_page(app: &App) -> El<'_> {
    let mut items: Vec<El<'_>> = vec![heading_row("Settings", true, None)];
    for vpn in app.vpns.values() {
        let kind = vpn.kind;
        let label = match kind {
            VpnKind::Tailscale => "Show Tailscale",
            VpnKind::NetBird => "Show NetBird",
        };
        items.push(toggle_line(
            label,
            app.config.shows(kind),
            Some(Box::new(move |show| Message::SetShow(kind, show))),
        ));
        if !vpn.installed {
            items.push(indented(caption_line(format!("{kind} is not installed."))));
        }
    }
    items.push(padded_control(divider::horizontal::default()).into());
    items.push(toggle_line(
        "Look for updates",
        app.config.check_updates,
        Some(Box::new(Message::SetCheckUpdates)),
    ));
    items.push(
        menu_button(row(vec![
            column(vec![
                text::body("Taildrop saves to").into(),
                text::caption(app.config.taildrop_dir().display().to_string()).into(),
            ]),
            space::horizontal().width(Length::Fill).into(),
            text::caption("Change…").into(),
        ]))
        .on_press(Message::TaildropPickFolder)
        .into(),
    );
    items.push(padded_control(divider::horizontal::default()).into());
    items.push(
        menu_button(row(vec![
            text::caption(format!("VPN applet {}", cosmic_vpn_update::CURRENT_VERSION))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    );
    column(items)
}

#[allow(clippy::cast_precision_loss)]
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_well() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(1500), "1.5 KB");
        assert_eq!(human_size(2_500_000), "2.5 MB");
        assert_eq!(human_size(7_000_000_000_000_000), "7000.0 TB");
    }
}
