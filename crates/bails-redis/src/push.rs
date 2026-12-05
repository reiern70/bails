//! The bus that carries what the servers push to the pages (#13) between them, through Redis' publish and subscribe.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use bails::push::{Deliver, PushBus, Pushed};
use futures_util::StreamExt;
use redis::aio::{ConnectionManager, PubSubStream};
use redis::{AsyncCommands, IntoConnectionInfo};
use serde::{Deserialize, Serialize};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// The channel of the pushes, unless the application names another.
pub const DEFAULT_CHANNEL: &str = "bails:push";

/// The pushes that wait to be published, at most: past them, while Redis does not answer, a push reaches only the
/// pages of its own server.
const WAITING: usize = 4096;

/// The longest wait before subscribing again, after Redis stopped answering.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// What goes through the channel: a push, and the server it comes from, which gave it to its own pages already.
#[derive(Serialize, Deserialize)]
struct Message {
    from: String,
    pushed: Pushed,
}

/// Carries the pushes of every server to every other through a channel of Redis' publish and subscribe, so a page
/// connected to one server gets what a handler or a task pushed on another (#13).
///
/// ```
/// # async fn example() -> bails::Result<()> {
/// use bails::App;
/// use bails_redis::RedisPushBus;
///
/// let bus = RedisPushBus::connect("redis://127.0.0.1:6379").await?;
/// let app = App::builder().push_bus(bus).build();
/// # let _ = app;
/// # Ok(())
/// # }
/// ```
///
/// A push goes at once to the pages of the server that sends it, and through Redis to the others, as JSON, in the
/// order it sends them. What Redis does not carry is lost: the pushes sent while it does not answer, or while a server
/// subscribes again, reach only the pages of the server that sent them (its pages get them all), and the others' pages
/// get what follows. Pages that must not miss anything read what changed when they get the next push, as a table that
/// reloads its rows. In a cluster, any node will do: Redis carries what is published on one to the subscribers of all.
///
/// It is cheap to clone: the clones share the connections. It needs Tokio, whose runtime runs its two tasks: one
/// publishes, the other listens to the channel. They end when the last clone is dropped.
#[derive(Clone)]
pub struct RedisPushBus {
    shared: Arc<Shared>,
}

struct Shared {
    channel: String,
    /// This server's name in the channel, so it skips its own pushes.
    server: String,
    listeners: Mutex<Vec<Deliver>>,
    publish: mpsc::Sender<String>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        for task in self.tasks.get_mut().unwrap_or_else(PoisonError::into_inner).drain(..) {
            task.abort();
        }
    }
}

impl fmt::Debug for RedisPushBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedisPushBus")
            .field("channel", &self.shared.channel)
            .finish_non_exhaustive()
    }
}

impl RedisPushBus {
    /// The bus on the channel `bails:push` of the Redis node at `url`, subscribed once this returns.
    pub async fn connect(url: impl IntoConnectionInfo) -> bails::Result<Self> {
        Self::connect_to(url, DEFAULT_CHANNEL).await
    }

    /// The bus on `channel` of the Redis node at `url`, subscribed once this returns: several applications that share
    /// one Redis each have a channel of their own.
    ///
    /// # Panics
    ///
    /// When `channel` is empty, or when this does not run on Tokio.
    pub async fn connect_to(url: impl IntoConnectionInfo, channel: &str) -> bails::Result<Self> {
        assert!(!channel.is_empty(), "the channel of the pushes has a name");
        let client = redis::Client::open(url).map_err(cannot_connect)?;
        let publisher = ConnectionManager::new(client.clone()).await.map_err(cannot_connect)?;
        let stream = subscribe(&client, channel).await.map_err(cannot_connect)?;
        let runtime = Handle::current();
        let (publish, waiting) = mpsc::channel(WAITING);
        let shared = Arc::new(Shared {
            channel: channel.to_owned(),
            server: bails::state::SessionId::generate().as_str().to_owned(),
            listeners: Mutex::new(Vec::new()),
            publish,
            tasks: Mutex::new(Vec::new()),
        });
        let tasks = [
            runtime.spawn(publish_all(publisher, channel.to_owned(), waiting)),
            runtime.spawn(listen_all(client, Arc::downgrade(&shared), stream)),
        ];
        shared
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(tasks);
        Ok(Self { shared })
    }
}

impl Shared {
    fn listeners(&self) -> MutexGuard<'_, Vec<Deliver>> {
        self.listeners.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn deliver(&self, pushed: Arc<Pushed>) {
        let listeners = self.listeners().clone();
        for deliver in listeners {
            deliver(Arc::clone(&pushed));
        }
    }

    /// Gives this server's listeners a push of another server, as the channel brought it.
    fn received(&self, payload: &[u8]) {
        match serde_json::from_slice::<Message>(payload) {
            Ok(message) if message.from == self.server => {}
            Ok(message) => self.deliver(Arc::new(message.pushed)),
            Err(error) => tracing::warn!("the channel {} brought what is no push: {error}", self.channel),
        }
    }
}

impl PushBus for RedisPushBus {
    fn publish(&self, pushed: Arc<Pushed>) {
        let shared = &self.shared;
        let message = Message {
            from: shared.server.clone(),
            pushed: Pushed::clone(&pushed),
        };
        shared.deliver(pushed);
        match serde_json::to_string(&message) {
            Ok(json) => {
                if shared.publish.try_send(json).is_err() {
                    tracing::warn!("Redis takes no more pushes: this one reaches only this server's pages");
                }
            }
            Err(error) => tracing::warn!("a push cannot be written as JSON: {error}"),
        }
    }

    fn listen(&self, deliver: Deliver) {
        self.shared.listeners().push(deliver);
    }
}

async fn subscribe(client: &redis::Client, channel: &str) -> redis::RedisResult<PubSubStream> {
    let mut pubsub = client.get_async_pubsub().await?;
    pubsub.subscribe(channel).await?;
    Ok(pubsub.into_on_message())
}

/// Publishes the pushes in the order they were sent; the connection reconnects by itself.
async fn publish_all(mut connection: ConnectionManager, channel: String, mut waiting: mpsc::Receiver<String>) {
    while let Some(json) = waiting.recv().await {
        if let Err(error) = connection.publish::<_, _, ()>(&channel, json).await {
            tracing::warn!("Redis did not take a push, which reaches only this server's pages: {error}");
        }
    }
}

/// Gives the listeners what the channel brings, and subscribes again when Redis stops answering, after a while that
/// doubles up to half a minute.
async fn listen_all(client: redis::Client, shared: Weak<Shared>, mut stream: PubSubStream) {
    loop {
        while let Some(message) = stream.next().await {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            shared.received(message.get_payload_bytes());
        }
        let Some(channel) = shared.upgrade().map(|shared| shared.channel.clone()) else {
            return;
        };
        tracing::warn!("the subscription to {channel} ended: subscribing again");
        let mut wait = Duration::from_millis(250);
        stream = loop {
            tokio::time::sleep(wait).await;
            match subscribe(&client, &channel).await {
                Ok(stream) => break stream,
                Err(error) => {
                    tracing::warn!("cannot subscribe to {channel} again: {error}");
                    wait = (wait * 2).min(LONGEST_WAIT);
                }
            }
        };
    }
}

fn cannot_connect(error: redis::RedisError) -> bails::Error {
    bails::Error::internal("the Redis bus cannot connect to Redis", error)
}
