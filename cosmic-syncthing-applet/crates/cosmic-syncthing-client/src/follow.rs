//! Follows one server for as long as the stream lives: a snapshot, then its events, its disk
//! events and its traffic, and a new snapshot whenever the line breaks or the config changes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cosmic_syncthing_core::wire::Event;
use cosmic_syncthing_core::{Error, Update};
use futures::channel::mpsc::{Sender, channel};
use futures::{FutureExt as _, SinkExt as _, Stream, StreamExt as _};
use tokio::time::Instant;

use crate::api::Server;

/// How often traffic is read while someone looks, and while nobody does.
pub const TRAFFIC_FAST: Duration = Duration::from_secs(2);
pub const TRAFFIC_SLOW: Duration = Duration::from_secs(30);
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MOST: Duration = Duration::from_secs(60);

/// Everything that happens on `server`. Traffic is read often while `looking` is set.
pub fn follow(server: Server, looking: Arc<AtomicBool>) -> impl Stream<Item = Update> + Send {
    let (output, updates) = channel(32);
    let driver = run(server, looking, output)
        .into_stream()
        .filter_map(|()| async { None });
    futures::stream::select(updates, driver)
}

async fn run(server: Server, looking: Arc<AtomicBool>, mut output: Sender<Update>) {
    let mut failures = 0;
    loop {
        match session(&server, &looking, &output).await {
            Ok(()) => failures = 0,
            Err(error) => {
                tracing::info!(%error, server = %server.endpoint().url(), "Syncthing");
                let wait = retry_after(&error, failures);
                failures += 1;
                if output.send(Update::Down(error)).await.is_err() {
                    return;
                }
                tokio::time::sleep(wait).await;
            }
        }
    }
}

/// How long to wait after the `failures`-th failure in a row.
pub fn retry_after(error: &Error, failures: u32) -> Duration {
    if error.needs_user() {
        return RETRY_MOST;
    }
    RETRY_FIRST
        .saturating_mul(2_u32.saturating_pow(failures))
        .min(RETRY_MOST)
}

/// Until the line breaks (an error) or a new snapshot is due (`Ok`).
async fn session(
    server: &Server,
    looking: &AtomicBool,
    output: &Sender<Update>,
) -> Result<(), Error> {
    let since = server.last_event_id().await?;
    let snapshot = server.snapshot().await?;
    let changes_since = snapshot.recent.iter().map(|change| change.id).max();
    let pull_errors = snapshot
        .folders
        .iter()
        .map(|folder| (folder.id.clone(), folder.summary.pull_errors))
        .collect();
    send(output, Update::Snapshot(Box::new(snapshot))).await;
    tokio::select! {
        result = events(server, since, pull_errors, output) => result,
        result = changes(server, changes_since.unwrap_or(0), output) => result,
        result = traffic(server, looking, output) => result,
    }
}

async fn send(output: &Sender<Update>, update: Update) {
    // Nobody listens once the stream is gone, and then this future is gone too.
    let _ = output.clone().send(update).await;
}

/// `pull_errors` is the number of pull errors last told for each folder: when it changes to
/// another number but zero, the folder's errors are read again, as Syncthing says nothing of
/// errors that went away.
async fn events(
    server: &Server,
    mut since: u64,
    mut pull_errors: HashMap<String, u64>,
    output: &Sender<Update>,
) -> Result<(), Error> {
    loop {
        for (id, event) in server.events(since).await? {
            since = since.max(id);
            match event {
                Event::FolderSummary { folder, summary } => {
                    let count = summary.pull_errors;
                    let before = pull_errors.insert(folder.clone(), count);
                    send(
                        output,
                        Update::Event(Event::FolderSummary {
                            folder: folder.clone(),
                            summary,
                        }),
                    )
                    .await;
                    if count > 0 && before != Some(count) {
                        reread_errors(server, folder, output).await?;
                    }
                }
                Event::ConfigSaved => return Ok(()),
                Event::Other => {}
                Event::PendingChanged => {
                    send(output, Update::Pending(server.pending().await?)).await;
                }
                Event::FolderCompletion { device } => {
                    let completion = server.completion(&device).await?;
                    send(
                        output,
                        Update::Completion {
                            device,
                            completion: completion.completion,
                            need_bytes: completion.need_bytes,
                        },
                    )
                    .await;
                }
                event => send(output, Update::Event(event)).await,
            }
        }
    }
}

/// A folder paused or removed meanwhile has no errors to read, which is no failure.
async fn reread_errors(
    server: &Server,
    folder: String,
    output: &Sender<Update>,
) -> Result<(), Error> {
    match server.folder_errors(&folder).await {
        Ok(errors) => {
            send(output, Update::FolderErrors { folder, errors }).await;
            Ok(())
        }
        Err(Error::Status { status: 404, .. }) => Ok(()),
        Err(error) => Err(error),
    }
}

async fn changes(server: &Server, mut since: u64, output: &Sender<Update>) -> Result<(), Error> {
    loop {
        let (newest, changes) = server.changes(since).await?;
        since = newest;
        if !changes.is_empty() {
            send(output, Update::Changes(changes)).await;
        }
    }
}

async fn traffic(
    server: &Server,
    looking: &AtomicBool,
    output: &Sender<Update>,
) -> Result<(), Error> {
    let mut last = Instant::now();
    loop {
        tokio::time::sleep(TRAFFIC_FAST).await;
        if looking.load(Ordering::Relaxed) || last.elapsed() >= TRAFFIC_SLOW {
            last = Instant::now();
            send(output, Update::Connections(server.connections().await?)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_slow_down_and_wait_for_the_user() {
        let down = Error::Unreachable("refused".into());
        assert_eq!(retry_after(&down, 0), Duration::from_secs(5));
        assert_eq!(retry_after(&down, 2), Duration::from_secs(20));
        assert_eq!(retry_after(&down, 40), RETRY_MOST);
        assert_eq!(retry_after(&Error::Unauthorized, 0), RETRY_MOST);
    }
}
