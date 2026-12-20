//! A state store in memory, backed by a store for good: on disk, in a database or in Redis (#568).

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use super::memory::{Written, parse};
use super::{
    InstanceId, MemoryStore, MemoryStoreLimits, RenderKey, SessionId, Spend, StateKey, StateStore, StateToken,
    StoredState, aside, claimed, now_millis,
};
use crate::{BoxFuture, Error, ErrorKind, Result};

/// Where a [`BackedStore`] keeps the versions of its pages for good, with what their events spent (#568).
///
/// [`FileBacking`](super::FileBacking) keeps them on disk; [`Queued`](super::Queued) writes them to another backing
/// from a background task.
pub trait Backing: Send + Sync {
    /// Writes `record`'s version, replacing one of its key, and its page's spending, unless the backing has one of a
    /// higher stamp.
    fn write(&self, record: Record) -> BoxFuture<'_, Result<()>>;

    /// The version `key` names, unless it expired, and the spending of its page.
    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>>;

    /// Removes the version `key` names, which the back button no longer reaches (#591), and keeps its page's spending;
    /// one it does not keep is no error.
    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>>;

    /// Removes every page of `session`.
    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>>;

    /// Removes what expired.
    fn clean_up(&self) -> BoxFuture<'_, Result<()>>;

    /// Whether it [lists the pages](Self::pages) of a session (#578), as Bails' backings do: a [`BackedStore`] in
    /// front of it then [sets aside](StateStore::set_aside) the pages of a session that ended on its own for its user.
    /// By default it does not.
    fn lists_pages(&self) -> bool {
        false
    }

    /// Every version of `session` it keeps that did not expire (#578), each with its page's spending, the one of the
    /// highest stamp written, but with the stamp of the version's own write; a page's versions in the order they were
    /// written, the stamps of their writes rising. None for a session it keeps nothing of.
    ///
    /// A [`BackedStore`] writes them again, in that order, under another session, and so moves them.
    ///
    /// By default an error: a backing that does not [list its pages](Self::lists_pages) is never asked to.
    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        let _ = session;
        Box::pin(std::future::ready(Err(Error::new(
            ErrorKind::Internal,
            "this backing does not list the pages of a session",
        ))))
    }
}

impl<B: Backing + ?Sized> Backing for Arc<B> {
    fn write(&self, record: Record) -> BoxFuture<'_, Result<()>> {
        (**self).write(record)
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>> {
        (**self).read(key)
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        (**self).forget(key)
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        (**self).remove_session(session)
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        (**self).clean_up()
    }

    fn lists_pages(&self) -> bool {
        (**self).lists_pages()
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        (**self).pages(session)
    }
}

/// A version of a page, as a [`Backing`] writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// Where it is kept.
    pub key: StateKey,
    /// The encoded state.
    pub state: Bytes,
    /// When it expires, in milliseconds since the Unix epoch.
    pub expires: u64,
    /// Its page's spending when it was written.
    pub spending: Spending,
}

/// What a [`Backing`] found of a version and its page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The version, unless it is gone or expired.
    pub version: Option<BackedVersion>,
    /// The spending of its page, the one of the highest stamp written.
    pub spending: Option<Spending>,
}

/// A version a [`Backing`] keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackedVersion {
    /// The encoded state.
    pub state: Bytes,
    /// When it expires, in milliseconds since the Unix epoch.
    pub expires: u64,
}

/// The renders a page instance spent (#176) and the numbers it gave its versions, written with each of its versions, so
/// a restart never runs an event twice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spending {
    /// Higher with each write of the page: a backing keeps the spending of the highest.
    pub stamp: u64,
    /// The highest number the page gave a version.
    pub next: u32,
    /// The renders spent, the latest last.
    pub renders: Vec<SpentRender>,
    /// When the newest render forgotten was made (#218).
    pub forgotten: Option<u64>,
}

/// The format of a spending's bytes, their first byte.
const SPENDING_FORMAT: u8 = 1;

impl Spending {
    /// Its bytes, as a backing keeps them: a byte of their format, then the spending.
    pub fn to_bytes(&self) -> Vec<u8> {
        postcard::to_extend(self, vec![SPENDING_FORMAT]).expect("a spending is written to memory")
    }

    /// The spending `bytes` hold, as [`to_bytes`](Self::to_bytes) writes them.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        match bytes.split_first() {
            Some((&SPENDING_FORMAT, rest)) => {
                postcard::from_bytes(rest).map_err(|error| Error::internal("a page's spending cannot be read", error))
            }
            _ => Err(Error::new(
                ErrorKind::Internal,
                "a page's spending is of no known format",
            )),
        }
    }
}

