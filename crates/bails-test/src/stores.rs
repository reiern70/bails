//! A test suite that every [`StateStore`] passes (#15), so each store, Bails' own or an application's, is checked the
//! same way: round trips, sessions and keys, versions, expiry, size limits, ended sessions, concurrent saves, the
//! renders a store on the server spends (#176), those it forgets, and the versions it keeps when an event left them as
//! they were (#218).
//!
//! [`StoreSuite::run`] runs every check, and each check is a method of its own too. They run on a Tokio runtime, such
//! as `#[tokio::test]`'s: the expiry check waits with Tokio's timer, for about two seconds. Each check works in
//! sessions of its own, random ones, so the store may keep other data while it runs: a database other tests use too,
//! or one Redis. A check that fails panics, naming the check and what it found.
//!
//! The suite is told what the store promises beyond the [`StateStore`] trait: how many versions of a page and how
//! many pages of a session it keeps, if it bounds them, whether it keeps the states on the server at all, and whether it
//! [keeps](StateStore::keep) a version an event left as it was.
//!
//! A [`SessionStore`] that keeps the sessions on the server is checked the same way by [`SessionStoreSuite`], and
//! with an application on it by [`SessionIdSuite`], which checks the ids its requests take (#236). A [`SpentSet`] that
//! servers share is checked by [`SpentSetSuite`] (#198), alone and with two applications on it, as two servers.
//!
//! ```
//! use bails::state::{MemoryStore, MemoryStoreLimits};
//! use bails_test::stores::StoreSuite;
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let limits = MemoryStoreLimits::default();
//! let store = MemoryStore::with_limits(limits);
//!
//! StoreSuite::new(&store)
//!     .versions_per_page(limits.versions_per_page)
//!     .pages_per_session(limits.pages_per_session)
//!     .run()
//!     .await;
//! # }
//! ```

use std::future::poll_fn;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bails::push::Timer;
use bails::session::{Forgotten, Replaced, SessionStore};
use bails::state::SESSION_COOKIE;
use bails::state::{
    InstanceId, RENDER_SLOTS, RenderKey, SPENT_MARK_FORMAT, SPENT_NOTE_LIMIT, SessionId, Spend, SpentId, SpentSet,
    StateKey, StateStore, StateToken, StoredState, render_id,
};
use bails::{
    App, BoxFuture, Component, ComponentExt, DataPage, ErrorKind, EventContext, Handle, Label, Link, Loaded, Mode,
    Page, PageContext, SealedStore, SealingKey,
};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::Tester;

const HOUR: Duration = Duration::from_secs(3600);

/// The checks every [`StateStore`] passes; see [the module](self).
#[derive(Debug)]
pub struct StoreSuite<'s, S: ?Sized> {
    store: &'s S,
    on_the_server: bool,
    versions_per_page: Option<usize>,
    pages_per_session: Option<usize>,
    large_state: usize,
    keeps: bool,
}

impl<'s, S: StateStore + ?Sized> StoreSuite<'s, S> {
    /// The suite for `store`, which keeps the states on the server, with no bound on their number, and keeps a state
    /// of 1 MiB.
    pub fn new(store: &'s S) -> Self {
        Self {
            store,
            on_the_server: true,
            versions_per_page: None,
            pages_per_session: None,
            large_state: 1024 * 1024,
            keeps: false,
        }
    }

    /// The store [keeps](StateStore::keep) a version an event left as it was (#218), as Bails' stores do, while it is
    /// there and, for a store in the page, while its token is fresh: the suite checks
    /// [`kept_versions`](Self::kept_versions).
    pub fn keeps_versions(mut self) -> Self {
        self.keeps = true;
        self
    }

    /// The store keeps the states in the page, as [`SealedStore`] does: forgetting a session
    /// forgets nothing, and a version saved again leaves the earlier token as it was.
    pub fn in_the_page(mut self) -> Self {
        self.on_the_server = false;
        self
    }

    /// The store keeps the last `versions` versions of a page, at least 2, and lets the older go.
    pub fn versions_per_page(mut self, versions: usize) -> Self {
        assert!(
            versions >= 2,
            "the suite needs a store that keeps at least 2 versions of a page"
        );
        self.versions_per_page = Some(versions);
        self
    }

    /// The store keeps the last `pages` pages of a session, at least 2, and lets the ones saved longest ago go.
    pub fn pages_per_session(mut self, pages: usize) -> Self {
        assert!(
            pages >= 2,
            "the suite needs a store that keeps at least 2 pages of a session"
        );
        self.pages_per_session = Some(pages);
        self
    }

    /// The size of the largest state, in bytes, that the store must keep whole; 1 MiB by default, well over the
    /// application's default limit (64 KiB).
    pub fn large_state(mut self, bytes: usize) -> Self {
        self.large_state = bytes;
        self
    }

    /// Runs every check.
    pub async fn run(&self) {
        self.round_trips().await;
        self.sessions_and_keys().await;
        self.versions().await;
        self.size_limits().await;
        self.ended_sessions().await;
        self.concurrent_saves().await;
        self.renders().await;
        self.forgotten_renders().await;
        self.kept_versions().await;
        self.set_aside_pages().await;
        self.expiry().await;
    }

    /// A saved state comes back whole, with its key: an empty one, a small one and a large one of every byte value.
    pub async fn round_trips(&self) {
        const CHECK: &str = "round trips";
        let session = SessionId::generate();
        let states = [Bytes::new(), Bytes::from_static(b"cart"), noise(1, self.large_state)];

        for (instance, state) in (1..).zip(states) {
            let key = key(&session, instance, 1);
            let token = self.save(CHECK, &key, state.clone(), HOUR).await;
            let stored = self.load(CHECK, &session, &token).await;
            let stored = stored.unwrap_or_else(|| panic!("{CHECK}: a state of {} bytes is gone", state.len()));
            assert_eq!(stored.key, key, "{CHECK}: the state came back with another key");
            if let Some(named) = self.store.instance_of(&session, &token) {
                assert_eq!(named, key.instance, "{CHECK}: the token names another page");
            }
            assert!(
                stored.state == state,
                "{CHECK}: a state of {} bytes came back changed, with {} bytes",
                state.len(),
                stored.state.len()
            );
        }
    }

    /// A state is found only within its session: another session finds nothing with its token, two sessions keep
    /// their own states under the same page and version, and a token the store did not make finds nothing (or is
    /// refused as [`Forbidden`](ErrorKind::Forbidden)).
    pub async fn sessions_and_keys(&self) {
        const CHECK: &str = "sessions and keys";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let anas = self.save(CHECK, &key(&ana, 7, 1), state("ana"), HOUR).await;
        let luiss = self.save(CHECK, &key(&luis, 7, 1), state("luis"), HOUR).await;

        for (session, token, own) in [(&ana, &anas, &b"ana"[..]), (&luis, &luiss, &b"luis"[..])] {
            assert_eq!(
                self.state(CHECK, session, token).await.as_deref(),
                Some(own),
                "{CHECK}: two sessions' states of the same page and version are not kept apart"
            );
        }
        // A store on the server may make the same token for the same page and version of two sessions: each then
        // finds its own state with it, never the other's.
        assert_ne!(
            self.state(CHECK, &luis, &anas).await.as_deref(),
            Some(&b"ana"[..]),
            "{CHECK}: another session found a state with its token"
        );
        assert_ne!(
            self.state(CHECK, &ana, &luiss).await.as_deref(),
            Some(&b"luis"[..]),
            "{CHECK}: another session found a state with its token"
        );
        assert_eq!(
            self.state(CHECK, &SessionId::generate(), &anas).await,
            None,
            "{CHECK}: a new session found a state with another's token"
        );

        let mut unknown = vec![String::new(), "7".into(), "7.".into(), ".1".into(), "x.1".into()];
        unknown.extend(
            [
                "7.x",
                "7.2",
                "8.1",
                "7.1.1",
                "-7.1",
                "7.-1",
                "7.4294967296",
                "18446744073709551616.1",
            ]
            .map(String::from),
        );
        unknown.extend([format!("{anas}x"), "%00".into(), "7.1'--".into(), "*".into()]);
        for token in unknown {
            match self.store.load(&ana, &StateToken::new(token.clone())).await {
                Ok(None) => {}
                Err(error) if error.kind() == ErrorKind::Forbidden => {}
                Ok(Some(stored)) => panic!("{CHECK}: the token {token:?} found the state of {:?}", stored.key),
                Err(error) => panic!(
                    "{CHECK}: the token {token:?} failed other than as forbidden: {}",
                    causes(&error)
                ),
            }
        }
    }

    /// Each version of a page is kept apart, so the back button finds the earlier ones; a version saved again holds
    /// the new state; and a store that bounds the versions of a page lets the oldest go.
    pub async fn versions(&self) {
        const CHECK: &str = "versions";
        let session = SessionId::generate();
        let kept = self.versions_per_page.unwrap_or(5).min(5);
        let mut tokens = Vec::new();
        for version in 1..=kept {
            let version = u32::try_from(version).expect("a few versions");
            tokens.push(
                self.save(CHECK, &key(&session, 1, version), numbered(version), HOUR)
                    .await,
            );
        }

        for (version, token) in (1..).zip(&tokens) {
            let stored = self.load(CHECK, &session, token).await;
            let stored = stored.unwrap_or_else(|| panic!("{CHECK}: version {version} of {kept} is gone"));
            assert_eq!(stored.key.version, version, "{CHECK}: a token found another version");
            assert_eq!(
                stored.state,
                numbered(version),
                "{CHECK}: version {version} holds another's state"
            );
        }
        for (i, token) in tokens.iter().enumerate() {
            assert!(
                !tokens[..i].contains(token),
                "{CHECK}: two versions have the same token"
            );
        }

        let again = self.save(CHECK, &key(&session, 1, 2), state("again"), HOUR).await;
        assert_eq!(
            self.state(CHECK, &session, &again).await.as_deref(),
            Some(&b"again"[..]),
            "{CHECK}: a version saved again does not hold its new state"
        );
        if self.on_the_server {
            assert_eq!(
                self.state(CHECK, &session, &tokens[1]).await.as_deref(),
                Some(&b"again"[..]),
                "{CHECK}: the token of a version saved again does not find its new state"
            );
        }
        assert_eq!(
            self.state(CHECK, &session, &tokens[0]).await,
            Some(numbered(1u32)),
            "{CHECK}: saving a version again changed another"
        );

        if let Some(limit) = self.versions_per_page {
            let session = SessionId::generate();
            let mut tokens = Vec::new();
            for version in 1..=limit + 1 {
                let version = u32::try_from(version).expect("a bounded number of versions");
                tokens.push(
                    self.save(CHECK, &key(&session, 1, version), numbered(version), HOUR)
                        .await,
                );
            }
            assert_eq!(
                self.state(CHECK, &session, &tokens[0]).await,
                None,
                "{CHECK}: the oldest version is kept beyond the limit of {limit}"
            );
            for (version, token) in (2u32..).zip(&tokens[1..]) {
                assert_eq!(
                    self.state(CHECK, &session, token).await,
                    Some(numbered(version)),
                    "{CHECK}: version {version} is gone, though within the limit of {limit}"
                );
            }
        }
    }

    /// A store that bounds the pages of a session lets the one saved longest ago go, and keeps other sessions'
    /// pages.
    pub async fn size_limits(&self) {
        const CHECK: &str = "size limits";
        let Some(limit) = self.pages_per_session else {
            return;
        };
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let luiss = self.save(CHECK, &key(&luis, 1, 1), state("luis"), HOUR).await;
        let mut tokens = Vec::new();
        for page in 1..=limit + 1 {
            let page = u64::try_from(page).expect("a bounded number of pages");
            tokens.push(self.save(CHECK, &key(&ana, page, 1), numbered(page), HOUR).await);
        }

        assert_eq!(
            self.state(CHECK, &ana, &tokens[0]).await,
            None,
            "{CHECK}: the page saved longest ago is kept beyond the limit of {limit} pages"
        );
        for (page, token) in (2u64..).zip(&tokens[1..]) {
            assert_eq!(
                self.state(CHECK, &ana, token).await,
                Some(numbered(page)),
                "{CHECK}: page {page} is gone, though within the limit of {limit} pages"
            );
        }
        assert_eq!(
            self.state(CHECK, &luis, &luiss).await.as_deref(),
            Some(&b"luis"[..]),
            "{CHECK}: another session lost its page"
        );
    }

