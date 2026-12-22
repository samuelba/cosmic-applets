//! The menu of the COSMIC command applet, without the panel: its items and file, edits to it,
//! finding an item by typing, and what came of each run.

pub mod file;
pub mod filter;
pub mod history;
pub mod menu;
pub mod run;
pub mod toggles;
pub mod tree;

pub use file::{FileError, Loaded};
pub use menu::{
    Command, Icon, Item, Kind, Live, Menu, Notify, Open, ShowOutcome, Tint, Toggle, ToggleState,
};
pub use run::{Outcome, Run};
