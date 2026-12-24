use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use rocket::listener::{Bind, Certificates, Connection, Endpoint, Listener};
use rocket::{Ignite, Request, Rocket};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;
use tokio::time::{Sleep, sleep};

use crate::idle::{Patience, Reading};

/// The address a connection is served on, and its peer's: no two open connections share them.
type Addresses = (SocketAddr, SocketAddr);

/// The open connections of every [`Watched`] listener, each with the receiver its close wakes.
static OPEN: Mutex<BTreeMap<Addresses, Open>> = Mutex::new(BTreeMap::new());

/// Tells a connection from a later one between the same addresses.
static OPENED: AtomicU64 = AtomicU64::new(0);

struct Open {
    id: u64,
    closed: watch::Receiver<()>,
    reading: Arc<Mutex<Reading>>,
}

fn open() -> MutexGuard<'static, BTreeMap<Addresses, Open>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A listener whose connections, as they close, stop the requests they carry for a Bails application, unless it
/// detached them (#755), as a dropped request does on the other servers.
///
/// Rocket runs each request to its end, even once its connection closed; launched on this listener, it does not:
///
/// ```no_run
/// use bails_rocket::Watched;
/// use rocket::listener::DefaultListener;
///
/// # async fn serve(rocket: rocket::Rocket<rocket::Build>) -> Result<(), rocket::Error> {
/// rocket.launch_with::<Watched<DefaultListener>>().await?;
/// # Ok(())
/// # }
/// ```
///
/// On it too, an application's [idle timeout](bails::AppBuilder::body_idle_timeout) covers the start of a URL-encoded
/// form's body, which Rocket reads before it routes the request (#1670): that of any route, once the application is
/// [mounted](crate::mount), and with several, that of the most patient one. It covers neither a connection of HTTP/2
/// nor a request sent before the one ahead of it was answered.
///
/// A connection is told by its own address and its peer's, so one over a Unix socket is not watched.
pub struct Watched<L> {
    listener: L,
    served: Option<(SocketAddr, Arc<Patience>)>,
}

impl<L: Listener> Watched<L> {
    /// `listener`, whose connections stop their requests as they close, for [`Rocket::launch_on`].
    pub fn new(listener: L) -> Self {
        let served = listener.endpoint().ok().and_then(|served| served.socket_addr());
        let served = served.map(|address| (address, Patience::at(address)));
        Self { listener, served }
    }
}

impl<B: Bind> Bind for Watched<B> {
    type Error = B::Error;

    async fn bind(rocket: &Rocket<Ignite>) -> Result<Self, Self::Error> {
        B::bind(rocket).await.map(Self::new)
    }

    fn bind_endpoint(rocket: &Rocket<Ignite>) -> Result<Endpoint, Self::Error> {
        B::bind_endpoint(rocket)
    }
}

impl<L: Listener> Listener for Watched<L> {
    type Accept = L::Accept;

    type Connection = WatchedConnection<L::Connection>;

    async fn accept(&self) -> io::Result<Self::Accept> {
        self.listener.accept().await
    }

    async fn connect(&self, accept: Self::Accept) -> io::Result<Self::Connection> {
        let connection = self.listener.connect(accept).await?;
        let peer = connection.endpoint().ok().and_then(|peer| peer.socket_addr());
        Ok(WatchedConnection::new(connection, self.served.as_ref().zip(peer)))
    }

    fn endpoint(&self) -> io::Result<Endpoint> {
        self.listener.endpoint()
    }
}

/// A connection of a [`Watched`] listener.
pub struct WatchedConnection<C> {
    connection: C,
    /// Where it is among the open connections, and the sender whose drop wakes its requests.
    open: Option<(Addresses, u64, watch::Sender<()>)>,
    reading: Arc<Mutex<Reading>>,
    patience: Option<Arc<Patience>>,
    /// The wait for the start of a body.
    waiting: Option<Pin<Box<Sleep>>>,
}