    /// Forgetting a session that ended forgets its states, and no other session's; forgetting it again, or a session
    /// the store never saw, is no error. A store that keeps the states in the page only has to succeed.
    pub async fn ended_sessions(&self) {
        const CHECK: &str = "ended sessions";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        let first = self.save(CHECK, &key(&ana, 1, 1), state("1"), HOUR).await;
        let second = self.save(CHECK, &key(&ana, 2, 1), state("2"), HOUR).await;
        let luiss = self.save(CHECK, &key(&luis, 1, 1), state("luis"), HOUR).await;

        for session in [&ana, &ana, &SessionId::generate()] {
            if let Err(error) = self.store.remove_session(session).await {
                panic!("{CHECK}: forgetting a session failed: {}", causes(&error));
            }
        }

        if self.on_the_server {
            assert_eq!(
                self.state(CHECK, &ana, &first).await,
                None,
                "{CHECK}: a state outlived its session"
            );
            assert_eq!(
                self.state(CHECK, &ana, &second).await,
                None,
                "{CHECK}: a state outlived its session"
            );
        }
        assert_eq!(
            self.state(CHECK, &luis, &luiss).await.as_deref(),
            Some(&b"luis"[..]),
            "{CHECK}: forgetting a session forgot another's state"
        );
    }

    /// Saves at once of many sessions, pages and versions all hold, each with its own state; saves at once of the
    /// same version leave one of them whole; and loads at once of the same token find the same state.
    pub async fn concurrent_saves(&self) {
        const CHECK: &str = "concurrent saves";
        let sessions: Vec<SessionId> = (0..8).map(|_| SessionId::generate()).collect();
        let keys: Vec<StateKey> = sessions
            .iter()
            .flat_map(|session| {
                (1..=2).flat_map(move |instance| (1..=2).map(move |version| key(session, instance, version)))
            })
            .collect();
        let states: Vec<Bytes> = (0u64..).zip(&keys).map(|(seed, _)| noise(seed, 512)).collect();
        let saves = keys
            .iter()
            .zip(&states)
            .map(|(key, state)| self.store.save(key, state.clone(), HOUR))
            .collect();
        let tokens = self.all(CHECK, "saving", join_all(saves).await);

        let loads = keys
            .iter()
            .zip(&tokens)
            .map(|(key, token)| self.store.load(&key.session, token))
            .collect();
        for ((key, state), stored) in keys
            .iter()
            .zip(&states)
            .zip(self.all(CHECK, "loading", join_all(loads).await))
        {
            let stored = stored.unwrap_or_else(|| panic!("{CHECK}: a state saved at once with others is gone"));
            assert_eq!(&stored.key, key, "{CHECK}: a state came back with another key");
            assert!(
                stored.state == state,
                "{CHECK}: a state saved at once with others holds another's state"
            );
        }

        let session = SessionId::generate();
        let same = key(&session, 1, 1);
        let rivals: Vec<Bytes> = (100..116).map(|seed| noise(seed, 4096)).collect();
        let saves = rivals
            .iter()
            .map(|state| self.store.save(&same, state.clone(), HOUR))
            .collect();
        let tokens = self.all(CHECK, "saving the same version", join_all(saves).await);
        for token in &tokens {
            let found = self.state(CHECK, &session, token).await;
            let found = found.unwrap_or_else(|| panic!("{CHECK}: a version saved at once by several is gone"));
            assert!(
                rivals.contains(&found),
                "{CHECK}: a version saved at once by several holds none of their states whole"
            );
        }

        let token = &tokens[0];
        let loads = (0..16).map(|_| self.store.load(&session, token)).collect();
        let found = self.all(CHECK, "loading the same token", join_all(loads).await);
        assert!(
            found.windows(2).all(|pair| pair[0] == pair[1]),
            "{CHECK}: loads at once of the same token found different states"
        );
    }

    /// For a store that [spends renders](StateStore::spends_renders) (#176): a render is spent once, and each first
    /// spend takes a version number of its own, higher than those before.
    ///
    /// The first spend of a render takes a number higher than the version rendered and every version of the page kept;
    /// a later one finds the same number, with a token that finds the version saved under it. Another render of the
    /// same version, as after the back button or in a second tab, takes a higher one; so does a render of the version
    /// it made, made in the same millisecond (#388). Renders are kept apart by session. Spends at once of one render, as
    /// a double click on two servers, find one first and the others spent, with its number; spends at once of many
    /// renders of one version take a number each; renders of versions that share an id are spent once each (#390). An
    /// ended session's renders are forgotten, by a store that keeps the states on the server.
    pub async fn renders(&self) {
        const CHECK: &str = "renders";
        if !self.store.spends_renders() {
            return;
        }
        let session = SessionId::generate();
        self.save(CHECK, &key(&session, 1, 0), state("zero"), HOUR).await;
        let clicked = render(&session, 1, 0, 11);
        let one = self.first(CHECK, &clicked, "a render never spent").await;
        assert!(one > 0, "{CHECK}: a render of version 0 made version {one}");
        self.save(CHECK, &key(&session, 1, one), state("one"), HOUR).await;
        match self.spend(CHECK, &clicked).await {
            Spend::Spent { version, token } => {
                assert_eq!(version, one, "{CHECK}: a render spent again names another version");
                assert_eq!(
                    self.state(CHECK, &session, &token).await.as_deref(),
                    Some(&b"one"[..]),
                    "{CHECK}: the token of a spent render's version does not find it"
                );
            }
            Spend::First { .. } => panic!("{CHECK}: a render was spent twice"),
            Spend::Clashed => clashed(CHECK),
        }

        let other_tab = self
            .first(CHECK, &render(&session, 1, 0, 12), "another render of a version")
            .await;
        assert!(
            other_tab > one,
            "{CHECK}: another render of version 0 took version {other_tab}, not higher than {one}"
        );
        self.save(CHECK, &key(&session, 1, 9), state("nine"), HOUR).await;
        let after = self.first(CHECK, &render(&session, 1, 0, 13), "a third render").await;
        assert!(
            after > 9,
            "{CHECK}: a render took version {after}, not higher than the page's version 9"
        );
        let unsaved = self
            .first(CHECK, &render(&session, 2, 41, 1), "a render of a page")
            .await;
        assert!(
            unsaved > 41,
            "{CHECK}: a render of version 41 took version {unsaved}, not higher"
        );

        let other = SessionId::generate();
        self.first(
            CHECK,
            &render(&other, 1, 0, 11),
            "another session's render of the same page and id",
        )
        .await;

        let session = SessionId::generate();
        let clicked = render(&session, 1, 0, 7);
        let spends = (0..16).map(|_| self.store.spend(&clicked, HOUR)).collect();
        let spends = self.all(CHECK, "spending one render", join_all(spends).await);
        let firsts: Vec<u32> = spends
            .iter()
            .filter_map(|spend| match spend {
                Spend::First { version } => Some(*version),
                Spend::Spent { .. } => None,
                Spend::Clashed => clashed(CHECK),
            })
            .collect();
        assert_eq!(
            firsts.len(),
            1,
            "{CHECK}: 16 spends at once of one render found it unspent {} times",
            firsts.len()
        );
        for spend in &spends {
            if let Spend::Spent { version, .. } = spend {
                assert_eq!(
                    *version, firsts[0],
                    "{CHECK}: a render spent at once names another version"
                );
            }
        }

        let tabs: Vec<RenderKey> = (100..116).map(|id| render(&session, 3, 0, id)).collect();
        let spends = tabs.iter().map(|tab| self.store.spend(tab, HOUR)).collect();
        let mut versions: Vec<u32> = self
            .all(CHECK, "spending many renders", join_all(spends).await)
            .into_iter()
            .map(|spend| match spend {
                Spend::First { version } => version,
                Spend::Spent { .. } => panic!("{CHECK}: a render spent at once with others was found spent"),
                Spend::Clashed => clashed(CHECK),
            })
            .collect();
        versions.sort_unstable();
        versions.dedup();
        assert_eq!(
            versions.len(),
            tabs.len(),
            "{CHECK}: renders spent at once took the same version number"
        );

        // Two renders of a page made in the same millisecond, as an Ajax answer and the next one make them, are two
        // renders (#388): each is spent once, and spent again names the version its own first spend took.
        let quick = SessionId::generate();
        self.save(CHECK, &key(&quick, 4, 0), state("zero"), HOUR).await;
        let minted = now_millis();
        let first = RenderKey {
            render: render_id(minted, 1),
            ..render(&quick, 4, 0, 0)
        };
        let made = self.first(CHECK, &first, "a render").await;
        self.save(CHECK, &key(&quick, 4, made), state("made"), HOUR).await;
        let second = RenderKey {
            render: render_id(minted, 2),
            ..render(&quick, 4, made, 0)
        };
        let next = self
            .first(
                CHECK,
                &second,
                "a render made in the same millisecond as another of its page",
            )
            .await;
        assert!(
            next > made,
            "{CHECK}: a render of version {made} took version {next}, not higher"
        );
        for (render, version) in [(&first, made), (&second, next)] {
            match self.spend(CHECK, render).await {
                Spend::Spent { version: named, .. } => assert_eq!(
                    named, version,
                    "{CHECK}: a render made in the same millisecond as another, spent again, names another version"
                ),
                Spend::First { .. } => {
                    panic!("{CHECK}: a render made in the same millisecond as another was spent twice")
                }
                Spend::Clashed => clashed(CHECK),
            }
        }

        // Renders of different versions that share an id, as two servers may make in one millisecond (#390).
        let twins = SessionId::generate();
        self.save(CHECK, &key(&twins, 5, 0), state("zero"), HOUR).await;
        let older = RenderKey {
            render: render_id(now_millis(), 3),
            ..render(&twins, 5, 0, 0)
        };
        let made = self.first(CHECK, &older, "a render").await;
        self.save(CHECK, &key(&twins, 5, made), state("made"), HOUR).await;
        let newer = RenderKey {
            version: made,
            ..older.clone()
        };
        let spends = (0..16).map(|_| self.store.spend(&newer, HOUR)).collect();
        let spends = self.all(
            CHECK,
            "spending a render whose id a render of another version holds",
            join_all(spends).await,
        );
        let firsts: Vec<u32> = spends
            .iter()
            .filter_map(|spend| match spend {
                Spend::First { version } => Some(*version),
                Spend::Spent { version, .. } if *version == made => panic!(
                    "{CHECK}: a render was found spent with what the render of another version that shares its id made"
                ),
                Spend::Spent { .. } => None,
                Spend::Clashed => clashed(CHECK),
            })
            .collect();
        assert_eq!(
            firsts.len(),
            1,
            "{CHECK}: 16 spends at once of a render whose id a render of another version holds found it unspent {} \
             times",
            firsts.len()
        );
        let next = firsts[0];
        assert!(
            next > made,
            "{CHECK}: a render of version {made} took version {next}, not higher"
        );
        let third = RenderKey {
            version: next,
            ..older.clone()
        };
        let last = self
            .first(CHECK, &third, "a render of a third version with the id of two others")
            .await;
        for (render, version) in [(&older, made), (&newer, next), (&third, last)] {
            match self.spend(CHECK, render).await {
                Spend::Spent { version: named, .. } => assert_eq!(
                    named, version,
                    "{CHECK}: a render whose id renders of other versions hold, spent again, names the version {named}, \
                     not the {version} its own first spend took"
                ),
                Spend::First { .. } => {
                    panic!("{CHECK}: a render whose id renders of other versions hold was spent twice")
                }
                Spend::Clashed => clashed(CHECK),
            }
        }
        match self.spend(CHECK, &older).await {
            Spend::Spent { token, .. } => assert_eq!(
                self.state(CHECK, &twins, &token).await.as_deref(),
                Some(&b"made"[..]),
                "{CHECK}: the token of a spent render's version does not find it once a render of another version with \
                 its id was spent"
            ),
            spend => panic!("{CHECK}: a render spent before is {spend:?}"),
        }

        // Every slot of a render's id held by other versions' renders (#390): clashed or first, never spent.
        let crowded = SessionId::generate();
        let render_of = |version| RenderKey {
            render: render_id(1_780_000_000_000, 9),
            ..render(&crowded, 6, version, 0)
        };
        for slot in 0..RENDER_SLOTS {
            let holder = RenderKey {
                render: render_of(1).slot(slot),
                ..render_of(100 + slot)
            };
            self.first(CHECK, &holder, "a render in a slot of another's id").await;
        }
        match self.spend(CHECK, &render_of(1)).await {
            Spend::First { .. } | Spend::Clashed => {}
            Spend::Spent { version, .. } => panic!(
                "{CHECK}: a render whose id's slots renders of other versions hold was found spent, with version \
                 {version}"
            ),
        }

        if self.on_the_server {
            self.store
                .remove_session(&session)
                .await
                .unwrap_or_else(|error| panic!("{CHECK}: forgetting a session failed: {}", causes(&error)));
            self.first(CHECK, &clicked, "an ended session's render").await;
        }
    }

