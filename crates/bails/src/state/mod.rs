//! Page state as data, and where it is kept between requests (#5).
//!
//! Only a page's state is stored, never its components: a plain `serde` struct ([`Page::State`](crate::Page::State)),
//! encoded with [`encode`] and kept by a [`StateStore`] under a [`StateKey`]. Each handled event makes a new version
//! of the state, and the last versions are kept, so the browser's back button works.
//!
//! A page finds its state again through a [`StateToken`], which it carries in its URL (`?s=`), its forms and its Ajax
//! requests. The token is opaque to everyone but the store: a store on the server makes it from the key
//! (`<instance>.<version>`), while a store that keeps the state in the page itself makes it from the state, signed and
//! optionally encrypted. So both kinds of store fit the same trait.
//!
//! Two stores come with Bails: [`MemoryStore`], bounded and least recently used out first, and [`SealedStore`], which
//! keeps the state in the page and needs no storage on the server at all. Two more come in crates of their own, so the
//! core needs no database driver (#15): `bails-sqlx`, in a SQL database, and `bails-redis`, in Redis. A
//! [`CachedStore`] in front of either keeps what the server saved and loaded in its memory for a while, so the next
//! request it answers finds it without a round trip. A [`BackedStore`] keeps the pages in memory and writes them to a
//! [`Backing`] for good (#568): on disk with [`FileBacking`], in the request or behind a [`Queued`] write-behind.
//!
//! Each render of a version has an id, and the first event of a render spends it (#176): a store on the server does it
//! in one atomic step with [`StateStore::spend`], which also gives the number of the version the event makes, higher
//! than every version of the page instance before it, so a version never replaces another. See [`RenderKey`]. A store
//! that keeps the state in the page spends nothing: the application keeps the spent renders in its memory, or, for
//! several servers without sticky sessions, in a [`SpentSet`] they share (#198).
//!
//! An event whose handler leaves the version's state as it was and tells nothing, on a page that shows no message, need
//! make no new one (#218): the store [keeps](StateStore::keep) the version it rendered, as the newest of its page and
//! for a time to live from then on, and the render's later events find that version. A render's id carries when it was
//! made ([`RenderKey::minted`]), so a render older than what the application and its store remember is refused as
//! expired, never run twice, however long its version is kept.
//!
//! The pages of a session that ended on its own, whose time ran out, may be set aside for the next login of the user
//! it was the session of, with [`AppBuilder::resumable_pages`](crate::AppBuilder::resumable_pages) (#578): a login
//! [claims](StateStore::claim) its new session for its user, which moves to it what that user's sessions
//! [set aside](StateStore::set_aside) as they ended, so the user goes on where they were. [`MemoryStore`] sets them
//! aside in memory, and a [`BackedStore`] in its backing, on disk, in SQL or in Redis.
//!
//! Each version Bails stores starts with the number of its format, [`PAGE_STATE_FORMAT`] (#233), so servers of two
//! versions of Bails share a store in a rolling deploy: see [rolling deploys](crate::session#rolling-deploys). The
//! spent renders are kept in the stores' own structures, columns in SQL and sorted sets in Redis, with nothing encoded
//! in them, and need no format: a change to them is one of the tables or the keys, which the changelog says.

mod backed;
mod cached;
mod encrypted;
mod file;
mod memory;
mod on_disk;
mod queued;
mod sealed;
mod session_file;
mod spent;
mod version_files;

use std::fmt;
use std::time::Duration;

use bytes::Bytes;
use http::HeaderMap;
use http::header::COOKIE;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use backed::{BackedStore, BackedVersion, Backing, BackingLimits, Found, Record, Spending, SpentRender};
pub use cached::CachedStore;
pub use encrypted::EncryptedBacking;
pub use file::{FileBacking, FileLimits};
pub use memory::{MemoryStore, MemoryStoreLimits};
pub use queued::Queued;
pub(crate) use sealed::check_keys;
pub use sealed::{SealedStore, SealingKey};
pub use session_file::SessionFileBacking;
pub use spent::{SPENT_MARK_FORMAT, SPENT_NOTE_LIMIT, SpentId, SpentSet};

