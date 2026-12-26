//! A state store in the server's memory.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::future::ready;
use std::hash::{BuildHasher, RandomState};
use std::num::NonZeroUsize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;

use super::{
    InstanceId, RENDER_RANDOM_BITS, RenderKey, SessionId, Spend, Spending, SpentRender, StateKey, StateStore,
    StateToken, StoredState, TabId, aside, now_millis,
};
use crate::{BoxFuture, Error, ErrorKind, Result};

/// How many spent renders a page instance remembers (#176); those spent longest ago are forgotten first.
pub(crate) const RENDERS_PER_PAGE: usize = 64;

/// The fewest pages a part of a [`MemoryStore`] keeps (#843): a store of fewer than twice as many is one part.
const PAGES_PER_PART: usize = 256;

/// The most parts of a [`MemoryStore`] for each CPU (#843).
const PARTS_PER_CPU: usize = 4;

/// The part of the pages a [`MemoryStore`] keeps, one in so many, that those no event used have for themselves: past it,
/// they go first.
const UNUSED_SHARE: usize = 4;

/// How much a [`MemoryStore`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryStoreLimits {
    /// Page instances in all, over all sessions; the least recently used go first, those no event used before the
    /// others while they are more than a quarter. A [`MemoryStore`] of at least 512 splits its sessions into parts, each
    /// with its share of them and a lock of its own (#843), and lets go of a part's pages when the part is full.
    pub pages: usize,
    /// Page instances of one session; its least recently used go first.
    pub pages_per_session: usize,
    /// Versions of one page instance; the oldest go first.
    pub versions_per_page: usize,
    /// Page instances of one browser tab of a session (#576), with
    /// [`AppBuilder::state_per_tab`](crate::AppBuilder::state_per_tab): a page is the tab's whose event saved it last,
    /// and the pages no tab's event saved yet are one tab more; the tab's least recently used go first, before the
    /// session's. Unbounded by default, so the session's limit alone holds; set it below `pages_per_session`, so a tab
    /// that opens many pages pushes out its own.
    pub pages_per_tab: usize,
}

impl Default for MemoryStoreLimits {
    /// 10 000 pages, 20 per session, 10 versions each, and no limit per tab.
    fn default() -> Self {
        Self {
            pages: 10_000,
            pages_per_session: 20,
            versions_per_page: 10,
            pages_per_tab: usize::MAX,
        }
    }
}

/// Keeps the states in the server's memory, bounded: the least recently used page instances go first, overall and
/// within each session, and each instance keeps its last versions. Its tokens are `<instance>.<version>`, looked up
/// within the session that asks.
///
/// Anyone who opens a page takes a place in it, without a session, so many requests at once, of a crawler or of somebody
/// who means it, could push everybody's pages out. So when the store is full, the pages no event used yet go first, as
/// long as they are more than a quarter of it: whoever only opens pages takes the places of others who did the same, not
/// of the users at work. Someone who sends events too still takes theirs, so a public site limits the requests of an
/// address in front of the application, or keeps the states elsewhere.
///
/// It spends the renders of its pages (#176) under the lock of their session: each instance remembers its last 64 spent
/// renders, for as long as a version is kept, and the highest number it gave a version, so a new one is always higher.
/// It remembers too when the newest render it forgot past the 64 was made, and refuses as expired a render it does not
/// remember made no later (#218). It [keeps](StateStore::keep) a version an event left as it was: the version becomes
/// its page's newest, for a time to live from then on, and the render's later spends find it.
///
/// Each event takes its store's lock three times, to load, to spend and to save: with one lock for all sessions, a
/// server on several cores would wait for it (#821). So a store of at least 512 pages splits its sessions into parts,
/// up to 4 for each CPU and of at least 256 pages each, by a hash of the session's id, and each part has its own lock
/// and its share of [`pages`](MemoryStoreLimits::pages) (#843). A session's pages are all in one part, so the limits
/// of a session and of a tab hold exactly; the limit of all pages holds within each part, which lets go of its own.
///
/// It [sets aside](StateStore::set_aside) the pages of a session that ended on its own for the user a login
/// [claimed](StateStore::claim) it for (#578), in memory and within its limits, as the pages of one more session: the
/// user's next claim moves them to the session it claims, from one part to another.
///
/// It is the default store, and suits one server; with several behind a load balancer, use a store they share or
/// [`SealedStore`](super::SealedStore).
#[derive(Debug)]
pub struct MemoryStore {
    limits: MemoryStoreLimits,
    /// The pages each part keeps: its share of `limits.pages`.
    part_pages: usize,
    /// Whether a backing keeps the pages too (#568): a page made here is then not known whole until restored.
    backed: bool,
    /// The parts, each the pages of its sessions (#843).
    parts: Box<[Mutex<Inner>]>,
    /// Picks a session's part.
    hasher: RandomState,
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::with_limits(MemoryStoreLimits::default())
    }
}

type PageKey = (SessionId, InstanceId);

#[derive(Debug, Default)]
struct Inner {
    pages: HashMap<PageKey, Page>,
    /// The pages by when they were last used, oldest first.
    used: BTreeMap<u64, PageKey>,
    /// When those of them no event used were last used.
    unused: BTreeSet<u64>,
    sessions: HashMap<SessionId, usize>,
    clock: u64,
    /// The user each session was claimed for (#578), until when it is remembered.
    claimed: HashMap<SessionId, (String, Instant)>,
}

