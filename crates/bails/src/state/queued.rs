//! A write-behind in front of a backing (#568), as Wicket's asynchronous page store.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use super::{BackedVersion, Backing, Found, Record, SessionId, StateKey, now_millis};
use crate::lifecycle::ApplicationListener;
use crate::{App, BoxFuture, Result};

/// A [`Backing`] that queues its writes, which a background task writes to `B` in order (#568): for a slow backing,
/// on disk, in a database or in Redis.
///
/// Reads find the versions whose write is pending; forgetting a version drops its pending write, when a later one of its
/// page is pending too (#1679), so under load only the versions kept are written; removing a session drops its pending writes, and its removal is
/// queued after the write in flight. A full queue takes its oldest write in the request that would add one. The
/// application runs the [`writer`](Self::writer) where `B` can do its work, and closes the queue when it stops, which
/// writes what is pending: the queue is an [`ApplicationListener`] that does it, or [`close`](Self::close) does. What
/// is pending when the process ends otherwise is lost.
///
/// Cloned, it is the same queue.
pub struct Queued<B> {
    shared: Arc<Shared<B>>,
}

impl<B> Clone for Queued<B> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<B> std::fmt::Debug for Queued<B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let queue = self.shared.queue();
        f.debug_struct("Queued")
            .field("pending", &queue.ops.len())
            .field("capacity", &self.shared.capacity)
            .field("closed", &queue.closed)
            .finish_non_exhaustive()
    }
}

struct Shared<B> {
    backing: B,
    capacity: usize,
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    /// The writes and removals pending, the oldest first.
    ops: VecDeque<Op>,
    /// Whether the first is being written: it stays in the queue until it is.
    writing: bool,
    closed: bool,
    writer: bool,
    wakers: Vec<Waker>,
}

#[derive(Clone)]
enum Op {
    Write(Record),
    Forget(StateKey),
    Remove(SessionId),
}

impl Op {
    fn session(&self) -> &SessionId {
        match self {
            Op::Write(record) => &record.key.session,
            Op::Forget(key) => &key.session,
            Op::Remove(session) => session,
        }
    }
}

/// What a caller waits for.
enum Turn {
    /// The first op, which it writes.
    Write(Op),
    /// Its op went into the queue.
    Queued,
    /// The queue is empty, or closed for its op.
    Done,
}

impl<B: Backing + 'static> Queued<B> {
    /// A queue of at most `capacity` writes, at least 1, in front of `backing`.
    pub fn new(backing: B, capacity: usize) -> Self {
        Self {
            shared: Arc::new(Shared {
                backing,
                capacity: capacity.max(1),
                queue: Mutex::default(),
            }),
        }
    }

    /// The backing behind the queue.
    pub fn backing(&self) -> &B {
        &self.shared.backing
    }

    /// The number of writes and removals pending.
    pub fn pending(&self) -> usize {
        self.shared.queue().ops.len()
    }

    /// The task that writes the queue, until it is closed and written; given once, `None` after. A failed write is
    /// logged, and the next one runs.
    pub fn writer(&self) -> Option<BoxFuture<'static, ()>> {
        let mut queue = self.shared.queue();
        if std::mem::replace(&mut queue.writer, true) {
            return None;
        }
        let shared = Arc::clone(&self.shared);
        Some(Box::pin(async move {
            while let Turn::Write(op) = poll_fn(|cx| shared.poll_turn(cx, None, true)).await {
                shared.write_first(op).await;
            }
        }))
    }

    /// Writes what is pending.
    pub async fn flush(&self) {
        self.shared.flush().await;
    }

    /// Closes the queue, whose writes then happen in the caller, and writes what is pending.
    pub async fn close(&self) {
        {
            let mut queue = self.shared.queue();
            queue.closed = true;
            queue.wake();
        }
        self.shared.flush().await;
    }
}

impl<B> Shared<B> {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<B: Backing> Shared<B> {
    /// Queues `op` when there is room, or gives the first op to write when no one writes it; with no op, gives the first
    /// op, or done once the queue is empty, or, for the writer, closed and empty.
    fn poll_turn(&self, cx: &mut Context<'_>, op: Option<&Op>, writer: bool) -> Poll<Turn> {
        let mut queue = self.queue();
        if let Some(op) = op {
            if queue.closed {
                return Poll::Ready(Turn::Done);
            }
            if queue.ops.len() < self.capacity || matches!(op, Op::Remove(_)) {
                queue.ops.push_back(op.clone());
                queue.wake();
                return Poll::Ready(Turn::Queued);
            }
        }
        if !queue.writing
            && let Some(first) = queue.ops.front().cloned()
        {
            queue.writing = true;
            return Poll::Ready(Turn::Write(first));
        }
        if op.is_none() && queue.ops.is_empty() && (!writer || queue.closed) {
            return Poll::Ready(Turn::Done);
        }
        if !queue.wakers.iter().any(|waker| waker.will_wake(cx.waker())) {
            queue.wakers.push(cx.waker().clone());
        }
        Poll::Pending
    }

