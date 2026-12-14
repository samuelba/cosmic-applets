use cosmic::Element;
use cosmic::app::{Core, Task};
use cosmic::iced::Rectangle;
use cosmic::iced::window::Id;
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::widget;

pub const APP_ID: &str = "dev.samuelba.CosmicVpnApplet";

#[derive(Default)]
pub struct App {
    core: Core,
    popup: Option<Id>,
}

#[derive(Debug, Clone)]
pub enum Message {
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, (): ()) -> (Self, Task<Message>) {
        (Self { core, popup: None }, Task::none())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let open = self.popup;
        let button = self
            .core
            .applet
            .icon_button("network-vpn-symbolic")
            .on_press_with_rectangle(move |offset, bounds| {
                if let Some(id) = open {
                    return Message::Surface(destroy_popup(id));
                }
                Message::Surface(app_popup::<App>(
                    |_| cosmic::surface::action::LiveSettings::default(),
                    move |state: &mut App| {
                        let id = Id::unique();
                        state.popup = Some(id);
                        let mut settings = state.core.applet.get_popup_settings(
                            state.core.main_window_id().unwrap_or(Id::NONE),
                            id,
                            None,
                            None,
                            None,
                        );
                        settings.positioner.anchor_rect = rect(offset, bounds);
                        settings
                    },
                    Some(Box::new(|state: &App| {
                        Element::from(state.core.applet.popup_container(widget::text("VPN")))
                            .map(cosmic::Action::App)
                    })),
                ))
            });
        self.core
            .applet
            .applet_tooltip(button, "VPN", self.popup.is_some(), Message::Surface, None)
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        widget::text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

#[allow(clippy::cast_possible_truncation)]
fn rect(offset: cosmic::iced::Vector, bounds: Rectangle) -> Rectangle<i32> {
    Rectangle {
        x: (bounds.x - offset.x) as i32,
        y: (bounds.y - offset.y) as i32,
        width: bounds.width as i32,
        height: bounds.height as i32,
    }
}