#[derive(Debug)]
struct Page {
    versions: VecDeque<Version>,
    used: u64,
    /// Whether an event spent a render of it.
    by_event: bool,
    /// The highest version number saved or given to an event (#176).
    next: u32,
    /// The renders spent, the latest last (#176).
    renders: VecDeque<Spent>,
    /// When the newest render forgotten past [`RENDERS_PER_PAGE`] was made (#218).
    forgotten: Option<u64>,
    /// How many times its spending was written (#568).
    stamp: u64,
    /// Whether its spending is whole: always, unless a backing keeps it and it was not read yet (#568).
    known: bool,
    /// The browser tab whose event saved it last (#576).
    tab: Option<TabId>,
}

#[derive(Debug)]
struct Spent {
    render: u64,
    /// The version it is of (#390).
    of: u32,
    /// The version its event makes, or, once it was kept, the one it kept (#218).
    version: u32,
    expires: Instant,
}

impl Spent {
    /// Whether it is `render`: of its version, with its id (#390).
    fn is(&self, render: &RenderKey) -> bool {
        self.render == render.render && self.of == render.version
    }
}

#[derive(Debug)]
struct Version {
    number: u32,
    state: Bytes,
    expires: Instant,
}

impl MemoryStore {
    /// A store with the [default limits](MemoryStoreLimits::default).
    pub fn new() -> Self {
        Self::default()
    }

    /// A store with the given limits; each is at least 1.
    pub fn with_limits(limits: MemoryStoreLimits) -> Self {
        let limits = MemoryStoreLimits {
            pages: limits.pages.max(1),
            pages_per_session: limits.pages_per_session.max(1),
            versions_per_page: limits.versions_per_page.max(1),
            pages_per_tab: limits.pages_per_tab.max(1),
        };
        let parts = (PARTS_PER_CPU * std::thread::available_parallelism().map_or(1, NonZeroUsize::get))
            .min(limits.pages / PAGES_PER_PART)
            .max(1);
        Self {
            limits,
            part_pages: limits.pages.div_ceil(parts),
            backed: false,
            parts: (0..parts).map(|_| Mutex::default()).collect(),
            hasher: RandomState::new(),
        }
    }

    /// A store in front of a backing (#568), whose pages are not known whole until restored from it.
    pub(super) fn backed(limits: MemoryStoreLimits) -> Self {
        Self {
            backed: true,
            ..Self::with_limits(limits)
        }
    }

    /// The number of page instances kept.
    pub fn len(&self) -> usize {
        self.parts.iter().map(|part| lock(part).pages.len()).sum()
    }