use crate::{BoxFuture, Error, ErrorKind, Result};

/// The name of the session id's cookie in [`Mode::Development`](crate::Mode::Development).
pub const SESSION_COOKIE: &str = "bails-session";

/// The name of the session id's cookie in [`Mode::Production`](crate::Mode::Production) (#236): with the `__Host-`
/// prefix, which a browser takes only from the host itself, `Secure`, with `Path=/` and without a `Domain`, so another
/// site under the same domain cannot set it. A cookie of the bare name is ignored there. Under a
/// [base path](crate::AppBuilder::base_path), the name ends with it (#199): see
/// [`App::session_cookie_name`](crate::App::session_cookie_name).
pub const HOST_SESSION_COOKIE: &str = "__Host-bails-session";

/// The session a page belongs to: a random id, kept in the session id's cookie (`Secure`, `HttpOnly`,
/// `SameSite=Lax`), signed with the application's secret (#236): see [the sessions](crate::session).
///
/// Its `Debug` output hides the id, so it does not end up in logs.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
    /// A new, random session id: 128 bits from the operating system, as 32 hexadecimal digits.
    pub fn generate() -> Self {
        Self(hex(&random_bytes::<16>()))
    }

    /// A session id, as a store keeps it.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id, as a store keeps it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionId(..)")
    }
}

/// One instance of a page within a session: each fresh visit to a page's URL makes a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub u64);

impl InstanceId {
    /// A new, random instance id.
    pub fn generate() -> Self {
        Self(u64::from_le_bytes(random_bytes::<8>()))
    }
}

/// The browser tab an event came from (#576), with [`AppBuilder::state_per_tab`](crate::AppBuilder::state_per_tab):
/// the random id the client keeps in the tab's `sessionStorage` (#180), which it sends with each event.
///
/// It names no secret, and a client may send any: a store counts a session's pages by tab, within the session's
/// limits, and never finds a page by it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(String);

impl TabId {
    /// The most characters of a tab's id.
    pub const MAX_LEN: usize = 64;

    /// The tab of id `id`: 1 to [`MAX_LEN`](Self::MAX_LEN) characters of URL-safe base64, as the client makes them;
    /// `None` for anything else.
    pub fn parse(id: &str) -> Option<Self> {
        let valid = (1..=Self::MAX_LEN).contains(&id.len())
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        valid.then(|| Self(id.to_owned()))
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a version of a page's state is kept: the session, the page instance and the version.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StateKey {
    /// The session the page belongs to.
    pub session: SessionId,
    /// The page instance.
    pub instance: InstanceId,
    /// The version: each handled event makes a new one.
    pub version: u32,
    /// The browser tab whose event made the version (#576), with
    /// [`AppBuilder::state_per_tab`](crate::AppBuilder::state_per_tab): a store with limits per tab counts the page
    /// in it from then on. `None` leaves the page in the tab it is counted in, or in none for a new page; a loaded
    /// version's key has none.
    pub tab: Option<TabId>,
}

/// What a page carries to find its state again: in its URL (`?s=`), its forms and its Ajax requests. Opaque to all but
/// the [`StateStore`] that made it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StateToken(String);

impl StateToken {
    /// A token, as a store makes it or a request brings it.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The token as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StateToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A version of a page's state, as a [`StateStore`] gives it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredState {
    /// Where it was kept.
    pub key: StateKey,
    /// The encoded state.
    pub state: Bytes,
}

/// One render of a version of a page (#176): the first event that comes from it spends it, with
/// [`StateStore::spend`].
///
/// Each time a version renders, whole or in an Ajax answer, the render gets an id of its own, which the page's forms,
/// links and Ajax requests bring back with the version's token, signed for the session. An event of a render spent
/// already runs no handler: a double click, or a second tab showing the same render, is answered with the version the
/// first event made.
///
/// The id tells when the render was made (#218): its top [`RENDER_MINT_BITS`] bits are the time, in milliseconds since
/// the Unix epoch, and its low [`RENDER_RANDOM_BITS`] bits are random; see [`render_id`]. A store that remembers a page's
/// spent renders up to a number of them refuses, as expired, a render it does not remember that was made no later than
/// the newest one it forgot: so the render of an event whose version is still kept, as by an event that changed
/// nothing, does not run again once the store forgot it. The servers' clocks are compared, so they are kept in step,
/// as with NTP: a server whose clock lags by more than the span of a page's last remembered renders has its renders of
/// that page refused, and the page reloads; none runs twice.
///
/// A server never gives two of its renders made in the same millisecond the same id: it draws the random bits again
/// when they are those of another (#388). Renders of one page that two servers make in the same millisecond share an
/// id with a chance of 1 in 2²⁰ for each pair, so a store matches a spent render by its version and its id (#390). The
/// id needs no more randomness: the signature that binds it to its session and its version keeps anyone from making
/// one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenderKey {
    /// The session the page belongs to.
    pub session: SessionId,
    /// The page instance.
    pub instance: InstanceId,
    /// The version that rendered.
    pub version: u32,
    /// The render's id: when it was made, then random bits; see [`render_id`].
    pub render: u64,
}

