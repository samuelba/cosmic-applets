//! What the editor shows: the menu as a tree on the left, the selected item's form on the right,
//! or a picker of icons or applications in its place.

use std::borrow::Cow;

use cosmic::Element;
use cosmic::iced::{Alignment, Background, Color, Length};
use cosmic::widget::{self, button, divider, icon, settings, space, text};
use cosmic_command_core::tree::Path;
use cosmic_command_core::{
    Command, Item, Kind, Notify, Open, ShowOutcome, Tint, Toggle, ToggleState,
};

use super::draft::{Change, Choice, Text, seconds_text};
use super::picker::{self, Picking};
use super::{Editor, Message, Trial, can_try};
use crate::icons;

type El<'a> = Element<'a, Message>;
type Col<'a> = widget::Column<'a, Message, cosmic::Theme, cosmic::Renderer>;

const KINDS: [&str; 8] = [
    "Command",
    "Web page",
    "File or folder",
    "Application",
    "Copy text",
    "Toggle",
    "Submenu",
    "Separator",
];
const TINTS: [&str; 5] = ["The theme's", "Accent", "Success", "Warning", "Destructive"];
const NOTIFY: [&str; 3] = ["When it fails", "When it ends", "Never"];
const NOTIFIES: [Notify; 3] = [Notify::Error, Notify::Always, Notify::Never];
const OUTCOME: [&str; 3] = ["Always", "When it fails", "Never"];
const OUTCOMES: [ShowOutcome; 3] = [ShowOutcome::Always, ShowOutcome::Error, ShowOutcome::Never];
/// How far each level of the tree sits in.
const INDENT: f32 = 20.0;
const TREE_WIDTH: f32 = 320.0;
const FORM_WIDTH: f32 = 720.0;
/// What an empty interval field shows: the interval it stands for.
const EVERY_PLACEHOLDER: &str = "30";
/// How many applications the picker shows at once.
const APPS_SHOWN: usize = 200;

pub fn header_end(editor: &Editor) -> Vec<El<'_>> {
    let draft = &editor.draft;
    let mut ends = vec![
        icon_button(
            "edit-undo-symbolic",
            "Undo (Ctrl+Z)",
            draft.can_undo().then_some(Message::Undo),
        ),
        icon_button(
            "edit-redo-symbolic",
            "Redo (Ctrl+Shift+Z)",
            draft.can_redo().then_some(Message::Redo),
        ),
        icon_button(
            "document-open-symbolic",
            "Import a menu…",
            Some(Message::Import),
        ),
        icon_button(
            "document-save-as-symbolic",
            "Export the menu…",
            Some(Message::Export),
        ),
    ];
    if draft.dirty()
        && let Some(problem) = editor.problem()
    {
        ends.push(
            widget::tooltip(
                widget::container(icons::tinted_icon(
                    "dialog-warning-symbolic",
                    Some(Tint::Warning),
                    16,
                ))
                .padding(8),
                text::caption(format!("Not saved yet: {problem}")),
                widget::tooltip::Position::Bottom,
            )
            .into(),
        );
    }
    ends.push(
        button::suggested("Save")
            .on_press_maybe(editor.can_save().then_some(Message::Save))
            .into(),
    );
    ends
}

pub fn view(editor: &Editor) -> El<'_> {
    let right = match editor.picking {
        Some(Picking::Icon) => icon_picker(editor),
        Some(Picking::App) => app_picker(editor),
        None => form(editor),
    };
    let body = widget::row::with_children(vec![
        tree_pane(editor),
        widget::scrollable(
            widget::container(right)
                .max_width(FORM_WIDTH)
                .padding([16, 24]),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
    ])
    .spacing(8)
    .height(Length::Fill);
    let banners = banners(editor);
    let gap = if banners.is_empty() { 0 } else { 8 };
    // The banners keep a column of their own so that one coming or going does not move the
    // body in the widget tree, which would drop the focus of the field being typed in.
    let content = widget::column::with_children(vec![
        widget::column::with_children(banners)
            .spacing(8)
            .padding([0, 0, gap, 0])
            .into(),
        body.into(),
    ])
    .padding([0, 8, 8, 8]);
    widget::toaster(&editor.toasts, content)
}