    /// Writes the first op, taken with [`poll_turn`](Self::poll_turn), and takes it out of the queue.
    async fn write_first(&self, op: Op) {
        let mut writing = Writing {
            shared: self,
            done: false,
        };
        let written = match &op {
            Op::Write(record) => self.backing.write(record.clone()).await,
            Op::Forget(key) => self.backing.forget(key).await,
            Op::Remove(session) => self.backing.remove_session(session).await,
        };
        if let Err(error) = written {
            tracing::warn!("a queued write of a page failed: {error}");
        }
        writing.done = true;
        drop(writing);
    }

    async fn flush(&self) {
        while let Turn::Write(op) = poll_fn(|cx| self.poll_turn(cx, None, false)).await {
            self.write_first(op).await;
        }
    }

    /// Queues `op`, or writes it when the queue is closed.
    async fn push(&self, op: Op) -> Result<()> {
        loop {
            match poll_fn(|cx| self.poll_turn(cx, Some(&op), false)).await {
                Turn::Queued => return Ok(()),
                Turn::Write(first) => self.write_first(first).await,
                Turn::Done => {
                    return match op {
                        Op::Write(record) => self.backing.write(record).await,
                        Op::Forget(key) => self.backing.forget(&key).await,
                        Op::Remove(session) => self.backing.remove_session(&session).await,
                    };
                }
            }
        }
    }
}

/// The first op of the queue being written: out of the queue once it is, left there for another try when its write is
/// dropped.
struct Writing<'s, B> {
    shared: &'s Shared<B>,
    done: bool,
}

impl<B> Drop for Writing<'_, B> {
    fn drop(&mut self) {
        let mut queue = self.shared.queue();
        if self.done {
            queue.ops.pop_front();
        }
        queue.writing = false;
        queue.wake();
    }
}

impl Queue {
    /// Drops the pending write of `key`, unless it is being written, or none after it writes its page's spending and
    /// browser tab.
    fn drop_write(&mut self, key: &StateKey) {
        let first = usize::from(self.writing);
        let mut later: Option<&Record> = None;
        let mut found = None;
        for (at, op) in self.ops.iter().enumerate().skip(first).rev() {
            let Op::Write(record) = op else {
                continue;
            };
            if record.key.instance != key.instance || record.key.session != key.session {
                continue;
            }
            if record.key.version == key.version {
                found = later
                    .filter(|later| {
                        later.spending.stamp >= record.spending.stamp
                            && (later.key.tab.is_some() || record.key.tab.is_none())
                    })
                    .map(|_| at);
                break;
            }
            later = later.or(Some(record));
        }
        if let Some(at) = found {
            self.ops.remove(at);
            self.wake();
        }
    }

    fn wake(&mut self) {
        self.wakers.drain(..).for_each(Waker::wake);
    }
}

impl<B: Backing + 'static> Backing for Queued<B> {
    fn write(&self, record: Record) -> BoxFuture<'_, Result<()>> {
        Box::pin(self.shared.push(Op::Write(record)))
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>> {
        Box::pin(async move {
            let mut pending = Found::default();
            let mut removed = false;
            let mut forgotten = false;
            {
                let queue = self.shared.queue();
                for op in queue.ops.iter().rev() {
                    match op {
                        Op::Remove(session) if *session == key.session => {
                            removed = true;
                            break;
                        }
                        Op::Forget(forgot)
                            if pending.version.is_none()
                                && (&forgot.session, forgot.instance, forgot.version)
                                    == (&key.session, key.instance, key.version) =>
                        {
                            forgotten = true;
                        }
                        Op::Write(record)
                            if record.key.session == key.session && record.key.instance == key.instance =>
                        {
                            if pending.version.is_none() && !forgotten && record.key.version == key.version {
                                pending.version = Some(BackedVersion {
                                    state: record.state.clone(),
                                    expires: record.expires,
                                });
                            }
                            if pending
                                .spending
                                .as_ref()
                                .is_none_or(|spending| spending.stamp < record.spending.stamp)
                            {
                                pending.spending = Some(record.spending.clone());
                            }
                        }
                        _ => {}
                    }
                }
            }
            pending.version = pending.version.filter(|version| version.expires > now_millis());
            if removed {
                return Ok(pending);
            }
            let found = self.shared.backing.read(key).await?;
            Ok(Found {
                version: pending.version.or(found.version.filter(|_| !forgotten)),
                spending: match (pending.spending, found.spending) {
                    (Some(pending), Some(found)) if found.stamp > pending.stamp => Some(found),
                    (pending, found) => pending.or(found),
                },
            })
        })
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.shared.queue().drop_write(key);
        Box::pin(self.shared.push(Op::Forget(key.clone())))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            {
                let mut queue = self.shared.queue();
                let first = usize::from(queue.writing);
                let mut at = 0;
                queue.ops.retain(|op| {
                    at += 1;
                    at <= first || op.session() != session
                });
            }
            self.shared.push(Op::Remove(session.clone())).await
        })
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        self.shared.backing.clean_up()
    }

    fn lists_pages(&self) -> bool {
        self.shared.backing.lists_pages()
    }

    /// Writes what is pending first, so the backing lists every version.
    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        Box::pin(async move {
            self.shared.flush().await;
            self.shared.backing.pages(session).await
        })
    }
}

impl<B: Backing + 'static> ApplicationListener for Queued<B> {
    /// Closes the queue, and writes what is pending.
    fn stopping<'a>(&'a self, _app: &'a App) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.close().await;
            Ok(())
        })
    }
}