/// How much a backing that counts pages and versions keeps, as the SQL and Redis ones do (#568).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackingLimits {
    /// Page instances of one session; those written longest ago go first.
    pub pages_per_session: usize,
    /// Versions of one page instance; those written longest ago go first.
    pub versions_per_page: usize,
}

impl Default for BackingLimits {
    /// 50 pages per session, 20 versions each: more than the memory in front keeps by default, so the back button
    /// finds the versions it let go.
    fn default() -> Self {
        Self {
            pages_per_session: 50,
            versions_per_page: 20,
        }
    }
}

/// A render a page spent (#176).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpentRender {
    /// The render's id.
    pub render: u64,
    /// The version it is of.
    pub of: u32,
    /// The version its event makes, or the one it kept.
    pub version: u32,
    /// When it is forgotten, in milliseconds since the Unix epoch.
    pub expires: u64,
}

/// A [`MemoryStore`] in front of a [`Backing`] (#568): the pages live in memory, bounded, and their versions are written
/// to the backing, which finds them again once memory let them go, or after a restart.
///
/// Renders are spent in memory; each version is written with its page's spending, so a restart never runs an event
/// twice. The version an Ajax event's answer replaced in the address bar, which the back button no longer reaches, the
/// backing [forgets](Backing::forget) (#591). Where the write happens is the backing's: in the request, as
/// [`FileBacking`](super::FileBacking) does, or from a background task, behind [`Queued`](super::Queued). For one
/// server, or several with sticky sessions; several without use a store they share.
///
/// In front of a backing that [lists the pages](Backing::lists_pages) of a session, as Bails' do, it
/// [sets aside](StateStore::set_aside) the pages of a session that ended on its own for the user a login
/// [claimed](StateStore::claim) it for (#578), in the backing: it writes them again under a session of the user's,
/// `aside-` and a hash of the user, which the user's next claim writes again under the session it claims. Which user
/// it claimed a session for, it keeps in the backing too, as a version of a session of its own, `claim-` and a hash of
/// the session's id, until the time the claim was given for. So a restart, or another server with sticky sessions,
/// finds them, and the backing's limits and cleanup hold for them as for any page.
#[derive(Debug)]
pub struct BackedStore<B> {
    memory: MemoryStore,
    backing: B,
}

/// How many times an operation reads its page again when memory lets it go as fast as it is read.
const TRIES: usize = 3;

impl<B: Backing> BackedStore<B> {
    /// A store with the [default limits](MemoryStoreLimits::default) in memory, in front of `backing`.
    pub fn new(backing: B) -> Self {
        Self {
            memory: MemoryStore::backed(MemoryStoreLimits::default()),
            backing,
        }
    }

    /// Keeps as much as `limits` says in memory.
    pub fn limits(mut self, limits: MemoryStoreLimits) -> Self {
        self.memory = MemoryStore::backed(limits);
        self
    }

    /// The backing.
    pub fn backing(&self) -> &B {
        &self.backing
    }

    /// The number of page instances in memory.
    pub fn in_memory(&self) -> usize {
        self.memory.len()
    }

    /// Reads `key` from the backing, and makes its page known whole; puts the version in memory when it is there.
    async fn restore(&self, key: &StateKey) -> Result<Option<Bytes>> {
        let found = self.backing.read(key).await?;
        self.restore_found(key, found)
    }

    /// Reads `key` from the backing for a load: a page the backing does not keep is not made in memory, so a token that
    /// names none lets no other page go.
    async fn restore_found_only(&self, key: &StateKey) -> Result<Option<Bytes>> {
        let found = self.backing.read(key).await?;
        if found.version.is_none() && found.spending.is_none() {
            return Ok(None);
        }
        self.restore_found(key, found)
    }

    fn restore_found(&self, key: &StateKey, found: Found) -> Result<Option<Bytes>> {
        self.memory
            .restore(&key.session, key.instance, &found.spending.unwrap_or_default());
        let Some(version) = found.version else {
            return Ok(None);
        };
        let left = version.expires.saturating_sub(now_millis());
        if left == 0 {
            return Ok(None);
        }
        self.memory
            .put(key, version.state.clone(), Instant::now() + Duration::from_millis(left));
        Ok(Some(version.state))
    }

    /// Writes the versions `records` hold again under `session` (#578), each page's in the order they come, and no
    /// sooner expired than `until` when there is one.
    async fn write_under(&self, records: Vec<Record>, session: &SessionId, until: Option<u64>) -> Result<()> {
        for mut record in records {
            record.key.session = session.clone();
            record.key.tab = None;
            if let Some(until) = until {
                record.expires = record.expires.max(until);
            }
            self.backing.write(record).await?;
        }
        Ok(())
    }