/// What needs deciding or knowing before going on: a file that did not load, and a change to it
/// elsewhere.
fn banners(editor: &Editor) -> Vec<El<'_>> {
    let mut banners = Vec::new();
    if editor.outside {
        banners.push(banner(
            "dialog-warning-symbolic",
            Some(Tint::Warning),
            "The file changed elsewhere while you edited it here.".to_owned(),
            vec![
                button::text("Load it")
                    .on_press(Message::LoadOutside)
                    .into(),
                button::text("Keep mine").on_press(Message::KeepMine).into(),
            ],
        ));
    }
    if let Some(problem) = &editor.load_problem {
        banners.push(banner(
            "dialog-error-symbolic",
            Some(Tint::Destructive),
            problem.clone(),
            vec![icon_button(
                "window-close-symbolic",
                "Dismiss",
                Some(Message::DismissLoadProblem),
            )],
        ));
    }
    banners
}

fn banner<'a>(symbol: &str, tint: Option<Tint>, words: String, actions: Vec<El<'a>>) -> El<'a> {
    let mut parts = vec![
        icons::tinted_icon(symbol, tint, 16),
        text::body(words).width(Length::Fill).into(),
    ];
    parts.extend(actions);
    widget::container(
        widget::row::with_children(parts)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .class(cosmic::theme::Container::Card)
    .width(Length::Fill)
    .into()
}

fn icon_button<'a>(name: &str, tip: &'static str, message: Option<Message>) -> El<'a> {
    widget::tooltip(
        button::icon(icon::from_name(name.to_owned())).on_press_maybe(message),
        text::caption(tip),
        widget::tooltip::Position::Bottom,
    )
    .into()
}

fn tree_pane(editor: &Editor) -> El<'_> {
    let draft = &editor.draft;
    let rows: Vec<El<'_>> = draft
        .rows()
        .into_iter()
        .map(|(path, item)| {
            let selected = draft.selected.as_ref() == Some(&path);
            tree_row(path, item, selected)
        })
        .collect();
    let list: El<'_> = if rows.is_empty() {
        widget::container(text::body("The menu is empty. Add something to it."))
            .padding(16)
            .into()
    } else {
        widget::scrollable(
            widget::column::with_children(rows)
                .spacing(2)
                .padding([0, 8, 0, 0]),
        )
        .height(Length::Fill)
        .into()
    };
    let chosen = draft.selected.is_some();
    let act = |message: Message| chosen.then_some(message);
    let toolbar = widget::row::with_children(vec![
        button::text("Add")
            .leading_icon(icon::from_name("list-add-symbolic"))
            .on_press(Message::ShowAdd(!editor.adding))
            .into(),
        space::horizontal().into(),
        icon_button(
            "go-up-symbolic",
            "Move up (Alt+Up)",
            act(Message::Shift(false)),
        ),
        icon_button(
            "go-down-symbolic",
            "Move down (Alt+Down)",
            act(Message::Shift(true)),
        ),
        icon_button(
            "format-indent-less-symbolic",
            "Out of its submenu (Alt+Left)",
            act(Message::Outdent),
        ),
        icon_button(
            "format-indent-more-symbolic",
            "Into the submenu above (Alt+Right)",
            act(Message::Indent),
        ),
        icon_button(
            "edit-copy-symbolic",
            "Duplicate (Ctrl+D)",
            act(Message::Duplicate),
        ),
        icon_button(
            "user-trash-symbolic",
            "Delete (Delete)",
            act(Message::Remove),
        ),
    ])
    .spacing(2)
    .align_y(Alignment::Center);
    let mut parts = vec![list];
    if editor.adding {
        parts.push(add_choices());
    }
    parts.push(divider::horizontal::default().into());
    parts.push(toolbar.into());
    widget::container(
        widget::column::with_children(parts)
            .spacing(8)
            .height(Length::Fill),
    )
    .padding(8)
    .width(Length::Fixed(TREE_WIDTH))
    .height(Length::Fill)
    .class(cosmic::theme::Container::Card)
    .into()
}