impl RenderKey {
    /// When the render was made (#218), in milliseconds since the Unix epoch: the top [`RENDER_MINT_BITS`] bits of its
    /// id.
    pub fn minted(&self) -> u64 {
        self.render >> RENDER_RANDOM_BITS
    }

    /// The render's id in slot `n` of a store that keeps one spent render for each id (#390): the id itself, or its
    /// time with `mix(id ^ mix((version << 32) | n))` for the random bits; fixed, so every server finds the same slots.
    pub fn slot(&self, n: u32) -> u64 {
        if n == 0 {
            return self.render;
        }
        let salt = mix((u64::from(self.version) << 32) | u64::from(n));
        render_id(self.minted(), mix(self.render ^ salt))
    }

    /// The render that a submit of a form sent twice spends, of the `version` this one's event made (#1043): fixed, so
    /// each later submit of one render finds the one before it.
    pub(crate) fn next(&self, version: u32) -> Self {
        Self {
            version,
            render: render_id(self.minted(), mix(!self.render)),
            ..self.clone()
        }
    }
}

/// How many [slots](RenderKey::slot) a store that keeps one spent render for each id tries for a render (#390).
pub const RENDER_SLOTS: u32 = 4;

/// The finalizer of SplitMix64, which [`RenderKey::slot`] mixes the bits of a render's slots with.
const fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// How many bits of a render's id tell when it was made (#218), in milliseconds since the Unix epoch: enough until
/// the year 2527.
pub const RENDER_MINT_BITS: u32 = 44;

/// How many low bits of a render's id are random (#218), never the same in two renders a server makes in one
/// millisecond (#388).
pub const RENDER_RANDOM_BITS: u32 = 64 - RENDER_MINT_BITS;

/// The id of a render made at `minted`, in milliseconds since the Unix epoch, with the low [`RENDER_RANDOM_BITS`] bits
/// of `random` (#218); a time past the bits it has keeps its low ones.
pub const fn render_id(minted: u64, random: u64) -> u64 {
    (minted << RENDER_RANDOM_BITS) | (random & ((1 << RENDER_RANDOM_BITS) - 1))
}

/// A new render's id: made now, with random bits from the operating system (#218), drawn again when they are those of
/// another render this server made in the same millisecond, so that no two of its renders share an id (#388).
pub fn new_render_id() -> u64 {
    MINTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .mint(now_millis, || u64::from_ne_bytes(random_bytes()))
}

/// The ids of the renders this server made in the last millisecond it made one (#388).
static MINTED: std::sync::Mutex<Minted> = std::sync::Mutex::new(Minted::new());