    /// Whether it keeps nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The part of `session`'s pages, locked.
    fn lock(&self, session: &SessionId) -> MutexGuard<'_, Inner> {
        let part = match self.parts.len() {
            1 => 0,
            parts => (self.hasher.hash_one(session.as_str()) % parts as u64) as usize,
        };
        lock(&self.parts[part])
    }

    /// How many parts it has (#843).
    #[cfg(test)]
    fn parts(&self) -> usize {
        self.parts.len()
    }

    pub(super) fn save_now(&self, key: &StateKey, state: Bytes, ttl: Duration) -> StateToken {
        self.save_in(&mut self.lock(&key.session), key, state, ttl)
    }

    fn save_in(&self, inner: &mut Inner, key: &StateKey, state: Bytes, ttl: Duration) -> StateToken {
        let page = self.used_page_of(inner, &(key.session.clone(), key.instance), key.tab.as_ref());
        page.next = page.next.max(key.version);
        page.versions.retain(|version| version.number != key.version);
        page.versions.push_back(Version {
            number: key.version,
            state,
            expires: Instant::now() + ttl,
        });
        while page.versions.len() > self.limits.versions_per_page {
            page.versions.pop_front();
        }
        token(key.instance, key.version)
    }

    /// Spends `render` (#176), in one step under the store's lock.
    pub(super) fn spend_now(&self, render: &RenderKey, ttl: Duration) -> Result<Spend> {
        self.spend_in(&mut self.lock(&render.session), render, ttl)
    }

    fn spend_in(&self, inner: &mut Inner, render: &RenderKey, ttl: Duration) -> Result<Spend> {
        let page_key = (render.session.clone(), render.instance);
        self.used_page(inner, &page_key);
        let page = inner.used_by_event(&page_key);
        let now = Instant::now();
        page.renders.retain(|spent| spent.expires > now);
        if let Some(spent) = page.renders.iter().find(|spent| spent.is(render)) {
            return Ok(Spend::Spent {
                version: spent.version,
                token: token(render.instance, spent.version),
            });
        }
        if page.forgotten.is_some_and(|forgotten| render.minted() <= forgotten) {
            return Err(Error::new(
                ErrorKind::Expired,
                "the render is older than those its page remembers spent",
            ));
        }
        let version = page.next.max(render.version).checked_add(1).ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the page instance has had as many versions as their numbers can count",
            )
        })?;
        page.next = version;
        page.renders.push_back(Spent {
            render: render.render,
            of: render.version,
            version,
            expires: now + ttl,
        });
        if page.renders.len() > RENDERS_PER_PAGE
            && let Some(gone) = page.renders.pop_front()
        {
            page.forgotten = page.forgotten.max(Some(gone.render >> RENDER_RANDOM_BITS));
        }
        Ok(Spend::First { version })
    }

    /// Keeps the version `render` rendered (#218): its page's newest version, for at least `ttl` from now, and its page
    /// the most recently used; the render, while it is remembered, names it from now on. `None` when the version is
    /// gone.
    pub(super) fn keep_now(&self, render: &RenderKey, ttl: Duration) -> Option<StateToken> {
        self.keep_in(&mut self.lock(&render.session), render, ttl)
    }

    fn keep_in(&self, inner: &mut Inner, render: &RenderKey, ttl: Duration) -> Option<StateToken> {
        let page_key = (render.session.clone(), render.instance);
        let page = inner.pages.get_mut(&page_key)?;
        let now = Instant::now();
        let at = page
            .versions
            .iter()
            .position(|version| version.number == render.version && version.expires > now)?;
        let mut version = page.versions.remove(at).expect("the version is there");
        version.expires = version.expires.max(now + ttl);
        page.versions.push_back(version);
        if let Some(spent) = page.renders.iter_mut().find(|spent| spent.is(render)) {
            spent.version = render.version;
        }
        self.used_page(inner, &page_key);
        Some(token(render.instance, render.version))
    }

    /// The page `page_key`, made when it is not kept yet, now the most recently used. A page made passes the limits
    /// by one at most: the least recently used page of its session, or of all, goes, which is never this one.
    fn used_page<'i>(&self, inner: &'i mut Inner, page_key: &PageKey) -> &'i mut Page {
        self.used_page_of(inner, page_key, None)
    }

    /// The page `page_key`, as [`used_page`](Self::used_page) gives it, now of the browser tab `tab` when it is one
    /// (#576): a page made, or moved into the tab, passes the tab's limit by one at most, and the tab's least recently
    /// used page goes, which is never this one.
    fn used_page_of<'i>(&self, inner: &'i mut Inner, page_key: &PageKey, tab: Option<&TabId>) -> &'i mut Page {
        let used = inner.tick();
        let mut moved = false;
        let is_new = match inner.pages.get_mut(page_key) {
            Some(page) => {
                let previous = std::mem::replace(&mut page.used, used);
                inner.used.remove(&previous);
                if inner.unused.remove(&previous) {
                    inner.unused.insert(used);
                }
                if let Some(tab) = tab.filter(|tab| page.tab.as_ref() != Some(*tab)) {
                    page.tab = Some(tab.clone());
                    moved = true;
                }
                false
            }
            None => {
                inner.pages.insert(
                    page_key.clone(),
                    Page {
                        versions: VecDeque::new(),
                        used,
                        by_event: false,
                        next: 0,
                        renders: VecDeque::new(),
                        forgotten: None,
                        stamp: 0,
                        known: !self.backed,
                        tab: tab.cloned(),
                    },
                );
                inner.unused.insert(used);
                *inner.sessions.entry(page_key.0.clone()).or_default() += 1;
                true
            }
        };
        inner.used.insert(used, page_key.clone());
        if (is_new || moved) && self.limits.pages_per_tab < usize::MAX {
            inner.limit_tab(page_key, self.limits.pages_per_tab);
        }
        if is_new {
            let session = &page_key.0;
            if inner.sessions[session] > self.limits.pages_per_session {
                let oldest = inner
                    .used
                    .values()
                    .find(|(owner, _)| owner == session)
                    .cloned()
                    .expect("it has pages");
                inner.remove(&oldest);
            }
            inner.limit_pages(self.part_pages);
        }
        inner.pages.get_mut(page_key).expect("the page was just used")
    }

    pub(super) fn load_now(&self, session: &SessionId, token: &StateToken) -> Option<StoredState> {
        let (instance, version) = parse(token)?;
        let page_key = (session.clone(), instance);

        let mut inner = self.lock(session);
        let page = inner.pages.get_mut(&page_key)?;
        let now = Instant::now();
        page.versions.retain(|version| version.expires > now);
        let state = page
            .versions
            .iter()
            .find(|stored| stored.number == version)
            .map(|stored| stored.state.clone());
        if page.versions.is_empty() {
            inner.remove(&page_key);
            return None;
        }
        let state = state?;
        let used = inner.tick();
        let page = inner.pages.get_mut(&page_key).expect("the page is there");
        let previous = std::mem::replace(&mut page.used, used);
        inner.used.remove(&previous);
        if inner.unused.remove(&previous) {
            inner.unused.insert(used);
        }
        inner.used.insert(used, page_key);
        Some(StoredState {
            key: StateKey {
                session: session.clone(),
                instance,
                version,
                tab: None,
            },
            state,
        })
    }
}

impl MemoryStore {
    /// Forgets the version `key` names, and its page when it was the last.
    pub(super) fn forget(&self, key: &StateKey) {
        let page_key = (key.session.clone(), key.instance);
        let mut inner = self.lock(&key.session);
        let Some(page) = inner.pages.get_mut(&page_key) else {
            return;
        };
        page.versions.retain(|version| version.number != key.version);
        if page.versions.is_empty() {
            inner.remove(&page_key);
        }
    }
}

/// The pages set aside for a user (#578).
impl MemoryStore {
    fn set_aside_now(&self, session: &SessionId, ttl: Duration) {
        let now = Instant::now();
        let (user, pages) = {
            let mut inner = self.lock(session);
            let user = inner
                .claimed
                .remove(session)
                .filter(|(_, until)| *until > now)
                .map(|(user, _)| user);
            (user, inner.take_session(session))
        };
        let Some(user) = user else {
            return;
        };
        let until = now + ttl;
        let pages = pages
            .into_iter()
            .map(|(instance, mut page)| {
                for version in &mut page.versions {
                    version.expires = version.expires.max(until);
                }
                page.tab = None;
                (instance, page)
            })
            .collect();
        let to = aside(&user);
        self.lock(&to)
            .put_session(&to, pages, self.limits.pages_per_session, self.part_pages);
    }

    fn claim_now(&self, session: &SessionId, user: &str, ttl: Duration) {
        let now = Instant::now();
        let from = aside(user);
        let pages = self.lock(&from).take_session(&from);
        let mut inner = self.lock(session);
        inner.claimed.retain(|_, (_, until)| *until > now);
        inner.claimed.insert(session.clone(), (user.to_owned(), now + ttl));
        inner.put_session(session, pages, self.limits.pages_per_session, self.part_pages);
    }
}

