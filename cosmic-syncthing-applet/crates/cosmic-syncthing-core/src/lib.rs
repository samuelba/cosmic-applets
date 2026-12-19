//! What a Syncthing server is made of, how its events change it, and what it amounts to.

mod error;
pub mod format;
pub mod model;
pub mod state;
pub mod status;
pub mod wire;

pub use error::Error;
pub use model::{
    Change, ChangeAction, Connection, Connections, Device, FileError, Folder, FolderKind,
    FolderState, Pending, PendingDevice, PendingFolder, Rates, Route, Summary, Traffic,
};
pub use state::{Link, ServerState, Snapshot, Update};
pub use status::{Progress, Status, overall};