/// How many renders a server makes in one millisecond at most (#388), four million a second: past them, the next one
/// waits for the next millisecond.
const MINTED_PER_MILLI: usize = 1 << 12;

/// The ids of the renders made in one millisecond (#388), which no other render made in it takes.
struct Minted {
    millis: u64,
    ids: Vec<u64>,
}

impl Minted {
    const fn new() -> Self {
        Self {
            millis: 0,
            ids: Vec::new(),
        }
    }

    /// A render's id, made at the time `now` reads, with the low bits of `random`, drawn again while they are those of
    /// another render made in the same millisecond.
    fn mint(&mut self, now: impl Fn() -> u64, mut random: impl FnMut() -> u64) -> u64 {
        let mut millis = now();
        if self.ids.len() >= MINTED_PER_MILLI {
            while millis == self.millis {
                std::thread::yield_now();
                millis = now();
            }
        }
        if millis != self.millis {
            self.millis = millis;
            self.ids.clear();
        }
        loop {
            let id = render_id(millis, random());
            if !self.ids.contains(&id) {
                self.ids.push(id);
                return id;
            }
        }
    }
}

pub(crate) use crate::clock::now_millis;

/// What [`StateStore::spend`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spend {
    /// The render's first event: its handler runs, and the version it makes is saved as `version`, a number no other
    /// version of the instance has had.
    First {
        /// The number of the version the event makes.
        version: u32,
    },
    /// An earlier event spent the render: its handler does not run again. The earlier one makes the version `version`,
    /// which `token` finds once it is saved; or, once the store [kept](StateStore::keep) the version it rendered, as
    /// the event changed nothing (#218), `version` is that one, which `token` finds.
    Spent {
        /// The number of the version the earlier event makes, or kept.
        version: u32,
        /// The token of that version.
        token: StateToken,
    },
    /// Every [slot](RenderKey::slot) of the render's id holds a render of another version (#390): nothing was spent.
    Clashed,
}

/// Keeps the versions of pages' states between requests.
///
/// Bails' stores: in memory and in the page itself (#5), in a SQL database (the crate `bails-sqlx`) and in Redis
/// (`bails-redis`, #15), and a [`CachedStore`] in front of another. Each passes the suite in `bails_test::stores`.
pub trait StateStore: Send + Sync {
    /// Keeps `state` under `key` for at least `ttl`, and gives back the token that finds it again.
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>>;

    /// The state that `token` points at, within `session`.
    ///
    /// `None` when it is gone (expired or evicted) or belongs to another session: the page then shows as expired. A
    /// token that was tampered with is an error of kind [`Forbidden`](crate::ErrorKind::Forbidden).
    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>>;

    /// The page instance that `token` names within `session`, whether its version is kept or gone, read from the token
    /// alone (#1126): a link of an expired page is checked for it before the page
    /// [starts again](crate::AppBuilder::run_expired_events_of).
    ///
    /// By default `None`, for a token that does not tell: such a link expires.
    fn instance_of(&self, session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        let _ = (session, token);
        None
    }