/// The kinds to add, in two columns that line up.
fn add_choices() -> El<'static> {
    let mut rows: Vec<El<'static>> =
        vec![text::caption_heading("Add after the selection, or into a selected submenu").into()];
    for pair in Choice::ALL.chunks(2) {
        let cells: Vec<El<'static>> = pair
            .iter()
            .map(|&choice| {
                let symbol = icons::kind_icon(&choice.item().kind)
                    .unwrap_or("view-more-horizontal-symbolic");
                widget::container(
                    button::text(choice.name())
                        .leading_icon(icon::from_name(symbol))
                        .on_press(Message::Add(choice)),
                )
                .width(Length::FillPortion(1))
                .into()
            })
            .collect();
        rows.push(widget::row::with_children(cells).spacing(4).into());
    }
    widget::column::with_children(rows).spacing(4).into()
}

fn tree_row(path: Path, item: &Item, selected: bool) -> El<'static> {
    let depth = path.len().saturating_sub(1);
    let words = if item.is_separator() {
        if item.label.trim().is_empty() {
            "Separator".to_owned()
        } else {
            format!("Separator · {}", item.label.trim())
        }
    } else if item.label.trim().is_empty() {
        "No label".to_owned()
    } else {
        item.label.clone()
    };
    let label = if item.is_separator() || item.hidden {
        text::body(words).class(cosmic::theme::Text::Color(dim()))
    } else {
        text::body(words)
    };
    #[allow(clippy::cast_precision_loss)]
    let mut parts = vec![
        space::horizontal().width(INDENT * depth as f32).into(),
        icons::item_icon(item, 16),
        label.width(Length::Fill).into(),
    ];
    if item.hidden {
        parts.push(icons::tinted_icon("user-invisible-symbolic", None, 16));
    }
    button::custom(
        widget::row::with_children(parts)
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 10])
    .class(row_class(selected))
    .on_press(Message::Select(path))
    .into()
}

/// The color of what is not shown in the menu as it is.
fn dim() -> Color {
    Color::from_rgba(0.5, 0.5, 0.5, 1.0)
}

/// A tree row: tinted with the accent when selected, lit while the pointer is on it.
fn row_class(selected: bool) -> cosmic::theme::Button {
    fn style(theme: &cosmic::Theme, selected: bool, lit: bool) -> button::Style {
        let cosmic = theme.cosmic();
        let mut style = button::Style::new();
        let background: Option<Color> = if selected {
            let accent: Color = cosmic.accent_color().into();
            Some(Color { a: 0.2, ..accent })
        } else if lit {
            Some(cosmic.text_button.hover.into())
        } else {
            None
        };
        style.background = background.map(Background::Color);
        style.text_color = Some(cosmic.on_bg_color().into());
        style.icon_color = Some(cosmic.on_bg_color().into());
        style.border_radius = cosmic.corner_radii.radius_s.into();
        style
    }
    cosmic::theme::Button::Custom {
        active: Box::new(move |_, theme| style(theme, selected, false)),
        disabled: Box::new(move |theme| style(theme, selected, false)),
        hovered: Box::new(move |_, theme| style(theme, selected, true)),
        pressed: Box::new(move |_, theme| style(theme, selected, true)),
    }
}

/// A titled text field that changes `field` of the selected item.
fn field<'a>(
    title: &'a str,
    placeholder: &'a str,
    value: impl Into<Cow<'a, str>>,
    field: Text,
) -> Col<'a> {
    widget::column::with_children(vec![
        text::body(title).into(),
        widget::text_input(placeholder, value)
            .on_input(move |value| Message::Change(Change::Text(field, value)))
            .into(),
    ])
    .spacing(6)
}