impl<C> WatchedConnection<C> {
    fn new(connection: C, addresses: Option<(&(SocketAddr, Arc<Patience>), SocketAddr)>) -> Self {
        let reading = Arc::new(Mutex::new(Reading::Start(0)));
        let patience = addresses.map(|((_, patience), _)| Arc::clone(patience));
        let open = addresses.map(|((served, _), peer)| {
            let addresses = (*served, peer);
            let id = OPENED.fetch_add(1, Ordering::Relaxed);
            let (closing, closed) = watch::channel(());
            let reading = Arc::clone(&reading);
            open().insert(addresses, Open { id, closed, reading });
            (addresses, id, closing)
        });
        Self {
            connection,
            open,
            reading,
            patience,
            waiting: None,
        }
    }

    /// Polls the wait for the start of a body, should the connection be in one: an error once it was too long.
    fn poll_stalled(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut reading = lock(&self.reading);
        let wait = match *reading {
            Reading::Body => self.patience.as_ref().and_then(|patience| patience.wait()),
            Reading::Stalled => return Poll::Ready(Err(stalled_error())),
            _ => None,
        };
        let Some(wait) = wait else {
            self.waiting = None;
            return Poll::Pending;
        };
        let waiting = self.waiting.get_or_insert_with(|| Box::pin(sleep(wait)));
        if waiting.as_mut().poll(cx).is_pending() {
            return Poll::Pending;
        }
        self.waiting = None;
        *reading = Reading::Stalled;
        Poll::Ready(Err(stalled_error()))
    }
}

impl<C> Drop for WatchedConnection<C> {
    fn drop(&mut self) {
        if let Some((addresses, id, _)) = &self.open {
            let mut open = open();
            if open.get(addresses).is_some_and(|open| open.id == *id) {
                open.remove(addresses);
            }
        }
    }
}

impl<C: Connection> Connection for WatchedConnection<C> {
    fn endpoint(&self) -> io::Result<Endpoint> {
        self.connection.endpoint()
    }

    fn certificates(&self) -> Option<Certificates<'_>> {
        self.connection.certificates()
    }

    fn server_name(&self) -> Option<&str> {
        self.connection.server_name()
    }
}

impl<C: AsyncRead + Unpin> AsyncRead for WatchedConnection<C> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        match Pin::new(&mut self.connection).poll_read(cx, buf) {
            Poll::Pending => self.poll_stalled(cx),
            Poll::Ready(read) => {
                self.waiting = None;
                lock(&self.reading).came(&buf.filled()[before..]);
                Poll::Ready(read)
            }
        }
    }
}

impl<C: AsyncWrite + Unpin> AsyncWrite for WatchedConnection<C> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.connection).poll_write(cx, buf)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.connection).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.connection.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.connection).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.connection).poll_shutdown(cx)
    }
}

fn lock(reading: &Mutex<Reading>) -> MutexGuard<'_, Reading> {
    reading.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The error of a body whose start did not come in time.
pub(crate) fn stalled_error() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "the start of the body did not come in time")
}

/// What `take` takes of `request`'s connection; `None` when it is not on a [`Watched`] listener.
fn connection<T>(request: &Request<'_>, take: impl FnOnce(&Open) -> T) -> Option<T> {
    let peer = request.remote().and_then(Endpoint::socket_addr)?;
    let open = open();
    request
        .rocket()
        .endpoints()
        .filter_map(Endpoint::socket_addr)
        .find_map(|served| open.get(&(served, peer)))
        .map(take)
}

/// Does `change` to where the reading of `request`'s connection is, when it is on a [`Watched`] listener.
pub(crate) fn reading<T>(request: &Request<'_>, change: impl FnOnce(&mut Reading) -> T) -> Option<T> {
    let reading = connection(request, |open| Arc::clone(&open.reading))?;
    let mut reading = lock(&reading);
    Some(change(&mut reading))
}

/// Ends as `request`'s connection closes; never when it is not on a [`Watched`] listener.
pub(crate) fn closed(request: &Request<'_>) -> impl Future<Output = ()> + Send + 'static {
    let closed = connection(request, |open| open.closed.clone());
    async move {
        match closed {
            // Its sender is never sent on: the receiver changes only as the connection drops it.
            Some(mut closed) => {
                let _ = closed.changed().await;
            }
            None => std::future::pending().await,
        }
    }
}