/// A version kept in memory, with its page's spending, for its backing to write (#568).
pub(super) struct Written {
    pub(super) token: StateToken,
    pub(super) state: Bytes,
    /// When it expires, in milliseconds since the Unix epoch.
    pub(super) expires: u64,
    pub(super) spending: Spending,
}

/// The operations of a [`BackedStore`](super::BackedStore) (#568): each is `None` when the page is not known whole.
impl MemoryStore {
    /// Merges `spending`, what the backing keeps of the page's, into the page, now known whole; a page known whole
    /// already keeps its own, which is newer.
    pub(super) fn restore(&self, session: &SessionId, instance: InstanceId, spending: &Spending) {
        let mut inner = self.lock(session);
        let page = self.used_page(&mut inner, &(session.clone(), instance));
        if page.known {
            return;
        }
        let (now, now_ms) = (Instant::now(), now_millis());
        let mut renders: VecDeque<Spent> = spending
            .renders
            .iter()
            .filter(|spent| spent.expires > now_ms)
            .map(|spent| Spent {
                render: spent.render,
                of: spent.of,
                version: spent.version,
                expires: now + Duration::from_millis(spent.expires - now_ms),
            })
            .collect();
        for spent in page.renders.drain(..) {
            if !renders
                .iter()
                .any(|known| known.render == spent.render && known.of == spent.of)
            {
                renders.push_back(spent);
            }
        }
        let mut forgotten = page.forgotten.max(spending.forgotten);
        while renders.len() > RENDERS_PER_PAGE {
            let gone = renders.pop_front().expect("there are renders");
            forgotten = forgotten.max(Some(gone.render >> RENDER_RANDOM_BITS));
        }
        let by_event = !renders.is_empty() || forgotten.is_some();
        page.renders = renders;
        page.forgotten = forgotten;
        page.next = page.next.max(spending.next);
        page.stamp = page.stamp.max(spending.stamp);
        page.known = true;
        if by_event {
            inner.used_by_event(&(session.clone(), instance));
        }
    }

    /// Puts a version the backing kept into memory, unless one of its number is there.
    pub(super) fn put(&self, key: &StateKey, state: Bytes, expires: Instant) {
        let mut inner = self.lock(&key.session);
        let page = self.used_page(&mut inner, &(key.session.clone(), key.instance));
        if page.versions.iter().any(|version| version.number == key.version) {
            return;
        }
        page.next = page.next.max(key.version);
        page.versions.push_back(Version {
            number: key.version,
            state,
            expires,
        });
        while page.versions.len() > self.limits.versions_per_page {
            page.versions.pop_front();
        }
    }

    pub(super) fn save_known(&self, key: &StateKey, state: Bytes, ttl: Duration) -> Option<Written> {
        let mut inner = self.lock(&key.session);
        let page_key = (key.session.clone(), key.instance);
        inner.pages.get(&page_key).filter(|page| page.known)?;
        let token = self.save_in(&mut inner, key, state.clone(), ttl);
        let page = inner.pages.get_mut(&page_key)?;
        Some(Written {
            token,
            state,
            expires: now_millis().saturating_add(millis(ttl)),
            spending: page.written(),
        })
    }

    pub(super) fn spend_known(&self, render: &RenderKey, ttl: Duration) -> Option<Result<Spend>> {
        let mut inner = self.lock(&render.session);
        inner
            .pages
            .get(&(render.session.clone(), render.instance))
            .filter(|page| page.known)?;
        Some(self.spend_in(&mut inner, render, ttl))
    }

    /// `Some(None)` when the page is known whole but the version is not in memory.
    pub(super) fn keep_known(&self, render: &RenderKey, ttl: Duration) -> Option<Option<Written>> {
        let mut inner = self.lock(&render.session);
        let page_key = (render.session.clone(), render.instance);
        inner.pages.get(&page_key).filter(|page| page.known)?;
        let Some(token) = self.keep_in(&mut inner, render, ttl) else {
            return Some(None);
        };
        let page = inner.pages.get_mut(&page_key)?;
        let version = page.versions.back()?;
        let (state, left) = (
            version.state.clone(),
            version.expires.saturating_duration_since(Instant::now()),
        );
        Some(Some(Written {
            token,
            state,
            expires: now_millis().saturating_add(millis(left)),
            spending: page.written(),
        }))
    }
}

impl Page {
    /// Its spending, as it is written now: with a stamp higher than any written before.
    fn written(&mut self) -> Spending {
        self.stamp += 1;
        let (now, now_ms) = (Instant::now(), now_millis());
        Spending {
            stamp: self.stamp,
            next: self.next,
            renders: self
                .renders
                .iter()
                .filter(|spent| spent.expires > now)
                .map(|spent| SpentRender {
                    render: spent.render,
                    of: spent.of,
                    version: spent.version,
                    expires: now_ms.saturating_add(millis(spent.expires - now)),
                })
                .collect(),
            forgotten: self.forgotten,
        }
    }
}