    /// Forgets every state of `session`, which has ended: at logout, or when a login gave it a new id (#28).
    ///
    /// By default it forgets nothing, and the states expire with their `ttl`: a store that keeps them in the page
    /// cannot reach them, and finds none of them for the session's new id. A store on the server removes them, so
    /// the ended session's cookie, if someone kept it, finds them no more.
    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        let _ = session;
        Box::pin(std::future::ready(Ok(())))
    }

    /// Lets go of the version `key`, whose page an Ajax event's answer moved on to the version it saved, in the address
    /// bar too (#591): the back button no longer reaches it.
    ///
    /// By default it keeps it until its limits or its `ttl` let it go. A [`BackedStore`] removes it from its backing.
    fn replaced<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        let _ = key;
        Box::pin(std::future::ready(Ok(())))
    }

    /// Whether the store spends the renders of its pages itself, with [`spend`](Self::spend) (#176).
    ///
    /// By default it does not, and the application keeps the spent renders, and the numbers of the versions, in its own
    /// memory: right on one server, and on several only while each page's requests reach the same one. A store on the
    /// server that several servers share spends them itself, as Bails' memory, SQL and Redis stores do. A store that
    /// keeps the state in the page, as [`SealedStore`] does, keeps nothing on the server to spend them in: the servers
    /// then share a [`SpentSet`] (#198).
    fn spends_renders(&self) -> bool {
        false
    }

    /// Spends `render` and takes the number of the version its event makes, in one atomic step (#176), for a store that
    /// [`spends_renders`](Self::spends_renders); the application calls it once for each event, before its handler runs.
    ///
    /// Two renders of different versions that share an id are two renders, each spent once (#390).
    ///
    /// The first call for a render is [`Spend::First`], with a number higher than that of every version of the instance
    /// the store keeps, the rendered one's included, and than every number it gave the instance that it still
    /// remembers: so a version never replaces another, even when an event acts on an older version, after the back
    /// button or in another tab. Every later call for the same render, also one at the same time on another server, is
    /// [`Spend::Spent`], with the same number and the token of that version; once the store [kept](Self::keep) the
    /// version the render rendered, with that version's number and token. The store remembers a spent render for at
    /// least `ttl`, the time a version is kept; it may forget it sooner when the page has had many renders spent since,
    /// or is gone. A store that forgets a page's spent renders for their number, past the last so many, remembers when
    /// the newest of those it forgot was made ([`RenderKey::minted`], #218), as long as it keeps the page: a render it
    /// does not remember made no later than that is refused with an error of kind [`Expired`](ErrorKind::Expired),
    /// which spends nothing. A store that forgets them only once their time ran out need not: the application refuses
    /// a render made longer than the time to live ago itself.
    ///
    /// By default an error: a store that does not spend renders is never asked to.
    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        let _ = (render, ttl);
        Box::pin(std::future::ready(Err(Error::new(
            ErrorKind::Internal,
            "this state store does not spend renders",
        ))))
    }

    /// Keeps the version that `render` rendered, which `token` finds, for the render's first event, whose handler left
    /// it as it was (#218): the application then saves no new version, and answers with `token` and a render of its own.
    ///
    /// The version is kept as if it had just been saved: for at least `ttl` from now, and as the newest of its page and
    /// of its session, for the limits of the versions of a page and of the pages of a session; so a page whose timer
    /// ticks on a state that does not change never sees it expire. A store that [spends renders](Self::spends_renders)
    /// also notes, once it kept the version, that the render's event kept it, so the render's later spends are
    /// [`Spend::Spent`] with this version's number and token; the number its first spend took is never given again.
    /// Should the store fail between the two, it gives an error: the version is kept, and the render still names that
    /// number, whose version the application then saves as failed, as after any event that failed.
    ///
    /// Gives the token that finds the version from now on, `token` itself or one of the same version; `None` when the
    /// store does not keep it: the version is gone, or the store keeps none, as by default, or would rather save it
    /// again, as a store in the page whose token is near its end does. The application then saves the event's version
    /// as for one that changed it, under the number its render's spend took.
    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        let _ = (render, token, ttl);
        Box::pin(std::future::ready(Ok(None)))
    }

    /// Whether the store sets aside the pages of a session that ended on its own for the next login of its user (#578),
    /// with [`set_aside`](Self::set_aside) and [`claim`](Self::claim), as [`MemoryStore`] does, and a [`BackedStore`]
    /// whose backing [lists its pages](Backing::lists_pages).
    ///
    /// By default it does not: [`set_aside`](Self::set_aside) removes the pages, as [`remove_session`](Self::remove_session)
    /// does, and [`claim`](Self::claim) moves none.
    fn sets_aside(&self) -> bool {
        false
    }

    /// Sets aside the pages of `session`, which ended on its own (#578): its time ran out, or the session store let it
    /// go. When a login [claimed](Self::claim) the session for a user, its pages are kept for at least `ttl` from now,
    /// their versions with them, for that user's next claim, which moves them to the session it claims; a session
    /// claimed for no user, or whose claim the store no longer remembers, loses them as with
    /// [`remove_session`](Self::remove_session). Either way, `session` finds them no more.
    ///
    /// The pages set aside stay within the store's limits: a store that bounds the pages of a session bounds those
    /// set aside for a user the same way.
    ///
    /// By default it removes them, with [`remove_session`](Self::remove_session).
    fn set_aside<'a>(&'a self, session: &'a SessionId, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        let _ = ttl;
        self.remove_session(session)
    }

    /// Claims `session`, which a login gave a new id, for `user` (#578): moves to it the pages that `user`'s sessions
    /// [set aside](Self::set_aside) as they ended, which it then finds under the tokens they had, and remembers for at
    /// least `ttl` that the session is `user`'s, so its own pages are set aside for them in turn once it ends on its own.
    /// A [`remove_session`](Self::remove_session) of the session, at logout, forgets that it is `user`'s.
    ///
    /// `user` names the user to the store alone: the application gives a keyed hash of its user's id, never the id.
    ///
    /// By default it does nothing: the store sets nothing aside.
    fn claim<'a>(&'a self, session: &'a SessionId, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        let _ = (session, user, ttl);
        Box::pin(std::future::ready(Ok(())))
    }
}

