//! Follows one engine for as long as the stream lives: its containers, then each change to them,
//! and their usage while someone looks. A new snapshot comes whenever the line breaks.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cosmic_container_core::{Action, Error, Event, Update};
use futures::channel::mpsc::{Sender, channel};
use futures::{FutureExt as _, SinkExt as _, Stream, StreamExt as _};
use tokio::time::Instant;

use crate::api::Api;

/// How often CPU and memory are read while someone looks.
pub const USAGE_EVERY: Duration = Duration::from_secs(2);
/// How often disk space is read while someone looks: it takes the engine a while.
pub const DISK_EVERY: Duration = Duration::from_secs(60);
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_MOST: Duration = Duration::from_secs(30);

/// Everything that happens on the engine. Usage is read while `looking` is set.
pub fn follow(api: Api, looking: Arc<AtomicBool>) -> impl Stream<Item = Update> + Send {
    let (output, updates) = channel(64);
    let driver = run(api, looking, output)
        .into_stream()
        .filter_map(|()| async { None });
    futures::stream::select(updates, driver)
}

async fn run(api: Api, looking: Arc<AtomicBool>, mut output: Sender<Update>) {
    let mut failures = 0;
    loop {
        let (error, reached) = session(&api, &looking, &output).await;
        tracing::info!(%error, engine = api.engine().name(), "engine");
        if reached {
            failures = 0;
        }
        let wait = retry_after(&error, failures);
        failures = failures.saturating_add(1);
        if output.send(Update::Down(error)).await.is_err() {
            return;
        }
        tokio::time::sleep(wait).await;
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

async fn send(output: &Sender<Update>, update: Update) {
    // Nobody listens once the stream is gone, and then this future is gone too.
    let _ = output.clone().send(update).await;
}

/// Until the line breaks: why, and whether the engine was reached before.
async fn session(api: &Api, looking: &AtomicBool, output: &Sender<Update>) -> (Error, bool) {
    let mut reached = false;
    let result: Result<(), Error> = async {
        // Listening first, so that nothing between the snapshot and the events is missed.
        let events = api.events().await?;
        let version = api.version().await?;
        let containers = api.containers().await?;
        send(
            output,
            Update::Snapshot {
                version,
                containers,
            },
        )
        .await;
        reached = true;
        tokio::select! {
            result = changes(api, events, output) => result,
            result = usage(api, looking, output) => result,
        }
    }
    .await;
    let error = result
        .err()
        .unwrap_or_else(|| Error::Unreachable("the engine went away".to_owned()));
    (error, reached)
}

async fn changes(
    api: &Api,
    events: impl Stream<Item = Result<Event, Error>>,
    output: &Sender<Update>,
) -> Result<(), Error> {
    let mut events = std::pin::pin!(events);
    while let Some(event) = events.next().await {
        let event = event?;
        let id = event.id.clone();
        let action = event.action.clone();
        send(output, Update::Event(event)).await;
        if action == Action::Destroy {
            send(output, Update::Removed(id)).await;
        } else if action.changes_container() {
            match api.inspect(&id).await? {
                Some(container) => send(output, Update::Changed(Box::new(container))).await,
                None => send(output, Update::Removed(id)).await,
            }
        }
    }
    Ok(())
}

async fn usage(api: &Api, looking: &AtomicBool, output: &Sender<Update>) -> Result<(), Error> {
    let mut disk_read: Option<Instant> = None;
    loop {
        if looking.load(Ordering::Relaxed) {
            send(output, Update::Samples(api.samples().await?)).await;
            if disk_read.is_none_or(|read| read.elapsed() >= DISK_EVERY) {
                disk_read = Some(Instant::now());
                send(output, Update::Disk(api.disk().await?)).await;
            }
        } else {
            // So that it is read again when someone looks next.
            disk_read = None;
        }
        tokio::time::sleep(USAGE_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_slow_down_and_wait_for_the_user() {
        let down = Error::Unreachable("refused".into());
        assert_eq!(retry_after(&down, 0), Duration::from_secs(2));
        assert_eq!(retry_after(&down, 2), Duration::from_secs(8));
        assert_eq!(retry_after(&down, 40), RETRY_MOST);
        assert_eq!(retry_after(&Error::Missing("off".into()), 0), RETRY_MOST);
    }
}
