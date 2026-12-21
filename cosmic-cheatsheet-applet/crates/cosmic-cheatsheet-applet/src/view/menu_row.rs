//! A menu button whose tooltips show next to what they belong to, and that the keyboard can be
//! on.
//!
//! libcosmic's button adds its own position to the translation it hands its content's overlays,
//! though layouts are already absolute: a tooltip inside a menu button lands that far off and is
//! then pushed to the popup's edge. [`OverlayInPlace`] takes that position off first.

use cosmic::Element;
use cosmic::applet::menu_button;
use cosmic::iced::advanced::renderer;
use cosmic::iced::advanced::widget::{Operation, Tree, tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, clipboard, layout, mouse, overlay};
use cosmic::iced::{Background, Event, Length, Rectangle, Size, Vector};
use cosmic::widget::button;

use super::El;
use crate::app::Message;

/// A full-width menu button around `content` that sends `message` when pressed, drawn as hovered
/// while the keyboard is on it.
pub(super) fn menu_row<'a>(
    content: impl Into<El<'a>>,
    message: Message,
    highlighted: bool,
) -> El<'a> {
    let mut button = menu_button(content).on_press(message);
    if highlighted {
        button = button.class(highlight());
    }
    Element::new(OverlayInPlace {
        content: button.into(),
    })
}

/// The menu button's look while the pointer is on it, for the row the keyboard is on.
fn highlight() -> cosmic::theme::Button {
    fn style(theme: &cosmic::Theme) -> button::Style {
        let cosmic = theme.cosmic();
        let mut style = button::Style::new();
        style.background = Some(Background::Color(cosmic.text_button.hover.into()));
        style.text_color = Some(cosmic.on_bg_color().into());
        style.icon_color = Some(cosmic.on_bg_color().into());
        style
    }
    cosmic::theme::Button::Custom {
        active: Box::new(|_, theme| style(theme)),
        disabled: Box::new(style),
        hovered: Box::new(|_, theme| style(theme)),
        pressed: Box::new(|_, theme| {
            let mut pressed = style(theme);
            pressed.background = Some(Background::Color(theme.cosmic().text_button.pressed.into()));
            pressed
        }),
    }
}

struct OverlayInPlace<'a> {
    content: El<'a>,
}

impl Widget<Message, cosmic::Theme, cosmic::Renderer> for OverlayInPlace<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.as_widget_mut().diff(tree);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, cosmic::Theme, cosmic::Renderer>> {
        let added_again = Vector::new(layout.position().x, layout.position().y);
        self.content.as_widget_mut().overlay(
            tree,
            layout,
            renderer,
            viewport,
            translation - added_again,
        )
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        dnd_rectangles: &mut clipboard::DndDestinationRectangles,
    ) {
        self.content
            .as_widget()
            .drag_destinations(tree, layout, renderer, dnd_rectangles);
    }
}
