use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use rocket::listener::{Bind, Certificates, Connection, Endpoint, Listener};
use rocket::{Ignite, Request, Rocket};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;

/// The address a connection is served on, and its peer's: no two open connections share them.
type Addresses = (SocketAddr, SocketAddr);

/// The open connections of every [`Watched`] listener, each with the receiver its close wakes.
static OPEN: Mutex<BTreeMap<Addresses, Open>> = Mutex::new(BTreeMap::new());

/// Tells a connection from a later one between the same addresses.
static OPENED: AtomicU64 = AtomicU64::new(0);

struct Open {
    id: u64,
    closed: watch::Receiver<()>,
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
/// A connection is told by its own address and its peer's, so one over a Unix socket is not watched.
pub struct Watched<L> {
    listener: L,
    served: Option<SocketAddr>,
}

impl<L: Listener> Watched<L> {
    /// `listener`, whose connections stop their requests as they close, for [`Rocket::launch_on`].
    pub fn new(listener: L) -> Self {
        let served = listener.endpoint().ok().and_then(|served| served.socket_addr());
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
        Ok(WatchedConnection::new(connection, self.served.zip(peer)))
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
}

impl<C> WatchedConnection<C> {
    fn new(connection: C, addresses: Option<Addresses>) -> Self {
        let open = addresses.map(|addresses| {
            let id = OPENED.fetch_add(1, Ordering::Relaxed);
            let (closing, closed) = watch::channel(());
            open().insert(addresses, Open { id, closed });
            (addresses, id, closing)
        });
        Self { connection, open }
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
        Pin::new(&mut self.connection).poll_read(cx, buf)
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

/// Ends as `request`'s connection closes; never when it is not on a [`Watched`] listener.
pub(crate) fn closed(request: &Request<'_>) -> impl Future<Output = ()> + Send + 'static {
    let closed = request.remote().and_then(Endpoint::socket_addr).and_then(|peer| {
        let open = open();
        request
            .rocket()
            .endpoints()
            .filter_map(Endpoint::socket_addr)
            .find_map(|served| open.get(&(served, peer)))
            .map(|open| open.closed.clone())
    });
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