    /// A store that spends renders and forgets those of a page past a number of them refuses the renders it forgot,
    /// with an error of kind [`Expired`](ErrorKind::Expired), never spending one anew (#218): and so every render of
    /// the page it does not remember made no later than the newest it forgot, from another tab, or from a server whose
    /// clock lags; a render made after it is spent, and so is a render of another page. A store that remembers 100
    /// spent renders of a page has nothing to check here.
    pub async fn forgotten_renders(&self) {
        const CHECK: &str = "forgotten renders";
        const RENDERS: u64 = 100;
        if !self.store.spends_renders() {
            return;
        }
        let session = SessionId::generate();
        self.save(CHECK, &key(&session, 1, 0), state("zero"), HOUR).await;
        let start = now_millis();
        let made = |page, minted, id| RenderKey {
            render: render_id(minted, id),
            ..render(&session, page, 0, 0)
        };
        for id in 0..RENDERS {
            self.first(CHECK, &made(1, start + id, id), "a render never spent")
                .await;
        }
        let refused = |what: &str, spend: bails::Result<Spend>| match spend {
            Err(error) if error.kind() == ErrorKind::Expired => {}
            Err(error) => panic!("{CHECK}: {what} failed: {}", causes(&error)),
            Ok(spend) => panic!("{CHECK}: {what} was not refused as expired: {spend:?}"),
        };
        match self.store.spend(&made(1, start, 0), HOUR).await {
            Ok(Spend::Spent { .. }) => return,
            Ok(Spend::First { .. }) => panic!(
                "{CHECK}: a render forgotten for the number spent since was spent anew; it is refused as expired"
            ),
            Ok(Spend::Clashed) => clashed(CHECK),
            spend => refused("a render forgotten for the number spent since", spend),
        }
        refused(
            "an unspent render made with the render forgotten",
            self.store.spend(&made(1, start, RENDERS), HOUR).await,
        );
        refused(
            "an unspent render made before the render forgotten, as on a server whose clock lags",
            self.store.spend(&made(1, start - 5_000, RENDERS + 1), HOUR).await,
        );
        self.first(
            CHECK,
            &made(1, start + RENDERS, RENDERS + 2),
            "a render made after those forgotten",
        )
        .await;
        match self.spend(CHECK, &made(1, start + RENDERS - 1, RENDERS - 1)).await {
            Spend::Spent { .. } => {}
            Spend::First { .. } => panic!("{CHECK}: the last render spent was spent again"),
            Spend::Clashed => clashed(CHECK),
        }
        self.first(CHECK, &made(2, start, 0), "a render of another page").await;
    }

    /// A store that [keeps versions](Self::keeps_versions) keeps one an event left as it was (#218). A store on the
    /// server gives a token that finds it, and a store that spends renders finds the render spent with that version
    /// from then on, while the number the render took is never given again, and a render of another version with the
    /// same id keeps its own (#390); the version is the newest of its page and its page the newest of its session, for
    /// the limits; a version gone is not kept. A store in the page gives a token that finds the version, for a fresh
    /// token, and none for one near its end, which is sealed anew.
    pub async fn kept_versions(&self) {
        const CHECK: &str = "kept versions";
        if !self.keeps {
            return;
        }
        let session = SessionId::generate();
        let zero = self.save(CHECK, &key(&session, 1, 0), state("zero"), HOUR).await;
        let ticked = render(&session, 1, 0, 1);
        if !self.on_the_server {
            let kept = self.kept(CHECK, &ticked, &zero, HOUR).await;
            let kept = kept.unwrap_or_else(|| panic!("{CHECK}: a fresh version was not kept"));
            assert_eq!(
                self.state(CHECK, &session, &kept).await.as_deref(),
                Some(&b"zero"[..]),
                "{CHECK}: the token of a kept version does not find it"
            );
            let ending = self
                .save(CHECK, &key(&session, 2, 0), state("ending"), Duration::from_secs(1))
                .await;
            assert_eq!(
                self.kept(CHECK, &render(&session, 2, 0, 1), &ending, HOUR).await,
                None,
                "{CHECK}: a version whose token is near its end was kept, not sealed anew"
            );
            return;
        }

        let spends = self.store.spends_renders();
        let taken = if spends {
            Some(self.first(CHECK, &ticked, "a render never spent").await)
        } else {
            None
        };
        let kept = self.kept(CHECK, &ticked, &zero, HOUR).await;
        let kept = kept.unwrap_or_else(|| panic!("{CHECK}: a version there was not kept"));
        assert_eq!(
            self.state(CHECK, &session, &kept).await.as_deref(),
            Some(&b"zero"[..]),
            "{CHECK}: the token of a kept version does not find it"
        );
        if let Some(taken) = taken {
            match self.spend(CHECK, &ticked).await {
                Spend::Spent { version, token } => {
                    assert_eq!(
                        version, 0,
                        "{CHECK}: a render whose event kept its version names version {version}"
                    );
                    assert_eq!(
                        self.state(CHECK, &session, &token).await.as_deref(),
                        Some(&b"zero"[..]),
                        "{CHECK}: the token of a render whose event kept its version does not find it"
                    );
                }
                Spend::First { .. } => panic!("{CHECK}: a render whose event kept its version was spent again"),
                Spend::Clashed => clashed(CHECK),
            }
            let next = self.first(CHECK, &render(&session, 1, 0, 2), "another render").await;
            assert!(
                next > taken,
                "{CHECK}: a render took version {next}, not higher than the {taken} a render that kept its version took"
            );

            let unsaved = render(&session, 1, 77, 3);
            let taken = self.first(CHECK, &unsaved, "a render of a version never saved").await;
            assert_eq!(
                self.kept(CHECK, &unsaved, &StateToken::new("1.77"), HOUR).await,
                None,
                "{CHECK}: a version never saved was kept"
            );
            match self.spend(CHECK, &unsaved).await {
                Spend::Spent { version, .. } => assert_eq!(
                    version, taken,
                    "{CHECK}: a render whose version was not kept names another than the one it took"
                ),
                Spend::First { .. } => panic!("{CHECK}: a render was spent twice"),
                Spend::Clashed => clashed(CHECK),
            }

            // Two renders of different versions of a page with one id (#390): each keeps its own version.
            let twins = SessionId::generate();
            let zero = self.save(CHECK, &key(&twins, 1, 0), state("zero"), HOUR).await;
            let five = self.save(CHECK, &key(&twins, 1, 5), state("five"), HOUR).await;
            let older = RenderKey {
                render: render_id(now_millis(), 5),
                ..render(&twins, 1, 0, 0)
            };
            let newer = RenderKey {
                version: 5,
                ..older.clone()
            };
            self.first(CHECK, &older, "a render").await;
            assert!(
                self.kept(CHECK, &older, &zero, HOUR).await.is_some(),
                "{CHECK}: a version there was not kept"
            );
            let took = self
                .first(CHECK, &newer, "a render whose id a render of another version holds")
                .await;
            for (render, version) in [(&older, 0), (&newer, took)] {
                match self.spend(CHECK, render).await {
                    Spend::Spent { version: named, .. } => assert_eq!(
                        named, version,
                        "{CHECK}: a render whose id a render of another version holds names version {named}, not \
                         {version}, once one of them kept its version"
                    ),
                    spend => panic!("{CHECK}: a render spent before is {spend:?}"),
                }
            }
            assert!(
                self.kept(CHECK, &newer, &five, HOUR).await.is_some(),
                "{CHECK}: a version there was not kept"
            );
            for (render, version, state) in [(&older, 0, "zero"), (&newer, 5, "five")] {
                match self.spend(CHECK, render).await {
                    Spend::Spent { version: named, token } => {
                        assert_eq!(
                            named, version,
                            "{CHECK}: of two renders of different versions with one id, each of whose events kept its \
                             version, one names version {named}, not {version}"
                        );
                        assert_eq!(
                            self.state(CHECK, &twins, &token).await.as_deref(),
                            Some(state.as_bytes()),
                            "{CHECK}: the token of a kept version does not find it"
                        );
                    }
                    spend => panic!("{CHECK}: a render spent before is {spend:?}"),
                }
            }
        }

        if let Some(versions) = self.versions_per_page {
            let session = SessionId::generate();
            let mut tokens = Vec::new();
            for version in 1..=versions as u32 {
                tokens.push(
                    self.save(CHECK, &key(&session, 1, version), numbered(version), HOUR)
                        .await,
                );
            }
            let oldest = render(&session, 1, 1, 1);
            if spends {
                self.first(CHECK, &oldest, "a render never spent").await;
            }
            assert!(
                self.kept(CHECK, &oldest, &tokens[0], HOUR).await.is_some(),
                "{CHECK}: a version there was not kept"
            );
            self.save(CHECK, &key(&session, 1, 1000), numbered(1000u32), HOUR).await;
            assert_eq!(
                self.state(CHECK, &session, &tokens[0]).await,
                Some(numbered(1u32)),
                "{CHECK}: a kept version is not the newest of its page: a save trimmed it"
            );
            assert_eq!(
                self.state(CHECK, &session, &tokens[1]).await,
                None,
                "{CHECK}: a save after a version was kept did not trim the oldest version left"
            );
        }

        if let Some(pages) = self.pages_per_session {
            let session = SessionId::generate();
            let mut tokens = Vec::new();
            for page in 1..=pages as u64 {
                tokens.push(self.save(CHECK, &key(&session, page, 1), numbered(page), HOUR).await);
            }
            let first = render(&session, 1, 1, 1);
            if spends {
                self.first(CHECK, &first, "a render never spent").await;
            }
            assert!(
                self.kept(CHECK, &first, &tokens[0], HOUR).await.is_some(),
                "{CHECK}: a version there was not kept"
            );
            self.save(CHECK, &key(&session, 1000, 1), numbered(1000u32), HOUR).await;
            assert_eq!(
                self.state(CHECK, &session, &tokens[0]).await,
                Some(numbered(1u32)),
                "{CHECK}: the page of a kept version is not the newest of its session: a save let it go"
            );
            assert_eq!(
                self.state(CHECK, &session, &tokens[1]).await,
                None,
                "{CHECK}: a save after a version was kept did not let go of the page saved longest ago"
            );
        }
    }