/// A field with a button that tries what it holds, and what trying showed.
fn tested<'a>(editor: &'a Editor, field: Col<'a>, trial: Trial) -> El<'a> {
    let mut field = field.push(
        button::text("Test")
            .leading_icon(icon::from_name("media-playback-start-symbolic"))
            .on_press(Message::Try(trial)),
    );
    if let Some(shown) = tried(editor, trial) {
        field = field.push(shown);
    }
    field.into()
}

fn tried(editor: &Editor, trial: Trial) -> Option<El<'_>> {
    let (path, tried, words) = editor.tried.as_ref()?;
    (*tried == trial && editor.draft.selected.as_ref() == Some(path)).then(|| {
        widget::container(text::body(words.as_str()).font(cosmic::font::mono()))
            .padding([8, 12])
            .width(Length::Fill)
            .class(cosmic::theme::Container::Card)
            .into()
    })
}

fn toggler(
    title: &str,
    on: bool,
    change: fn(bool) -> Change,
) -> widget::list::ListButton<'_, Message> {
    settings::item::builder(title).toggler(on, move |on| Message::Change(change(on)))
}

fn caption<'a>(words: impl Into<Cow<'a, str>> + 'a) -> El<'a> {
    text::caption(words).into()
}

fn form(editor: &Editor) -> El<'_> {
    let Some(item) = editor.draft.selected_item() else {
        return widget::column::with_children(vec![
            text::title3("Nothing is selected").into(),
            text::body("Pick an item on the left, or add one.").into(),
            button::suggested("Add a command")
                .on_press(Message::Add(Choice::Command))
                .into(),
        ])
        .spacing(12)
        .into();
    };
    let mut sections = vec![title_row(editor, item), general(item)];
    match &item.kind {
        Kind::Command(command) => {
            sections.push(command_section(command));
            sections.push(variables(editor));
        }
        Kind::Open(open) => sections.push(open_section(editor, open)),
        Kind::Toggle(toggle) => sections.push(toggle_section(editor, toggle)),
        Kind::Submenu { items, inline } => sections.push(
            settings::section()
                .title("Submenu")
                .add(toggler("Fold open in place", *inline, Change::Inline))
                .add(caption(match items.len() {
                    0 => "It is empty: select it and add items to put them in it.".to_owned(),
                    1 => "It holds 1 item.".to_owned(),
                    n => format!("It holds {n} items."),
                }))
                .into(),
        ),
        Kind::Separator => {}
    }
    if !item.is_separator() {
        sections.push(live_section(editor, item));
    }
    widget::column::with_children(sections).spacing(24).into()
}

fn title_row<'a>(editor: &'a Editor, item: &'a Item) -> El<'a> {
    let name = if item.label.trim().is_empty() {
        item.kind_name()
    } else {
        item.label.as_str()
    };
    let mut parts = vec![
        icons::item_icon(item, 32),
        widget::column::with_children(vec![
            text::title3(name).into(),
            text::caption(item.kind_name()).into(),
        ])
        .width(Length::Fill)
        .into(),
    ];
    if can_try(item) {
        let words = match &item.kind {
            Kind::Command(_) => "Run it now",
            Kind::Open(Open::Copy(_)) => "Copy it now",
            _ => "Open it now",
        };
        parts.push(
            button::standard(words)
                .leading_icon(icon::from_name("media-playback-start-symbolic"))
                .on_press(Message::Try(Trial::Item))
                .into(),
        );
    }
    let mut column = vec![
        widget::row::with_children(parts)
            .spacing(16)
            .align_y(Alignment::Center)
            .into(),
    ];
    column.extend(tried(editor, Trial::Item));
    widget::column::with_children(column).spacing(12).into()
}