/// The newest format of the versions of the pages' states (#233): the one Bails writes, unless the application pins an
/// older one with [`AppBuilder::page_state_format`](crate::AppBuilder::page_state_format), and the newest it reads. A
/// version starts with the number of its format, one byte, before the bytes of the page's route, its state, its
/// feedback and what else the event that made it did, each encoded with `postcard`; a version of a format newer than
/// this version of Bails reads has expired for it. See [rolling deploys](crate::session#rolling-deploys).
///
/// - 1: the page's route, its state, its feedback, and what the event that made it did besides (#176), when it did.
/// - 2: as 1, with the hashed paths of the components that left the page last after its state (#766), so a component
///   that comes back is readded, not initialized again.
/// - 3: as 2, with the rows the page's widgets show after the hashed paths (#782): each row's key and the fields its
///   widget keeps of it.
/// - 4: as 3, with each message of its feedback a string or a [`Text`](crate::Text), looked up by the render that shows
///   it (#361); the formats before keep a `Text` as it read when it was added.
/// - 5: as 4, with the messages Bails adds itself, as those of a refused input, looked up by the render that shows them
///   (#1087); the formats before keep them as they read when they were added.
/// - 6: as 5, with the hashed paths of the components that hear their presence after the rows (#842), or nothing when
///   there are too many, so an event need not walk the page's tree before it to find them.
pub const PAGE_STATE_FORMAT: u8 = 6;

/// Encodes a page's state for a [`StateStore`], with `postcard`; an error when it is larger than `limit` bytes.
pub fn encode<T: Serialize + ?Sized>(state: &T, limit: usize) -> Result<Bytes> {
    encode_after(Vec::new(), state, limit)
}

/// Encodes `state` after the bytes of `start`, as [`encode`] does, with them in `limit`.
pub(crate) fn encode_after<T: Serialize + ?Sized>(start: Vec<u8>, state: &T, limit: usize) -> Result<Bytes> {
    let bytes =
        postcard::to_extend(state, start).map_err(|error| Error::internal("cannot encode the page state", error))?;
    if bytes.len() > limit {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the page state takes {} bytes, more than the limit of {limit}",
                bytes.len()
            ),
        ));
    }
    Ok(Bytes::from(bytes))
}

/// The bytes `value` takes encoded as [`encode`] encodes it, counted without encoding it (#379).
pub(crate) fn encoded_len<T: Serialize + ?Sized>(value: &T) -> usize {
    postcard::serialize_with_flavor(value, postcard::ser_flavors::Size::default()).unwrap_or(usize::MAX)
}

