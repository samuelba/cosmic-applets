//! Follows the menu's file, so that an edit by hand or by the editor shows at once.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cosmic::iced::Subscription;
use futures::{SinkExt, StreamExt};
use notify::{Event, EventKind, RecursiveMode, Watcher};

/// Edits come in bursts, as editors write a file in steps; one reload follows the burst.
const SETTLE: Duration = Duration::from_millis(150);
/// How often the file is looked at when the folder cannot be followed.
const POLL: Duration = Duration::from_secs(2);

/// Whether `event` changed the menu at `path`, or the folder it is in. Reading the file is no
/// change: the reload that follows a change reads it, and would start the next reload.
pub fn concerns(path: &Path, event: &Event) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    event.paths.is_empty()
        || event
            .paths
            .iter()
            .any(|changed| changed == path || Some(changed.as_path()) == path.parent())
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

/// A message each time the file at `path` changes.
pub fn subscription(path: PathBuf) -> Subscription<()> {
    Subscription::run_with(path, |path| {
        let path = path.clone();
        cosmic::iced::stream::channel(4, async move |mut out| {
            let (send, mut changes) = futures::channel::mpsc::unbounded::<()>();
            let watched = path.clone();
            let watcher =
                notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                    if let Ok(event) = event
                        && concerns(&watched, &event)
                    {
                        let _ = send.unbounded_send(());
                    }
                });
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let _ = std::fs::create_dir_all(&folder);
            let watcher = watcher.and_then(|mut watcher| {
                watcher
                    .watch(&folder, RecursiveMode::NonRecursive)
                    .map(|()| watcher)
            });
            match watcher {
                Ok(_watcher) => {
                    while changes.next().await.is_some() {
                        tokio::time::sleep(SETTLE).await;
                        while changes.try_recv().is_ok() {}
                        if out.send(()).await.is_err() {
                            return;
                        }
                    }
                }
                Err(error) => {
                    tracing::info!(%error, "cannot follow the menu's folder; looking every 2 s");
                    let mut last = modified(&path);
                    loop {
                        tokio::time::sleep(POLL).await;
                        let now = modified(&path);
                        if now != last {
                            last = now;
                            if out.send(()).await.is_err() {
                                return;
                            }
                        }
                    }
                }
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use notify::event::{AccessKind, AccessMode, ModifyKind, RenameMode};

    fn changed(paths: &[&str]) -> Event {
        paths.iter().fold(
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::To))),
            |event, path| event.add_path(PathBuf::from(path)),
        )
    }

    #[test]
    fn only_the_menu_and_its_folder_matter() {
        let path = PathBuf::from("/c/cosmic-command-applet/menu.toml");
        assert!(concerns(
            &path,
            &changed(&["/c/cosmic-command-applet/menu.toml"])
        ));
        assert!(concerns(&path, &changed(&["/c/cosmic-command-applet"])));
        assert!(concerns(&path, &changed(&[])));
        assert!(!concerns(
            &path,
            &changed(&["/c/cosmic-command-applet/.menu.toml.new"])
        ));
    }

    #[test]
    fn reading_the_menu_is_no_change() {
        let path = PathBuf::from("/c/cosmic-command-applet/menu.toml");
        for kind in [
            AccessKind::Open(AccessMode::Any),
            AccessKind::Close(AccessMode::Read),
            AccessKind::Read,
        ] {
            let event = Event::new(EventKind::Access(kind)).add_path(path.clone());
            assert!(!concerns(&path, &event), "{kind:?}");
        }
    }

    /// The file read again and again by the reload it starts would reload for ever.
    #[tokio::test]
    async fn a_reload_does_not_start_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("menu.toml");
        std::fs::write(&path, "").unwrap();
        let (send, mut changes) = futures::channel::mpsc::unbounded::<()>();
        let watched = path.clone();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            if let Ok(event) = event
                && concerns(&watched, &event)
            {
                let _ = send.unbounded_send(());
            }
        })
        .unwrap();
        watcher
            .watch(dir.path(), RecursiveMode::NonRecursive)
            .unwrap();
        std::fs::read_to_string(&path).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(changes.try_recv().is_err(), "a read was taken for a change");
        std::fs::write(&path, "[[item]]").unwrap();
        let change = tokio::time::timeout(Duration::from_secs(5), changes.next()).await;
        assert!(change.is_ok_and(|change| change.is_some()));
    }
}