fn general(item: &Item) -> El<'_> {
    let choice = Choice::of(&item.kind);
    let kind_index = Choice::ALL.iter().position(|each| *each == choice);
    let tint_index = item
        .tint
        .and_then(|tint| Tint::ALL.iter().position(|each| *each == tint))
        .map_or(0, |index| index + 1);
    let mut section = settings::section().title("Item").add(settings::item(
        "Kind",
        widget::dropdown(&KINDS[..], kind_index, |index| {
            Message::Change(Change::Kind(Choice::ALL[index]))
        }),
    ));
    if matches!(&item.kind, Kind::Submenu { items, .. } if !items.is_empty()) {
        section = section.add(caption("A submenu with items in it stays a submenu."));
    }
    if item.is_separator() {
        return section
            .add(field(
                "Heading",
                "None: just a line",
                item.label.as_str(),
                Text::Label,
            ))
            .add(toggler("Hide it in the menu", item.hidden, Change::Hidden))
            .into();
    }
    let icon_text = item.icon.as_ref().map_or("", |icon| icon.as_str());
    section
        .add(field(
            "Label",
            "What the menu shows",
            item.label.as_str(),
            Text::Label,
        ))
        .add(
            widget::column::with_children(vec![
                text::body("Icon").into(),
                widget::row::with_children(vec![
                    icons::item_icon(item, 24),
                    widget::text_input("The kind's own, an icon name or a file", icon_text)
                        .on_input(|value| Message::Change(Change::Text(Text::Icon, value)))
                        .into(),
                    button::standard("Choose…")
                        .on_press(Message::Pick(Some(Picking::Icon)))
                        .into(),
                ])
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            ])
            .spacing(6),
        )
        .add(settings::item(
            "Color of the icon",
            widget::dropdown(&TINTS[..], Some(tint_index), |index| {
                Message::Change(Change::Tint(
                    index.checked_sub(1).map(|index| Tint::ALL[index]),
                ))
            }),
        ))
        .add(field(
            "Tooltip",
            "None",
            item.tooltip.as_deref().unwrap_or_default(),
            Text::Tooltip,
        ))
        .add(toggler("Hide it in the menu", item.hidden, Change::Hidden))
        .into()
}

fn command_section(command: &Command) -> El<'_> {
    let mut section = settings::section()
        .title("Command")
        .add(field(
            "Run",
            "A shell command, as in make deploy",
            command.run.as_str(),
            Text::Run,
        ))
        .add(field(
            "Folder it runs in",
            "The applet's own",
            command.cwd.as_deref().unwrap_or_default(),
            Text::Cwd,
        ))
        .add(field(
            "Shell",
            "The one in the settings; bash -ic for ~/.bashrc's functions",
            command.shell.as_deref().unwrap_or_default(),
            Text::Shell,
        ))
        .add(toggler(
            "Run it in a terminal",
            command.terminal,
            Change::Terminal,
        ));
    if command.terminal {
        section = section.add(toggler(
            "Keep the terminal open when it ends",
            command.hold,
            Change::Hold,
        ));
    } else {
        section = section.add(field(
            "Stop it after this many seconds",
            "Never",
            seconds_text(command.timeout),
            Text::Timeout,
        ));
    }
    let notify_index = NOTIFIES.iter().position(|each| *each == command.notify);
    let outcome_index = OUTCOMES.iter().position(|each| *each == command.outcome);
    section
        .add(toggler(
            "Ask before it runs",
            command.confirm,
            Change::Confirm,
        ))
        .add(settings::item(
            "Notify",
            widget::dropdown(&NOTIFY[..], notify_index, |index| {
                Message::Change(Change::Notify(NOTIFIES[index]))
            }),
        ))
        .add(settings::item(
            "Show how it went",
            widget::dropdown(&OUTCOME[..], outcome_index, |index| {
                Message::Change(Change::Outcome(OUTCOMES[index]))
            }),
        ))
        .into()
}