    /// A state saved with no time to live is gone at once, and one saved for a second is there at once and gone two
    /// seconds later; one saved for an hour stays. A store that [keeps versions](Self::keeps_versions) on the server
    /// keeps one saved for a second for an hour from then on.
    pub async fn expiry(&self) {
        const CHECK: &str = "expiry";
        let session = SessionId::generate();
        let at_once = self.save(CHECK, &key(&session, 1, 1), state("x"), Duration::ZERO).await;
        assert_eq!(
            self.state(CHECK, &session, &at_once).await,
            None,
            "{CHECK}: a state saved with no time to live was found"
        );

        let short = self
            .save(CHECK, &key(&session, 2, 1), state("short"), Duration::from_secs(1))
            .await;
        let saved = Instant::now();
        let long = self.save(CHECK, &key(&session, 2, 2), state("long"), HOUR).await;
        assert_eq!(
            self.state(CHECK, &session, &short).await.as_deref(),
            Some(&b"short"[..]),
            "{CHECK}: a state saved for a second is gone at once"
        );

        let renewed = if self.keeps && self.on_the_server {
            let renewed = self
                .save(CHECK, &key(&session, 3, 1), state("renewed"), Duration::from_secs(1))
                .await;
            let ticked = render(&session, 3, 1, 1);
            if self.store.spends_renders() {
                self.first(CHECK, &ticked, "a render never spent").await;
            }
            let kept = self.kept(CHECK, &ticked, &renewed, HOUR).await;
            Some(kept.unwrap_or_else(|| panic!("{CHECK}: a version there was not kept")))
        } else {
            None
        };

        tokio::time::sleep_until((saved + Duration::from_secs(2)).into()).await;
        assert_eq!(
            self.state(CHECK, &session, &short).await,
            None,
            "{CHECK}: a state saved for a second is there two seconds later"
        );
        if let Some(renewed) = renewed {
            assert_eq!(
                self.state(CHECK, &session, &renewed).await.as_deref(),
                Some(&b"renewed"[..]),
                "{CHECK}: a state saved for a second, then kept for an hour, is gone two seconds later"
            );
        }
        assert_eq!(
            self.state(CHECK, &session, &long).await.as_deref(),
            Some(&b"long"[..]),
            "{CHECK}: a state saved for an hour went with an expired version of its page"
        );
    }

    /// A store that [sets aside](StateStore::set_aside) the pages of a session that ended on its own (#578) keeps them
    /// for the user a login [claimed](StateStore::claim) the session for, longer than they were saved for: that user's
    /// next claim moves them to the session it claims, under their tokens, with the numbers their versions took, once;
    /// another user's claim finds none. The ended session finds them no more, and the pages of a session claimed for
    /// no user, or one a logout removed, go. A store that sets nothing aside removes them, as a removed session's.
    pub async fn set_aside_pages(&self) {
        const CHECK: &str = "pages set aside";
        let nobody = SessionId::generate();
        let anonymous = self.save(CHECK, &key(&nobody, 1, 1), state("anonymous"), HOUR).await;
        // The pages must be set aside before the time they are saved for ends, however slow the machine is: when it
        // ended first, they are saved anew for twice as long, for a user and a session of their own.
        let mut short = Duration::from_millis(800);
        let (ana, ended, [first, second, other], expired) = loop {
            let (ana, ended) = (SessionId::generate(), SessionId::generate());
            self.claim(CHECK, &ended, ana.as_str()).await;
            let saved = Instant::now();
            let tokens = [
                self.save(CHECK, &key(&ended, 1, 1), state("one"), short).await,
                self.save(CHECK, &key(&ended, 1, 2), state("two"), short).await,
                self.save(CHECK, &key(&ended, 2, 1), state("other"), short).await,
            ];
            let last = Instant::now();
            self.set_aside(CHECK, &ended).await;
            if saved.elapsed() < short {
                break (ana, ended, tokens, last + short + Duration::from_millis(200));
            }
            short *= 2;
        };
        // Users of their own, so the check runs on a store other checks or tests use.
        let luis = SessionId::generate();
        let (ana, luis) = (ana.as_str(), luis.as_str());
        self.set_aside(CHECK, &nobody).await;
        if self.on_the_server {
            assert_eq!(
                self.state(CHECK, &ended, &first).await,
                None,
                "{CHECK}: a session found its pages once they were set aside"
            );
            assert_eq!(
                self.state(CHECK, &nobody, &anonymous).await,
                None,
                "{CHECK}: the pages of a session claimed for no user stayed"
            );
        }
        if !self.store.sets_aside() {
            return;
        }

        let stranger = SessionId::generate();
        self.claim(CHECK, &stranger, luis).await;
        assert_eq!(
            self.state(CHECK, &stranger, &first).await,
            None,
            "{CHECK}: another user's claim found the pages set aside"
        );
        // Past the time they were saved for: set aside, they are kept for the time given.
        tokio::time::sleep_until(expired.into()).await;
        let next = SessionId::generate();
        self.claim(CHECK, &next, ana).await;
        for (token, text) in [(&first, "one"), (&second, "two"), (&other, "other")] {
            assert_eq!(
                self.state(CHECK, &next, token).await.as_deref(),
                Some(text.as_bytes()),
                "{CHECK}: the user's next claim did not find the version {token} set aside"
            );
        }
        if self.store.spends_renders() {
            let version = self
                .first(CHECK, &render(&next, 1, 2, 1), "a render of a page moved")
                .await;
            assert!(
                version > 2,
                "{CHECK}: a page moved gave its next version the number {version}, which one of its versions had"
            );
        }
        let again = SessionId::generate();
        self.claim(CHECK, &again, ana).await;
        assert_eq!(
            self.state(CHECK, &again, &first).await,
            None,
            "{CHECK}: the pages set aside were moved twice"
        );

        // The claim of a session a logout removed is gone with it: its pages are not set aside.
        let logged_out = self.save(CHECK, &key(&next, 3, 1), state("logged out"), HOUR).await;
        if let Err(error) = self.store.remove_session(&next).await {
            panic!("{CHECK}: forgetting a session failed: {}", causes(&error));
        }
        self.set_aside(CHECK, &next).await;
        let last = SessionId::generate();
        self.claim(CHECK, &last, ana).await;
        assert_eq!(
            self.state(CHECK, &last, &logged_out).await,
            None,
            "{CHECK}: the pages of a session removed by a logout were set aside"
        );
    }

    async fn set_aside(&self, check: &str, session: &SessionId) {
        if let Err(error) = self.store.set_aside(session, HOUR).await {
            panic!("{check}: setting a session's pages aside failed: {}", causes(&error));
        }
    }

    async fn claim(&self, check: &str, session: &SessionId, user: &str) {
        if let Err(error) = self.store.claim(session, user, HOUR).await {
            panic!("{check}: claiming a session for a user failed: {}", causes(&error));
        }
    }

    async fn save(&self, check: &str, key: &StateKey, state: Bytes, ttl: Duration) -> StateToken {
        match self.store.save(key, state, ttl).await {
            Ok(token) => token,
            Err(error) => panic!("{check}: saving a state failed: {}", causes(&error)),
        }
    }

    async fn load(&self, check: &str, session: &SessionId, token: &StateToken) -> Option<StoredState> {
        match self.store.load(session, token).await {
            Ok(stored) => stored,
            Err(error) => panic!("{check}: loading a state failed: {}", causes(&error)),
        }
    }

    async fn spend(&self, check: &str, render: &RenderKey) -> Spend {
        match self.store.spend(render, HOUR).await {
            Ok(spend) => spend,
            Err(error) => panic!("{check}: spending a render failed: {}", causes(&error)),
        }
    }

    async fn kept(&self, check: &str, render: &RenderKey, token: &StateToken, ttl: Duration) -> Option<StateToken> {
        match self.store.keep(render, token, ttl).await {
            Ok(kept) => kept,
            Err(error) => panic!("{check}: keeping a version failed: {}", causes(&error)),
        }
    }

    /// The version number the first spend of `render` takes; a panic when `what` was found spent.
    async fn first(&self, check: &str, render: &RenderKey, what: &str) -> u32 {
        match self.spend(check, render).await {
            Spend::First { version } => version,
            Spend::Spent { .. } => panic!("{check}: {what} was found spent"),
            Spend::Clashed => panic!("{check}: {what} clashed with renders of other versions in every slot of its id"),
        }
    }

    async fn state(&self, check: &str, session: &SessionId, token: &StateToken) -> Option<Bytes> {
        self.load(check, session, token).await.map(|stored| stored.state)
    }

    fn all<T>(&self, check: &str, doing: &str, results: Vec<bails::Result<T>>) -> Vec<T> {
        results
            .into_iter()
            .map(|result| result.unwrap_or_else(|error| panic!("{check}: {doing} at once failed: {}", causes(&error))))
            .collect()
    }
}

/// The checks every [`SessionStore`] that keeps the sessions on the server passes (#15), as a database or Redis does:
/// round trips, sessions kept apart, removal, taking a session once, sessions closed that stay closed (#1660), concurrent
/// saves, and expiry, with the sessions it forgot told once (#181). A store that keeps them in the browser, as
/// [`SealedSessionStore`](bails::SealedSessionStore) does, needs the cookie it gives back, and is not one.
///
/// It runs as [`StoreSuite`] does: on Tokio, each check with sessions of its own, panicking with the check's name.
#[derive(Debug)]
pub struct SessionStoreSuite<'s, S: ?Sized> {
    store: &'s S,
}

impl<'s, S: SessionStore + ?Sized> SessionStoreSuite<'s, S> {
    /// The suite for `store`.
    pub fn new(store: &'s S) -> Self {
        Self { store }
    }

    /// Runs every check.
    pub async fn run(&self) {
        self.round_trips().await;
        self.sessions_apart().await;
        self.removal().await;
        self.taking().await;
        if self.store.find(&|_| false).await.is_ok() {
            self.finding().await;
        }
        self.replacing().await;
        self.concurrent_saves().await;
        self.expiry().await;
    }

    /// A saved session comes back whole: an empty one, a small one and one of 256 KiB of every byte value; and the
    /// store gives back no cookie.
    pub async fn round_trips(&self) {
        const CHECK: &str = "session round trips";
        for session in [Bytes::new(), state("visit"), noise(7, 256 * 1024)] {
            let id = SessionId::generate();
            self.save(CHECK, &id, session.clone(), HOUR).await;
            let found = self.load(CHECK, &id).await;
            let found = found.unwrap_or_else(|| panic!("{CHECK}: a session of {} bytes is gone", session.len()));
            assert!(
                found == session,
                "{CHECK}: a session of {} bytes came back changed",
                session.len()
            );
        }
    }

    /// Each session is kept under its id: another id finds nothing, and saving a session again replaces it.
    pub async fn sessions_apart(&self) {
        const CHECK: &str = "sessions apart";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        self.save(CHECK, &ana, state("ana"), HOUR).await;
        self.save(CHECK, &luis, state("luis"), HOUR).await;

        assert_eq!(
            self.load(CHECK, &ana).await.as_deref(),
            Some(&b"ana"[..]),
            "{CHECK}: sessions mixed up"
        );
        assert_eq!(
            self.load(CHECK, &luis).await.as_deref(),
            Some(&b"luis"[..]),
            "{CHECK}: sessions mixed up"
        );
        assert_eq!(
            self.load(CHECK, &SessionId::generate()).await,
            None,
            "{CHECK}: a new id found a session"
        );

        self.save(CHECK, &ana, state("ana again"), HOUR).await;
        assert_eq!(
            self.load(CHECK, &ana).await.as_deref(),
            Some(&b"ana again"[..]),
            "{CHECK}: a session saved again does not hold its new data"
        );
    }

    /// Removing a session forgets it, and no other; removing it again, or an id the store never saw, is no error.
    pub async fn removal(&self) {
        const CHECK: &str = "session removal";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        self.save(CHECK, &ana, state("ana"), HOUR).await;
        self.save(CHECK, &luis, state("luis"), HOUR).await;

        for id in [&ana, &ana, &SessionId::generate()] {
            if let Err(error) = self.store.remove(id).await {
                panic!("{CHECK}: removing a session failed: {}", causes(&error));
            }
        }

        assert_eq!(
            self.load(CHECK, &ana).await,
            None,
            "{CHECK}: a removed session is still there"
        );
        assert_eq!(
            self.load(CHECK, &luis).await.as_deref(),
            Some(&b"luis"[..]),
            "{CHECK}: removing a session removed another"
        );
    }

    /// A session that lives is [found](SessionStore::find) among the others by its id (#1876), and one removed, or that
    /// the store never saw, is not. [`run`](Self::run) leaves it out for a store that finds none, as those written before
    /// it was there.
    pub async fn finding(&self) {
        const CHECK: &str = "finding a session";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        self.save(CHECK, &ana, state("ana"), HOUR).await;
        self.save(CHECK, &luis, state("luis"), HOUR).await;
        for id in [&ana, &luis] {
            assert_eq!(
                self.find(CHECK, id).await.as_ref(),
                Some(id),
                "{CHECK}: a session kept was not found"
            );
        }
        assert!(self.take(CHECK, &ana).await, "{CHECK}: a session kept was not taken");
        for id in [&ana, &SessionId::generate()] {
            assert_eq!(
                self.find(CHECK, id).await,
                None,
                "{CHECK}: a session the store does not keep was found"
            );
        }
    }

