//! The keyboard: moving through the sheet from the search field, and keys that reach no field.

use cosmic::app::Task;
use cosmic::iced::event::{self, listen_with};
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::iced::{Event, Subscription};
use cosmic::widget;
use cosmic_cheatsheet_core::Source;

use super::{App, Message, Page, focus_search};
use crate::view;

/// Keys no field took.
pub(super) fn subscription() -> Subscription<Message> {
    listen_with(|event, status, _| match (event, status) {
        (
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }),
            event::Status::Ignored,
        ) => Some(Message::Key(
            key,
            modifiers,
            text.map(|text| text.to_string()),
        )),
        _ => None,
    })
}

/// Text a key writes, if any.
fn printable(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
}

/// The row the keyboard goes to from `at`, down or up, round at the ends.
fn moved(at: Option<usize>, count: usize, down: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (at, down) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => at.checked_sub(1).unwrap_or(count - 1),
    })
}

impl App {
    pub(super) fn key(
        &mut self,
        key: &Key,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
    ) -> Task<Message> {
        if let Key::Named(Named::Escape) = key {
            return self.escape();
        }
        if self.page != Page::Main || modifiers.control() || modifiers.alt() || modifiers.logo() {
            return Task::none();
        }
        if let Some(draft) = self.draft.as_mut().filter(|draft| draft.conflict.is_none()) {
            // The keys' field lost the keyboard: what is typed goes to it all the same.
            if let Some(text) = printable(text) {
                draft.typed.push_str(text);
                draft.problem = None;
                return widget::text_input::focus(view::draft_id());
            }
            return Task::none();
        }
        let count = self.visible().len();
        match key {
            Key::Named(Named::ArrowDown) => self.highlight = moved(self.highlight, count, true),
            Key::Named(Named::ArrowUp) => self.highlight = moved(self.highlight, count, false),
            Key::Named(Named::Tab) => {
                self.highlight = moved(self.highlight, count, !modifiers.shift());
            }
            Key::Named(Named::Enter) => self.unfold_highlighted(),
            Key::Named(Named::Backspace) => {
                self.query.pop();
                self.highlight = None;
                return focus_search();
            }
            _ => {
                // The search field lost the keyboard: what is typed goes to it all the same.
                if let Some(text) = printable(text) {
                    self.query.push_str(text);
                    self.highlight = None;
                    return focus_search();
                }
            }
        }
        Task::none()
    }

    pub(super) fn highlight_next(&mut self) {
        self.highlight = moved(self.highlight, self.visible().len(), true);
    }

    /// Enter: unfolds the row the keyboard is on, or the first, or folds it again.
    pub(super) fn unfold_highlighted(&mut self) {
        let visible = self.visible();
        if let Some(&index) = visible.get(self.highlight.unwrap_or(0)) {
            let source = self.entries[index].source.clone();
            self.toggle_unfolded(source);
        }
    }

    pub(super) fn toggle_unfolded(&mut self, source: Source) {
        self.end_draft();
        self.unfolded = (self.unfolded.as_ref() != Some(&source)).then_some(source);
    }

    /// Esc clears the search, then folds the open row, then goes back, then closes.
    fn escape(&mut self) -> Task<Message> {
        if self.draft.is_some() {
            self.end_draft();
        } else if self.note_draft.take().is_some() {
        } else if !self.query.is_empty() {
            self.query.clear();
            self.highlight = None;
        } else if self.unfolded.is_some() {
            self.unfolded = None;
        } else if self.page != Page::Main {
            self.page = if self.page == Page::Notes {
                Page::Settings
            } else {
                Page::Main
            };
        } else {
            return self.close_popup();
        }
        if self.page == Page::Main {
            focus_search()
        } else {
            Task::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn the_highlight_goes_round() {
        assert_eq!(moved(None, 0, true), None);
        assert_eq!(moved(None, 3, true), Some(0));
        assert_eq!(moved(None, 3, false), Some(2));
        assert_eq!(moved(Some(2), 3, true), Some(0));
        assert_eq!(moved(Some(0), 3, false), Some(2));
    }
}