fn variables(editor: &Editor) -> El<'_> {
    let mut section = settings::section().title("Environment variables");
    for (row, (key, value)) in editor.draft.env.iter().enumerate() {
        section = section.add(
            widget::row::with_children(vec![
                widget::text_input("NAME", key.as_str())
                    .on_input(move |value| Message::Change(Change::Text(Text::EnvKey(row), value)))
                    .width(Length::FillPortion(2))
                    .into(),
                widget::text_input("value", value.as_str())
                    .on_input(move |value| {
                        Message::Change(Change::Text(Text::EnvValue(row), value))
                    })
                    .width(Length::FillPortion(3))
                    .into(),
                icon_button(
                    "list-remove-symbolic",
                    "Remove it",
                    Some(Message::Change(Change::RemoveEnv(row))),
                ),
            ])
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    section
        .add(
            button::text("Add a variable")
                .leading_icon(icon::from_name("list-add-symbolic"))
                .on_press(Message::Change(Change::AddEnv)),
        )
        .into()
}

fn open_section<'a>(editor: &'a Editor, open: &'a Open) -> El<'a> {
    let section = settings::section().title("Opens");
    match open {
        Open::Url(url) => section
            .add(field("Address", "https://…", url.as_str(), Text::Target))
            .into(),
        Open::Path(path) => section
            .add(field(
                "File or folder",
                "~/Documents",
                path.as_str(),
                Text::Target,
            ))
            .into(),
        Open::Copy(words) => section
            .add(field(
                "Text to copy",
                "What lands on the clipboard",
                words.as_str(),
                Text::Target,
            ))
            .into(),
        Open::App(id) => {
            let app = editor
                .apps
                .as_ref()
                .and_then(|apps| apps.iter().find(|app| app.id == *id));
            let symbol = app
                .and_then(|app| app.icon.clone())
                .unwrap_or_else(|| "application-x-executable-symbolic".to_owned());
            let name = match app {
                Some(app) => app.name.clone(),
                None if id.trim().is_empty() => "None chosen".to_owned(),
                None => id.clone(),
            };
            section
                .add(
                    widget::row::with_children(vec![
                        icon::from_name(symbol).size(32).icon().into(),
                        text::body(name).width(Length::Fill).into(),
                        button::standard("Choose…")
                            .on_press(Message::Pick(Some(Picking::App)))
                            .into(),
                    ])
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .add(field(
                    "Desktop file",
                    "As in org.gnome.Nautilus",
                    id.as_str(),
                    Text::Target,
                ))
                .into()
        }
    }
}

fn toggle_section<'a>(editor: &'a Editor, toggle: &'a Toggle) -> El<'a> {
    let checked = matches!(toggle.state, ToggleState::Check { .. });
    let mut section = settings::section()
        .title("Toggle")
        .add(field(
            "Turns it on",
            "A shell command",
            toggle.on.as_str(),
            Text::On,
        ))
        .add(field(
            "Turns it off",
            "A shell command",
            toggle.off.as_str(),
            Text::Off,
        ))
        .add(toggler(
            "Ask a command whether it is on",
            checked,
            Change::Checked,
        ));
    match &toggle.state {
        ToggleState::Check { command, every } => {
            section = section
                .add(tested(
                    editor,
                    field(
                        "On while this ends with 0",
                        "As in systemctl is-active --quiet sshd",
                        command.as_str(),
                        Text::Check,
                    ),
                    Trial::Check,
                ))
                .add(every_field(*every, Text::CheckEvery));
        }
        ToggleState::Remember => {
            section = section.add(caption("The switch shows how it was last turned."));
        }
    }
    section.into()
}

fn every_field(every: u64, field_of: Text) -> El<'static> {
    field(
        "Ask again every this many seconds, while the menu is open",
        EVERY_PLACEHOLDER,
        seconds_text(Some(every)),
        field_of,
    )
    .into()
}

fn live_section<'a>(editor: &'a Editor, item: &'a Item) -> El<'a> {
    let mut section = settings::section().title("Live label").add(toggler(
        "Take the label from a command",
        item.live.is_some(),
        Change::Labelled,
    ));
    if let Some(live) = &item.live {
        section = section
            .add(tested(
                editor,
                field(
                    "Its first line is the label",
                    "As in date +%H:%M",
                    live.command.as_str(),
                    Text::Live,
                ),
                Trial::Live,
            ))
            .add(every_field(live.every, Text::LiveEvery));
    }
    section.into()
}

fn picker_heading<'a>(title: &'a str, placeholder: &'a str, query: &'a str) -> Vec<El<'a>> {
    vec![
        widget::row::with_children(vec![
            icon_button(
                "go-previous-symbolic",
                "Back (Esc)",
                Some(Message::Pick(None)),
            ),
            text::title3(title).into(),
        ])
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
        widget::search_input(placeholder, query)
            .on_input(Message::Query)
            .into(),
    ]
}