    /// Taking a session forgets it, and says so once (#181): taking it again, or an id the store never saw, says it took
    /// nothing, and of takes at once of one session, one alone took it.
    pub async fn taking(&self) {
        const CHECK: &str = "taking a session";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        self.save(CHECK, &ana, state("ana"), HOUR).await;
        self.save(CHECK, &luis, state("luis"), HOUR).await;

        assert!(self.take(CHECK, &ana).await, "{CHECK}: a session kept was not taken");
        assert!(!self.take(CHECK, &ana).await, "{CHECK}: a session was taken twice");
        assert!(
            !self.take(CHECK, &SessionId::generate()).await,
            "{CHECK}: a session the store never saw was taken"
        );
        assert_eq!(
            self.load(CHECK, &ana).await,
            None,
            "{CHECK}: a taken session is still there"
        );
        assert_eq!(
            self.load(CHECK, &luis).await.as_deref(),
            Some(&b"luis"[..]),
            "{CHECK}: taking a session took another"
        );

        let takes = (0..8).map(|_| self.store.take(&luis)).collect();
        let took = join_all(takes)
            .await
            .into_iter()
            .map(|took| took.unwrap_or_else(|error| panic!("{CHECK}: taking at once failed: {}", causes(&error))))
            .filter(|took| *took)
            .count();
        assert_eq!(took, 1, "{CHECK}: of takes at once of one session, {took} took it");
    }

    /// A session is [replaced](SessionStore::replace) while the store keeps it, and never brought back once it was removed
    /// or taken (#1660): not by a replacement that comes after, nor by those at the same time as the take, after which
    /// the store tells of no such session either.
    pub async fn replacing(&self) {
        const CHECK: &str = "replacing a session";
        let (ana, luis) = (SessionId::generate(), SessionId::generate());
        assert!(
            !self.replace(CHECK, &ana, state("ana"), HOUR).await,
            "{CHECK}: a session the store never saw was replaced"
        );
        assert_eq!(
            self.load(CHECK, &ana).await,
            None,
            "{CHECK}: replacing a session the store never saw kept it"
        );

        self.save(CHECK, &ana, state("ana"), HOUR).await;
        self.save(CHECK, &luis, state("luis"), HOUR).await;
        // The second leaves the session as it is.
        for _ in 0..2 {
            assert!(
                self.replace(CHECK, &ana, state("ana again"), HOUR).await,
                "{CHECK}: a session kept was not replaced"
            );
            assert_eq!(
                self.load(CHECK, &ana).await.as_deref(),
                Some(&b"ana again"[..]),
                "{CHECK}: a session replaced does not hold its new data"
            );
        }

        if let Err(error) = self.store.remove(&ana).await {
            panic!("{CHECK}: removing a session failed: {}", causes(&error));
        }
        assert!(self.take(CHECK, &luis).await, "{CHECK}: a session kept was not taken");
        for (id, closed) in [(&ana, "removed"), (&luis, "taken")] {
            assert!(
                !self.replace(CHECK, id, state("late"), HOUR).await,
                "{CHECK}: a session {closed} was replaced"
            );
            assert_eq!(
                self.load(CHECK, id).await,
                None,
                "{CHECK}: replacing a session {closed} brought it back"
            );
        }

        let mut closed = Vec::new();
        for _ in 0..16 {
            let id = SessionId::generate();
            self.save(CHECK, &id, state("open"), HOUR).await;
            let replacing = || async {
                let replaced = self.store.replace(&id, state("late"), HOUR).await;
                replaced.map(|replaced| replaced == Replaced::Gone)
            };
            let mut calls: Vec<BoxFuture<'_, bails::Result<bool>>> = Vec::new();
            for n in 0..8 {
                match n {
                    4 => calls.push(self.store.take(&id)),
                    _ => calls.push(Box::pin(replacing())),
                }
            }
            for (n, done) in join_all(calls).await.into_iter().enumerate() {
                let done = done.unwrap_or_else(|error| panic!("{CHECK}: replacing at once failed: {}", causes(&error)));
                assert!(n != 4 || done, "{CHECK}: a session was not taken as others replaced it");
            }
            assert_eq!(
                self.load(CHECK, &id).await,
                None,
                "{CHECK}: a session taken as others replaced it is still there"
            );
            closed.push(id);
        }
        let told = self.take_expired(CHECK, 1000).await;
        assert!(
            !told.iter().any(|(id, _)| closed.contains(id)),
            "{CHECK}: a session the application took was told of as forgotten"
        );
    }

    /// Saves at once of many sessions all hold; saves at once of the same session leave one of them whole.
    pub async fn concurrent_saves(&self) {
        const CHECK: &str = "concurrent session saves";
        let ids: Vec<SessionId> = (0..16).map(|_| SessionId::generate()).collect();
        let sessions: Vec<Bytes> = (200u64..).zip(&ids).map(|(seed, _)| noise(seed, 512)).collect();
        let saves = ids
            .iter()
            .zip(&sessions)
            .map(|(id, session)| self.store.save(id, session.clone(), HOUR))
            .collect();
        for saved in join_all(saves).await {
            if let Err(error) = saved {
                panic!("{CHECK}: saving at once failed: {}", causes(&error));
            }
        }
        for (id, session) in ids.iter().zip(&sessions) {
            assert_eq!(
                self.load(CHECK, id).await.as_ref(),
                Some(session),
                "{CHECK}: a session saved at once with others holds another's data"
            );
        }

        let id = SessionId::generate();
        let rivals: Vec<Bytes> = (300..316).map(|seed| noise(seed, 4096)).collect();
        let saves = rivals
            .iter()
            .map(|session| self.store.save(&id, session.clone(), HOUR))
            .collect();
        for saved in join_all(saves).await {
            if let Err(error) = saved {
                panic!("{CHECK}: saving the same session at once failed: {}", causes(&error));
            }
        }
        let found = self.load(CHECK, &id).await;
        assert!(
            found.is_some_and(|found| rivals.contains(&found)),
            "{CHECK}: a session saved at once by several holds none of their data whole"
        );
    }

    /// A session saved with no time to live is gone at once, and one saved for a second is there at once and gone two
    /// seconds later. Then the store tells of it once among the sessions it forgot (#181), and of one whose expired
    /// record a save of its id replaced, and of one the application took only once it expired, and never of one that
    /// lives, or one the application took, as many at a time as it is asked for, to one of several calls at once.
    pub async fn expiry(&self) {
        const CHECK: &str = "session expiry";
        let at_once = SessionId::generate();
        self.save(CHECK, &at_once, state("x"), Duration::ZERO).await;
        assert_eq!(
            self.load(CHECK, &at_once).await,
            None,
            "{CHECK}: a session saved with no time to live was found"
        );

        let short = SessionId::generate();
        self.save(CHECK, &short, state("short"), Duration::from_secs(1)).await;
        let saved = Instant::now();
        assert_eq!(
            self.load(CHECK, &short).await.as_deref(),
            Some(&b"short"[..]),
            "{CHECK}: a session saved for a second is gone at once"
        );
        let (revived, late, lives) = (SessionId::generate(), SessionId::generate(), SessionId::generate());
        let taken = SessionId::generate();
        self.save(CHECK, &revived, state("first"), Duration::from_secs(1)).await;
        self.save(CHECK, &late, state("late"), Duration::from_secs(1)).await;
        self.save(CHECK, &lives, state("lives"), HOUR).await;
        self.save(CHECK, &taken, state("taken"), HOUR).await;
        // Replaced, a session lives as long as its replacement says (#1660).
        let renewed = SessionId::generate();
        self.save(CHECK, &renewed, state("brief"), Duration::from_secs(1)).await;
        assert!(
            self.replace(CHECK, &renewed, state("renewed"), HOUR).await,
            "{CHECK}: a session kept was not replaced"
        );
        tokio::time::sleep_until((saved + Duration::from_secs(2)).into()).await;
        assert_eq!(
            self.load(CHECK, &short).await,
            None,
            "{CHECK}: a session saved for a second is there two seconds later"
        );
        assert_eq!(
            self.load(CHECK, &renewed).await.as_deref(),
            Some(&b"renewed"[..]),
            "{CHECK}: a session replaced for an hour is gone two seconds later"
        );
        // The browser comes back with the id of a session that expired: a new one takes its place.
        self.save(CHECK, &revived, state("second"), HOUR).await;
        // The application ends a session that lives, and tries one whose time ran out, which stays for
        // `take_expired`.
        assert!(
            self.take(CHECK, &taken).await,
            "{CHECK}: the application could not take a session that lives"
        );
        assert!(
            !self.take(CHECK, &late).await,
            "{CHECK}: the application took a session whose time ran out"
        );
        // Nor does a request that found it before write it again (#1660).
        assert!(
            !self.replace(CHECK, &late, state("later"), HOUR).await,
            "{CHECK}: a session whose time ran out was replaced"
        );
        assert_eq!(
            self.load(CHECK, &late).await,
            None,
            "{CHECK}: replacing a session whose time ran out brought it back"
        );

        // The store may hold the sessions of others, which it may tell of too.
        let ours = [&at_once, &short, &revived, &late, &taken, &lives, &renewed];
        let mut told: Vec<(SessionId, Forgotten)> = Vec::new();
        let first = self.take_expired(CHECK, 1).await;
        assert!(
            first.len() <= 1,
            "{CHECK}: asked for one forgotten session, the store told of {}",
            first.len()
        );
        told.extend(first);
        for _ in 0..100 {
            let calls = (0..2).map(|_| self.store.take_expired(1000)).collect();
            let mut more = Vec::new();
            for taken in join_all(calls).await {
                more.extend(
                    taken.unwrap_or_else(|error| {
                        panic!("{CHECK}: taking the expired sessions failed: {}", causes(&error))
                    }),
                );
            }
            if more.is_empty() {
                break;
            }
            told.extend(more);
        }
        told.retain(|(id, _)| ours.contains(&id));
        let times = |id: &SessionId| told.iter().filter(|(told, _)| told == id).count();
        assert_eq!(
            times(&short),
            1,
            "{CHECK}: an expired session was told of {} times",
            times(&short)
        );
        assert_eq!(
            times(&revived),
            1,
            "{CHECK}: an expired session whose id was saved again was told of {} times",
            times(&revived)
        );
        assert_eq!(
            times(&late),
            1,
            "{CHECK}: an expired session the application tried to take was told of {} times",
            times(&late)
        );
        assert_eq!(
            times(&taken),
            0,
            "{CHECK}: a session the application took was told of as forgotten"
        );
        assert_eq!(
            times(&lives),
            0,
            "{CHECK}: a session that lives was told of as forgotten"
        );
        assert_eq!(
            times(&renewed),
            0,
            "{CHECK}: a session replaced for an hour was told of as forgotten"
        );
        assert!(times(&at_once) <= 1, "{CHECK}: a session was told of twice");
        assert!(
            told.iter().all(|(_, why)| *why == Forgotten::Expired),
            "{CHECK}: an expired session was told of as evicted"
        );
        assert_eq!(
            self.load(CHECK, &revived).await.as_deref(),
            Some(&b"second"[..]),
            "{CHECK}: telling of an expired session forgot the new one of its id"
        );
        assert_eq!(
            self.load(CHECK, &lives).await.as_deref(),
            Some(&b"lives"[..]),
            "{CHECK}: telling of the expired sessions forgot one that lives"
        );
    }

    async fn take(&self, check: &str, id: &SessionId) -> bool {
        self.store
            .take(id)
            .await
            .unwrap_or_else(|error| panic!("{check}: taking a session failed: {}", causes(&error)))
    }

    async fn find(&self, check: &str, id: &SessionId) -> Option<SessionId> {
        let found = self.store.find(&|other| other == id).await;
        found.unwrap_or_else(|error| panic!("{check}: finding a session failed: {}", causes(&error)))
    }