/// Decodes a page's state that [`encode`] wrote. State that no longer fits the type, as after a release that changed
/// it, is an error of kind [`Expired`](crate::ErrorKind::Expired): the page starts again.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    postcard::from_bytes(bytes).map_err(|error| {
        Error::new(ErrorKind::Expired, "the stored state no longer fits the page's state").with_source(error)
    })
}

/// The value of the cookie `name` that the request brings; the first, when it brings several.
pub(crate) fn cookie<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(found, _)| *found == name)
        .map(|(_, value)| value.trim())
}

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    try_random_bytes().expect("the operating system gives random bytes")
}

/// `N` random bytes from the operating system's generator, or its error: for what an answer must not be written
/// without, as the pad of its request token and the nonce of its links' keys (#210), which have no fallback.
pub(crate) fn try_random_bytes<const N: usize>() -> Result<[u8; N], getrandom::Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|digit| char::from(DIGITS[usize::from(digit)]))
        .collect()
}

/// The session a store keeps the pages set aside for `user` under (#578): `aside-` and a hash of the user, of a form no
/// session's id has.
pub(crate) fn aside(user: &str) -> SessionId {
    SessionId(format!("aside-{}", digest(b"bails pages set aside\0", user)))
}

/// The session a store keeps the user it claimed `session` for under (#578): `claim-` and a hash of the session's id, of
/// a form no session's id has.
pub(crate) fn claimed(session: &SessionId) -> SessionId {
    SessionId(format!(
        "claim-{}",
        digest(b"bails session claimed\0", session.as_str())
    ))
}

/// The session a store keeps the spent renders of the page `instance` under, which takes events without a session
/// (#1611): `stateless-` and a hash of the instance, of a form no session's id has.
pub(crate) fn stateless(instance: InstanceId) -> SessionId {
    SessionId(format!(
        "stateless-{}",
        digest(b"bails stateless page\0", &instance.0.to_string())
    ))
}