fn icon_picker(editor: &Editor) -> El<'_> {
    let mut parts = picker_heading("Choose an icon", "Search the icons", &editor.query);
    parts.push(
        widget::row::with_children(vec![
            button::standard("The kind's own")
                .on_press(Message::PickIcon(String::new()))
                .into(),
            button::standard("Choose a file…")
                .on_press(Message::ChooseIconFile)
                .into(),
        ])
        .spacing(8)
        .into(),
    );
    match &editor.icons {
        None => parts.push(caption("Looking for icons…")),
        Some(all) => {
            let found = picker::find_icons(all, &editor.query);
            if found.is_empty() {
                parts.push(caption(format!(
                    "No icon has “{}” in its name.",
                    editor.query.trim()
                )));
            } else {
                let full = found.len() == picker::SHOWN;
                let icons: Vec<El<'_>> = found
                    .into_iter()
                    .map(|found| {
                        widget::tooltip(
                            button::custom(
                                widget::icon(icon::from_path(found.path.clone()))
                                    .size(picker::PREVIEW),
                            )
                            .padding(8)
                            .class(cosmic::theme::Button::Icon)
                            .on_press(Message::PickIcon(found.name.clone())),
                            text::caption(found.name.as_str()),
                            widget::tooltip::Position::Bottom,
                        )
                        .into()
                    })
                    .collect();
                parts.push(
                    widget::flex_row(icons)
                        .row_spacing(4)
                        .column_spacing(4)
                        .into(),
                );
                if full {
                    parts.push(caption(format!(
                        "The first {} of {} icons. Type to find others.",
                        picker::SHOWN,
                        all.len()
                    )));
                }
            }
        }
    }
    widget::column::with_children(parts).spacing(16).into()
}

fn app_picker(editor: &Editor) -> El<'_> {
    let mut parts = picker_heading(
        "Choose an application",
        "Search the applications",
        &editor.query,
    );
    match &editor.apps {
        None => parts.push(caption("Looking for applications…")),
        Some(apps) => {
            let found = picker::find_apps(apps, &editor.query);
            if found.is_empty() {
                parts.push(caption("No application matches."));
            }
            let mut list = widget::list_column();
            for app in found.into_iter().take(APPS_SHOWN) {
                let symbol = app
                    .icon
                    .clone()
                    .unwrap_or_else(|| "application-x-executable-symbolic".to_owned());
                list = list.add(
                    button::custom(
                        widget::row::with_children(vec![
                            icon::from_name(symbol).size(32).icon().into(),
                            widget::column::with_children(vec![
                                text::body(app.name.as_str()).into(),
                                text::caption(app.id.as_str()).into(),
                            ])
                            .into(),
                        ])
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .class(row_class(false))
                    .on_press(Message::PickApp(app.id.clone())),
                );
            }
            parts.push(list.into());
        }
    }
    widget::column::with_children(parts).spacing(16).into()
}

#[cfg(test)]
mod tests {
    use cosmic_command_core::menu::DEFAULT_EVERY;

    use super::*;

    #[test]
    fn an_empty_interval_shows_the_default() {
        assert_eq!(EVERY_PLACEHOLDER, DEFAULT_EVERY.to_string());
    }

    #[test]
    fn the_lists_match_their_values() {
        assert_eq!(KINDS.len(), Choice::ALL.len());
        for (name, choice) in KINDS.iter().zip(Choice::ALL) {
            assert_eq!(*name, choice.name());
        }
        assert_eq!(TINTS.len(), Tint::ALL.len() + 1);
        assert_eq!(NOTIFY.len(), NOTIFIES.len());
    }
}