    async fn take_expired(&self, check: &str, limit: usize) -> Vec<(SessionId, Forgotten)> {
        self.store
            .take_expired(limit)
            .await
            .unwrap_or_else(|error| panic!("{check}: taking the expired sessions failed: {}", causes(&error)))
    }

    /// Whether the store kept `session` in place of the one of `id`.
    async fn replace(&self, check: &str, id: &SessionId, session: Bytes, ttl: Duration) -> bool {
        match self.store.replace(id, session, ttl).await {
            Ok(Replaced::Kept(None)) => true,
            Ok(Replaced::Gone) => false,
            Ok(Replaced::Kept(Some(_))) => {
                panic!("{check}: the store gave back a cookie, as a store in the browser does")
            }
            Err(error) => panic!("{check}: replacing a session failed: {}", causes(&error)),
        }
    }

    async fn save(&self, check: &str, id: &SessionId, session: Bytes, ttl: Duration) {
        match self.store.save(id, session, ttl).await {
            Ok(None) => {}
            Ok(Some(_)) => panic!("{check}: the store gave back a cookie, as a store in the browser does"),
            Err(error) => panic!("{check}: saving a session failed: {}", causes(&error)),
        }
    }

    async fn load(&self, check: &str, id: &SessionId) -> Option<Bytes> {
        match self.store.load(id, None).await {
            Ok(found) => found,
            Err(error) => panic!("{check}: loading a session failed: {}", causes(&error)),
        }
    }
}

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

/// The render `id` of the version `version` of the page `instance`, made now (#218).
fn render(session: &SessionId, instance: u64, version: u32, id: u64) -> RenderKey {
    RenderKey {
        session: session.clone(),
        instance: InstanceId(instance),
        version,
        render: render_id(now_millis(), id),
    }
}

/// The time now, in milliseconds since the Unix epoch.
fn now_millis() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

fn numbered(n: impl Into<u64>) -> Bytes {
    Bytes::from(format!("state {}", n.into()))
}

/// `len` bytes that look random and take every value, zero and invalid UTF-8 included, the same for the same seed.
fn noise(seed: u64, len: usize) -> Bytes {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        bytes.extend_from_slice(&x.to_le_bytes()[..(len - bytes.len()).min(8)]);
    }
    Bytes::from(bytes)
}

/// Runs the futures at once, on the task that awaits it, and gives their outputs in their order.
async fn join_all<'a, T>(futures: Vec<BoxFuture<'a, T>>) -> Vec<T> {
    let mut pending: Vec<Option<BoxFuture<'a, T>>> = futures.into_iter().map(Some).collect();
    let mut outputs: Vec<Option<T>> = pending.iter().map(|_| None).collect();
    poll_fn(|cx| {
        let mut done = true;
        for (slot, output) in pending.iter_mut().zip(outputs.iter_mut()) {
            if let Some(future) = slot {
                match future.as_mut().poll(cx) {
                    Poll::Ready(value) => {
                        *output = Some(value);
                        *slot = None;
                    }
                    Poll::Pending => done = false,
                }
            }
        }
        if done { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    outputs
        .into_iter()
        .map(|output| output.expect("every future finished"))
        .collect()
}

/// Checks how an application takes the session ids its requests bring (#236), with a [`SessionStore`] that keeps the
/// sessions on the server: a visitor who keeps nothing keeps the id the application gave, and the cookie says once the
/// store keeps a record of it; an id the application did not sign is never taken; a session whose time ran out, or that
/// the store forgot otherwise, starts anew under a new id, and the store tells of the old one once and never uses its id
/// again; a login gives a new id. It runs an application of its own on the store, in [`Mode::Development`], with an
/// idle timeout of one second, and waits for it once.
pub struct SessionIdSuite<S> {
    store: S,
}

impl<S: SessionStore + Clone + 'static> SessionIdSuite<S> {
    /// The suite for `store`, which the application under test shares with the suite.
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// Runs every check.
    pub async fn run(&self) {
        const CHECK: &str = "session ids";
        let app = App::builder()
            .mount::<IdsPage>("/session-ids")
            .session::<Visits>()
            .session_store(self.store.clone())
            .session_idle_timeout(Duration::from_secs(1))
            .mode(Mode::Development)
            .build();
        let mut ana = Tester::new(app.clone());
        ana.start::<IdsPage>(()).await;
        let first = ana.session_id().expect("a page gives a session id");
        ana.click("count").await.assert_text("shown", "1");
        assert_eq!(
            ana.session_id().as_ref(),
            Some(&first),
            "{CHECK}: a visitor who keeps nothing got a new id"
        );
        assert_eq!(
            self.load(CHECK, &first).await,
            None,
            "{CHECK}: a session with nothing to keep was kept"
        );
        let unkept = ana.cookie(SESSION_COOKIE).map(str::to_owned);
        ana.click("visit").await;
        assert_eq!(
            ana.session_id().as_ref(),
            Some(&first),
            "{CHECK}: a session kept for the first time got a new id"
        );
        assert_ne!(
            ana.cookie(SESSION_COOKIE).map(str::to_owned),
            unkept,
            "{CHECK}: the cookie did not change once the store kept the session"
        );
        assert!(
            self.load(CHECK, &first).await.is_some(),
            "{CHECK}: a session with something to keep was not kept"
        );

        let mut eve = Tester::new(app.clone());
        eve.set_cookie(SESSION_COOKIE, first.as_str());
        eve.start::<IdsPage>(()).await.assert_text("visits", "0");
        assert_ne!(
            eve.session_id().as_ref(),
            Some(&first),
            "{CHECK}: an id the application did not sign was taken"
        );
        ana.start::<IdsPage>(()).await.assert_text("visits", "1");

        // The session's time runs out.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        ana.start::<IdsPage>(()).await.assert_text("visits", "0");
        let second = ana.session_id().expect("a session id");
        assert_ne!(second, first, "{CHECK}: a session whose time ran out kept its id");
        ana.click("visit").await;
        ana.start::<IdsPage>(()).await.assert_text("visits", "1");
        assert_eq!(
            ana.session_id().as_ref(),
            Some(&second),
            "{CHECK}: a new session changed id"
        );
        assert_eq!(
            self.load(CHECK, &first).await,
            None,
            "{CHECK}: the id of a session whose time ran out was used again"
        );
        let mut told = 0;
        for _ in 0..100 {
            let taken = self
                .store
                .take_expired(1000)
                .await
                .unwrap_or_else(|error| panic!("{CHECK}: taking the expired sessions failed: {}", causes(&error)));
            if taken.is_empty() {
                break;
            }
            told += taken.iter().filter(|(id, _)| *id == first).count();
        }
        assert_eq!(
            told, 1,
            "{CHECK}: the session whose time ran out was told of {told} times"
        );

        // Another server takes the session.
        assert!(
            self.store
                .take(&second)
                .await
                .unwrap_or_else(|error| panic!("{CHECK}: taking a session failed: {}", causes(&error))),
            "{CHECK}: a session that lives was not taken"
        );
        ana.start::<IdsPage>(()).await.assert_text("visits", "0");
        let third = ana.session_id().expect("a session id");
        assert_ne!(third, second, "{CHECK}: a session the store forgot kept its id");

        ana.click("visit").await;
        ana.click("login").await;
        let fourth = ana.session_id().expect("a session id");
        assert_ne!(fourth, third, "{CHECK}: a login kept the id");
        ana.start::<IdsPage>(()).await.assert_text("visits", "1");
        assert_eq!(
            self.load(CHECK, &third).await,
            None,
            "{CHECK}: the session's id before a login is kept"
        );
    }

    async fn load(&self, check: &str, id: &SessionId) -> Option<Bytes> {
        self.store
            .load(id, None)
            .await
            .unwrap_or_else(|error| panic!("{check}: loading a session failed: {}", causes(&error)))
    }
}

#[bails::template("templates/session_ids.html")]
struct IdsView;

/// What the application of [`SessionIdSuite`] keeps in a session.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Visits {
    visits: u32,
}

/// The page of [`SessionIdSuite`]: its state counts its clicks, and its data is the session's visits.
struct IdsPage;

type IdsLoaded = Loaded<u32, u32>;

const SHOWN: Handle = Handle::new();

impl DataPage for IdsPage {
    type Params = ();
    type State = u32;
    type Data = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<u32> {
        Ok(0)
    }

    async fn load(_state: &u32, cx: &PageContext<'_>) -> bails::Result<u32> {
        Ok(cx.session::<Visits>()?.visits)
    }

    fn build(_page: &IdsLoaded) -> Box<dyn Component<IdsLoaded>> {
        Box::new(IdsView {
            visits: Label::new(|page: &IdsLoaded| *page.data()),
            shown: Label::new(|page: &IdsLoaded| **page).handle(SHOWN),
            count: Link::new(|page: &mut IdsLoaded, cx| {
                **page += 1;
                cx.add(&SHOWN);
            }),
            visit: Link::new(|_page: &mut IdsLoaded, cx| {
                cx.session::<Visits>().expect("the session").visits += 1;
            }),
            login: Link::new(|_page: &mut IdsLoaded, cx| cx.renew_session()),
        })
    }
}

/// The checks every [`SpentSet`] passes (#198), through two handles on it, as two servers have: two connections to
/// one Redis, two pools on one database. Its marks: each spent once, also by spends at once on both; its notes:
/// whole, the last one kept, and seen through both; its time to live; and two applications on it, each with a
/// [`SealedStore`], as two servers without sticky sessions, also while one is pinned to the marks before
/// ([`AppBuilder::spent_mark_format`](bails::AppBuilder::spent_mark_format), #398), as in a rolling deploy. Each check works with marks of its own, random ones, so the
/// set may keep others while it runs. A check that fails panics, naming the check and what it found.
///
/// ```
/// # use bails_test::stores::SpentSetSuite;
/// # async fn example<S: bails::SpentSet + Clone + 'static>(one: &S, two: &S) {
/// SpentSetSuite::new(one).other_server(two).run().await;
/// # }
/// ```
#[derive(Debug)]
pub struct SpentSetSuite<'s, S: ?Sized> {
    set: &'s S,
    other: &'s S,
}

impl<'s, S: SpentSet + ?Sized> SpentSetSuite<'s, S> {
    /// The suite for `set`, through it alone, until [`other_server`](Self::other_server) gives another handle.
    pub fn new(set: &'s S) -> Self {
        Self { set, other: set }
    }

    /// Checks the set through `other` too: another handle on the same set, as another server's.
    pub fn other_server(mut self, other: &'s S) -> Self {
        self.other = other;
        self
    }

    /// Runs every check.
    pub async fn run(&self)
    where
        S: Clone + 'static,
    {
        self.marks().await;
        self.notes().await;
        self.servers().await;
        self.expiry().await;
    }

    /// A mark is spent once: the first spend finds it new, every later one, through either handle, spent. Spends at
    /// once of one mark, on both, find it new once; spends at once of many marks find each new.
    pub async fn marks(&self) {
        const CHECK: &str = "marks";
        let mark = new_mark();
        assert!(
            self.spend(CHECK, self.set, &mark).await,
            "{CHECK}: a new mark was found spent"
        );
        assert!(
            !self.spend(CHECK, self.set, &mark).await,
            "{CHECK}: a mark was spent twice"
        );
        assert!(
            !self.spend(CHECK, self.other, &mark).await,
            "{CHECK}: another server spent a mark spent already"
        );
        assert!(
            self.spend(CHECK, self.other, &new_mark()).await,
            "{CHECK}: another mark was found spent"
        );

        let mark = new_mark();
        let spends = (0..16)
            .map(|n| (if n % 2 == 0 { self.set } else { self.other }).spend(&mark, HOUR))
            .collect();
        let firsts = join_all(spends)
            .await
            .into_iter()
            .map(|spent| spent.unwrap_or_else(|error| panic!("{CHECK}: spending a mark failed: {}", causes(&error))))
            .filter(|first| *first)
            .count();
        assert_eq!(
            firsts, 1,
            "{CHECK}: 16 spends at once of one mark found it new {firsts} times"
        );

        let marks: Vec<SpentId> = (0..16).map(|_| new_mark()).collect();
        let spends = marks.iter().map(|mark| self.set.spend(mark, HOUR)).collect();
        for spent in join_all(spends).await {
            assert!(
                spent.unwrap_or_else(|error| panic!("{CHECK}: spending a mark failed: {}", causes(&error))),
                "{CHECK}: a mark spent at once with others was found spent"
            );
        }
    }

