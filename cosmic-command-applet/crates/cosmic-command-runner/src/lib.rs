//! Runs the commands of the COSMIC command applet: in the background with their output
//! captured, stopped on time or on request with everything they started; in a terminal; or
//! hands a page, file or application to the desktop.

pub mod apps;
pub mod open;
pub mod spawn;
pub mod terminal;

pub use cosmic_applet_terminal::Programs;
pub use spawn::{Cancel, Job, Runner};
