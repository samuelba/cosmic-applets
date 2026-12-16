//! The applet's line to NetworkManager.

use std::time::Duration;

use cosmic::iced::stream;
use cosmic_network_core::{Error, Overview};
use cosmic_network_manager::{AgentEvent, Client};
use futures::channel::mpsc::Sender;
use futures::{SinkExt, Stream};

const RETRY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Client),
    Overview(Box<Overview>),
    Agent(AgentEvent),
    /// The bus is gone. The line is tried again.
    Lost,
}

/// Everything that happens, for as long as the applet runs.
pub(crate) fn follow() -> impl Stream<Item = Event> + Send {
    stream::channel(16, |mut output: Sender<Event>| async move {
        loop {
            if let Err(error) = session(&output).await {
                tracing::warn!(%error, "no line to NetworkManager");
            }
            let _ = output.send(Event::Lost).await;
            tokio::time::sleep(RETRY).await;
        }
    })
}

async fn session(output: &Sender<Event>) -> Result<(), Error> {
    let client = Client::connect().await?;
    let mut watch = client.watch().await?;
    let mut states = output.clone();
    let mut questions = output.clone();
    let _ = states.send(Event::Ready(client.clone())).await;

    let (sender, mut asked) = tokio::sync::mpsc::unbounded_channel();
    let follow_states = async {
        while let Some(snapshot) = watch.next().await {
            let overview = Box::new(Overview::new(&snapshot));
            let _ = states.send(Event::Overview(overview)).await;
        }
    };
    let follow_questions = async {
        while let Some(event) = asked.recv().await {
            let _ = questions.send(Event::Agent(event)).await;
        }
    };
    let answer = async {
        if let Err(error) = client.serve_secrets(sender).await {
            tracing::warn!(%error, "no answers to questions for passwords");
        }
        futures::future::pending::<()>().await;
    };
    tokio::select! {
        () = follow_states => {}
        () = follow_questions => {}
        () = answer => {}
    }
    Ok(())
}