    /// A mark has no note until one is noted; then both handles find it whole, of every byte value, from one byte to
    /// [`SPENT_NOTE_LIMIT`], and a later note takes its place. A mark never spent has none, even noted.
    pub async fn notes(&self) {
        const CHECK: &str = "notes";
        let mark = new_mark();
        self.spend(CHECK, self.set, &mark).await;
        assert_eq!(
            self.noted(CHECK, self.other, &mark).await,
            None,
            "{CHECK}: a new mark has a note"
        );
        for (seed, len) in [(1, 1), (2, 100), (3, 2077), (4, SPENT_NOTE_LIMIT)] {
            let note = noise(seed, len);
            self.note(CHECK, self.set, &mark, note.clone()).await;
            assert_eq!(
                self.noted(CHECK, self.other, &mark).await,
                Some(note.clone()),
                "{CHECK}: a note of {len} bytes did not come back whole through the other server"
            );
            assert_eq!(self.noted(CHECK, self.set, &mark).await, Some(note));
        }
        self.note(CHECK, self.other, &mark, Bytes::from_static(b"last")).await;
        assert_eq!(
            self.noted(CHECK, self.set, &mark).await.as_deref(),
            Some(&b"last"[..]),
            "{CHECK}: a later note did not take the place of the one before"
        );
        assert!(
            !self.spend(CHECK, self.other, &mark).await,
            "{CHECK}: a mark with a note was found new"
        );

        let other = new_mark();
        self.spend(CHECK, self.set, &other).await;
        assert_eq!(
            self.noted(CHECK, self.set, &other).await,
            None,
            "{CHECK}: a mark has another's note"
        );

        let never = new_mark();
        assert_eq!(
            self.noted(CHECK, self.set, &never).await,
            None,
            "{CHECK}: a mark never spent has a note"
        );
        self.note(CHECK, self.set, &never, Bytes::from_static(b"lost")).await;
        assert_eq!(
            self.noted(CHECK, self.set, &never).await,
            None,
            "{CHECK}: a note of a mark never spent was kept"
        );
        assert!(
            self.spend(CHECK, self.other, &never).await,
            "{CHECK}: a note made a mark never spent spent"
        );
    }

    /// A mark and its note are kept for their time to live: one spent and noted for two seconds is there a second
    /// later.
    pub async fn expiry(&self) {
        const CHECK: &str = "expiry";
        let ttl = Duration::from_secs(2);
        let mark = new_mark();
        assert!(
            self.set
                .spend(&mark, ttl)
                .await
                .unwrap_or_else(|error| panic!("{CHECK}: spending a mark failed: {}", causes(&error))),
            "{CHECK}: a new mark was found spent"
        );
        self.set
            .note(&mark, Bytes::from_static(b"made"), ttl)
            .await
            .unwrap_or_else(|error| panic!("{CHECK}: noting failed: {}", causes(&error)));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(
            !self.spend(CHECK, self.other, &mark).await,
            "{CHECK}: a mark spent for two seconds was gone after one"
        );
        assert_eq!(
            self.noted(CHECK, self.other, &mark).await.as_deref(),
            Some(&b"made"[..]),
            "{CHECK}: a note kept for two seconds was gone after one"
        );
    }

    /// Two applications on the set, each with a [`SealedStore`] of the same key and the same secret, as two servers
    /// without sticky sessions: a link followed on one and again on the other runs once, and both go to the version
    /// it made; two tabs of one version, whose events each server runs, make two versions of one number, which never
    /// take each other's place, and each tab's double submit, on the other server, goes to its own. A link followed on
    /// a server pinned to the marks before (#398) and again on one that is not, or the other way, runs once.
    pub async fn servers(&self)
    where
        S: Clone + 'static,
    {
        const CHECK: &str = "two servers";
        let runs = Arc::new(AtomicUsize::new(0));
        let key = SealingKey::generate(1);
        let secret: [u8; 32] = std::array::from_fn(|n| n as u8);
        let server = |set: &S, format: u8| {
            App::builder()
                .mount::<SpentPage>("/spent")
                .secret(secret)
                .store(SealedStore::signed(vec![key.clone()]))
                .spent_set(set.clone())
                .spent_mark_format(format)
                .extension(SpentRuns(runs.clone()))
                .extension(Timer::new(|wait| Box::pin(tokio::time::sleep(wait))))
                .mode(Mode::Development)
                .build()
        };
        let (one, two) = (
            server(self.set, SPENT_MARK_FORMAT),
            server(self.other, SPENT_MARK_FORMAT),
        );
        // Without the client, a link's event is a `GET` of its `href`, which another server may answer as it is.
        let mut here = Tester::new(one.clone());
        here.set_javascript(false);
        here.start::<SpentPage>(()).await;
        let cookie = here
            .cookie(one.session_cookie_name())
            .expect("a session cookie")
            .to_owned();
        let mut there = Tester::new(two.clone());
        there
            .set_javascript(false)
            .set_cookie(two.session_cookie_name(), &cookie);

        let link = href(&here, "add");
        here.get(&link).await.assert_text("count", "1");
        let added = here.url().to_owned();
        there.get(&link).await;
        assert_eq!(
            there.url(),
            added,
            "{CHECK}: a link followed again on the other server went elsewhere"
        );
        there.assert_text("count", "1");
        assert_eq!(
            runs.load(Ordering::SeqCst),
            1,
            "{CHECK}: a link followed on two servers ran twice"
        );

        // Two tabs of one version, the second rendered by the other server.
        here.start::<SpentPage>(()).await;
        let page = here.url().to_owned();
        let add = href(&here, "add");
        there.get(&page).await;
        let ten = href(&there, "ten");
        here.get(&add).await.assert_text("count", "1");
        let added = here.url().to_owned();
        there.get(&ten).await.assert_text("count", "10");
        let tenned = there.url().to_owned();
        let session = here.session_id().expect("a session id");
        let opener = SealedStore::signed(vec![key.clone()]);
        let mut versions = Vec::new();
        for url in [&added, &tenned] {
            let token = url
                .split("s=")
                .nth(1)
                .and_then(|rest| rest.split('&').next())
                .expect("a state token");
            let stored = opener
                .load(&session, &StateToken::new(token))
                .await
                .unwrap_or_else(|error| panic!("{CHECK}: opening a version failed: {}", causes(&error)))
                .unwrap_or_else(|| panic!("{CHECK}: a version is gone"));
            versions.push(stored.key.version);
        }
        assert_eq!(
            versions,
            [1, 1],
            "{CHECK}: the servers did not each number their version 1"
        );
        for tester in [&mut here, &mut there] {
            tester.get(&added).await.assert_text("count", "1");
            tester.get(&tenned).await.assert_text("count", "10");
        }
        here.get(&ten).await;
        assert_eq!(
            here.url(),
            tenned,
            "{CHECK}: a tab's double submit went to the other tab's version"
        );
        there.get(&add).await;
        assert_eq!(
            there.url(),
            added,
            "{CHECK}: a tab's double submit went to the other tab's version"
        );
        assert_eq!(
            runs.load(Ordering::SeqCst),
            3,
            "{CHECK}: a double submit on the other server ran again"
        );

        // A rolling deploy that brings the marks of format 2 (#398): a server pinned to format 1 and one that is not.
        let mut pinned = Tester::new(server(self.set, 1));
        pinned
            .set_javascript(false)
            .set_cookie(two.session_cookie_name(), &cookie);
        for pinned_first in [true, false] {
            let (first, again) = if pinned_first {
                (&mut pinned, &mut there)
            } else {
                (&mut there, &mut pinned)
            };
            first.start::<SpentPage>(()).await;
            let link = href(first, "add");
            first.get(&link).await.assert_text("count", "1");
            let added = first.url().to_owned();
            again.get(&link).await;
            assert_eq!(
                again.url(),
                added,
                "{CHECK}: a link followed again on a server pinned to the marks before, or one that is not, went \
                 elsewhere"
            );
        }
        assert_eq!(
            runs.load(Ordering::SeqCst),
            5,
            "{CHECK}: a link followed on a server pinned to the marks before and on one that is not ran twice"
        );
    }

    async fn spend(&self, check: &str, set: &S, mark: &SpentId) -> bool {
        set.spend(mark, HOUR)
            .await
            .unwrap_or_else(|error| panic!("{check}: spending a mark failed: {}", causes(&error)))
    }

    async fn note(&self, check: &str, set: &S, mark: &SpentId, note: Bytes) {
        set.note(mark, note, HOUR)
            .await
            .unwrap_or_else(|error| panic!("{check}: noting failed: {}", causes(&error)));
    }

    async fn noted(&self, check: &str, set: &S, mark: &SpentId) -> Option<Bytes> {
        set.noted(mark)
            .await
            .unwrap_or_else(|error| panic!("{check}: reading a note failed: {}", causes(&error)))
    }
}

/// The panic of a check whose render a store took as [clashed](Spend::Clashed) where no other render holds its id.
fn clashed(check: &str) -> ! {
    panic!("{check}: a render whose id no render of another version holds clashed with renders of other versions")
}

