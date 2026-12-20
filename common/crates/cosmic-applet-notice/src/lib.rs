//! Which instance of an applet tells about what all its instances see.
//!
//! The panel runs one instance per panel. They follow the same services, so a change there would
//! be notified once per panel. The instance that holds a lock under the runtime folder notifies;
//! the lock goes with its process, and the next instance with something to tell takes it over.
//! Notices about what the user did in one instance are that instance's own and need no lock.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

static HELD: Mutex<Option<File>> = Mutex::new(None);

/// Whether this instance of `applet` notifies about what all its instances see. Without the
/// runtime folder, or when the lock cannot be tried, every instance does: a duplicate beats none.
pub fn leads(applet: &str) -> bool {
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    if held.is_some() {
        return true;
    }
    let dirs = directories::BaseDirs::new();
    let Some(runtime) = dirs.as_ref().and_then(directories::BaseDirs::runtime_dir) else {
        return true;
    };
    match take(runtime, applet) {
        Taken::Held(file) => {
            *held = Some(file);
            true
        }
        Taken::Elsewhere => false,
        Taken::Failed => true,
    }
}

#[derive(Debug)]
enum Taken {
    Held(File),
    Elsewhere,
    Failed,
}

/// Locks `<runtime>/<applet>/notices.lock` for as long as the returned file is open.
fn take(runtime: &Path, applet: &str) -> Taken {
    let dir = runtime.join(applet);
    if let Err(error) = std::fs::create_dir_all(&dir) {
        tracing::debug!(%error, "cannot create the notice lock's folder");
        return Taken::Failed;
    }
    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("notices.lock"))
    {
        Ok(file) => file,
        Err(error) => {
            tracing::debug!(%error, "cannot open the notice lock");
            return Taken::Failed;
        }
    };
    match file.try_lock() {
        Ok(()) => Taken::Held(file),
        Err(TryLockError::WouldBlock) => Taken::Elsewhere,
        Err(TryLockError::Error(error)) => {
            tracing::debug!(%error, "cannot lock the notice lock");
            Taken::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_instance_leads_until_it_ends() {
        let runtime = tempfile::tempdir().unwrap();
        let first = take(runtime.path(), "cosmic-syncthing-applet");
        assert!(matches!(first, Taken::Held(_)));
        assert!(matches!(
            take(runtime.path(), "cosmic-syncthing-applet"),
            Taken::Elsewhere
        ));
        assert!(
            matches!(
                take(runtime.path(), "cosmic-container-applet"),
                Taken::Held(_)
            ),
            "each applet has its own lock"
        );
        drop(first);
        assert!(matches!(
            take(runtime.path(), "cosmic-syncthing-applet"),
            Taken::Held(_)
        ));
    }

    #[test]
    fn without_a_folder_for_the_lock_every_instance_leads() {
        let runtime = tempfile::tempdir().unwrap();
        let blocked = runtime.path().join("file");
        std::fs::write(&blocked, "").unwrap();
        assert!(matches!(take(&blocked, "applet"), Taken::Failed));
    }
}