    /// The user the backing keeps that `session` was claimed for (#578), unless the claim expired.
    async fn claimed_for(&self, session: &SessionId) -> Result<Option<String>> {
        let found = self.backing.read(&claim_key(session)).await?;
        Ok(found
            .version
            .filter(|claim| claim.expires > now_millis())
            .and_then(|claim| String::from_utf8(claim.state.to_vec()).ok()))
    }

    async fn write(&self, key: &StateKey, written: Written) -> Result<StateToken> {
        self.backing
            .write(Record {
                key: key.clone(),
                state: written.state,
                expires: written.expires,
                spending: written.spending,
            })
            .await?;
        Ok(written.token)
    }
}

fn let_go() -> Error {
    Error::new(
        ErrorKind::Internal,
        "the page was let go of memory as fast as it was read from its backing",
    )
}

impl<B: Backing> StateStore for BackedStore<B> {
    fn instance_of(&self, _session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        parse(token).map(|(instance, _)| instance)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            for _ in 0..TRIES {
                if let Some(written) = self.memory.save_known(key, state.clone(), ttl) {
                    return self.write(key, written).await;
                }
                self.restore(key).await?;
            }
            Err(let_go())
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async move {
            if let Some(stored) = self.memory.load_now(session, token) {
                return Ok(Some(stored));
            }
            let Some((instance, version)) = parse(token) else {
                return Ok(None);
            };
            let key = StateKey {
                session: session.clone(),
                instance,
                version,
                tab: None,
            };
            Ok(self
                .restore_found_only(&key)
                .await?
                .map(|state| StoredState { key, state }))
        })
    }

    /// Removes it from the backing alone: memory keeps the page's last versions, for a tab still on this one.
    fn replaced<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.backing.forget(key)
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.memory.remove_session(session).await?;
            self.backing.remove_session(session).await?;
            if self.backing.lists_pages() {
                self.backing.remove_session(&claimed(session)).await?;
            }
            Ok(())
        })
    }

    fn sets_aside(&self) -> bool {
        self.backing.lists_pages()
    }

    /// Reads the session's pages from the backing, which keeps every version memory does, and writes them again under
    /// the session of the user it was claimed for, then removes them.
    fn set_aside<'a>(&'a self, session: &'a SessionId, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if !self.backing.lists_pages() {
                return self.remove_session(session).await;
            }
            self.memory.remove_session(session).await?;
            if let Some(user) = self.claimed_for(session).await? {
                let until = now_millis().saturating_add(u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX));
                let records = self.backing.pages(session).await?;
                self.write_under(records, &aside(&user), Some(until)).await?;
            }
            self.backing.remove_session(session).await?;
            self.backing.remove_session(&claimed(session)).await
        })
    }

    fn claim<'a>(&'a self, session: &'a SessionId, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if !self.backing.lists_pages() {
                return Ok(());
            }
            let from = aside(user);
            let records = self.backing.pages(&from).await?;
            if !records.is_empty() {
                self.write_under(records, session, None).await?;
                self.backing.remove_session(&from).await?;
            }
            self.backing
                .write(Record {
                    key: claim_key(session),
                    state: Bytes::copy_from_slice(user.as_bytes()),
                    expires: now_millis().saturating_add(u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX)),
                    spending: Spending::default(),
                })
                .await
        })
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        Box::pin(async move {
            for _ in 0..TRIES {
                if let Some(spent) = self.memory.spend_known(render, ttl) {
                    return spent;
                }
                self.restore(&rendered(render)).await?;
            }
            Err(let_go())
        })
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        _token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(async move {
            let key = rendered(render);
            let mut read = false;
            for _ in 0..TRIES {
                match self.memory.keep_known(render, ttl) {
                    Some(Some(written)) => return self.write(&key, written).await.map(Some),
                    Some(None) if read => return Ok(None),
                    _ => {}
                }
                self.restore(&key).await?;
                read = true;
            }
            Err(let_go())
        })
    }
}

/// The key of the version that keeps the user a session was claimed for (#578).
fn claim_key(session: &SessionId) -> StateKey {
    StateKey {
        session: claimed(session),
        instance: InstanceId(0),
        version: 0,
        tab: None,
    }
}

/// The key of the version `render` rendered.
fn rendered(render: &RenderKey) -> StateKey {
    StateKey {
        session: render.session.clone(),
        instance: render.instance,
        version: render.version,
        tab: None,
    }
}