/// 32 hexadecimal digits of a SHA-256 of `purpose` and `text`.
fn digest(purpose: &[u8], text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(purpose);
    hash.update(text.as_bytes());
    hex(&hash.finalize()[..16])
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[test]
    fn a_session_id_stays_out_of_debug_output() {
        let session = SessionId::new("s3cr3t");

        assert_eq!(format!("{session:?}"), "SessionId(..)");
        assert_eq!(session.as_str(), "s3cr3t");
    }

    #[test]
    fn generated_ids_are_random() {
        let (a, b) = (SessionId::generate(), SessionId::generate());

        assert_ne!(a, b);
        assert_eq!(a.as_str().len(), 32);
        assert_ne!(InstanceId::generate(), InstanceId::generate());
    }

    #[test]
    fn a_renders_slots_are_a_fixed_function_of_its_id_and_its_version() {
        // The same on every server and in every version of Bails (#390), worked out apart from this code.
        let render = |version| RenderKey {
            session: SessionId::new("a"),
            instance: InstanceId(1),
            version,
            render: render_id(1_780_000_000_000, 0x5_a5a5),
        };
        let slots = |version| (0..RENDER_SLOTS).map(|n| render(version).slot(n)).collect::<Vec<_>>();
        assert_eq!(
            slots(7),
            [
                0x19e7_0448_8005_a5a5,
                0x19e7_0448_8005_06b0,
                0x19e7_0448_8009_12d2,
                0x19e7_0448_800f_b038
            ]
        );
        assert_eq!(
            slots(8),
            [
                0x19e7_0448_8005_a5a5,
                0x19e7_0448_800d_3c6a,
                0x19e7_0448_800c_45cf,
                0x19e7_0448_8009_39b4
            ]
        );
        // The session and the page are the store's to tell apart: the slots do not hang on them.
        let elsewhere = RenderKey {
            session: SessionId::generate(),
            instance: InstanceId(9),
            ..render(7)
        };
        assert_eq!(
            (0..RENDER_SLOTS).map(|n| elsewhere.slot(n)).collect::<Vec<_>>(),
            slots(7)
        );
    }

    #[test]
    fn a_renders_slots_keep_when_it_was_made_and_differ_for_each_version() {
        let mut seen = std::collections::HashSet::new();
        for version in 0..1_000 {
            let render = RenderKey {
                session: SessionId::new("a"),
                instance: InstanceId(1),
                version,
                render: render_id(1_780_000_000_123, 42),
            };
            for n in 1..RENDER_SLOTS {
                let slot = RenderKey {
                    render: render.slot(n),
                    ..render.clone()
                };
                assert_eq!(slot.minted(), render.minted(), "slot {n} of version {version}");
                seen.insert(slot.render);
            }
        }
        // 3,000 slots in 2²⁰ random values: a few may meet by chance, as two renders' ids may.
        assert!(seen.len() > 2_990, "only {} distinct slots", seen.len());
    }

    #[test]
    fn the_renders_a_server_makes_never_share_an_id() {
        // Thousands in each millisecond: with 20 random bits drawn once, a few dozen shared an id (#388).
        let ids: Vec<u64> = (0..100_000).map(|_| new_render_id()).collect();

        let distinct: std::collections::HashSet<u64> = ids.iter().copied().collect();
        assert_eq!(
            distinct.len(),
            ids.len(),
            "{} ids were made twice",
            ids.len() - distinct.len()
        );
    }

    /// A source of random numbers that gives `draws`, one after the other.
    fn drawn(draws: &[u64]) -> impl FnMut() -> u64 + '_ {
        let mut draws = draws.iter();
        move || *draws.next().expect("no more draws")
    }

    #[test]
    fn a_render_draws_again_the_bits_another_of_its_millisecond_took() {
        const NOW: u64 = 1_780_000_000_000;
        let mut minted = Minted::new();

        assert_eq!(minted.mint(|| NOW, drawn(&[5])), render_id(NOW, 5));
        // The same low bits, with others above them that the id does not keep, are drawn again.
        assert_eq!(minted.mint(|| NOW, drawn(&[5, 5 | (1 << 20), 7])), render_id(NOW, 7));
        assert_eq!(minted.mint(|| NOW + 1, drawn(&[5])), render_id(NOW + 1, 5));
        assert_eq!(minted.mint(|| NOW + 1, drawn(&[5, 7])), render_id(NOW + 1, 7));
    }

    #[test]
    fn past_the_renders_of_a_millisecond_the_next_waits_for_the_next_millisecond() {
        const NOW: u64 = 1_780_000_000_000;
        let mut minted = Minted::new();
        let mut count = 0..;
        for _ in 0..MINTED_PER_MILLI {
            minted.mint(|| NOW, || count.next().unwrap());
        }

        let reads = std::cell::Cell::new(0);
        let clock = || {
            reads.set(reads.get() + 1);
            if reads.get() < 3 { NOW } else { NOW + 1 }
        };
        assert_eq!(minted.mint(clock, drawn(&[0])), render_id(NOW + 1, 0));
        assert_eq!(reads.get(), 3);
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Cart {
        customer: String,
        items: Vec<(u32, String)>,
    }

    #[test]
    fn state_round_trips_through_encode_and_decode() {
        let cart = Cart {
            customer: "Ana".into(),
            items: vec![(2, "pears".into())],
        };

        let bytes = encode(&cart, 1024).unwrap();

        assert_eq!(decode::<Cart>(&bytes).unwrap(), cart);
    }

    #[test]
    fn state_larger_than_the_limit_is_refused() {
        let cart = Cart {
            customer: "x".repeat(100),
            items: Vec::new(),
        };

        let error = encode(&cart, 50).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("more than the limit of 50"), "{error}");
    }

    #[test]
    fn state_that_no_longer_fits_its_type_has_expired() {
        let bytes = encode(&(7u8,), 16).unwrap();

        assert_eq!(decode::<Cart>(&bytes).unwrap_err().kind(), ErrorKind::Expired);
    }
}
