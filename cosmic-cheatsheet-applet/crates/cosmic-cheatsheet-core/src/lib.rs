//! COSMIC's keyboard shortcuts as a cheat sheet: what each is called and where it belongs, how to
//! find one, and how the user's changes are written.

pub mod edit;
pub mod model;
pub mod names;
pub mod search;

pub use cosmic_settings_config::shortcuts::{
    Action, Binding, Modifiers, Shortcuts, SystemActions, action,
};
pub use model::{Entry, Keys, Note, Source, entries, merged};
pub use names::Category;