/// An error and its causes, each after a colon, as the application logs them: a store's failure says what the
/// database answered, such as SQLite's «database is locked» (#254), and not only what the store was doing.
pub fn causes(error: &bails::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// The `href` of the link at `path` of the tester's page: the `GET` that sends its click without the client.
fn href(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .and_then(|link| link.attribute("href").map(str::to_owned))
        .unwrap_or_else(|| panic!("the page shows no link at `{path}`"))
}

/// A new, random mark.
fn new_mark() -> SpentId {
    SpentId::new(SessionId::generate().as_str()).expect("a session id is 32 hexadecimal digits")
}

#[bails::template("templates/spent_set.html")]
struct SpentView;

/// How many times the handlers of [`SpentSetSuite`]'s page ran, over both servers.
#[derive(Clone)]
struct SpentRuns(Arc<AtomicUsize>);

fn spent_ran(cx: &EventContext<'_>) {
    if let Some(runs) = cx.extension::<SpentRuns>() {
        runs.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The page of [`SpentSetSuite`]: its state is a count, which its links add 1 and 10 to.
struct SpentPage;

impl Page for SpentPage {
    type Params = ();
    type State = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<u32> {
        Ok(0)
    }

    fn build(_state: &u32) -> Box<dyn Component<u32>> {
        Box::new(SpentView {
            count: Label::new(|count: &u32| *count),
            add: Link::new(|count: &mut u32, cx| {
                spent_ran(cx);
                *count += 1;
            }),
            ten: Link::new(|count: &mut u32, cx| {
                spent_ran(cx);
                *count += 10;
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use bails::state::MemoryStore;

    use super::*;

    /// A [`MemoryStore`] with one fault, to show that the suite finds it.
    #[derive(Default)]
    struct Faulty {
        inner: MemoryStore,
        ignores_ttl: bool,
        ignores_session: bool,
        truncates_at: Option<usize>,
    }

    impl StateStore for Faulty {
        fn save<'a>(
            &'a self,
            key: &'a StateKey,
            mut state: Bytes,
            ttl: Duration,
        ) -> BoxFuture<'a, bails::Result<StateToken>> {
            let ttl = if self.ignores_ttl { HOUR } else { ttl };
            if let Some(limit) = self.truncates_at {
                state.truncate(limit);
            }
            Box::pin(async move {
                if self.ignores_session {
                    let shared = StateKey {
                        session: SessionId::new("shared"),
                        ..key.clone()
                    };
                    self.inner.save(&shared, state, ttl).await
                } else {
                    self.inner.save(key, state, ttl).await
                }
            })
        }

        fn load<'a>(
            &'a self,
            session: &'a SessionId,
            token: &'a StateToken,
        ) -> BoxFuture<'a, bails::Result<Option<StoredState>>> {
            if self.ignores_session {
                Box::pin(async move {
                    let stored = self.inner.load(&SessionId::new("shared"), token).await?;
                    Ok(stored.map(|stored| StoredState {
                        key: StateKey {
                            session: session.clone(),
                            ..stored.key
                        },
                        ..stored
                    }))
                })
            } else {
                self.inner.load(session, token)
            }
        }
    }

    /// A [`MemoryStore`] that says it spends renders, but finds each one unspent.
    #[derive(Default)]
    struct Forgetful {
        inner: MemoryStore,
        spends: std::sync::atomic::AtomicU64,
    }

    impl StateStore for Forgetful {
        fn save<'a>(
            &'a self,
            key: &'a StateKey,
            state: Bytes,
            ttl: Duration,
        ) -> BoxFuture<'a, bails::Result<StateToken>> {
            self.inner.save(key, state, ttl)
        }

        fn load<'a>(
            &'a self,
            session: &'a SessionId,
            token: &'a StateToken,
        ) -> BoxFuture<'a, bails::Result<Option<StoredState>>> {
            self.inner.load(session, token)
        }

        fn spends_renders(&self) -> bool {
            true
        }

        fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, bails::Result<Spend>> {
            let spends = self.spends.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let fresh = RenderKey {
                render: render.render ^ spends,
                ..render.clone()
            };
            Box::pin(async move { self.inner.spend(&fresh, ttl).await })
        }
    }

    #[tokio::test]
    #[should_panic(expected = "renders: a render was spent twice")]
    async fn a_store_that_spends_a_render_twice_fails() {
        StoreSuite::new(&Forgetful::default()).renders().await;
    }

    /// A [`MemoryStore`] that matches a spent render by its id alone, as Bails did before #390.
    #[derive(Default)]
    struct ById {
        inner: MemoryStore,
        first: std::sync::Mutex<std::collections::HashMap<(SessionId, InstanceId, u64), u32>>,
    }

    impl ById {
        /// `render`, as of the version of the first render of its id.
        fn first_of(&self, render: &RenderKey) -> RenderKey {
            let mut first = self.first.lock().unwrap();
            let version = *first
                .entry((render.session.clone(), render.instance, render.render))
                .or_insert(render.version);
            RenderKey {
                version,
                ..render.clone()
            }
        }
    }

    impl StateStore for ById {
        fn save<'a>(
            &'a self,
            key: &'a StateKey,
            state: Bytes,
            ttl: Duration,
        ) -> BoxFuture<'a, bails::Result<StateToken>> {
            self.inner.save(key, state, ttl)
        }

        fn load<'a>(
            &'a self,
            session: &'a SessionId,
            token: &'a StateToken,
        ) -> BoxFuture<'a, bails::Result<Option<StoredState>>> {
            self.inner.load(session, token)
        }

        fn spends_renders(&self) -> bool {
            true
        }

        fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, bails::Result<Spend>> {
            let first = self.first_of(render);
            Box::pin(async move { self.inner.spend(&first, ttl).await })
        }
    }

    #[tokio::test]
    #[should_panic(
        expected = "renders: a render was found spent with what the render of another version that shares its id made"
    )]
    async fn a_store_that_matches_spent_renders_by_their_id_alone_fails() {
        StoreSuite::new(&ById::default()).renders().await;
    }

    /// A [`MemoryStore`] that spends anew, as another render, a render it refuses as forgotten.
    #[derive(Default)]
    struct Amnesic(MemoryStore);

    impl StateStore for Amnesic {
        fn save<'a>(
            &'a self,
            key: &'a StateKey,
            state: Bytes,
            ttl: Duration,
        ) -> BoxFuture<'a, bails::Result<StateToken>> {
            self.0.save(key, state, ttl)
        }

        fn load<'a>(
            &'a self,
            session: &'a SessionId,
            token: &'a StateToken,
        ) -> BoxFuture<'a, bails::Result<Option<StoredState>>> {
            self.0.load(session, token)
        }

        fn spends_renders(&self) -> bool {
            true
        }

        fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, bails::Result<Spend>> {
            Box::pin(async move {
                match self.0.spend(render, ttl).await {
                    Err(error) if error.kind() == ErrorKind::Expired => {
                        let anew = RenderKey {
                            render: render_id(now_millis() + 60_000, render.render),
                            ..render.clone()
                        };
                        self.0.spend(&anew, ttl).await
                    }
                    spent => spent,
                }
            })
        }
    }

    #[tokio::test]
    #[should_panic(expected = "forgotten renders: a render forgotten for the number spent since was spent anew")]
    async fn a_store_that_spends_a_forgotten_render_anew_fails() {
        StoreSuite::new(&Amnesic::default()).forgotten_renders().await;
    }

    #[tokio::test]
    #[should_panic(expected = "kept versions: a version there was not kept")]
    async fn a_store_that_says_it_keeps_versions_and_keeps_none_fails() {
        StoreSuite::new(&Amnesic::default())
            .keeps_versions()
            .kept_versions()
            .await;
    }

    #[tokio::test]
    #[should_panic(expected = "expiry: a state saved with no time to live was found")]
    async fn a_store_that_ignores_the_time_to_live_fails() {
        let store = Faulty {
            ignores_ttl: true,
            ..Faulty::default()
        };

        StoreSuite::new(&store).expiry().await;
    }

    #[tokio::test]
    #[should_panic(
        expected = "sessions and keys: two sessions' states of the same page and version are not kept apart"
    )]
    async fn a_store_that_mixes_up_sessions_fails() {
        let store = Faulty {
            ignores_session: true,
            ..Faulty::default()
        };

        StoreSuite::new(&store).sessions_and_keys().await;
    }

    /// A session store on the server whose `replace` only saves.
    struct Resurrecting(bails::MemorySessionStore);

    impl SessionStore for Resurrecting {
        fn save<'a>(
            &'a self,
            id: &'a SessionId,
            session: Bytes,
            ttl: Duration,
        ) -> BoxFuture<'a, bails::Result<Option<String>>> {
            self.0.save(id, session, ttl)
        }

        fn replace<'a>(
            &'a self,
            id: &'a SessionId,
            session: Bytes,
            ttl: Duration,
        ) -> BoxFuture<'a, bails::Result<Replaced>> {
            Box::pin(async move { self.0.save(id, session, ttl).await.map(Replaced::Kept) })
        }

        fn load<'a>(
            &'a self,
            id: &'a SessionId,
            carried: Option<&'a str>,
        ) -> BoxFuture<'a, bails::Result<Option<Bytes>>> {
            self.0.load(id, carried)
        }

        fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, bails::Result<()>> {
            self.0.remove(id)
        }

        fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, bails::Result<bool>> {
            self.0.take(id)
        }
    }

    #[tokio::test]
    #[should_panic(expected = "replacing a session: a session the store never saw was replaced")]
    async fn a_session_store_that_brings_back_what_was_closed_fails() {
        let store = Resurrecting(bails::MemorySessionStore::new());

        SessionStoreSuite::new(&store).replacing().await;
    }

    #[tokio::test]
    #[should_panic(expected = "round trips: a state of 1048576 bytes came back changed, with 65535 bytes")]
    async fn a_store_that_cuts_large_states_fails() {
        let store = Faulty {
            truncates_at: Some(65_535),
            ..Faulty::default()
        };

        StoreSuite::new(&store).round_trips().await;
    }

    #[tokio::test]
    #[should_panic(expected = "versions: the oldest version is kept beyond the limit of 3")]
    async fn a_store_that_keeps_more_versions_than_it_says_fails() {
        StoreSuite::new(&MemoryStore::new())
            .versions_per_page(3)
            .versions()
            .await;
    }

    #[tokio::test]
    #[should_panic(expected = "ended sessions: a state outlived its session")]
    async fn a_store_on_the_server_that_forgets_no_session_fails() {
        // It keeps the trait's `remove_session`, which forgets nothing.
        StoreSuite::new(&Faulty::default()).ended_sessions().await;
    }

    #[test]
    fn noise_is_repeatable_and_takes_every_byte_value() {
        let bytes = noise(1, 64 * 1024);

        assert_eq!(bytes.len(), 64 * 1024);
        assert_eq!(bytes, noise(1, 64 * 1024));
        assert_ne!(bytes, noise(2, 64 * 1024));
        assert_eq!(noise(3, 5).len(), 5);
        for value in 0..=u8::MAX {
            assert!(bytes.contains(&value), "{value}");
        }
    }

    /// A [`SpentSet`] in memory, which its clones share, with one fault, to show that the suite finds it.
    #[derive(Clone, Default)]
    struct Marks {
        kept: Arc<std::sync::Mutex<std::collections::HashMap<SpentId, Option<Bytes>>>>,
        /// Finds every mark new.
        forgets: bool,
        /// Keeps no note.
        loses_notes: bool,
        /// Keeps a note for a mark never spent.
        notes_anything: bool,
        /// Forgets a mark at once.
        ignores_ttl: bool,
    }

    impl SpentSet for Marks {
        fn spend<'a>(&'a self, id: &'a SpentId, ttl: Duration) -> BoxFuture<'a, bails::Result<bool>> {
            let mut kept = self.kept.lock().unwrap();
            let first = self.forgets || !kept.contains_key(id);
            if !self.ignores_ttl || ttl >= HOUR {
                kept.entry(id.clone()).or_insert(None);
            }
            Box::pin(std::future::ready(Ok(first)))
        }

        fn note<'a>(&'a self, id: &'a SpentId, note: Bytes, _ttl: Duration) -> BoxFuture<'a, bails::Result<()>> {
            let mut kept = self.kept.lock().unwrap();
            if self.notes_anything {
                kept.insert(id.clone(), Some(note));
            } else if let Some(kept) = kept.get_mut(id).filter(|_| !self.loses_notes) {
                *kept = Some(note);
            }
            Box::pin(std::future::ready(Ok(())))
        }

        fn noted<'a>(&'a self, id: &'a SpentId) -> BoxFuture<'a, bails::Result<Option<Bytes>>> {
            let note = self.kept.lock().unwrap().get(id).cloned().flatten();
            Box::pin(std::future::ready(Ok(note)))
        }
    }

    #[tokio::test]
    async fn a_set_in_memory_that_its_clones_share_passes() {
        let set = Marks::default();
        SpentSetSuite::new(&set).other_server(&set.clone()).run().await;
    }

    #[tokio::test]
    #[should_panic(expected = "marks: a mark was spent twice")]
    async fn a_set_that_spends_a_mark_twice_fails() {
        let set = Marks {
            forgets: true,
            ..Marks::default()
        };
        SpentSetSuite::new(&set).marks().await;
    }

    #[tokio::test]
    #[should_panic(expected = "marks: another server spent a mark spent already")]
    async fn a_set_that_the_servers_do_not_share_fails() {
        SpentSetSuite::new(&Marks::default())
            .other_server(&Marks::default())
            .marks()
            .await;
    }

    #[tokio::test]
    #[should_panic(expected = "two servers: a link followed again on the other server went elsewhere")]
    async fn servers_that_do_not_share_their_set_run_a_double_submit_twice() {
        SpentSetSuite::new(&Marks::default())
            .other_server(&Marks::default())
            .servers()
            .await;
    }

    #[tokio::test]
    #[should_panic(expected = "notes: a note of 1 bytes did not come back whole")]
    async fn a_set_that_loses_its_notes_fails() {
        let set = Marks {
            loses_notes: true,
            ..Marks::default()
        };
        SpentSetSuite::new(&set).notes().await;
    }

    #[tokio::test]
    #[should_panic(expected = "notes: a note of a mark never spent was kept")]
    async fn a_set_that_notes_a_mark_never_spent_fails() {
        let set = Marks {
            notes_anything: true,
            ..Marks::default()
        };
        SpentSetSuite::new(&set).notes().await;
    }

    #[tokio::test]
    #[should_panic(expected = "expiry: a mark spent for two seconds was gone after one")]
    async fn a_set_that_ignores_the_time_to_live_fails() {
        let set = Marks {
            ignores_ttl: true,
            ..Marks::default()
        };
        SpentSetSuite::new(&set).expiry().await;
    }
}