/// `part`, locked.
fn lock(part: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    // A panic while holding the lock leaves consistent maps: every change completes before anything can panic.
    part.lock().unwrap_or_else(PoisonError::into_inner)
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// The token of a version: `<instance>.<version>`.
fn token(instance: InstanceId, version: u32) -> StateToken {
    StateToken::new(format!("{}.{version}", instance.0))
}

/// The page instance and the version a token of [`token`] names.
pub(super) fn parse(token: &StateToken) -> Option<(InstanceId, u32)> {
    let (instance, version) = token.as_str().split_once('.')?;
    Some((InstanceId(instance.parse().ok()?), version.parse().ok()?))
}

impl Inner {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Removes the least recently used pages of the session and the tab of `page_key`'s page, the most recently used,
    /// until the tab holds `limit` (#576).
    fn limit_tab(&mut self, page_key: &PageKey, limit: usize) {
        let (session, tab) = (&page_key.0, self.pages[page_key].tab.clone());
        let in_tab: Vec<PageKey> = self
            .used
            .values()
            .filter(|key| key.0 == *session && self.pages[*key].tab == tab)
            .cloned()
            .collect();
        for oldest in &in_tab[..in_tab.len().saturating_sub(limit)] {
            self.remove(oldest);
        }
    }

    fn remove(&mut self, key: &PageKey) {
        self.take(key);
    }

    /// The page `key`, which is kept, now one an event used.
    fn used_by_event(&mut self, key: &PageKey) -> &mut Page {
        let page = self.pages.get_mut(key).expect("the page is kept");
        page.by_event = true;
        self.unused.remove(&page.used);
        page
    }

    /// Removes pages until `limit` are left, the least recently used first: of those no event used while they are more
    /// than their share, else of all. Never the most recently used, as their share is one at least.
    fn limit_pages(&mut self, limit: usize) {
        let share = (limit / UNUSED_SHARE).max(1);
        while self.pages.len() > limit {
            let unused = self.unused.first().filter(|_| self.unused.len() > share);
            let oldest = match unused {
                Some(used) => self.used.get(used),
                None => self.used.values().next(),
            };
            let oldest = oldest.cloned().expect("there are pages");
            self.remove(&oldest);
        }
    }

    fn take(&mut self, key: &PageKey) -> Option<Page> {
        let page = self.pages.remove(key)?;
        self.used.remove(&page.used);
        self.unused.remove(&page.used);
        let session = &key.0;
        if let Some(count) = self.sessions.get_mut(session) {
            *count -= 1;
            if *count == 0 {
                self.sessions.remove(session);
            }
        }
        Some(page)
    }

    /// The pages of `session`, the least recently used first.
    fn pages_of(&self, session: &SessionId) -> Vec<PageKey> {
        if !self.sessions.contains_key(session) {
            return Vec::new();
        }
        self.used.values().filter(|(of, _)| of == session).cloned().collect()
    }

    /// Takes the pages of `session` out, the least recently used first (#578).
    fn take_session(&mut self, session: &SessionId) -> Vec<(InstanceId, Page)> {
        let keys = self.pages_of(session);
        keys.into_iter()
            .filter_map(|key| self.take(&key).map(|page| (key.1, page)))
            .collect()
    }

    /// Puts `pages` in as `session`'s, the most recently used, in their order (#578): one whose instance is there
    /// already is dropped, and the least recently used go past `per_session` in the session and `part_pages` in all.
    fn put_session(
        &mut self,
        session: &SessionId,
        pages: Vec<(InstanceId, Page)>,
        per_session: usize,
        part_pages: usize,
    ) {
        for (instance, mut page) in pages {
            let key = (session.clone(), instance);
            if self.pages.contains_key(&key) {
                continue;
            }
            page.used = self.tick();
            self.used.insert(page.used, key.clone());
            if !page.by_event {
                self.unused.insert(page.used);
            }
            *self.sessions.entry(session.clone()).or_default() += 1;
            self.pages.insert(key, page);
        }
        self.limit_session(session, per_session);
        self.limit_pages(part_pages);
    }

    /// Removes the least recently used pages of `session` until it holds `limit`.
    fn limit_session(&mut self, session: &SessionId, limit: usize) {
        while self.sessions.get(session).is_some_and(|count| *count > limit) {
            let oldest = self
                .used
                .values()
                .find(|(of, _)| of == session)
                .cloned()
                .expect("it has pages");
            self.remove(&oldest);
        }
    }
}

impl StateStore for MemoryStore {
    fn instance_of(&self, _session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        parse(token).map(|(instance, _)| instance)
    }

    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(ready(Ok(self.save_now(key, state, ttl))))
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(ready(Ok(self.load_now(session, token))))
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        Box::pin(ready(self.spend_now(render, ttl)))
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        _token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(ready(Ok(self.keep_now(render, ttl))))
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        let mut inner = self.lock(session);
        inner.claimed.remove(session);
        if inner.sessions.contains_key(session) {
            let pages: Vec<PageKey> = inner.pages.keys().filter(|(s, _)| s == session).cloned().collect();
            for page in &pages {
                inner.remove(page);
            }
        }
        Box::pin(ready(Ok(())))
    }

    fn sets_aside(&self) -> bool {
        true
    }

    fn set_aside<'a>(&'a self, session: &'a SessionId, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        self.set_aside_now(session, ttl);
        Box::pin(ready(Ok(())))
    }

    fn claim<'a>(&'a self, session: &'a SessionId, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        self.claim_now(session, user, ttl);
        Box::pin(ready(Ok(())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    fn key(session: &SessionId, instance: u64, version: u32) -> StateKey {
        StateKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version,
            tab: None,
        }
    }

    fn state(text: &'static str) -> Bytes {
        Bytes::from_static(text.as_bytes())
    }

    async fn load(store: &MemoryStore, session: &SessionId, token: &StateToken) -> Option<Bytes> {
        store.load(session, token).await.unwrap().map(|stored| stored.state)
    }

    #[tokio::test]
    async fn a_saved_state_comes_back_with_its_key() {
        let store = MemoryStore::new();
        let session = SessionId::generate();

        let token = store.save(&key(&session, 42, 3), state("cart"), HOUR).await.unwrap();

        assert_eq!(token.as_str(), "42.3");
        let stored = store.load(&session, &token).await.unwrap().unwrap();
        assert_eq!(stored.state, "cart");
        assert_eq!(stored.key, key(&session, 42, 3));
    }

    #[tokio::test]
    async fn another_session_finds_nothing() {
        let store = MemoryStore::new();
        let token = store
            .save(&key(&SessionId::generate(), 1, 1), state("mine"), HOUR)
            .await
            .unwrap();

        assert_eq!(load(&store, &SessionId::generate(), &token).await, None);
    }

    #[tokio::test]
    async fn a_malformed_or_unknown_token_finds_nothing() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        store.save(&key(&session, 1, 1), state("x"), HOUR).await.unwrap();

        for token in ["", "1", "1.", "x.1", "1.x", "1.2", "2.1", "1.1.1"] {
            assert_eq!(load(&store, &session, &StateToken::new(token)).await, None, "{token}");
        }
    }

    #[tokio::test]
    async fn an_expired_state_is_gone() {
        let store = MemoryStore::new();
        let session = SessionId::generate();

        let token = store
            .save(&key(&session, 1, 1), state("x"), Duration::ZERO)
            .await
            .unwrap();

        assert_eq!(load(&store, &session, &token).await, None);
        assert!(store.is_empty(), "a page without versions left goes");
    }

    #[tokio::test]
    async fn a_page_keeps_its_last_versions() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            versions_per_page: 2,
            ..MemoryStoreLimits::default()
        });
        let session = SessionId::generate();
        let mut tokens = Vec::new();
        for (version, text) in [(1, "one"), (2, "two"), (3, "three")] {
            tokens.push(store.save(&key(&session, 9, version), state(text), HOUR).await.unwrap());
        }

        assert_eq!(load(&store, &session, &tokens[0]).await, None, "the oldest went");
        assert_eq!(load(&store, &session, &tokens[1]).await.unwrap(), "two", "back works");
        assert_eq!(load(&store, &session, &tokens[2]).await.unwrap(), "three");
        assert_eq!(store.len(), 1);
    }

    fn in_tab(session: &SessionId, instance: u64, version: u32, tab: &str) -> StateKey {
        StateKey {
            tab: Some(TabId::parse(tab).unwrap()),
            ..key(session, instance, version)
        }
    }

    #[tokio::test]
    async fn a_tab_that_opens_many_pages_pushes_out_its_own_and_not_another_tabs() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages_per_session: 10,
            pages_per_tab: 2,
            ..MemoryStoreLimits::default()
        });
        let session = SessionId::generate();
        let quiet = store
            .save(&in_tab(&session, 1, 1, "a"), state("a"), HOUR)
            .await
            .unwrap();

        let mut busy = Vec::new();
        for instance in 2..6 {
            busy.push(
                store
                    .save(&in_tab(&session, instance, 1, "b"), state("b"), HOUR)
                    .await
                    .unwrap(),
            );
        }

        assert_eq!(
            load(&store, &session, &quiet).await.unwrap(),
            "a",
            "the other tab's page stays"
        );
        assert_eq!(
            load(&store, &session, &busy[0]).await,
            None,
            "the busy tab's oldest went"
        );
        assert_eq!(load(&store, &session, &busy[1]).await, None);
        assert_eq!(load(&store, &session, &busy[3]).await.unwrap(), "b");
        assert_eq!(store.len(), 3);
    }

    #[tokio::test]
    async fn a_page_is_the_tab_whose_event_saved_it_last_and_one_without_stays_in_its_tab() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages_per_tab: 1,
            ..MemoryStoreLimits::default()
        });
        let session = SessionId::generate();
        let opened = store.save(&key(&session, 1, 1), state("opened"), HOUR).await.unwrap();
        store
            .save(&in_tab(&session, 1, 2, "a"), state("a"), HOUR)
            .await
            .unwrap();
        let kept = store.save(&key(&session, 1, 3), state("kept"), HOUR).await.unwrap();

        let other = store.save(&key(&session, 2, 1), state("other"), HOUR).await.unwrap();

        assert_eq!(load(&store, &session, &opened).await.unwrap(), "opened");
        assert_eq!(
            load(&store, &session, &kept).await.unwrap(),
            "kept",
            "tab a holds it, not the pages of no tab"
        );
        assert_eq!(load(&store, &session, &other).await.unwrap(), "other");

        store
            .save(&in_tab(&session, 2, 2, "a"), state("moved"), HOUR)
            .await
            .unwrap();

        assert_eq!(
            load(&store, &session, &kept).await,
            None,
            "moved into tab a, it pushed out the tab's other"
        );
    }

    #[tokio::test]
    async fn saving_a_version_again_replaces_it() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        store.save(&key(&session, 1, 1), state("old"), HOUR).await.unwrap();

        let token = store.save(&key(&session, 1, 1), state("new"), HOUR).await.unwrap();

        assert_eq!(load(&store, &session, &token).await.unwrap(), "new");
    }

    #[tokio::test]
    async fn the_least_recently_used_page_of_a_session_goes_first() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages_per_session: 2,
            ..MemoryStoreLimits::default()
        });
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let first = store.save(&key(&ana, 1, 1), state("1"), HOUR).await.unwrap();
        let second = store.save(&key(&ana, 2, 1), state("2"), HOUR).await.unwrap();
        let other = store.save(&key(&luis, 1, 1), state("luis"), HOUR).await.unwrap();
        load(&store, &ana, &first).await.unwrap();

        let third = store.save(&key(&ana, 3, 1), state("3"), HOUR).await.unwrap();

        assert_eq!(load(&store, &ana, &second).await, None, "used longest ago");
        assert!(load(&store, &ana, &first).await.is_some(), "used again since");
        assert!(load(&store, &ana, &third).await.is_some());
        assert!(
            load(&store, &luis, &other).await.is_some(),
            "another session keeps its pages"
        );
    }

    #[tokio::test]
    async fn an_ended_session_takes_its_pages_along() {
        let store = MemoryStore::new();
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let first = store.save(&key(&ana, 1, 1), state("1"), HOUR).await.unwrap();
        let second = store.save(&key(&ana, 2, 1), state("2"), HOUR).await.unwrap();
        let other = store.save(&key(&luis, 1, 1), state("luis"), HOUR).await.unwrap();

        store.remove_session(&ana).await.unwrap();

        assert_eq!(load(&store, &ana, &first).await, None);
        assert_eq!(load(&store, &ana, &second).await, None);
        assert!(
            load(&store, &luis, &other).await.is_some(),
            "another session keeps its pages"
        );
        assert_eq!(store.len(), 1);
        store.remove_session(&ana).await.unwrap();
    }

    /// The render `id` of version 0 of page 1, made `minted` milliseconds after a moment of 2026.
    fn render(session: &SessionId, id: u64) -> RenderKey {
        made(session, 0, id, id)
    }

    fn made(session: &SessionId, version: u32, minted: u64, id: u64) -> RenderKey {
        RenderKey {
            session: session.clone(),
            instance: InstanceId(1),
            version,
            render: super::super::render_id(1_780_000_000_000 + minted, id),
        }
    }

    #[tokio::test]
    async fn a_page_forgets_the_renders_spent_longest_ago_past_its_limit_and_refuses_older_ones() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        for id in 0..=RENDERS_PER_PAGE as u64 {
            let spend = store.spend(&render(&session, id), HOUR).await.unwrap();
            assert_eq!(spend, Spend::First { version: id as u32 + 1 });
        }

        let last = store
            .spend(&render(&session, RENDERS_PER_PAGE as u64), HOUR)
            .await
            .unwrap();
        assert!(matches!(last, Spend::Spent { version, .. } if version == RENDERS_PER_PAGE as u32 + 1));
        let first = store.spend(&render(&session, 0), HOUR).await.unwrap_err();
        assert_eq!(
            first.kind(),
            ErrorKind::Expired,
            "forgotten, it is refused, never spent anew"
        );
        // An unspent render made at the same moment as the one forgotten, or before: refused too.
        let older = store.spend(&made(&session, 0, 0, 999), HOUR).await.unwrap_err();
        assert_eq!(older.kind(), ErrorKind::Expired);
        // One made after it is a render of its own.
        assert_eq!(
            store.spend(&made(&session, 0, 1, 999), HOUR).await.unwrap(),
            Spend::First {
                version: RENDERS_PER_PAGE as u32 + 2
            }
        );
        assert!(matches!(
            store.spend(&render(&session, 2), HOUR).await.unwrap(),
            Spend::Spent { .. }
        ));
    }

    #[tokio::test]
    async fn a_kept_version_is_the_one_its_render_names_and_the_newest_of_its_page() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            versions_per_page: 3,
            ..MemoryStoreLimits::default()
        });
        let session = SessionId::generate();
        let at = |version| key(&session, 1, version);
        let kept = store
            .save(&at(1), state("one"), Duration::from_millis(300))
            .await
            .unwrap();
        store.save(&at(2), state("two"), HOUR).await.unwrap();
        store.save(&at(3), state("three"), HOUR).await.unwrap();
        let ticked = made(&session, 1, 0, 1);
        assert_eq!(store.spend(&ticked, HOUR).await.unwrap(), Spend::First { version: 4 });

        assert_eq!(store.keep(&ticked, &kept, HOUR).await.unwrap(), Some(kept.clone()));

        assert_eq!(
            store.spend(&ticked, HOUR).await.unwrap(),
            Spend::Spent {
                version: 1,
                token: kept.clone()
            }
        );
        // The number the render took is never given again.
        assert_eq!(
            store.spend(&made(&session, 1, 1, 2), HOUR).await.unwrap(),
            Spend::First { version: 5 }
        );
        // The kept version is the newest: the next save trims version 2.
        store.save(&at(5), state("five"), HOUR).await.unwrap();
        assert_eq!(load(&store, &session, &kept).await.unwrap(), "one");
        assert_eq!(load(&store, &session, &StateToken::new("1.2")).await, None);
        // And it lives on past the time it was saved for.
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(load(&store, &session, &kept).await.unwrap(), "one");
    }

    #[tokio::test]
    async fn a_version_gone_is_not_kept() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        let gone = store
            .save(&key(&session, 1, 1), state("x"), Duration::ZERO)
            .await
            .unwrap();
        store.save(&key(&session, 1, 2), state("y"), HOUR).await.unwrap();
        let ticked = made(&session, 1, 0, 1);
        assert_eq!(store.spend(&ticked, HOUR).await.unwrap(), Spend::First { version: 3 });

        assert_eq!(store.keep(&ticked, &gone, HOUR).await.unwrap(), None);
        assert_eq!(
            store
                .keep(&made(&SessionId::generate(), 1, 0, 1), &gone, HOUR)
                .await
                .unwrap(),
            None
        );
        assert!(
            matches!(
                store.spend(&ticked, HOUR).await.unwrap(),
                Spend::Spent { version: 3, .. }
            ),
            "the render still names the version its event saves"
        );
    }

    #[tokio::test]
    async fn a_spent_render_is_forgotten_once_its_time_passed() {
        let store = MemoryStore::new();
        let session = SessionId::generate();

        store.spend(&render(&session, 5), Duration::ZERO).await.unwrap();

        assert_eq!(
            store.spend(&render(&session, 5), HOUR).await.unwrap(),
            Spend::First { version: 2 }
        );
    }

    #[tokio::test]
    async fn a_store_of_fewer_than_512_pages_is_one_part() {
        assert_eq!(
            MemoryStore::with_limits(MemoryStoreLimits {
                pages: 511,
                ..MemoryStoreLimits::default()
            })
            .parts(),
            1
        );
        assert_eq!(
            MemoryStore::with_limits(MemoryStoreLimits {
                pages: 2,
                ..MemoryStoreLimits::default()
            })
            .parts(),
            1
        );
    }

    #[tokio::test]
    async fn a_large_store_splits_its_sessions_into_parts_each_with_its_share_of_the_pages() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages: 512,
            ..MemoryStoreLimits::default()
        });
        assert_eq!(
            store.parts(),
            2,
            "two parts of 256 pages, on a machine of one CPU or more"
        );
        let sessions: Vec<SessionId> = (0..2000).map(|_| SessionId::generate()).collect();
        let mut tokens = Vec::new();
        for session in &sessions {
            tokens.push(store.save(&key(session, 1, 1), state("x"), HOUR).await.unwrap());
        }

        assert_eq!(store.len(), 512, "each part keeps its 256");
        assert!(
            load(&store, &sessions[1999], &tokens[1999]).await.is_some(),
            "the newest page is kept"
        );
        assert_eq!(
            load(&store, &sessions[0], &tokens[0]).await,
            None,
            "the oldest page went"
        );
    }

    #[tokio::test]
    async fn the_default_store_has_parts_and_keeps_the_limit_of_each_session() {
        let store = MemoryStore::new();
        assert!(store.parts() > 1, "10,000 pages are split");
        let sessions: Vec<SessionId> = (0..50).map(|_| SessionId::generate()).collect();
        for session in &sessions {
            for instance in 0..25 {
                store.save(&key(session, instance, 1), state("x"), HOUR).await.unwrap();
            }
        }

        assert_eq!(
            store.len(),
            50 * 20,
            "each session keeps its 20 pages, whatever its part"
        );
        for session in &sessions {
            assert_eq!(
                load(&store, session, &token(InstanceId(4), 1)).await,
                None,
                "its oldest went"
            );
            assert!(load(&store, session, &token(InstanceId(5), 1)).await.is_some());
        }
        for session in &sessions {
            store.remove_session(session).await.unwrap();
        }
        assert!(store.is_empty(), "each session's pages went from its part");
    }

    #[tokio::test]
    async fn a_render_is_spent_once_in_its_sessions_part() {
        let store = MemoryStore::new();
        let session = SessionId::generate();
        store.save(&key(&session, 1, 1), state("x"), HOUR).await.unwrap();
        let render = made(&session, 1, 1, 7);

        assert!(matches!(
            store.spend(&render, HOUR).await.unwrap(),
            Spend::First { version: 2 }
        ));
        assert!(matches!(
            store.spend(&render, HOUR).await.unwrap(),
            Spend::Spent { version: 2, .. }
        ));
    }

    #[tokio::test]
    async fn the_least_recently_used_page_overall_goes_first() {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages: 2,
            ..MemoryStoreLimits::default()
        });
        let sessions: Vec<SessionId> = (0..3).map(|_| SessionId::generate()).collect();
        let mut tokens = Vec::new();
        for session in &sessions {
            tokens.push(store.save(&key(session, 1, 1), state("x"), HOUR).await.unwrap());
        }

        assert_eq!(store.len(), 2);
        assert_eq!(load(&store, &sessions[0], &tokens[0]).await, None);
        assert!(load(&store, &sessions[2], &tokens[2]).await.is_some());
    }

    /// A store of `pages` pages, one of which, of the session given back, an event used.
    async fn with_a_used_page(pages: usize) -> (MemoryStore, SessionId, StateToken) {
        let store = MemoryStore::with_limits(MemoryStoreLimits {
            pages,
            ..MemoryStoreLimits::default()
        });
        let session = SessionId::generate();
        let token = store.save(&key(&session, 1, 0), state("used"), HOUR).await.unwrap();
        store.spend(&render(&session, 1), HOUR).await.unwrap();
        (store, session, token)
    }

    #[tokio::test]
    async fn many_pages_only_opened_push_out_one_another_and_not_the_pages_in_use() {
        let (store, ana, used) = with_a_used_page(8).await;
        let opened = SessionId::generate();
        let first = store.save(&key(&opened, 1, 0), state("opened"), HOUR).await.unwrap();

        for _ in 0..100 {
            store
                .save(&key(&SessionId::generate(), 1, 0), state("flood"), HOUR)
                .await
                .unwrap();
        }

        assert_eq!(store.len(), 8);
        assert_eq!(load(&store, &ana, &used).await.unwrap(), "used");
        assert_eq!(load(&store, &opened, &first).await, None, "no event used it");
    }

    #[tokio::test]
    async fn the_pages_in_use_leave_those_only_opened_a_quarter_of_the_store() {
        let (store, ana, oldest) = with_a_used_page(8).await;
        let mut used = Vec::new();
        for _ in 0..7 {
            let session = SessionId::generate();
            let token = store.save(&key(&session, 1, 0), state("used"), HOUR).await.unwrap();
            store.spend(&render(&session, 1), HOUR).await.unwrap();
            used.push((session, token));
        }
        let mut opened = Vec::new();
        for _ in 0..3 {
            let session = SessionId::generate();
            let token = store.save(&key(&session, 1, 0), state("opened"), HOUR).await.unwrap();
            opened.push((session, token));
        }

        assert_eq!(store.len(), 8);
        assert_eq!(store.parts[0].lock().unwrap().unused.len(), 2);
        assert_eq!(
            load(&store, &ana, &oldest).await,
            None,
            "the least recently used of all"
        );
        let mut there = Vec::new();
        for (session, token) in used.iter().chain(&opened) {
            there.push(load(&store, session, token).await.is_some());
        }
        let (gone, kept) = (false, true);
        assert_eq!(
            there,
            [gone, kept, kept, kept, kept, kept, kept, gone, kept, kept],
            "the third opened took the place of the first"
        );
        assert_eq!(
            store.parts[0].lock().unwrap().unused.len(),
            2,
            "a page loaded again counts once"
        );
    }
}
