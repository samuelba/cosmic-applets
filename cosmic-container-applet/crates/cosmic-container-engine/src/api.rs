//! What the applet asks of an engine: its containers, their usage, disk space, and changes.

use std::path::PathBuf;
use std::time::Duration;

use cosmic_container_core::wire::{self, Df, Inspect, Listed, Pruned, Stats};
use cosmic_container_core::{Container, Disk, Engine, Error, Event, Sample};
use futures::{Stream, StreamExt as _};
use hyper::Method;

use crate::socket::{Socket, escape};

/// Patience for questions, which the engine answers at once.
const QUICK: Duration = Duration::from_secs(10);
/// Patience for starting, stopping and restarting, which waits for the container.
const SLOW: Duration = Duration::from_secs(90);
/// Patience for pruning, which may delete a lot.
const PRUNE: Duration = Duration::from_secs(600);
/// How long a container may take to stop before the engine kills it, in seconds.
const STOP_WAIT: u32 = 10;
/// How many containers are inspected or measured at once.
const AT_ONCE: usize = 8;
const ONLY_CONTAINERS: &str = r#"{"type":["container"]}"#;
const ONLY_RUNNING: &str = r#"{"status":["running"]}"#;
const ONLY_DANGLING: &str = r#"{"dangling":["true"]}"#;

#[derive(Debug, Clone)]
pub struct Api {
    socket: Socket,
}

impl Api {
    pub fn new(engine: Engine, path: PathBuf) -> Self {
        Self {
            socket: Socket::new(engine, path),
        }
    }

    pub fn engine(&self) -> Engine {
        self.socket.engine()
    }

    pub fn socket(&self) -> &Socket {
        &self.socket
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let bytes = self.socket.send(Method::GET, path, QUICK).await?;
        wire::parse(path, &bytes)
    }

    pub async fn version(&self) -> Result<String, Error> {
        let version: wire::Version = self.get("/version").await?;
        Ok(version.version)
    }

    /// Every container, inspected. One removed in the meantime is left out.
    pub async fn containers(&self) -> Result<Vec<Container>, Error> {
        let listed: Vec<Listed> = self.get("/containers/json?all=1").await?;
        let inspected: Vec<Result<Option<Container>, Error>> = futures::stream::iter(
            listed
                .into_iter()
                .map(|listed| async move { self.inspect(&listed.id).await }),
        )
        .buffered(AT_ONCE)
        .collect()
        .await;
        inspected
            .into_iter()
            .filter_map(Result::transpose)
            .collect()
    }

    /// The container, or none when it is gone.
    pub async fn inspect(&self, id: &str) -> Result<Option<Container>, Error> {
        match self
            .get::<Inspect>(&format!("/containers/{}/json", escape(id)))
            .await
        {
            Ok(inspect) => Ok(Some(Container::from_inspect(self.engine(), inspect))),
            Err(Error::Status { status: 404, .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn post(&self, path: &str, patience: Duration) -> Result<bytes::Bytes, Error> {
        self.socket.send(Method::POST, path, patience).await
    }

    pub async fn start(&self, id: &str) -> Result<(), Error> {
        self.post(&format!("/containers/{}/start", escape(id)), SLOW)
            .await
            .map(drop)
    }

    pub async fn stop(&self, id: &str) -> Result<(), Error> {
        let path = format!("/containers/{}/stop?t={STOP_WAIT}", escape(id));
        self.post(&path, SLOW).await.map(drop)
    }

    pub async fn restart(&self, id: &str) -> Result<(), Error> {
        let path = format!("/containers/{}/restart?t={STOP_WAIT}", escape(id));
        self.post(&path, SLOW).await.map(drop)
    }

    /// The IDs of the containers that run now.
    pub async fn running(&self) -> Result<Vec<String>, Error> {
        let path = format!("/containers/json?filters={}", escape(ONLY_RUNNING));
        let listed: Vec<Listed> = self.get(&path).await?;
        Ok(listed.into_iter().map(|listed| listed.id).collect())
    }

    pub async fn sample(&self, id: &str) -> Result<Sample, Error> {
        let path = format!(
            "/containers/{}/stats?stream=false&one-shot=true",
            escape(id)
        );
        let stats: Stats = self.get(&path).await?;
        Ok(Sample::from_stats(&stats))
    }

    /// A reading of each container that runs. One that stopped in the meantime is left out.
    pub async fn samples(&self) -> Result<Vec<(String, Sample)>, Error> {
        let running = self.running().await?;
        let samples: Vec<Option<(String, Sample)>> =
            futures::stream::iter(running.into_iter().map(|id| async move {
                match self.sample(&id).await {
                    Ok(sample) => Some((id, sample)),
                    Err(error) => {
                        tracing::debug!(%error, id, "no reading");
                        None
                    }
                }
            }))
            .buffered(AT_ONCE)
            .collect()
            .await;
        Ok(samples.into_iter().flatten().collect())
    }

    pub async fn disk(&self) -> Result<Disk, Error> {
        let df: Df = self.get("/system/df").await?;
        Ok(Disk::from_df(&df))
    }

    /// Deletes images that no tag and no container uses, and Docker's build cache that nothing
    /// uses. Containers and volumes are never touched: they hold distroboxes and data. Gives the
    /// bytes it freed.
    pub async fn prune(&self) -> Result<u64, Error> {
        let path = format!("/images/prune?filters={}", escape(ONLY_DANGLING));
        let images: Pruned = wire::parse("prune", &self.post(&path, PRUNE).await?)?;
        let mut freed = images.space_reclaimed;
        // Podman has no build cache of its own here: buildah's lives with its images.
        if self.engine() == Engine::Docker {
            let cache: Pruned = wire::parse("prune", &self.post("/build/prune", PRUNE).await?)?;
            freed += cache.space_reclaimed;
        }
        Ok(freed)
    }

    /// The containers' events from now on. The stream ends with an error when the line breaks.
    pub async fn events(
        &self,
    ) -> Result<impl Stream<Item = Result<Event, Error>> + Send + 'static, Error> {
        let path = format!("/events?filters={}", escape(ONLY_CONTAINERS));
        let lines = self.socket.lines(&path).await?;
        Ok(lines.filter_map(|line| async move {
            let line = match line {
                Ok(line) => line,
                Err(error) => return Some(Err(error)),
            };
            if line.trim_ascii().is_empty() {
                return None;
            }
            match wire::parse::<wire::Event>("event", &line) {
                Ok(event) => Event::from_wire(&event).map(Ok),
                Err(error) => Some(Err(error)),
            }
        }))
    }
}
