//! Follows the menu's file, so that an edit by hand or by the editor shows at once.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cosmic::iced::Subscription;
use futures::{SinkExt, StreamExt};
use notify::{RecursiveMode, Watcher};

/// Edits come in bursts, as editors write a file in steps; one reload follows the burst.
const SETTLE: Duration = Duration::from_millis(150);
/// How often the file is looked at when the folder cannot be followed.
const POLL: Duration = Duration::from_secs(2);

/// Whether a change at `changed` is one to the menu at `path`, or to the folder it is in.
pub fn concerns(path: &Path, changed: &[PathBuf]) -> bool {
    changed.is_empty()
        || changed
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
                        && concerns(&watched, &event.paths)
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

    #[test]
    fn only_the_menu_and_its_folder_matter() {
        let path = PathBuf::from("/c/cosmic-command-applet/menu.toml");
        assert!(concerns(&path, std::slice::from_ref(&path)));
        assert!(concerns(
            &path,
            &[PathBuf::from("/c/cosmic-command-applet")]
        ));
        assert!(concerns(&path, &[]));
        assert!(!concerns(
            &path,
            &[PathBuf::from("/c/cosmic-command-applet/.menu.toml.new")]
        ));
    }
}
