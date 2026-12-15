//! Connections watched for their client closing them, as Poem's server does not cancel their requests then (#760).

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::task::{Context, Poll, ready};

use poem::Addr;
use poem::http::uri::Scheme;
use poem::listener::Acceptor;
use poem::web::{LocalAddr, RemoteAddr};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch as signal;

/// Watches each connection `acceptor` takes for its client closing it, for [`Server::new_with_acceptor`](poem::Server):
/// an event the application did not detach is then cancelled, as Poem's server does not cancel it (#760).
pub fn watch<A: Acceptor>(acceptor: A) -> Watch<A> {
    Watch(acceptor)
}

/// An acceptor whose connections are watched for their client closing them: made by [`watch`].
#[derive(Debug)]
pub struct Watch<A>(A);

impl<A: Acceptor> Acceptor for Watch<A> {
    type Io = Watched<A::Io>;

    fn local_addr(&self) -> Vec<LocalAddr> {
        self.0.local_addr()
    }

    async fn accept(&mut self) -> io::Result<(Self::Io, LocalAddr, RemoteAddr, Scheme)> {
        let (io, local, remote, scheme) = self.0.accept().await?;
        let (closed, watcher) = signal::channel(false);
        let key = key(&local, &remote);
        if let Some(key) = key {
            connections().insert(key, watcher);
        }
        Ok((Watched { io, key, closed }, local, remote, scheme))
    }
}

/// A connection taken by [`Watch`], which signals its client closing it to the events on it.
#[derive(Debug)]
pub struct Watched<T> {
    io: T,
    key: Option<Connection>,
    closed: signal::Sender<bool>,
}

impl<T: AsyncRead + Unpin> AsyncRead for Watched<T> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let read = ready!(Pin::new(&mut self.io).poll_read(cx, buf));
        if read.is_err() || (buf.filled().len() == before && buf.remaining() > 0) {
            self.closed.send_replace(true);
        }
        Poll::Ready(read)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Watched<T> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }
}

impl<T> Drop for Watched<T> {
    fn drop(&mut self) {
        self.closed.send_replace(true);
        if let Some(key) = self.key {
            let mut connections = connections();
            if connections
                .get(&key)
                .is_some_and(|watcher| watcher.same_channel(&self.closed.subscribe()))
            {
                connections.remove(&key);
            }
        }
    }
}

/// A connection by its local and remote addresses, which Poem gives each of its requests.
type Connection = (SocketAddr, SocketAddr);

fn key(local: &LocalAddr, remote: &RemoteAddr) -> Option<Connection> {
    match (&local.0, &remote.0) {
        (Addr::SocketAddr(local), Addr::SocketAddr(remote)) => Some((*local, *remote)),
        _ => None,
    }
}

/// The connections [`Watch`] took that are open, each with the signal of its client closing it.
fn connections() -> MutexGuard<'static, HashMap<Connection, signal::Receiver<bool>>> {
    static CONNECTIONS: OnceLock<Mutex<HashMap<Connection, signal::Receiver<bool>>>> = OnceLock::new();
    CONNECTIONS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The signal of the client closing the connection of a request, when [`Watch`] took it.
pub(crate) fn closed(local: &LocalAddr, remote: &RemoteAddr) -> Option<signal::Receiver<bool>> {
    key(local, remote).and_then(|key| connections().get(&key).cloned())
}
