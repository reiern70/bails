//! Session data (#28): what a user's visit keeps across its pages, as Wicket's `Session` does: the logged-in user,
//! the language the user chose, anything the application puts there.
//!
//! # The session
//!
//! A browser gets a [`SessionId`] on its first visit, in the session id's cookie, which binds the pages' states and
//! the request token to it (see [the session id](#the-session-id)). What the session keeps is a type of the application's own, a `serde` struct with
//! `Default` ([`SessionData`]), given with [`AppBuilder::session`](crate::AppBuilder::session), and read and changed
//! from the contexts of pages and events: [`PageContext::session`](crate::PageContext::session) in a page's `init`
//! and `load`, [`EventContext::session`](crate::EventContext::session) in a handler.
//!
//! ```
//! use bails::{App, EventContext, PageContext, Result};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Visit {
//!     user: Option<String>,
//! }
//!
//! /// Who is logged in, as a page's `load` reads it into the page's data.
//! fn user(cx: &PageContext<'_>) -> Result<Option<String>> {
//!     Ok(cx.session::<Visit>()?.user.clone())
//! }
//!
//! /// A login, in the handler of the login form: a new id, then the user.
//! fn login(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
//!     cx.renew_session();
//!     cx.session::<Visit>()?.user = Some(user.to_owned());
//!     Ok(())
//! }
//!
//! /// A logout: the session and all it kept are gone.
//! fn logout(cx: &mut EventContext<'_>) {
//!     cx.end_session();
//! }
//!
//! let app = App::builder().session::<Visit>().build();
//! ```
//!
//! A module that several applications use, or one part of a large one, keeps what is its own in a type of its own,
//! which the others need not know (#1875): the application gives it a name with
//! [`AppBuilder::module_session`](crate::AppBuilder::module_session), and it is read and changed as the application's
//! own, by its type. It lives and ends with the session.
//!
//! ```
//! use bails::{AppBuilder, EventContext, Result};
//! use serde::{Deserialize, Serialize};
//!
//! /// Who gave the right password and still owes a code.
//! #[derive(Default, Serialize, Deserialize)]
//! struct Owed {
//!     user: Option<String>,
//! }
//!
//! /// What the application calls to have the module.
//! pub fn two_factor(app: AppBuilder) -> AppBuilder {
//!     app.module_session::<Owed>("two-factor")
//! }
//!
//! fn ask_for_code(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
//!     cx.session::<Owed>()?.user = Some(user.to_owned());
//!     Ok(())
//! }
//! ```
//!
//! Rendering does not read it: a page shows its state and its data, and its [`load`](crate::DataPage::load) reads
//! from the session what the page shows.
//!
//! # Where it is kept
//!
//! In a [`SessionStore`]: in memory ([`MemorySessionStore`], the default, which may
//! [spill](MemorySessionStore::spill) to disk when full), sealed into a cookie of its own
//! ([`SealedSessionStore`]), in a SQL database (`bails_sqlx::DatabaseStore::sessions`) or in Redis
//! (`bails_redis::RedisStore::sessions`). A session is kept only when there is something to keep, data other than its
//! default, a language the user chose, or calls kept for the next page the browser shows
//! ([`EventContext::call_on_next_page`](crate::EventContext::call_on_next_page)), not on every visit, and written only
//! when it changed, or to renew its idle timeout, at most once a minute. Once kept, its record stays, empty if nothing
//! is left in it, until a logout or its timeouts end it; a login moves it to the session's new id. The
//! [session listeners](crate::lifecycle#sessions) hear a session created, renewed, its language changed and its end
//! (#181).
//!
//! # The session id
//!
//! The session id's cookie (#236) holds `<id>.<k|n>.<mac>`: the id, 32 hexadecimal digits from the operating system,
//! `k` once the store keeps a record of the session and `n` before, and an HMAC-SHA256 of both with the application's
//! [secret](crate::AppBuilder::secret), 128 bits of it, under a purpose of its own. It is `HttpOnly`, `Secure`,
//! `SameSite=Lax` and `Path=/`, without a `Domain`, and lasts until the browser closes. In
//! [`Mode::Production`](crate::Mode::Production) it is named [`HOST_SESSION_COOKIE`],
//! `__Host-bails-session`, and the cookie of a session kept in the browser [`HOST_SESSION_DATA_COOKIE`],
//! `__Host-bails-session-data`: a browser takes a cookie of such a name only from the host itself, so another site
//! under the same domain cannot set it, and a cookie of the bare name is ignored. In
//! [`Mode::Development`](crate::Mode::Development) they keep the bare names, as browsers differ on the prefix over
//! `http://localhost`. An application under a [base path](crate::AppBuilder::base_path) (#199) adds it to both
//! names after a `.`, `__Host-bails-session.shop`, so each application of a host has its own session, and keeps the
//! path `/` the prefix needs; [`App::session_cookie_name`](crate::App::session_cookie_name) gives the name.
//!
//! A request takes the id its cookie brings only when the application signed it, and the store keeps a record of the
//! session that lives, or kept none, as its `n` says: a visitor who kept nothing in the session keeps the id, and the
//! pages under it. Otherwise it gets a new id, as PHP's `session.use_strict_mode` and servlet containers do: for a
//! cookie the application did not sign, one of another form, or one signed with a secret it no longer has; and for one
//! whose `k` names a record the store no longer keeps, as it expired, was taken or evicted, or that expired by the
//! application's clock, or no longer reads. The store forgets that record, or keeps it for
//! [`SessionStore::take_expired`], and the request that finds it removes the states of the old id's pages; its id is
//! never used again. The `k` changes only with what the server writes, once it saved a record, and goes back to `n`
//! only with a new id, at a logout. [`AppBuilder::previous_secrets`](crate::AppBuilder::previous_secrets) keeps taking
//! the cookies of a secret the application used before, and signs them again with the current one.
//!
//! What this cannot block: an id the application gave, which someone planted in another's browser, is taken as any
//! other, as long as it lives, and what the visitor keeps before logging in is then the planter's to see; a login
//! gives a new id. In production, the `__Host-` prefix is what keeps another site of the domain from planting it; a
//! script on the site itself, or a network attacker before HSTS, still could.
//!
//! # Login and logout
//!
//! A login renews the session with [`EventContext::renew_session`](crate::EventContext::renew_session): it gets a
//! new id, against session fixation, and keeps its data. The request token changes with the id, and the states of the
//! old id's pages expire, so the browser goes on to a page: the one the handler sends it to, or the next version of
//! the event's page, kept under the new id. The old id's cookie finds nothing. A logout ends the session with
//! [`EventContext::end_session`](crate::EventContext::end_session): its data, its language and its pages' states go,
//! and the browser gets a new id. A login that names its user, with
//! [`EventContext::renew_session_for`](crate::EventContext::renew_session_for), finds the pages that user's sessions
//! left as they ended on their own, when the application [keeps them](#resumable-pages).
//!
//! A page the visitor may not see before they sign in sends them to the login page with an
//! [intercept](crate::lifecycle#intercepts) (#270), which remembers in the session where they were going; the login
//! form's handler, once it renewed the session, sends them on there with
//! [`EventContext::continue_to_destination`](crate::EventContext::continue_to_destination). The renewal keeps the
//! destination, and the logout drops it.
//!
//! # Timeouts
//!
//! A session whose time is up is gone, as if it had never been kept: when it was idle longer than its idle timeout,
//! which each request renews, 30 minutes by default
//! ([`AppBuilder::session_idle_timeout`](crate::AppBuilder::session_idle_timeout)), or lived longer than its
//! absolute timeout since it was first kept, a login's new id included, 12 hours by default
//! ([`AppBuilder::session_absolute_timeout`](crate::AppBuilder::session_absolute_timeout)). The browser gets a new id
//! at its next request (#236), and the states of the old id's pages go.
//!
//! Requests of one session at the same time each read the session as it was, and the last to end writes it, as long as
//! the session lives: once a logout or a login ended it, or its time ran out, a request that found it before keeps
//! nothing of what it did to it, on any server that shares the store ([`SessionStore::replace`], #1660), and its answer
//! leaves the browser the cookies it has. Of two logins at once from one session, the first to end renews it. A session
//! kept in the browser is the exception: the server cannot take it back.
//!
//! # Resumable pages
//!
//! The pages' states go with their session, unless the application keeps them for the user's next login with
//! [`AppBuilder::resumable_pages`](crate::AppBuilder::resumable_pages) (#578): then a session that ended on its own,
//! idle or past its absolute timeout, or let go by its store, leaves its pages set aside for as long as it says, for
//! the user it was the session of, so they log in again and go on where they were. A login names its user with
//! [`EventContext::renew_session_for`](crate::EventContext::renew_session_for) in place of `renew_session`:
//!
//! ```
//! use std::time::Duration;
//! use bails::{App, EventContext, Result};
//! # #[derive(Default, serde::Serialize, serde::Deserialize)]
//! # struct Visit { user: Option<String> }
//!
//! /// A login, which names its user, so the pages their sessions left come to this one.
//! fn login(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
//!     cx.renew_session_for(user);
//!     cx.session::<Visit>()?.user = Some(user.to_owned());
//!     Ok(())
//! }
//!
//! let app = App::builder()
//!     .session::<Visit>()
//!     .resumable_pages(Duration::from_secs(8 * 60 * 60))
//!     .build();
//! ```
//!
//! The state store [claims](crate::StateStore::claim) the session's new id for the user, a keyed hash of the id the
//! application gives, never the id itself: the pages the user's sessions [set aside](crate::StateStore::set_aside)
//! come to it, under the URLs they had, which the browser finds again at the address it was on, by the back button,
//! from a bookmark or from the destination an [intercept](crate::lifecycle#intercepts) remembered; and its own pages
//! are set aside for the user once it ends on its own in turn, by the [sweep](crate::App::sweep_sessions) or by the
//! next request of its browser, which finds it ended. Another user's login finds none of them. A logout removes the
//! pages as always, and so does the end of a session whose login named no user; a login of another user on the same
//! browser sets the pages of the session before aside for the user who logged in to it.
//!
//! # The language
//!
//! The language the user chose with [`EventContext::set_language`](crate::EventContext::set_language) is kept in the
//! session. Each request is answered in it when the application speaks it, and else in the one its `Accept-Language`
//! asks for (#11).
//!
//! # Rolling deploys
//!
//! While a deploy replaces the servers behind a load balancer one by one, servers of two versions share the stores. A
//! session's record and each version of a page's state start with the number of their format, one byte (#233):
//! [`SESSION_FORMAT`] and [`PAGE_STATE_FORMAT`](crate::state::PAGE_STATE_FORMAT) are the newest, a release changes
//! them only when it changes what it stores, and the changelog says which ones each release writes. A server reads
//! every format up to its own:
//!
//! - A record of an older format is read, with the defaults of what came after it, and written again at once in the
//!   format the server writes.
//! - A record of a newer format, which a server of a newer version wrote, is left alone: it is not read, nor written,
//!   taken or renewed, so it expires on its own when the newer server let it, unless that server writes it again
//!   first; the states of its pages stay too. The request gets a new session, under a new id, and a warning is logged,
//!   the first time.
//! - A version of a page's state of a newer format has expired for the server: the page starts again. A version is
//!   never written over, so the newer servers lose nothing.
//!
//! So an older server never misreads what a newer one wrote, nor writes over it; but a user whose requests reach both
//! kinds loses the session on the older ones. When a release changes a format, deploy it in two steps, and nobody
//! does:
//!
//! 1. Deploy the new version with [`AppBuilder::session_format`](crate::AppBuilder::session_format),
//!    [`AppBuilder::page_state_format`](crate::AppBuilder::page_state_format) and, with a spent set,
//!    [`AppBuilder::spent_mark_format`](crate::AppBuilder::spent_mark_format) pinned to the formats of the version
//!    before: the new servers read every format, and write those the old ones read; they spend the renders' marks of
//!    both formats, so a double submit whose requests reach an old and a new server runs once.
//! 2. Once every server runs it, remove the pins and deploy again.
//!
//! Sticky sessions, which keep each user on one server for the deploy, are the other way; a release that changes no
//! format needs neither. The application's own types, its [`SessionData`] and its pages' states, are encoded with
//! `postcard`, which has no formats: once one changes, what the other version wrote no longer reads, so the session's
//! data starts from its default and the page expires. Change them in two releases as well: one that reads both, then
//! one that writes the new.
//!
//! The other sites the browser may be sent to, [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins),
//! are each server's own (#374), and each checks every push the bus brings it against them, whoever sent it: while a
//! deploy adds an origin, the servers that do not list it yet drop the pushes that send the browser there, and refuse
//! such a redirect, so deploy the origin before the code that sends the browser there. The repository's
//! `docs/hosting.md` says more of running Bails on several servers.

use std::any::{Any, TypeId, type_name};
use std::collections::VecDeque;
use std::fmt;
use std::future::ready;
use std::io;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;
use http::{HeaderMap, HeaderValue};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ajax::Call;
use crate::app::base::BasePath;
use crate::app::security::{self, SentId};
use crate::client_info::ClientInfo;
use crate::lifecycle::SessionEnd;
use crate::state::{HOST_SESSION_COOKIE, SESSION_COOKIE, SealedStore, check_keys, cookie};
use crate::{
    BoxFuture, Error, ErrorKind, InstanceId, Language, Result, SealingKey, SessionId, StateKey, StateStore, StateToken,
};

mod beside;
mod by_expiry;
mod sign_in;
mod spill;

pub use beside::{ReadSession, SessionRenewal};
use by_expiry::ByExpiry;
pub(crate) use sign_in::{Answered, Asked, SignInCell, SignIns};
pub use sign_in::{HOST_SIGN_IN_COOKIE, SIGN_IN_COOKIE, SignInStore, SignedIn, TokenHash};
use spill::Disk;
pub use spill::SpillLimits;

/// The name of the cookie that keeps the session in the browser, for a [`SealedSessionStore`], in
/// [`Mode::Development`](crate::Mode::Development).
pub const SESSION_DATA_COOKIE: &str = "bails-session-data";

/// The name of the cookie that keeps the session in the browser, for a [`SealedSessionStore`], in
/// [`Mode::Production`](crate::Mode::Production) (#236): with the `__Host-` prefix, as
/// [`HOST_SESSION_COOKIE`].
pub const HOST_SESSION_DATA_COOKIE: &str = "__Host-bails-session-data";

/// The path a page asks, without renewing its session, how long the session has left, or where the page goes once it
/// ended on its own (#577), when the application names such a page with
/// [`AppBuilder::session_end_page`](crate::AppBuilder::session_end_page).
pub const SESSION_PATH: &str = "/_bails/session";

/// The meta element whose content is the session's idle timeout in seconds, in the pages of an application with a
/// [`session_end_page`](crate::AppBuilder::session_end_page) (#577).
pub const EXPIRY_META: &str = "bails-session-expiry";

/// The meta element whose content is the session guard's warning (#793), as JSON: the seconds before the end it
/// shows, and its texts.
pub const WARNING_META: &str = "bails-session-warning";

/// What a session keeps: a type of the application's own, given with
/// [`AppBuilder::session`](crate::AppBuilder::session). Any `serde` struct with `Default` is one; a session starts
/// with the default, and is kept only once it holds something else.
pub trait SessionData: Serialize + DeserializeOwned + Default + Send + Sync + 'static {}

impl<T: Serialize + DeserializeOwned + Default + Send + Sync + 'static> SessionData for T {}

/// Keeps sessions between requests, encoded by the application: on the server in memory ([`MemorySessionStore`]), in a
/// SQL database (the crate `bails-sqlx`) or in Redis (`bails-redis`), or in the browser ([`SealedSessionStore`]). Each
/// passes the suite in `bails_test::stores`.
///
/// A store on the server keeps each session under its id. A store in the browser seals it into a cookie of its own,
/// [`SESSION_DATA_COOKIE`], bound to the id: [`save`](Self::save) gives back the cookie's value, and
/// [`load`](Self::load) opens the one the request brings.
pub trait SessionStore: Send + Sync {
    /// Keeps `session`, the encoded session of `id`, for at least `ttl`, in place of what it kept for `id`. A store
    /// in the browser gives back the value of the session's cookie; one on the server, `None`.
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>>;

    /// Keeps `session` for at least `ttl` in place of the session of `id`, as [`save`](Self::save) does, but only while
    /// the store keeps one that lives (#1660): once the session was [removed](Self::remove), [taken](Self::take) or
    /// forgotten, by a request on any of the servers that share the store, it keeps nothing and says
    /// [`Gone`](Replaced::Gone). Bails writes with it every session a request found, so a request that began before a
    /// logout and ends after it does not bring the session back.
    ///
    /// Whether the session is kept and its replacement are one step: a store that looks first and saves after leaves a
    /// moment in which a logout is undone. The suite in `bails_test::stores` checks it.
    ///
    /// It has no default, as a store on the server that only [saves](Self::save) lets a session outlive its logout. Write
    /// it with the conditional write of what is behind the store: in SQL, an `UPDATE` of the record of `id` that has not
    /// expired, which says `Gone` when it changed no row; in Redis, `SET` with `XX`; in memory, a look and a write under
    /// one lock. A store that wraps another calls its `replace`. A store in the browser, which cannot take a session
    /// back, seals it anew: `self.save(id, session, ttl).await.map(Replaced::Kept)`, as [`SealedSessionStore`] does.
    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>>;

    /// The session of `id`, as [`save`](Self::save) got it. `carried` is the value of the session's cookie the
    /// request brings, which a store in the browser opens and one on the server ignores.
    ///
    /// `None` when there is none, or it expired. A cookie that was changed is an error of kind
    /// [`Forbidden`](ErrorKind::Forbidden).
    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>>;

    /// Forgets the session of `id`, which ended. A store in the browser has nothing to forget: the application
    /// removes its cookie.
    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>>;

    /// Forgets the session of `id`, as [`remove`](Self::remove) does, and says whether this call forgot it (#181): of
    /// the requests and the servers that take one session at once, one alone gets `true`, so what follows the end of a
    /// session happens once. `false` when the store keeps nothing for `id`, or nothing that lives: a session whose
    /// time ran out stays for [`take_expired`](Self::take_expired), which tells of it.
    ///
    /// By default, [`remove`](Self::remove), then `true`: a store in the browser keeps nothing to take, so each
    /// request that brings a session ends it as it finds it.
    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move { self.remove(id).await.map(|()| true) })
    }

    /// Takes up to `limit` of the sessions the store forgot without being asked (#181): those whose time ran out,
    /// those it let go to keep within a limit of its own, and those whose expired record a [`save`](Self::save) of the
    /// same id replaced. Each is given once, to one call on one of the servers that share the store, and is gone from
    /// the store after it, so the application tells of each session's end once; a session the application ended
    /// itself, with [`remove`](Self::remove) or [`take`](Self::take), is never among them.
    ///
    /// By default none: a store that cannot tell, as one in the browser, whose sessions the server never sees again
    /// once their browsers drop them.
    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        let _ = limit;
        Box::pin(ready(Ok(Vec::new())))
    }

    /// The id of the session that lives and that `is` says is the one, among all those the store keeps, on every server
    /// that shares it; `None` when none is (#1876). [`App::end_session`](crate::App::end_session) finds with it the
    /// session of a [`SessionKey`], which is made from the id and does not tell it. It may read every id, a part at a
    /// time, and never the sessions; an administrator ends a session now and then, so it needs no index.
    ///
    /// By default an error of kind [`Internal`](ErrorKind::Internal): a store that cannot tell, as one in the browser.
    fn find<'a>(&'a self, is: &'a IsSession<'a>) -> BoxFuture<'a, Result<Option<SessionId>>> {
        let _ = is;
        Box::pin(ready(Err(Error::new(
            ErrorKind::Internal,
            "the session store cannot find a session by its key: see `SessionStore::find`",
        ))))
    }
}

/// Whether a session's id is the one [`SessionStore::find`] looks for.
pub type IsSession<'a> = dyn Fn(&SessionId) -> bool + Send + Sync + 'a;

/// What [`SessionStore::replace`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replaced {
    /// It keeps the session, and gives what [`SessionStore::save`] does: the value of the session's cookie for a store in
    /// the browser, `None` for one on the server.
    Kept(Option<String>),
    /// It kept no session of the id that lives, so it wrote nothing.
    Gone,
}

/// Why a store forgot a session it was not asked to forget: see [`SessionStore::take_expired`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Forgotten {
    /// Its time ran out: it was idle for longer than its idle timeout, or lived for longer than its absolute one.
    Expired,
    /// The store let it go before its time to keep within a limit of its own, as a [`MemorySessionStore`] full of
    /// sessions does.
    Evicted,
}

/// A store shared with the code that made it, as a test that looks into it.
impl<T: SessionStore + ?Sized> SessionStore for Arc<T> {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        (**self).save(id, session, ttl)
    }

    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>> {
        (**self).replace(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        (**self).load(id, carried)
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        (**self).remove(id)
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        (**self).take(id)
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        (**self).take_expired(limit)
    }

    fn find<'a>(&'a self, is: &'a IsSession<'a>) -> BoxFuture<'a, Result<Option<SessionId>>> {
        (**self).find(is)
    }
}

/// Keeps the sessions in the server's memory, bounded: when it holds more than its limit, the expired ones go, and
/// then those that would expire first, or move to disk when it [spills](Self::spill) (#569).
///
/// A request without a session can start one, as when it asks for a page that needs a sign-in. So those that hold none
/// of the application's [data](SessionData) go before the others, as long as they are more than a quarter of the limit:
/// many requests of visitors who did not sign in sign nobody out. Where a visitor's session gets data before they sign
/// in, as a cart, a public site limits the requests of an address in front of the application.
///
/// It is the default store, and suits one server; with several behind a load balancer, use a store they share or
/// [`SealedSessionStore`].
///
/// It tells which sessions it forgot ([`SessionStore::take_expired`], #181): those it finds expired, at a request, at a
/// save, at a [`take`](SessionStore::take) or when it looks for them, and those it lets go when it is full. It keeps the ids of those not taken yet up to
/// the number of sessions it keeps, on disk too, and forgets the oldest past it.
pub struct MemorySessionStore {
    limit: usize,
    kept: Mutex<MemorySessions>,
}

/// What a [`MemorySessionStore`] keeps.
#[derive(Default)]
struct MemorySessions {
    sessions: ByExpiry<Bytes>,
    /// The sessions it forgot without being asked, not taken yet, the oldest first.
    forgotten: VecDeque<(SessionId, Forgotten)>,
    /// Where the sessions past its limit go, when it spills.
    disk: Option<Disk>,
    /// How many of the sessions it forgot it keeps: as many as it keeps sessions.
    told: usize,
}

struct Kept {
    session: Bytes,
    expires: Instant,
}

/// Whether `session` is the record of a session that holds no data of the application or its modules; not when it does not read up
/// to there. The store asks it under the lock of all its sessions, so it reads whether there are data and not the data,
/// however many they are.
fn is_blank(session: &[u8]) -> bool {
    /// The fields of a [`Record`] up to its data, which every format has.
    type UpToData = (u64, u64, Option<String>, Option<()>);

    let Some((&format, rest)) = session.split_first() else {
        return false;
    };
    let mut fields = Reader { format, rest };
    (1..=SESSION_FORMAT).contains(&format)
        && matches!(fields.read::<UpToData>(1), Ok((_, _, _, None)))
        // The number of the modules that keep data (#1875).
        && matches!(fields.read::<usize>(7), Ok(0))
}

impl MemorySessions {
    /// Notes that `id` was forgotten, `why`, keeping the newest it may.
    fn forgot(&mut self, id: SessionId, why: Forgotten) {
        if self.forgotten.len() >= self.told {
            self.forgotten.pop_front();
        }
        self.forgotten.push_back((id, why));
    }

    /// Keeps `session` for `id` in memory, and makes room for it.
    fn keep(&mut self, id: &SessionId, session: Kept, now: Instant, limit: usize) {
        let blank = is_blank(&session.session);
        self.sessions
            .insert(id.clone(), session.session, session.expires, blank);
        if self.sessions.len() > limit {
            for id in self.sessions.expired(now, usize::MAX) {
                self.sessions.remove(&id);
                self.forgot(id, Forgotten::Expired);
            }
        }
        while self.sessions.len() > limit {
            let first = self
                .sessions
                .first(limit, Some(id))
                .cloned()
                .expect("there are other sessions");
            let (session, expires) = self.sessions.remove(&first).expect("it is kept");
            let forgotten = match &mut self.disk {
                Some(disk) => disk.spill(first, Kept { session, expires }, now),
                None => vec![(first, Forgotten::Evicted)],
            };
            for (id, why) in forgotten {
                self.forgot(id, why);
            }
        }
    }
}

impl Default for MemorySessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MemorySessionStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kept = self.lock();
        let mut debug = f.debug_struct("MemorySessionStore");
        debug
            .field("limit", &self.limit)
            .field("sessions", &kept.sessions.len());
        if let Some(disk) = &kept.disk {
            debug.field("spilled", &disk.len(Instant::now()));
        }
        debug.finish()
    }
}

impl MemorySessionStore {
    /// A store of up to 100 000 sessions.
    pub fn new() -> Self {
        Self::with_limit(100_000)
    }

    /// A store of up to `sessions` sessions, at least 1.
    pub fn with_limit(sessions: usize) -> Self {
        Self {
            limit: sessions.max(1),
            kept: Mutex::new(MemorySessions {
                told: sessions.max(1),
                ..MemorySessions::default()
            }),
        }
    }

    /// The store, moving the sessions past its limit to files in the folder `root` (#569), made when it is not there,
    /// instead of forgetting them, within the [default limits](SpillLimits::default): see
    /// [`spill_with_limits`](Self::spill_with_limits).
    pub fn spill(self, root: impl Into<PathBuf>) -> io::Result<Self> {
        self.spill_with_limits(root, SpillLimits::default())
    }

    /// The store, moving the sessions past its limit to files in the folder `root`, made when it is not there,
    /// instead of forgetting them: those that would expire first go, each to a file of its own named by a hash of its
    /// id. A request for one of them moves it back to memory, and another to disk in its place.
    ///
    /// Within `limits`, at least a session: past them, the sessions that expired go from the disk, then those that
    /// would expire first, as the store forgets them when it does not spill. The files of those that expired are
    /// removed when it finds them so, at a request, a save or when it looks for them
    /// ([`take_expired`](SessionStore::take_expired)), and when it opens: the sessions the folder holds outlive a
    /// restart. The folder is its own, for one server; its other files stay.
    ///
    /// Its writes and reads are blocking, in the thread that calls them, and keep the store for themselves while they
    /// run. A session is written as the application encoded it, as a database keeps it, or
    /// [encrypted](Self::spill_encrypted): on Unix, its files, and the
    /// folder when it makes it, are for their owner alone.
    pub fn spill_with_limits(self, root: impl Into<PathBuf>, limits: SpillLimits) -> io::Result<Self> {
        self.spill_to(root.into(), limits, Vec::new())
    }

    /// As [`spill_with_limits`](Self::spill_with_limits), with the sessions and their ids encrypted on disk (#1144): the
    /// first of `keys` encrypts, and every key opens. Give it the application's
    /// [`secret`](crate::AppBuilder::secret), then those [before it](crate::AppBuilder::previous_secrets). The files it
    /// finds that none of them opens, or that are not encrypted, are removed.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn spill_encrypted(
        self,
        root: impl Into<PathBuf>,
        limits: SpillLimits,
        keys: Vec<SealingKey>,
    ) -> io::Result<Self> {
        check_keys(&keys);
        self.spill_to(root.into(), limits, keys)
    }

    fn spill_to(self, root: PathBuf, limits: SpillLimits, keys: Vec<SealingKey>) -> io::Result<Self> {
        let (disk, forgotten) = Disk::open(root, limits, keys)?;
        {
            let mut kept = self.lock();
            kept.disk = Some(disk);
            kept.told = self.limit.saturating_add(limits.sessions.max(1));
            for (id, why) in forgotten {
                kept.forgot(id, why);
            }
        }
        Ok(self)
    }

    /// The number of sessions it keeps that have not expired, in memory and on disk.
    pub fn len(&self) -> usize {
        let now = Instant::now();
        let kept = self.lock();
        let spilled = kept.disk.as_ref().map_or(0, |disk| disk.len(now));
        kept.sessions.live(now) + spilled
    }

    /// Whether it keeps no session that has not expired.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The number of sessions it keeps on disk that have not expired.
    pub fn spilled(&self) -> usize {
        let kept = self.lock();
        kept.disk.as_ref().map_or(0, |disk| disk.len(Instant::now()))
    }

    fn lock(&self) -> MutexGuard<'_, MemorySessions> {
        // Every change completes before anything can panic, so a poisoned map is still whole.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save_now(&self, id: &SessionId, session: Bytes, ttl: Duration) -> io::Result<()> {
        let now = Instant::now();
        let mut kept = self.lock();
        let replaced = match kept.sessions.remove(id) {
            Some((_, expires)) => Some(expires),
            None => match &mut kept.disk {
                Some(disk) => disk.take(id)?,
                None => None,
            },
        };
        // A session whose time ran out ended, though its id goes on with a new one.
        if replaced.is_some_and(|expires| expires <= now) {
            kept.forgot(id.clone(), Forgotten::Expired);
        }
        kept.keep(
            id,
            Kept {
                session,
                expires: now + ttl,
            },
            now,
            self.limit,
        );
        Ok(())
    }

    /// Keeps `session` in place of the one of `id`, when it keeps one that lives: whether it did.
    fn replace_now(&self, id: &SessionId, session: Bytes, ttl: Duration) -> io::Result<bool> {
        let now = Instant::now();
        let mut kept = self.lock();
        let expires = match kept.sessions.remove(id) {
            Some((_, expires)) => Some(expires),
            None => match &mut kept.disk {
                Some(disk) => disk.take(id)?,
                None => None,
            },
        };
        match expires {
            Some(expires) if expires > now => {}
            Some(_) => {
                kept.forgot(id.clone(), Forgotten::Expired);
                return Ok(false);
            }
            None => return Ok(false),
        }
        let session = Kept {
            session,
            expires: now + ttl,
        };
        kept.keep(id, session, now, self.limit);
        Ok(true)
    }

    fn load_now(&self, id: &SessionId) -> io::Result<Option<Bytes>> {
        let now = Instant::now();
        let mut kept = self.lock();
        match kept.sessions.get(id) {
            Some((session, expires)) if expires > now => return Ok(Some(session.clone())),
            Some(_) => {
                kept.sessions.remove(id);
                kept.forgot(id.clone(), Forgotten::Expired);
                return Ok(None);
            }
            None => {}
        }
        let Some(disk) = &mut kept.disk else {
            return Ok(None);
        };
        match disk.load(id, now)? {
            Some(Ok(session)) => {
                let found = session.session.clone();
                kept.keep(id, session, now, self.limit);
                Ok(Some(found))
            }
            Some(Err(why)) => {
                kept.forgot(id.clone(), why);
                Ok(None)
            }
            None => Ok(None),
        }
    }

    /// Removes the session of `id`: gives when it expires, `None` when it keeps none.
    fn remove_now(&self, id: &SessionId) -> io::Result<Option<Instant>> {
        let mut kept = self.lock();
        if let Some((_, expires)) = kept.sessions.remove(id) {
            return Ok(Some(expires));
        }
        match &mut kept.disk {
            Some(disk) => disk.take(id),
            None => Ok(None),
        }
    }
}

impl SessionStore for MemorySessionStore {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(ready(
            self.save_now(id, session, ttl)
                .map(|()| None)
                .map_err(spill_failed("cannot write a session to disk")),
        ))
    }

    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>> {
        let replaced = self.replace_now(id, session, ttl).map(|kept| match kept {
            true => Replaced::Kept(None),
            false => Replaced::Gone,
        });
        Box::pin(ready(replaced.map_err(spill_failed("cannot write a session to disk"))))
    }

    fn load<'a>(&'a self, id: &'a SessionId, _carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        Box::pin(ready(
            self.load_now(id)
                .map_err(spill_failed("cannot read a session from disk")),
        ))
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(
            self.remove_now(id)
                .map(drop)
                .map_err(spill_failed("cannot remove a session from disk")),
        ))
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        let taken = self.remove_now(id).map(|expires| match expires {
            Some(expires) if expires > Instant::now() => true,
            Some(_) => {
                self.lock().forgot(id.clone(), Forgotten::Expired);
                false
            }
            None => false,
        });
        Box::pin(ready(taken.map_err(spill_failed("cannot remove a session from disk"))))
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        let mut kept = self.lock();
        let mut taken: Vec<(SessionId, Forgotten)> = Vec::new();
        while taken.len() < limit {
            match kept.forgotten.pop_front() {
                Some(forgotten) => taken.push(forgotten),
                None => break,
            }
        }
        let now = Instant::now();
        if taken.len() < limit {
            for id in kept.sessions.expired(now, limit - taken.len()) {
                kept.sessions.remove(&id);
                taken.push((id, Forgotten::Expired));
            }
        }
        if taken.len() < limit
            && let Some(disk) = &mut kept.disk
        {
            for id in disk.take_expired(limit - taken.len(), now) {
                taken.push((id, Forgotten::Expired));
            }
        }
        Box::pin(ready(Ok(taken)))
    }

    fn find<'a>(&'a self, is: &'a IsSession<'a>) -> BoxFuture<'a, Result<Option<SessionId>>> {
        // The ids are copied, so that no request waits for the store while they are tried.
        let ids = {
            let now = Instant::now();
            let kept = self.lock();
            let mut ids = kept.sessions.living(now);
            if let Some(disk) = &kept.disk {
                ids.extend(disk.living(now));
            }
            ids
        };
        Box::pin(ready(Ok(ids.into_iter().find(|id| is(id)))))
    }
}

fn spill_failed(doing: &'static str) -> impl FnOnce(io::Error) -> Error {
    move |error| Error::internal(doing, error)
}

/// Keeps the session in the browser, in the cookie [`SESSION_DATA_COOKIE`]: signed with HMAC-SHA256 or encrypted with
/// ChaCha20-Poly1305, with its expiry, and bound to the session's id, as [`SealedStore`] seals pages' states. The
/// server keeps nothing, so any number of servers can answer any request.
///
/// Keys rotate as [`SealedStore`]'s do, and its keys may be the same: a session's cookie and a page's state token
/// cannot stand in for each other. A cookie that was changed is refused: the request is answered with 403, and the
/// cookie removed.
///
/// A cookie holds about 4 KB, so the session must stay small; a larger one is an internal error. A signed session can
/// be read by whoever has the browser; encrypt it when it holds anything the user should not see.
///
/// What the browser keeps, the server cannot take back: a cookie someone kept opens until it expires, after a logout
/// too. Keep the timeouts short, or the sessions on the server, when that matters.
///
/// Nor can it tell which sessions ended on their own (#181): [`take_expired`](SessionStore::take_expired) gives
/// none, as the server never sees a session again once its browser drops the cookie, or keeps it past its time without
/// coming back. And its [`take`](SessionStore::take) answers `true` to every call, as nothing on the server tells which
/// request took a session first: requests at once that end one session each hear that they took it.
#[derive(Debug)]
pub struct SealedSessionStore {
    sealed: SealedStore,
    limit: usize,
}

impl SealedSessionStore {
    /// A store whose cookies are signed, readable but not changeable by the user.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn signed(keys: Vec<SealingKey>) -> Self {
        Self {
            sealed: SealedStore::for_sessions(keys, false),
            limit: 4000,
        }
    }

    /// A store whose cookies are encrypted, neither readable nor changeable by the user.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn encrypted(keys: Vec<SealingKey>) -> Self {
        Self {
            sealed: SealedStore::for_sessions(keys, true),
            limit: 4000,
        }
    }

    /// The largest the cookie's value may be, in bytes; 4000 by default, as browsers keep cookies of up to 4096
    /// bytes, with their names.
    pub fn limit(mut self, bytes: usize) -> Self {
        self.limit = bytes;
        self
    }

    /// The key a session is sealed under: its id alone.
    fn key(id: &SessionId) -> StateKey {
        StateKey {
            session: id.clone(),
            instance: InstanceId(0),
            version: 0,
            tab: None,
        }
    }
}

impl SessionStore for SealedSessionStore {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        let cookie = self.sealed.seal(&Self::key(id), &session, ttl);
        let saved = if cookie.as_str().len() > self.limit {
            Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the session takes {} bytes in its cookie, more than the limit of {}: keep less in it, or keep \
                     it on the server",
                    cookie.as_str().len(),
                    self.limit
                ),
            ))
        } else {
            Ok(Some(cookie.as_str().to_owned()))
        };
        Box::pin(ready(saved))
    }

    /// Seals the session, as [`save`](Self::save) does, and never says [`Gone`](Replaced::Gone): the browser keeps the
    /// session, so the server does not know whether it was closed.
    fn replace<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Replaced>> {
        Box::pin(async move { self.save(id, session, ttl).await.map(Replaced::Kept) })
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        let opened = match carried {
            None => Ok(None),
            Some(cookie) => match self.sealed.open(id, &StateToken::new(cookie)) {
                Ok(stored) => Ok(stored.map(|stored| stored.state)),
                Err(error) => {
                    Err(Error::new(ErrorKind::Forbidden, "the session's cookie was changed").with_source(error))
                }
            },
        };
        Box::pin(ready(opened))
    }

    fn remove<'a>(&'a self, _id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(Ok(())))
    }
}

/// The session's data, read and changed through a context: what
/// [`PageContext::session`](crate::PageContext::session) and [`EventContext::session`](crate::EventContext::session)
/// give.
///
/// It holds the session while it lives, so it cannot be kept across an `.await`; take from it what is needed and let it
/// go. Changes are kept when the request is answered.
pub struct SessionGuard<'a, S> {
    session: MutexGuard<'a, RequestSession>,
    data: PhantomData<fn() -> S>,
}

impl<S: SessionData> Deref for SessionGuard<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        let mut data = self.session.data.iter();
        data.find_map(|(_, data)| data.as_any().downcast_ref())
            .expect("the guard was made for the session's data")
    }
}

impl<S: SessionData> DerefMut for SessionGuard<'_, S> {
    fn deref_mut(&mut self) -> &mut S {
        let mut data = self.session.data.iter_mut();
        data.find_map(|(_, data)| data.as_any_mut().downcast_mut())
            .expect("the guard was made for the session's data")
    }
}

impl<S: SessionData + fmt::Debug> fmt::Debug for SessionGuard<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

// What the application does with sessions.

/// The application's type of session data.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SessionType {
    id: TypeId,
    name: &'static str,
}

impl SessionType {
    pub(crate) fn of<S: SessionData>() -> Self {
        Self {
            id: TypeId::of::<S>(),
            name: type_name::<S>(),
        }
    }

    /// Whether it is `S`.
    pub(crate) fn is<S: SessionData>(&self) -> bool {
        self.id == TypeId::of::<S>()
    }
}

/// The application's types of session data: its own, and its modules', each under its name (#1875).
#[derive(Clone, Debug, Default)]
pub(crate) struct SessionTypes {
    pub(crate) own: Option<SessionType>,
    modules: Arc<[(&'static str, SessionType)]>,
}

/// Whose data of a session: the application's own for `None`, or the module's of a name (#1875).
type Owner = Option<&'static str>;

impl SessionTypes {
    /// # Panics
    ///
    /// When two modules share a name, or a type is given twice.
    pub(crate) fn new(own: Option<SessionType>, modules: Vec<(&'static str, SessionType)>) -> Self {
        let mut kept: Vec<(&'static str, SessionType)> = Vec::new();
        for (name, ty) in modules {
            if kept.iter().any(|(other, known)| *other == name && known.id == ty.id) {
                continue;
            }
            assert!(
                kept.iter().all(|(other, _)| *other != name),
                "two modules keep session data under the name `{name}`: see `AppBuilder::module_session`"
            );
            assert!(
                own.iter()
                    .chain(kept.iter().map(|(_, known)| known))
                    .all(|known| known.id != ty.id),
                "the session data `{}` of the module `{name}` is the application's or another module's too: see \
                 `AppBuilder::module_session`",
                ty.name
            );
            kept.push((name, ty));
        }
        Self {
            own,
            modules: kept.into(),
        }
    }

    /// Whose data `S` is; an error of kind [`Internal`](ErrorKind::Internal) when it is nobody's.
    pub(crate) fn owner<S: SessionData>(&self) -> Result<Owner> {
        if self.own.is_some_and(|ty| ty.is::<S>()) {
            return Ok(None);
        }
        if let Some((name, _)) = self.modules.iter().find(|(_, ty)| ty.is::<S>()) {
            return Ok(Some(name));
        }
        let message = match self.own {
            Some(ty) => format!(
                "the application's session data is `{}`, not `{}`",
                ty.name,
                type_name::<S>()
            ),
            None => "the application keeps no session data: give it its type with `AppBuilder::session`".to_owned(),
        };
        Err(Error::new(ErrorKind::Internal, message))
    }
}

/// The encoded data of a session, as its record keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct KeptData {
    /// The application's own; `None` when it is the default.
    own: Option<Vec<u8>>,
    /// The modules' by their names, in their order (#1875), without those that are the default.
    modules: Vec<(String, Vec<u8>)>,
}

impl KeptData {
    pub(crate) fn of(&self, owner: Owner) -> Option<&[u8]> {
        match owner {
            None => self.own.as_deref(),
            Some(name) => {
                let mut modules = self.modules.iter();
                modules.find(|(other, _)| other == name).map(|(_, data)| &**data)
            }
        }
    }

    fn set(&mut self, owner: Owner, data: Option<Vec<u8>>) {
        let Some(name) = owner else {
            self.own = data;
            return;
        };
        let place = self.modules.binary_search_by(|(other, _)| other.as_str().cmp(name));
        match (place, data) {
            (Ok(place), Some(data)) => self.modules[place].1 = data,
            (Ok(place), None) => drop(self.modules.remove(place)),
            (Err(place), Some(data)) => self.modules.insert(place, (name.to_owned(), data)),
            (Err(_), None) => {}
        }
    }

    fn len(&self) -> usize {
        let modules = self.modules.iter().map(|(_, data)| data.len());
        self.own.as_ref().map_or(0, Vec::len) + modules.sum::<usize>()
    }
}

/// The language and the encoded data of the session's record `saved`, as the store keeps it, for the session
/// listeners (#181); `None` when it does not read, or is of a newer format than this version reads (#233).
pub(crate) fn saved_parts(saved: &[u8]) -> Option<(Option<Language>, KeptData)> {
    match Record::decode(saved, SESSION_FORMAT) {
        Read::Known(record, _) => Some((record.language.as_deref().and_then(Language::parse), record.data)),
        Read::Newer(_) | Read::Unreadable(_) => None,
    }
}

/// The session's data, of type `S`, from `encoded` as [`saved_parts`] gives it: the default for `None`; `None` when it
/// does not read.
pub(crate) fn decode_data<S: SessionData>(encoded: Option<&[u8]>) -> Option<S> {
    match encoded {
        None => Some(S::default()),
        Some(bytes) => postcard::from_bytes(bytes).ok(),
    }
}

/// The session's data, of the application's type.
trait AnyData: Send + Sync {
    /// The data, encoded; `None` when it is the default, which there is no need to keep.
    fn kept(&self) -> Result<Option<Vec<u8>>>;

    fn as_any(&self) -> &dyn Any;

    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<S: SessionData> AnyData for S {
    fn kept(&self) -> Result<Option<Vec<u8>>> {
        let encode = |data: &S| {
            postcard::to_allocvec(data).map_err(|error| Error::internal("cannot encode the session's data", error))
        };
        let bytes = encode(self)?;
        Ok((bytes != encode(&S::default())?).then_some(bytes))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The newest format of a session's record (#233): the one Bails writes, unless the application pins an older one
/// with [`AppBuilder::session_format`](crate::AppBuilder::session_format), and the newest it reads. A record starts
/// with the number of its format, one byte; see [rolling deploys](self#rolling-deploys).
///
/// - 1: when the session was first kept and last written, the language the user chose, the application's data, the
///   calls kept for the next page (#63) and the download tickets the session spent (#179).
/// - 2: what the browser told of itself (#186), besides.
/// - 3: the destination remembered for the browser to go on to (#270), besides.
/// - 4: the style of the session's pages (#245), besides.
/// - 5: how the server slows the session down (#419), besides.
/// - 6: the messages and values kept for the next page the browser shows (#278), besides; a format before it keeps
///   none.
/// - 7: the data of the application's modules (#1875), besides; a format before it keeps none.
///
/// A release that brings a new format is deployed in two steps on several servers (see
/// [rolling deploys](self#rolling-deploys)): with [`AppBuilder::session_format`](crate::AppBuilder::session_format)
/// pinned to 2 until every server runs the version that reads 3, then without the pin. While it is pinned to 2, no
/// destination is remembered: [`EventContext::intercept`](crate::EventContext::intercept) and its kin send the browser
/// to their page, and the page it was going to is forgotten.
pub const SESSION_FORMAT: u8 = 7;

/// The most messages and values a session keeps for the next page the browser shows (#278).
pub(crate) const NEXT_PAGE_VALUES: usize = 64;

/// What a page's load reads of the session and a handler may change (#1697): the application's data, encoded, and the
/// values kept for the next page.
#[derive(PartialEq)]
pub(crate) struct ReadByLoad {
    data: KeptData,
    next: Vec<(String, serde_json::Value)>,
}

/// A message or value kept under its key for the next page the browser shows (#278).
#[derive(Debug)]
struct NextValue {
    key: String,
    value: serde_json::Value,
    /// Whether the session's record kept it when the request came, so a logout drops it.
    found: bool,
    /// Whether a page of the request showed it, so it is not kept past it.
    shown: bool,
    /// Whether the page's data was loaded with it (#1861), so the answer shows it when it renders the page.
    read: bool,
}

/// A session as its store keeps it: its fields, each with the format it came in, are written and read by
/// [`encode`](Self::encode) and [`decode`](Self::decode), in the order they came, but the modules' data, which follow
/// the application's so that [`is_blank`] finds them.
#[derive(Clone, Debug, PartialEq)]
struct Record {
    /// When it was first kept, in milliseconds since the Unix epoch: for its absolute timeout.
    created: u64,
    /// When it was last written: for its idle timeout.
    seen: u64,
    /// The language the user chose.
    language: Option<String>,
    /// The application's data, and its modules' (#1875).
    data: KeptData,
    /// The calls kept for the next page the browser shows (#63), as JSON; `None` when there are none.
    calls: Option<String>,
    /// The ids of the download tickets the session spent (#179), each with when the ticket expires, in milliseconds
    /// since the Unix epoch: kept until then, so a ticket is spent once.
    spent: Vec<(u64, [u8; 16])>,
    /// What the browser told of itself (#186), when a page asked.
    client: Option<ClientInfo>,
    /// Where the browser goes on to once the page it was sent to is done with it (#270): a path of the application's
    /// with its query.
    destination: Option<String>,
    /// The style of the session's pages (#245).
    style: Option<String>,
    /// How the server slows the session down (#419); `None` when nothing does.
    slowdown: Option<crate::slowdown::Slowdown>,
    /// The messages and values kept for the next page the browser shows (#278), as JSON; `None` when there are none.
    next: Option<String>,
}

impl Record {
    /// The record as a store keeps it (#233): the number of `format`, one byte, then the fields of that format, each encoded with `postcard`. A field newer than `format` is left out.
    fn encode(&self, format: u8) -> Result<Bytes> {
        debug_assert!((1..=SESSION_FORMAT).contains(&format), "format {format}");
        let mut fields = Writer {
            format,
            bytes: vec![format],
        };
        fields.write(1, &self.created)?;
        fields.write(1, &self.seen)?;
        fields.write(1, &self.language)?;
        fields.write(1, &self.data.own)?;
        fields.write(7, &self.data.modules)?;
        fields.write(1, &self.calls)?;
        fields.write(1, &self.spent)?;
        fields.write(2, &self.client)?;
        fields.write(3, &self.destination)?;
        fields.write(4, &self.style)?;
        fields.write(5, &self.slowdown)?;
        fields.write(6, &self.next)?;
        Ok(Bytes::from(fields.bytes))
    }

    /// The record `bytes` holds, as a version of Bails whose newest format is `newest` reads it (#233). A record of a
    /// newer format is not read at all, whatever follows its first byte; the fields that came after a record's format
    /// take their defaults.
    fn decode(bytes: &[u8], newest: u8) -> Read {
        let (format, rest) = match bytes.split_first() {
            None | Some((0, _)) => return Read::Unreadable("it names no format".into()),
            Some((&format, _)) if format > newest => return Read::Newer(format),
            Some((&format, rest)) => (format, rest),
        };
        let mut fields = Reader { format, rest };
        match Self::read(&mut fields) {
            Ok(record) if fields.rest.is_empty() => Read::Known(Box::new(record), format),
            Ok(_) => Read::Unreadable(format!("bytes are left after the fields of format {format}")),
            Err(error) => Read::Unreadable(format!("its fields do not fit format {format}: {error}")),
        }
    }

    fn read(fields: &mut Reader<'_>) -> postcard::Result<Self> {
        Ok(Self {
            created: fields.read(1)?,
            seen: fields.read(1)?,
            language: fields.read(1)?,
            data: KeptData {
                own: fields.read(1)?,
                modules: fields.read(7)?,
            },
            calls: fields.read(1)?,
            spent: fields.read(1)?,
            client: fields.read(2)?,
            destination: fields.read(3)?,
            style: fields.read(4)?,
            slowdown: fields.read(5)?,
            next: fields.read(6)?,
        })
    }
}

/// What a session's record, as a store keeps it, reads as (#233).
#[derive(Debug)]
enum Read {
    /// A record of a format this version knows: the record, and the format it was written in.
    Known(Box<Record>, u8),
    /// A record of a newer format than this version knows, which it leaves alone.
    Newer(u8),
    /// A record that does not read: one that names no format, or whose fields do not fit the format it names.
    Unreadable(String),
}

/// Writes the fields of a record of `format` (#233).
struct Writer {
    format: u8,
    bytes: Vec<u8>,
}

impl Writer {
    /// Writes `value`, a field that came in the format `since`; nothing for an older format.
    fn write<T: Serialize>(&mut self, since: u8, value: &T) -> Result<()> {
        if self.format >= since {
            self.bytes = postcard::to_extend(value, std::mem::take(&mut self.bytes))
                .map_err(|error| Error::internal("cannot encode the session", error))?;
        }
        Ok(())
    }
}

/// Reads the fields of a record of `format` (#233).
struct Reader<'a> {
    format: u8,
    rest: &'a [u8],
}

impl Reader<'_> {
    /// The next field, which came in the format `since`: its default in a record of an older format.
    fn read<T: DeserializeOwned + Default>(&mut self, since: u8) -> postcard::Result<T> {
        if self.format < since {
            return Ok(T::default());
        }
        let (value, rest) = postcard::take_from_bytes(self.rest)?;
        self.rest = rest;
        Ok(value)
    }
}

/// How many spent download tickets a session keeps at most (#179).
const SPENT_LIMIT: usize = 64;

/// The session of the request being answered.
pub(crate) struct RequestSession {
    types: SessionTypes,
    /// The id the browser sent, in its cookie, signed with the application's secret (#236).
    sent: Option<SessionId>,
    /// Whether the session's id is the one sent: the store keeps a record of it that lives, or kept none, as its cookie
    /// says (#236).
    adopted: bool,
    /// Whether the cookie of the id adopted says that the store keeps a record of it.
    sent_kept: bool,
    /// Whether the cookie of the id adopted was signed with a secret the application used before, so it gets one
    /// signed with the current secret.
    resign: bool,
    /// The session's id: the one sent, or a new one.
    id: SessionId,
    /// What the store keeps for the id sent.
    stored: Option<Record>,
    /// The format the record the store keeps was written in (#233); 0 for none.
    stored_format: u8,
    /// Whether the store keeps a record of the id sent of a newer format than this version reads (#233): the request
    /// leaves it alone, and the old id's pages too, under a new id.
    left_alone: bool,
    /// Whether the request brought the session's cookie, of a store in the browser.
    carried: bool,
    /// The data a context asked for, of the application and of its modules.
    data: Vec<(Owner, Box<dyn AnyData>)>,
    /// The language the user chose.
    language: Option<Language>,
    /// The style of the session's pages (#245).
    style: Option<crate::Style>,
    /// How the server slows the session down (#419).
    slowdown: crate::slowdown::Slowdown,
    /// Whether a login renewed the session, or a logout ended it, so it has a new id.
    moved: bool,
    /// Whether the request found a record of the session that lives, under the id it adopted.
    found: bool,
    /// Whether a logout ended the session.
    logged_out: bool,
    /// The id whose record the request found ended, when it took it from the store, and why (#181): the session
    /// listeners hear of it.
    found_ended: Option<(SessionId, SessionEnd)>,
    /// The calls kept for the next page the browser shows (#63).
    calls: Vec<Call>,
    /// The messages and values kept for the next page the browser shows (#278), oldest first.
    next: Vec<NextValue>,
    /// The download tickets the session spent (#179), with when each expires.
    spent: Vec<(u64, [u8; 16])>,
    /// Whether the request spent a ticket, which the session keeps whatever its answer.
    spends: bool,
    /// What the browser told of itself (#186).
    client: Option<ClientInfo>,
    /// Where the browser goes on to once the page it was sent to is done with it (#270).
    destination: Option<String>,
    /// Whether the request remembered the destination as it failed, as a refusal mapped to an intercept does: the
    /// session keeps it whatever the answer, as the session was before with the destination besides.
    remembers: bool,
    /// Whether the request renews the session even when nothing changed, as the session guard's keep-alive (#793).
    touched: bool,
    /// Whether the request leaves the session's idle timeout as it is, as one that asks whether lazy panels' content is
    /// ready (#1588).
    untimed: bool,
    /// The user a login renewed the session for (#578), as the application names them: the store claims the new id
    /// for them.
    claim: Option<String>,
    /// What the handlers asked of the sign-in that outlasts the session (#1127).
    sign_in: Option<Asked>,
    /// Whether the browser gets no cookie of a new session the store keeps nothing of, as for a stateless page (#1381).
    unstarted: bool,
}

impl RequestSession {
    /// A session with a new id, which the request may adopt the sent one in place of.
    fn new(types: SessionTypes, carried: bool) -> Self {
        Self {
            types,
            id: SessionId::generate(),
            sent: None,
            adopted: false,
            sent_kept: false,
            resign: false,
            stored: None,
            stored_format: 0,
            left_alone: false,
            carried,
            data: Vec::new(),
            language: None,
            style: None,
            slowdown: crate::slowdown::Slowdown::default(),
            moved: false,
            found: false,
            logged_out: false,
            found_ended: None,
            calls: Vec::new(),
            next: Vec::new(),
            spent: Vec::new(),
            spends: false,
            client: None,
            destination: None,
            remembers: false,
            touched: false,
            untimed: false,
            claim: None,
            sign_in: None,
            unstarted: false,
        }
    }

    /// Whether the browser gets no cookie of a new session the store keeps nothing of (#1381).
    pub(crate) fn set_unstarted(&mut self, unstarted: bool) {
        self.unstarted = unstarted;
    }

    /// Renews the session at the end of the request, even when nothing changed in it (#793).
    pub(crate) fn touch(&mut self) {
        self.touched = true;
    }

    /// Leaves the session's idle timeout as it is at the end of the request, unless the request changed the session
    /// (#1588).
    pub(crate) fn leave_time(&mut self) {
        self.untimed = true;
    }

    /// Whether the request found a record of the session that lives.
    pub(crate) fn found(&self) -> bool {
        self.found
    }

    /// The session's id, which a login or a logout changes.
    pub(crate) fn id(&self) -> &SessionId {
        &self.id
    }

    /// Whether the store keeps the session, as the request found it (#13).
    pub(crate) fn kept(&self) -> bool {
        self.stored.is_some()
    }

    /// Whether the request brought a session: its id, in its cookie, signed with the application's secret, and with a
    /// record in the store that lives when its cookie says the store keeps one (#236).
    pub(crate) fn brought(&self) -> bool {
        self.adopted
    }

    /// Whether the browser keeps the session as it is now, though the request fails: the request brought it, and did
    /// not give it a new id (#291).
    pub(crate) fn outlives_failure(&self) -> bool {
        self.adopted && !self.moved
    }

    /// Whether the session the request's cookie named ended without this request: its record is gone or expired.
    pub(crate) fn ended(&self) -> bool {
        self.sent.is_some() && !self.adopted && !self.left_alone
    }

    /// Takes the id the browser sent as the session's.
    fn adopt(&mut self, sent: SentId) {
        self.id = sent.id;
        self.adopted = true;
        self.sent_kept = sent.kept;
        self.resign = sent.key != 0;
    }

    /// Whether a login or a logout gave the session a new id in this request, so the page's tokens are no longer
    /// those of the session: the browser must go on to a page (#10).
    pub(crate) fn moved(&self) -> bool {
        self.moved
    }

    /// The language the user chose.
    pub(crate) fn language(&self) -> Option<&Language> {
        self.language.as_ref()
    }

    pub(crate) fn set_language(&mut self, language: Option<Language>) {
        self.language = language;
    }

    /// The style of the session's pages (#245).
    pub(crate) fn style(&self) -> Option<&crate::Style> {
        self.style.as_ref()
    }

    pub(crate) fn set_style(&mut self, style: Option<crate::Style>) {
        self.style = style;
    }

    /// How the server slows the session down (#419).
    pub(crate) fn slowdown(&self) -> crate::slowdown::Slowdown {
        self.slowdown
    }

    pub(crate) fn set_slowdown(&mut self, slowdown: crate::slowdown::Slowdown) {
        self.slowdown = slowdown;
    }

    /// A new id, with the same data.
    pub(crate) fn renew(&mut self) {
        self.id = SessionId::generate();
        self.moved = true;
    }

    /// A new id, with the same data, for the login of `user` (#578).
    pub(crate) fn renew_for(&mut self, user: &str) {
        self.renew();
        self.claim = Some(user.to_owned());
    }

    /// A new id, and nothing kept.
    pub(crate) fn end(&mut self) {
        self.renew();
        self.logged_out = true;
        self.stored = None;
        self.data.clear();
        self.language = None;
        self.style = None;
        self.slowdown = crate::slowdown::Slowdown::default();
        self.calls.clear();
        // What this request kept for the next page stays, as its calls do (#278): the page after a logout shows it.
        self.next.retain(|value| !value.found);
        self.client = None;
        self.destination = None;
        self.remembers = false;
        self.claim = None;
        self.sign_in = Some(Asked::Leave);
    }

    /// Keeps a sign-in of `user` that outlasts the session (#1127).
    pub(crate) fn stay_signed_in(&mut self, user: &str) {
        self.sign_in = Some(Asked::Stay(user.to_owned()));
    }

    /// Forgets the sign-in the browser kept, and keeps the session.
    pub(crate) fn forget_sign_in(&mut self) {
        self.sign_in = Some(Asked::Leave);
    }

    /// What the handlers asked of the sign-in that outlasts the session, once.
    pub(crate) fn take_sign_in(&mut self) -> Option<Asked> {
        self.sign_in.take()
    }

    /// The id whose record the request found ended, and took from the store, and why (#181), once.
    pub(crate) fn take_found_ended(&mut self) -> Option<(SessionId, SessionEnd)> {
        self.found_ended.take()
    }

    /// What the browser told of itself (#186), when a page of the session asked.
    pub(crate) fn client_info(&self) -> Option<&ClientInfo> {
        self.client.as_ref()
    }

    /// Keeps `client` as what the browser told of itself, in place of what it told before (#186).
    pub(crate) fn set_client_info(&mut self, client: ClientInfo) {
        self.client = Some(client);
    }

    /// Keeps `calls` for the next page the browser shows, after those kept already (#63).
    pub(crate) fn keep_calls(&mut self, calls: Vec<Call>) {
        self.calls.extend(calls);
    }

    /// The calls kept for the next page the browser shows, which this answer makes: none are kept any longer.
    pub(crate) fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    /// Keeps `value` under `key` for the next page the browser shows, after those kept already (#278); past
    /// [`NEXT_PAGE_VALUES`], the oldest go.
    pub(crate) fn keep_for_next_page(&mut self, key: String, value: serde_json::Value) {
        self.next.push(NextValue {
            key,
            value,
            found: false,
            shown: false,
            read: false,
        });
        let over = self.next.len().saturating_sub(NEXT_PAGE_VALUES);
        if over > 0 {
            tracing::debug!(
                dropped = over,
                "too many values are kept for the next page, so the oldest go"
            );
            self.next.drain(..over);
        }
    }

    /// The values kept under `key` for the next page the browser shows (#278), oldest first, which this request shows:
    /// they are not kept past it.
    pub(crate) fn show_next_page(&mut self, key: &str) -> Vec<serde_json::Value> {
        self.next
            .iter_mut()
            .filter(|value| value.key == key)
            .map(|value| {
                value.shown = true;
                value.value.clone()
            })
            .collect()
    }

    /// The values kept under `key` for the next page the browser shows, oldest first, which the page's data is loaded
    /// with (#1861): not kept past this request when its answer [renders](Self::renders) the page.
    pub(crate) fn read_next_page(&mut self, key: &str) -> Vec<serde_json::Value> {
        self.next
            .iter_mut()
            .filter(|value| value.key == key)
            .map(|value| {
                value.read = true;
                value.value.clone()
            })
            .collect()
    }

    /// How many values are kept under `key` for the next page that no page of this request showed.
    pub(crate) fn unshown_next_page(&self, key: &str) -> usize {
        let kept = self.next.iter().filter(|value| value.key == key);
        kept.filter(|value| !value.shown && !value.read).count()
    }

    /// The answer renders the page, or components of it: it shows what the page's data was loaded with (#1861).
    pub(crate) fn renders(&mut self) {
        for value in &mut self.next {
            value.shown |= value.read;
        }
    }

    /// Keeps the values at `places` among those under `key` no longer than this request, which shows them.
    pub(crate) fn take_next_page(&mut self, key: &str, places: &[usize]) {
        let kept = self.next.iter_mut().filter(|value| value.key == key);
        for (_, value) in kept.enumerate().filter(|(place, _)| places.contains(place)) {
            value.shown = true;
        }
    }

    /// The values kept under `key` for the next page the browser shows (#278), oldest first, those this request showed
    /// already as well; they stay kept.
    pub(crate) fn peek_next_page(&self, key: &str) -> Vec<serde_json::Value> {
        self.next
            .iter()
            .filter(|value| value.key == key)
            .map(|value| value.value.clone())
            .collect()
    }

    /// Remembers `destination` as where the browser goes on to (#270), in place of the one remembered before, the
    /// newest standing, when it is a path of the application's, below its `base` path (#199) when it has one (see
    /// [`is_destination_under`](security::is_destination_under)): `false`, and nothing remembered, when it is not.
    /// `whatever` keeps it whatever the request's answer, as for a refusal mapped to an intercept.
    pub(crate) fn remember(&mut self, destination: String, whatever: bool, base: Option<&BasePath>) -> bool {
        if !security::is_destination_under(&destination, base) {
            tracing::debug!("a destination that is not a path of the application's is not remembered");
            return false;
        }
        self.destination = Some(destination);
        self.remembers |= whatever;
        true
    }

    /// Takes the destination remembered (#270), when it is a path of the application's still, below its `base` path
    /// (#199) when it has one: none is remembered any longer, whatever it was.
    pub(crate) fn take_destination(&mut self, base: Option<&BasePath>) -> Option<String> {
        let destination = self.destination.take()?;
        if security::is_destination_under(&destination, base) {
            Some(destination)
        } else {
            tracing::debug!("the destination the session kept is not a path of the application's, so it is dropped");
            None
        }
    }

    /// Forgets the destination remembered (#270).
    pub(crate) fn clear_destination(&mut self) {
        self.destination = None;
    }

    /// Spends the download ticket `id`, which expires at `expires`, at `now`, both in milliseconds since the Unix epoch
    /// (#179): `false` when the session spent it before. The session keeps it until it expires, whatever the answer, and
    /// keeps the last [`SPENT_LIMIT`] alone, so a page that downloads in a loop does not grow the session's record: one
    /// forgotten early lets the session download again what it could order again anyway.
    pub(crate) fn spend(&mut self, id: [u8; 16], expires: u64, now: u64) -> bool {
        self.spent.retain(|(until, _)| *until > now);
        if self.spent.iter().any(|(_, spent)| *spent == id) {
            return false;
        }
        if self.spent.len() >= SPENT_LIMIT {
            self.spent.drain(..=self.spent.len() - SPENT_LIMIT);
        }
        self.spent.push((expires, id));
        self.spends = true;
        true
    }

    /// The bytes of the application's data of the session as the store would keep it now, 0 for none or the default:
    /// what the debug bar of an application in development shows (#184). Data the request changed is encoded again.
    pub(crate) fn data_size(&self) -> usize {
        self.kept_data().map_or(0, |data| data.len())
    }

    /// The data as the store would keep it now: what the request read is encoded again, for it may have changed.
    pub(crate) fn kept_data(&self) -> Result<KeptData> {
        let mut kept = self
            .stored
            .as_ref()
            .map(|record| record.data.clone())
            .unwrap_or_default();
        for (owner, data) in &self.data {
            kept.set(*owner, data.kept()?);
        }
        Ok(kept)
    }

    /// What a page's load reads of the session, as it is now (#1697).
    pub(crate) fn read_by_load(&self) -> Result<ReadByLoad> {
        let next = self.next.iter().map(|next| (next.key.clone(), next.value.clone()));
        Ok(ReadByLoad {
            data: self.kept_data()?,
            next: next.collect(),
        })
    }

    /// Decodes the data `S` from what the store keeps the first time it is asked for, or makes the default.
    fn read_data<S: SessionData>(&mut self) -> Result<()> {
        let owner = self.types.owner::<S>()?;
        if self.data.iter().any(|(other, _)| *other == owner) {
            return Ok(());
        }
        let stored = self.stored.as_ref().and_then(|record| record.data.of(owner));
        let data = stored.map_or_else(S::default, |bytes| {
            postcard::from_bytes(bytes).unwrap_or_else(|error| {
                tracing::debug!(
                    "the session's data no longer fits `{}`, so it starts anew: {error}",
                    type_name::<S>()
                );
                S::default()
            })
        });
        self.data.push((owner, Box::new(data)));
        Ok(())
    }

    /// Takes `data` as the application's own, in place of what the session has.
    fn set_own_data(&mut self, data: Box<dyn AnyData>) {
        self.data.retain(|(owner, _)| owner.is_some());
        self.data.push((None, data));
    }
}

/// What names a session to the application without being its id (#66): a keyed hash of the id, made with the
/// application's [secret](crate::AppBuilder::secret), the same for the whole session and another once a login renews
/// its id. The application keeps it where it keeps something of the session, such as an upload, and compares it with
/// the key of a later request: [`PageContext::session_key`](crate::PageContext::session_key) and its kin. Unlike the
/// id, the cookie's secret, it does not let anyone act as the session.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SessionKey(String);

impl SessionKey {
    pub(crate) fn new(key: String) -> Self {
        Self(key)
    }

    /// The key as text: 43 characters of URL-safe base64.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The session of the request being answered, which its contexts share.
pub(crate) struct SessionCell {
    session: Mutex<RequestSession>,
    /// The application's secret, which the session's key is made with.
    secret: [u8; 32],
    /// Whether the request keeps the session it makes when it brings none: a page's or an event's does, a resource's
    /// does not.
    keeps_new: bool,
    /// The cookies the request's handlers set, which its answer gets (#239).
    cookies: crate::cookie::AnswerCookies,
    /// The rows the request's providers counted (#1822).
    counts: crate::data::Counts,
    /// The status and the headers the request's page gives its answer (#1122).
    page_answer: crate::page_answer::PageAnswer,
    /// What the answer does with the sign-in's cookie (#1127).
    sign_in: SignInCell,
    /// Whether the request's code read the session, so no cache shares its answer (#1381).
    read: AtomicBool,
}

impl SessionCell {
    /// The rows the request's providers counted.
    pub(crate) fn counts(&self) -> &crate::data::Counts {
        &self.counts
    }

    pub(crate) fn new(session: RequestSession) -> Self {
        Self {
            session: Mutex::new(session),
            secret: [0; 32],
            keeps_new: false,
            cookies: crate::cookie::AnswerCookies::default(),
            counts: crate::data::Counts::default(),
            page_answer: Default::default(),
            sign_in: SignInCell::default(),
            read: AtomicBool::new(false),
        }
    }

    /// Keeps the answer out of the caches users share (#1381).
    pub(crate) fn mark_read(&self) {
        self.read.store(true, Ordering::Relaxed);
    }

    /// Whether the answer is of this session: the request's code read it, or the store keeps it (#1381).
    pub(crate) fn is_personal(&self) -> bool {
        self.read.load(Ordering::Relaxed) || self.lock().found()
    }

    /// The same cell, whose request's handlers set `cookies` on its answer (#239).
    pub(crate) fn answering(mut self, cookies: crate::cookie::AnswerCookies) -> Self {
        self.cookies = cookies;
        self
    }

    /// The cookies the request's handlers set, which its answer gets (#239).
    pub(crate) fn cookies(&self) -> &crate::cookie::AnswerCookies {
        &self.cookies
    }

    /// The same cell, whose answer does `answered` with the sign-in's cookie (#1127).
    pub(crate) fn signed_in(mut self, answered: Answered) -> Self {
        self.sign_in = SignInCell::new(answered);
        self
    }

    /// What the answer does with the sign-in's cookie (#1127).
    pub(crate) fn sign_in(&self) -> &SignInCell {
        &self.sign_in
    }

    /// The status and the headers the request's page gives its answer (#1122).
    pub(crate) fn page_answer(&self) -> &crate::page_answer::PageAnswer {
        &self.page_answer
    }

    /// The same cell, whose session's key is made with `secret`; `keeps_new` when the request keeps the session it
    /// makes when it brings none.
    pub(crate) fn keyed(mut self, secret: [u8; 32], keeps_new: bool) -> Self {
        self.secret = secret;
        self.keeps_new = keeps_new;
        self
    }

    /// The session's key (#66); `None` when the request brought no session and keeps none.
    pub(crate) fn key(&self) -> Option<SessionKey> {
        self.mark_read();
        let mut session = self.lock();
        // The application may keep the key, so its session goes on (#1381).
        session.unstarted = false;
        (session.brought() || self.keeps_new)
            .then(|| SessionKey(crate::app::security::session_key(&self.secret, session.id())))
    }

    /// The session's key, as [`key`](Self::key) gives it, for code that may hold a guard of the session: an error while it
    /// lives (#1876).
    pub(crate) fn key_beside_guards(&self) -> Result<Option<SessionKey>> {
        drop(self.borrow()?);
        Ok(self.key())
    }

    /// The key of the page `instance` of the session (#13).
    pub(crate) fn page_key(&self, instance: InstanceId) -> crate::push::PageKey {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::page_key(&self.secret, &session, instance)
    }

    /// The token of the page `instance`'s subscription to `topic` (#13), signed for the session as it is now: kept in
    /// the store or not; and for the page's `mount` and the parameters' part `params` of its tokens (#297).
    pub(crate) fn push_token(
        &self,
        instance: InstanceId,
        mount: crate::app::routes::MountId,
        params: &str,
        topic: &crate::push::Topic,
    ) -> String {
        let session = self.lock();
        let kept = session.stored.is_some() && !session.moved;
        let key = SessionKey(crate::app::security::session_key(&self.secret, session.id()));
        crate::app::security::push_token(&self.secret, &key, instance, kept, mount, params, topic)
    }

    /// The session's request token, which a form writes for a post without the client (#131), masked with `pad`, the
    /// answer's (#210).
    pub(crate) fn request_token(&self, pad: &[u8; crate::app::security::REQUEST_PAD_LEN]) -> String {
        crate::app::security::masked_request_token(&self.secret, self.lock().id(), pad)
    }

    /// The keys that let the links of the page `instance` send their events to it without the client (#131), for the
    /// session's id as it is now: one render's links, or one link's check, within the request. The session's key is
    /// derived once for all of them (#168).
    pub(crate) fn link_keys(&self, instance: InstanceId) -> crate::app::security::LinkKeys {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::LinkKeys::new(&self.secret, &session, instance)
    }

    /// The keys of the session's renders (#176).
    pub(crate) fn render_keys(&self) -> crate::app::security::RenderKeys {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::RenderKeys::new(&self.secret, &session)
    }

    /// The grant that lets the file field whose control is named `control`, on the page `instance`, bring files
    /// within `limits` (#177).
    pub(crate) fn file_grant(&self, instance: InstanceId, control: &str, limits: &str) -> String {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::file_grant(&self.secret, &session, instance, control, limits)
    }

    /// The grant that lets the events of the form at `form`, of the page mounted at `mount`, bring as much as `limits`
    /// (#1584).
    pub(crate) fn form_grant(&self, mount: crate::app::routes::MountId, form: &str, limits: &str) -> String {
        let session = SessionKey(crate::app::security::session_key(&self.secret, self.lock().id()));
        crate::app::security::form_grant(&self.secret, &session, mount, form, limits)
    }

    /// The session, for the application, which never asks while a guard lives.
    pub(crate) fn lock(&self) -> MutexGuard<'_, RequestSession> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session, for a context that may have lent a guard of it: an error while the guard lives.
    pub(crate) fn borrow(&self) -> Result<MutexGuard<'_, RequestSession>> {
        match self.session.try_lock() {
            Ok(session) => Ok(session),
            Err(TryLockError::Poisoned(poisoned)) => Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => Err(Error::new(
                ErrorKind::Internal,
                "the session is in use: let its guard go before asking for it again",
            )),
        }
    }

    /// The session's data, for a context. An error when the application's data is not an `S`, or a guard of it lives
    /// still.
    pub(crate) fn data<S: SessionData>(&self) -> Result<SessionGuard<'_, S>> {
        self.mark_read();
        let mut session = self.borrow()?;
        session.read_data::<S>()?;
        Ok(SessionGuard {
            session,
            data: PhantomData,
        })
    }
}

/// What the application does with sessions: where it keeps them, their type and their timeouts.
pub(crate) struct Sessions {
    pub(crate) store: Box<dyn SessionStore>,
    pub(crate) types: SessionTypes,
    pub(crate) idle: Duration,
    pub(crate) absolute: Duration,
    /// The application's secrets the session id's cookie is signed with (#236): the current one, which signs, then
    /// those it used before, which still open.
    pub(crate) secrets: Vec<[u8; 32]>,
    /// The names of the session's cookies (#236, #199).
    pub(crate) cookies: SessionCookies,
    /// The format the records are written in (#233): [`SESSION_FORMAT`], unless the application pinned an older one.
    pub(crate) format: u8,
    /// Whether a record of a newer format was found, which is logged once (#233).
    pub(crate) newer_found: AtomicBool,
    /// How long the pages of a session that ended on its own are set aside for its user's next login (#578), with
    /// [`AppBuilder::resumable_pages`](crate::AppBuilder::resumable_pages).
    pub(crate) resume: Option<Duration>,
}

/// The names of the cookies of an application's session: the id's and the data's of a session kept in the browser, with
/// the `__Host-` prefix in production (#236), and the application's base path after a `.` when it has one (#199):
/// `__Host-bails-session.shop`, so each application of a host has its own session.
#[derive(Clone, Debug)]
pub(crate) struct SessionCookies {
    id: Box<str>,
    data: Box<str>,
}

impl SessionCookies {
    /// The names, with the `__Host-` prefix when `host`, and for the application under `base`.
    pub(crate) fn new(host: bool, base: Option<&BasePath>) -> Self {
        let (id, data) = if host {
            (HOST_SESSION_COOKIE, HOST_SESSION_DATA_COOKIE)
        } else {
            (SESSION_COOKIE, SESSION_DATA_COOKIE)
        };
        match base {
            Some(base) => {
                let suffix = base.cookie_suffix();
                Self {
                    id: format!("{id}.{suffix}").into(),
                    data: format!("{data}.{suffix}").into(),
                }
            }
            None => Self {
                id: id.into(),
                data: data.into(),
            },
        }
    }

    /// The name of the session id's cookie.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// The name of the cookie of a session kept in the browser.
    pub(crate) fn data(&self) -> &str {
        &self.data
    }
}

/// What the end of a request does with its session, worked out while the session is held.
pub(crate) struct Closing {
    id: SessionId,
    write: Write,
    /// The id the browser sent, when its session ended or moved to a new id: what was kept for it goes.
    ended: Option<SessionId>,
    /// The id the browser sent, when the request did not adopt it as its record ended (#236): its pages' states go.
    dropped: Option<SessionId>,
    /// Whether the browser gets the id's cookie.
    send_id: bool,
    /// Whether the store keeps a record of the session once the request wrote it, as the id's cookie says (#236).
    kept: bool,
    /// Whether the session's cookie the browser brought no longer fits, so it goes unless a new one takes its place.
    drop_carried: bool,
    /// What the session listeners hear of the request (#181).
    told: Told,
    /// The keyed hash of the user a login renewed the session for, with resumable pages (#578): the state store claims
    /// the session's new id for them.
    claim: Option<String>,
}

/// What a request did to its session that the session listeners hear (#181), once the session was written.
#[derive(Default)]
pub(crate) struct Told {
    /// The session's id and its record as the store keeps it now, when the request wrote it.
    pub(crate) saved: Option<(SessionId, Bytes)>,
    /// Whether the store kept the session for the first time.
    pub(crate) created: bool,
    /// The id a login moved the session from, when the store kept it under that id.
    pub(crate) renewed: Option<SessionId>,
    /// Whether the session keeps another language than it did.
    pub(crate) language_changed: bool,
    /// The id a logout ended, when the store kept a record of it, which this request took.
    pub(crate) logged_out: Option<SessionId>,
}

/// What a request's end did with its session: the `Set-Cookie` headers of its answer, and what the session listeners
/// hear (#181).
#[derive(Default)]
pub(crate) struct Closed {
    pub(crate) cookies: Vec<HeaderValue>,
    pub(crate) told: Told,
    /// Whether the session the request found ended before the request did, by a logout or a login beside it or with its
    /// time, so nothing the request did to it is kept (#1660).
    pub(crate) too_late: bool,
}

enum Write {
    Nothing,
    /// A session the store keeps nothing of yet.
    Save(Bytes, Duration),
    /// The session the request found, under its id: only while the store keeps it still (#1660).
    Replace(Bytes, Duration),
    /// The session the request found, under the new id of a login: only when this request ends it under the old one
    /// (#1660).
    Move(Bytes, Duration),
}

impl Closing {
    /// The id the browser sent, when a login or a logout gave the session a new one (#13).
    pub(crate) fn ended(&self) -> Option<&SessionId> {
        self.ended.as_ref()
    }

    /// Whether the store keeps the session once the request is done.
    pub(crate) fn kept(&self) -> bool {
        self.kept
    }
}

impl Sessions {
    /// The name of the session id's cookie: with the `__Host-` prefix in production (#236), and the base path (#199).
    pub(crate) fn id_cookie(&self) -> &str {
        self.cookies.id()
    }

    /// The name of the cookie of a session kept in the browser: with the `__Host-` prefix in production (#236), and the
    /// base path (#199).
    pub(crate) fn data_cookie(&self) -> &str {
        self.cookies.data()
    }

    /// The session id the request's cookie holds, when the application signed it (#236); `None` for a cookie of
    /// another form, one signed with another secret, or one of the bare name in production.
    pub(crate) fn sent(&self, headers: &HeaderMap) -> Option<SentId> {
        cookie(headers, self.id_cookie()).and_then(|value| security::read_session_id_cookie(&self.secrets, value))
    }

    /// The session the request brings: its id, and what the store keeps for it. An error when the store fails, or the
    /// session's cookie was changed: the request is then answered with that error.
    ///
    /// The request adopts the id the browser sent (#236) only when the application signed its cookie, and the store
    /// keeps a record of it that lives, or kept none, as the cookie says. Else the session gets a new id: when the
    /// cookie says the store kept a record that it no longer keeps, as it expired, was taken or evicted, and when the
    /// record expired by the application's clock, or no longer fits; the store forgets that record, and the states of
    /// the old id's pages go at the end of the request.
    pub(crate) async fn open(&self, headers: &HeaderMap) -> (RequestSession, Result<()>) {
        let sent = self.sent(headers);
        let carried = cookie(headers, self.data_cookie()).filter(|value| !value.is_empty());
        let mut session = RequestSession::new(self.types.clone(), carried.is_some());
        let Some(sent) = sent else {
            return (session, Ok(()));
        };
        session.sent = Some(sent.id.clone());
        let bytes = match self.store.load(&sent.id, carried).await {
            Ok(Some(bytes)) => bytes,
            // The record its cookie names ended: the session starts anew, under a new id.
            Ok(None) if sent.kept => return (session, Ok(())),
            Ok(None) => {
                session.adopt(sent);
                return (session, Ok(()));
            }
            Err(error) => {
                session.adopt(sent);
                return (session, Err(error));
            }
        };
        let (record, format) = match Record::decode(&bytes, SESSION_FORMAT) {
            Read::Known(record, format) if !self.expired(&record, now_millis()) => (*record, format),
            Read::Newer(format) => {
                // A server of a newer version wrote it, as in a rolling deploy (#233): it is not read, written, taken
                // nor renewed, and neither are its pages' states; the request gets a new session, under a new id.
                self.found_newer(format);
                session.left_alone = true;
                return (session, Ok(()));
            }
            other => {
                let end = match &other {
                    Read::Unreadable(error) => {
                        tracing::debug!("the session no longer fits its record, so it starts anew: {error}");
                        SessionEnd::Unreadable
                    }
                    _ => SessionEnd::Expired,
                };
                // Its time ran out by the application's clock, or it no longer reads: it ends, and the session starts
                // anew under a new id. The request that takes it tells the session listeners (#181).
                match self.store.take(&sent.id).await {
                    Ok(true) => session.found_ended = Some((sent.id, end)),
                    Ok(false) => {}
                    Err(error) => return (session, Err(error)),
                }
                return (session, Ok(()));
            }
        };
        session.adopt(sent);
        session.found = true;
        session.language = record.language.as_deref().and_then(Language::parse);
        session.style = record.style.as_deref().and_then(|name| crate::Style::new(name).ok());
        session.slowdown = record.slowdown.unwrap_or_default();
        session.calls = record
            .calls
            .as_deref()
            .and_then(|calls| serde_json::from_str(calls).ok())
            .unwrap_or_default();
        session.next = record
            .next
            .as_deref()
            .and_then(|next| serde_json::from_str::<Vec<(String, serde_json::Value)>>(next).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|(key, value)| NextValue {
                key,
                value,
                found: true,
                shown: false,
                read: false,
            })
            .collect();
        session.spent.clone_from(&record.spent);
        session.client.clone_from(&record.client);
        session.destination.clone_from(&record.destination);
        session.stored = Some(record);
        session.stored_format = format;
        (session, Ok(()))
    }

    /// Logs, the first time alone, that the store keeps a session's record of `format`, newer than this version reads
    /// (#233); whether it logged.
    fn found_newer(&self, format: u8) -> bool {
        let first = !self.newer_found.swap(true, Ordering::Relaxed);
        if first {
            tracing::warn!(
                "the store keeps a session's record of format {format}, newer than {SESSION_FORMAT}, the newest this \
                 version of Bails reads: a server of a newer version wrote it, as in a rolling deploy. It is left as \
                 it is, and the request gets a new session; see `bails::session`, rolling deploys. Logged once"
            );
        }
        first
    }

    /// How long `session` has left at `now`, in milliseconds since the Unix epoch, unless a request renews it: the idle
    /// timeout for one the store does not keep.
    pub(crate) fn left(&self, session: &RequestSession, now: u64) -> Duration {
        let Some(record) = &session.stored else {
            return self.idle;
        };
        let end = record
            .seen
            .saturating_add(millis(self.idle))
            .min(record.created.saturating_add(millis(self.absolute)));
        Duration::from_millis(end.saturating_sub(now))
    }

    /// How long a session renewed at `now` has left: the idle timeout, or less when its absolute timeout comes first.
    pub(crate) fn left_renewed(&self, session: &RequestSession, now: u64) -> Duration {
        let created = session.stored.as_ref().map_or(now, |record| record.created);
        let end = now
            .saturating_add(millis(self.idle))
            .min(created.saturating_add(millis(self.absolute)));
        Duration::from_millis(end.saturating_sub(now))
    }

    fn expired(&self, record: &Record, now: u64) -> bool {
        now >= record.seen.saturating_add(millis(self.idle))
            || now >= record.created.saturating_add(millis(self.absolute))
    }

    /// How long after it was written a session that did not change is written again, to renew its idle timeout: a
    /// quarter of the timeout, at most a minute.
    fn renew_every(&self) -> u64 {
        millis(self.idle / 4).min(60_000)
    }

    /// Works out what the end of a request does with `session`. Only an answer that is `kept`, a success or a
    /// redirect, keeps what the request did to it; but the download ticket it spent (#179), and the destination it
    /// remembered as it was refused (#270), whatever its answer.
    pub(crate) fn closing(&self, session: &RequestSession, kept: bool) -> Result<Closing> {
        self.closing_at(session, kept, now_millis())
    }

    fn closing_at(&self, session: &RequestSession, kept: bool, now: u64) -> Result<Closing> {
        let mut closing = Closing {
            id: session.id.clone(),
            write: Write::Nothing,
            ended: None,
            dropped: session.sent.clone().filter(|_| !session.adopted && !session.left_alone),
            send_id: false,
            kept: false,
            drop_carried: session.carried && session.stored.is_none() && !session.left_alone,
            told: Told::default(),
            claim: None,
        };
        if !kept && (!(session.spends || session.remembers) || session.moved()) {
            return Ok(closing);
        }
        let stored = session.stored.as_ref();
        let (data, language, style, slowdown, calls, next, client, destination) = if kept {
            let data = session.kept_data()?;
            let language = session.language.as_ref().map(ToString::to_string);
            let style = session.style.as_ref().map(ToString::to_string);
            let slowdown = Some(session.slowdown).filter(crate::slowdown::Slowdown::is_slowing);
            let calls = if session.calls.is_empty() {
                None
            } else {
                Some(
                    serde_json::to_string(&session.calls)
                        .map_err(|error| Error::internal("cannot encode the session's calls", error))?,
                )
            };
            // What a page of the request showed is gone (#278).
            let next: Vec<(&str, &serde_json::Value)> = session
                .next
                .iter()
                .filter(|value| !value.shown)
                .map(|value| (value.key.as_str(), &value.value))
                .collect();
            let next = if next.is_empty() {
                None
            } else {
                Some(
                    serde_json::to_string(&next)
                        .map_err(|error| Error::internal("cannot encode the session's next page", error))?,
                )
            };
            (
                data,
                language,
                style,
                slowdown,
                calls,
                next,
                session.client.clone(),
                session.destination.clone(),
            )
        } else {
            // A failed answer keeps the session as it was, with the ticket it spent and the destination it remembered:
            // the one the request remembered, never the older one stored.
            let destination = match session.remembers {
                true => session.destination.clone(),
                false => stored.and_then(|record| record.destination.clone()),
            };
            (
                stored.map(|record| record.data.clone()).unwrap_or_default(),
                stored.and_then(|record| record.language.clone()),
                stored.and_then(|record| record.style.clone()),
                stored.and_then(|record| record.slowdown),
                stored.and_then(|record| record.calls.clone()),
                stored.and_then(|record| record.next.clone()),
                stored.and_then(|record| record.client.clone()),
                destination,
            )
        };
        // A record of a format before 3, as an application pins for a rolling deploy (#233), keeps no destination.
        let destination = destination.filter(|_| self.format >= 3);
        // Nor before 4 a style (#245).
        let style = style.filter(|_| self.format >= 4);
        // Nor before 5 a slowdown (#419).
        let slowdown = slowdown.filter(|_| self.format >= 5);
        // Nor before 6 what is kept for the next page (#278).
        let next = next.filter(|_| self.format >= 6);
        // Nor before 7 the modules' data (#1875).
        let mut data = data;
        if self.format < 7 {
            data.modules.clear();
        }
        let spent: Vec<(u64, [u8; 16])> = session
            .spent
            .iter()
            .filter(|(until, _)| *until > now)
            .copied()
            .collect();
        // What the store keeps for the session's id: nothing yet for a new one.
        let kept_now = session.stored.as_ref().filter(|_| !session.moved());
        closing.drop_carried = session.carried && kept_now.is_none() && !session.left_alone;
        let nothing = data == KeptData::default()
            && language.is_none()
            && style.is_none()
            && slowdown.is_none()
            && calls.is_none()
            && next.is_none()
            && spent.is_empty()
            && client.is_none()
            && destination.is_none();
        // Whether the session goes on from a record the store kept, under its id or the new one of a login.
        let continuing = session.found && !session.logged_out;
        // A record, once kept, is kept with nothing in it rather than removed, as the id's cookie says the store keeps
        // one (#236), and a login moves it to the new id: the session ends at a logout or with its time.
        if !(nothing && kept_now.is_none() && !continuing) {
            let created = session.stored.as_ref().map_or(now, |record| record.created);
            let before = session.stored.as_ref().filter(|_| continuing);
            closing.told.language_changed = before.and_then(|record| record.language.as_ref()) != language.as_ref();
            let record = Record {
                created,
                seen: now,
                language,
                style,
                slowdown,
                data,
                calls,
                next,
                spent,
                client,
                destination,
            };
            let changed = kept_now.is_none_or(|kept| {
                kept.data.own != record.data.own
                    || (self.format >= 7 && kept.data.modules != record.data.modules)
                    || kept.language != record.language
                    || kept.style.as_ref().filter(|_| self.format >= 4) != record.style.as_ref()
                    || kept.slowdown.filter(|_| self.format >= 5) != record.slowdown
                    || kept.calls != record.calls
                    || kept.next.as_ref().filter(|_| self.format >= 6) != record.next.as_ref()
                    || kept.spent != record.spent
                    || kept.client != record.client
                    // A format before 3 writes no destination, whatever the record kept.
                    || kept.destination.as_ref().filter(|_| self.format >= 3) != record.destination.as_ref()
                    || (!session.untimed && now.saturating_sub(kept.seen) >= self.renew_every())
                    || session.touched
                    // A record of an older format is written again in the one the application writes (#233).
                    || session.stored_format < self.format
            });
            if changed {
                let left = millis(self.absolute).saturating_sub(now.saturating_sub(created));
                let ttl = self.idle.min(Duration::from_millis(left));
                let bytes = record.encode(self.format)?;
                closing.told.saved = Some((session.id.clone(), bytes.clone()));
                closing.told.created = !continuing;
                if continuing && session.moved() {
                    closing.told.renewed = session.sent.clone();
                }
                closing.write = if kept_now.is_some() {
                    Write::Replace(bytes, ttl)
                } else if continuing {
                    Write::Move(bytes, ttl)
                } else {
                    Write::Save(bytes, ttl)
                };
            } else {
                closing.told.language_changed = false;
            }
        }
        if session.moved() && session.adopted {
            closing.ended = session.sent.clone();
            if session.logged_out && session.found {
                closing.told.logged_out = session.sent.clone();
            }
        }
        if self.resume.is_some()
            && session.moved()
            && let Some(user) = &session.claim
        {
            let secret = self.secrets.first().expect("the application has a secret");
            closing.claim = Some(security::user_key(secret, user));
        }
        closing.kept = kept_now.is_some() || !matches!(closing.write, Write::Nothing);
        closing.send_id = !session.adopted || session.moved() || session.resign || closing.kept != session.sent_kept;
        if session.unstarted && session.sent.is_none() && !session.moved() && !closing.kept {
            closing.send_id = false;
        }
        Ok(closing)
    }

    /// Lets go of the pages' states in `states` of `session`, which ended on its own, its time ran out or the store let
    /// it go: sets them aside for its user's next login with resumable pages (#578), and removes them otherwise.
    pub(crate) async fn let_go(&self, states: &dyn StateStore, session: &SessionId) -> Result<()> {
        match self.resume {
            Some(ttl) => states.set_aside(session, ttl).await,
            None => states.remove_session(session).await,
        }
    }

    /// Does what [`closing`](Self::closing) worked out: the session written or removed, what an ended id kept removed
    /// with its pages' states in `states`. Gives back the `Set-Cookie` headers of the answer, and what the session
    /// listeners hear.
    ///
    /// A session the request found is written only while it lives (#1660): once another request ended it, or its time ran
    /// out, nothing is kept, and the answer gets no cookie of the session, so the browser keeps the one the logout gave.
    pub(crate) async fn close(&self, closing: Closing, states: &dyn StateStore) -> Result<Closed> {
        let mut told = closing.told;
        let mut cookies = Vec::new();
        if closing.send_id {
            let secret = self.secrets.first().expect("the application has a secret");
            cookies.push(header(&format!(
                "{}={}; Path=/; Secure; HttpOnly; SameSite=Lax",
                self.id_cookie(),
                security::session_id_cookie(secret, &closing.id, closing.kept)
            ))?);
        }
        let mut carried = None;
        let mut moved = false;
        match closing.write {
            Write::Nothing => {}
            Write::Save(session, ttl) => carried = self.store.save(&closing.id, session, ttl).await?,
            Write::Replace(session, ttl) => match self.store.replace(&closing.id, session, ttl).await? {
                Replaced::Kept(cookie) => carried = cookie,
                Replaced::Gone => return self.too_late(&closing.id, states).await,
            },
            Write::Move(session, ttl) => {
                // Written first, so a store that fails between the two leaves the session under its old id. Nobody knows
                // the new id before the answer.
                carried = self.store.save(&closing.id, session, ttl).await?;
                if let Some(old) = &closing.ended
                    && !self.store.take(old).await?
                {
                    self.store.remove(&closing.id).await?;
                    states.remove_session(&closing.id).await?;
                    return self.too_late(old, states).await;
                }
                moved = true;
            }
        }
        if let Some(ended) = &closing.ended {
            if told.logged_out.is_some() {
                // A logout takes the record, so that of the requests and servers that end the session at once, one
                // alone tells of its end (#181).
                if !self.store.take(ended).await? {
                    told.logged_out = None;
                }
            } else if !moved {
                self.store.remove(ended).await?;
            }
            if closing.claim.is_some() {
                // A login: the pages of the session before go aside for the user it was claimed for, if one was, and
                // come to the new id when it is the same user's (#578).
                self.let_go(states, ended).await?;
            } else {
                states.remove_session(ended).await?;
            }
        }
        if let Some(dropped) = &closing.dropped {
            // The store forgot the record, or keeps it for `take_expired`.
            self.let_go(states, dropped).await?;
        }
        if let Some(user) = &closing.claim {
            // The session lives no longer than its absolute timeout, a login's new id included.
            states.claim(&closing.id, user, self.absolute).await?;
        }
        match carried {
            Some(value) => {
                cookies.push(self.carried_cookie(&value)?);
            }
            None if closing.drop_carried => cookies.push(header(&format!(
                "{}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
                self.data_cookie()
            ))?),
            None => {}
        }
        Ok(Closed {
            cookies,
            told,
            too_late: false,
        })
    }

    /// The end of a request whose session `id` ended before it (#1660): the pages it saved meanwhile go as the others of
    /// the session did.
    async fn too_late(&self, id: &SessionId, states: &dyn StateStore) -> Result<Closed> {
        tracing::debug!(
            "a session ended while a request of it was answered, so what the request did to it is not kept"
        );
        self.let_go(states, id).await?;
        Ok(Closed {
            too_late: true,
            ..Closed::default()
        })
    }

    /// The `Set-Cookie` header of a session kept in the browser, whose store gave `value`.
    fn carried_cookie(&self, value: &str) -> Result<HeaderValue> {
        if value.is_empty()
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b',' | b';' | b'\\'))
        {
            return Err(Error::new(
                ErrorKind::Internal,
                "the session store gave a value that cannot be a cookie's",
            ));
        }
        header(&format!(
            "{}={value}; Path=/; Secure; HttpOnly; SameSite=Lax",
            self.data_cookie()
        ))
    }
}

/// A request's session, for the tests of the contexts.
#[cfg(test)]
pub(crate) fn for_tests<S: SessionData>() -> SessionCell {
    SessionCell::new(RequestSession::new(
        SessionTypes::new(Some(SessionType::of::<S>()), Vec::new()),
        false,
    ))
}

fn header(value: &str) -> Result<HeaderValue> {
    HeaderValue::from_str(value).map_err(|error| Error::internal("cannot set a cookie", error))
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub(crate) use crate::clock::now_millis;

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Visit {
        user: Option<String>,
        visits: u32,
    }

    fn bytes(text: &'static str) -> Bytes {
        Bytes::from_static(text.as_bytes())
    }

    #[tokio::test]
    async fn the_memory_store_keeps_a_session_under_its_id() {
        let store = MemorySessionStore::new();
        let (ana, luis) = (SessionId::generate(), SessionId::generate());

        assert_eq!(store.save(&ana, bytes("ana"), HOUR).await.unwrap(), None);

        assert_eq!(store.load(&ana, None).await.unwrap().unwrap(), "ana");
        assert_eq!(store.load(&luis, Some("ana")).await.unwrap(), None);
        store.save(&ana, bytes("ana again"), HOUR).await.unwrap();
        assert_eq!(store.load(&ana, None).await.unwrap().unwrap(), "ana again");
        assert_eq!(store.len(), 1);

        store.remove(&ana).await.unwrap();
        assert_eq!(store.load(&ana, None).await.unwrap(), None);
        assert!(store.is_empty());
    }

    #[tokio::test]
    async fn the_memory_store_forgets_an_expired_session() {
        let store = MemorySessionStore::new();
        let id = SessionId::generate();

        store.save(&id, bytes("x"), Duration::ZERO).await.unwrap();

        assert!(store.is_empty());
        assert_eq!(store.load(&id, None).await.unwrap(), None);
        assert_eq!(store.lock().sessions.len(), 0, "loading it removed it");
        assert_eq!(
            store.take_expired(10).await.unwrap(),
            [(id, Forgotten::Expired)],
            "it tells of it once"
        );
        assert_eq!(store.take_expired(10).await.unwrap(), []);
    }

    #[tokio::test]
    async fn over_its_limit_the_memory_store_drops_the_expired_sessions_then_those_expiring_first() {
        let store = MemorySessionStore::with_limit(2);
        let ids: Vec<SessionId> = (0..4).map(|_| SessionId::generate()).collect();
        store.save(&ids[0], bytes("0"), Duration::ZERO).await.unwrap();
        store.save(&ids[1], bytes("1"), HOUR).await.unwrap();
        store.save(&ids[2], bytes("2"), HOUR * 2).await.unwrap();
        assert_eq!(store.lock().sessions.len(), 2, "the expired one went");

        store.save(&ids[3], bytes("3"), HOUR / 2).await.unwrap();

        assert_eq!(store.load(&ids[1], None).await.unwrap(), None, "it would expire first");
        assert!(store.load(&ids[2], None).await.unwrap().is_some());
        assert!(
            store.load(&ids[3], None).await.unwrap().is_some(),
            "the one saved stays"
        );
        assert_eq!(
            store.take_expired(1).await.unwrap(),
            [(ids[0].clone(), Forgotten::Expired)]
        );
        assert_eq!(
            store.take_expired(10).await.unwrap(),
            [(ids[1].clone(), Forgotten::Evicted)]
        );
    }

    /// The data of a session that holds `own` of the application's, and none of a module.
    fn own(own: Option<Vec<u8>>) -> KeptData {
        KeptData {
            own,
            modules: Vec::new(),
        }
    }

    /// The record of a session that holds `data` of the application's.
    fn kept(data: Option<Vec<u8>>) -> Bytes {
        let record = Record {
            created: 0,
            seen: 0,
            language: None,
            data: own(data),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: None,
            style: None,
            slowdown: None,
            next: None,
        };
        record.encode(SESSION_FORMAT).unwrap()
    }

    #[test]
    fn a_session_is_blank_by_what_comes_before_its_data() {
        for format in 1..=SESSION_FORMAT {
            for language in [None, Some("es".to_owned())] {
                for data in [None, Some(Vec::new()), Some(vec![0; 300])] {
                    let blank = data.is_none();
                    let record = Record {
                        language: language.clone(),
                        data: own(data),
                        ..fixture(SESSION_FORMAT)
                    };
                    assert_eq!(is_blank(&record.encode(format).unwrap()), blank, "format {format}");
                }
            }
        }

        assert!(is_blank(&[SESSION_FORMAT, 0, 0, 0, 0, 0]), "what follows is not read");
        let others: [&[u8]; 6] = [
            &[],
            &[0],
            &[0, 0, 0, 0, 0],
            &[SESSION_FORMAT, 0xff],
            &[SESSION_FORMAT, 0, 0, 0, 0],
            &[SESSION_FORMAT + 1, 0, 0, 0, 0],
        ];
        for other in others {
            assert!(!is_blank(other), "{other:?}");
        }
    }

    #[test]
    fn a_session_with_data_of_a_module_alone_is_not_blank() {
        let mut record = fixture(SESSION_FORMAT);
        record.data.own = None;
        assert!(!is_blank(&record.encode(SESSION_FORMAT).unwrap()));
        assert!(is_blank(&record.encode(6).unwrap()), "format 6 keeps none");
    }

    #[tokio::test]
    async fn many_visitors_sign_no_user_out_of_the_memory_store() {
        let store = MemorySessionStore::with_limit(8);
        let (user, visitor) = (SessionId::generate(), SessionId::generate());
        store.save(&user, kept(Some(b"ana".to_vec())), HOUR).await.unwrap();
        store.save(&visitor, kept(None), HOUR).await.unwrap();

        for _ in 0..100 {
            store.save(&SessionId::generate(), kept(None), HOUR * 2).await.unwrap();
        }

        assert_eq!(store.lock().sessions.len(), 8);
        assert!(store.load(&user, None).await.unwrap().is_some());
        assert_eq!(store.load(&visitor, None).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_memory_store_keeps_the_newest_ids_it_forgot_up_to_its_limit() {
        let store = MemorySessionStore::with_limit(2);
        let ids: Vec<SessionId> = (0..5).map(|_| SessionId::generate()).collect();
        for id in &ids {
            store.save(id, bytes("x"), Duration::ZERO).await.unwrap();
            store.load(id, None).await.unwrap();
        }

        let told: Vec<SessionId> = store
            .take_expired(10)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();

        assert_eq!(told, &ids[3..]);
    }

    #[test]
    fn the_memory_store_keeps_its_sessions_out_of_debug_output() {
        let store = MemorySessionStore::with_limit(5);

        assert_eq!(format!("{store:?}"), "MemorySessionStore { limit: 5, sessions: 0 }");
    }

    fn sealed() -> [SealedSessionStore; 2] {
        let key = SealingKey::new(1, [7; 32]);
        [
            SealedSessionStore::signed(vec![key.clone()]),
            SealedSessionStore::encrypted(vec![key]),
        ]
    }

    #[tokio::test]
    async fn a_sealed_session_comes_back_from_its_cookie_for_its_id_only() {
        for store in sealed() {
            let (id, other) = (SessionId::generate(), SessionId::generate());

            let cookie = store.save(&id, bytes("user=ana"), HOUR).await.unwrap().unwrap();

            assert_eq!(store.load(&id, Some(&cookie)).await.unwrap().unwrap(), "user=ana");
            assert_eq!(store.load(&id, None).await.unwrap(), None);
            assert_eq!(store.load(&other, Some(&cookie)).await.unwrap(), None);
            store.remove(&id).await.unwrap();
            assert!(
                store.load(&id, Some(&cookie)).await.unwrap().is_some(),
                "it keeps nothing to remove"
            );
        }
    }

    #[tokio::test]
    async fn a_sealed_session_expires() {
        for store in sealed() {
            let id = SessionId::generate();

            let cookie = store.save(&id, bytes("x"), Duration::ZERO).await.unwrap().unwrap();

            assert_eq!(store.load(&id, Some(&cookie)).await.unwrap(), None);
        }
    }

    #[tokio::test]
    async fn a_changed_session_cookie_is_refused() {
        for store in sealed() {
            let id = SessionId::generate();
            let cookie = store.save(&id, bytes("user=ana"), HOUR).await.unwrap().unwrap();
            let mut changed = URL_SAFE_NO_PAD.decode(&cookie).unwrap();
            let last = changed.len() - 1;
            changed[last] ^= 1;

            for cookie in [URL_SAFE_NO_PAD.encode(changed), "junk".into(), String::new()] {
                let error = store.load(&id, Some(&cookie)).await.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Forbidden, "{cookie}");
            }
        }
    }

    #[tokio::test]
    async fn a_state_token_is_no_session_cookie_and_the_other_way_round() {
        let key = SealingKey::new(1, [7; 32]);
        let (sessions, states) = (
            SealedSessionStore::encrypted(vec![key.clone()]),
            SealedStore::encrypted(vec![key]),
        );
        let id = SessionId::generate();
        let state = states
            .save(&SealedSessionStore::key(&id), bytes("state"), HOUR)
            .await
            .unwrap();
        let session = sessions.save(&id, bytes("session"), HOUR).await.unwrap().unwrap();

        assert_eq!(
            sessions.load(&id, Some(state.as_str())).await.unwrap_err().kind(),
            ErrorKind::Forbidden
        );
        assert_eq!(
            states.load(&id, &StateToken::new(session)).await.unwrap_err().kind(),
            ErrorKind::Forbidden
        );
    }

    #[tokio::test]
    async fn a_sealed_session_over_its_limit_is_an_internal_error() {
        let store = SealedSessionStore::signed(vec![SealingKey::generate(1)]).limit(200);
        let id = SessionId::generate();

        let error = store.save(&id, Bytes::from(vec![b'x'; 100]), HOUR).await.unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("more than the limit of 200"), "{error}");
        assert!(store.save(&id, bytes("small"), HOUR).await.unwrap().is_some());
    }

    #[test]
    fn the_data_is_the_default_until_it_changes() {
        let cell = for_tests::<Visit>();

        assert_eq!(*cell.data::<Visit>().unwrap(), Visit::default());
        assert_eq!(cell.lock().kept_data().unwrap(), KeptData::default(), "nothing to keep");

        cell.data::<Visit>().unwrap().visits += 1;

        assert_eq!(cell.data::<Visit>().unwrap().visits, 1);
        assert!(cell.lock().kept_data().unwrap().own.is_some());
    }

    #[test]
    fn the_data_is_of_the_applications_type() {
        let cell = for_tests::<Visit>();

        let error = cell.data::<String>().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(
            error
                .message()
                .contains("is `bails::session::tests::Visit`, not `alloc::string::String`"),
            "{error}"
        );

        let none = SessionCell::new(RequestSession::new(SessionTypes::default(), false));
        let error = none.data::<Visit>().unwrap_err();
        assert!(error.message().contains("AppBuilder::session"), "{error}");
    }

    #[test]
    fn the_data_is_lent_once_at_a_time() {
        let cell = for_tests::<Visit>();
        let guard = cell.data::<Visit>().unwrap();

        let error = cell.data::<Visit>().unwrap_err();

        assert!(error.message().contains("the session is in use"), "{error}");
        drop(guard);
        assert!(cell.data::<Visit>().is_ok());
    }

    fn types() -> SessionTypes {
        SessionTypes::new(Some(SessionType::of::<Visit>()), Vec::new())
    }

    fn sessions() -> Sessions {
        Sessions {
            store: Box::new(MemorySessionStore::new()),
            types: types(),
            idle: HOUR,
            absolute: HOUR * 12,
            secrets: vec![[7; 32]],
            cookies: SessionCookies::new(false, None),
            format: SESSION_FORMAT,
            newer_found: AtomicBool::new(false),
            resume: None,
        }
    }

    /// The record `bytes` holds, which must be of the newest format.
    fn known(bytes: &[u8]) -> Record {
        match Record::decode(bytes, SESSION_FORMAT) {
            Read::Known(record, format) => {
                assert_eq!(format, SESSION_FORMAT);
                *record
            }
            other => panic!("{other:?}"),
        }
    }

    /// A session whose id the request brought, its cookie saying whether the store `kept` a record of it.
    fn brought(types: SessionTypes, kept: bool) -> RequestSession {
        let mut session = RequestSession::new(types, false);
        let id = SessionId::generate();
        session.sent = Some(id.clone());
        session.adopt(SentId { id, kept, key: 0 });
        session
    }

    #[test]
    fn a_session_with_nothing_to_keep_is_not_written() {
        let sessions = sessions();
        let session = brought(sessions.types.clone(), false);

        let closing = sessions.closing(&session, true).unwrap();

        assert!(matches!(closing.write, Write::Nothing));
        assert!(!closing.send_id && closing.ended.is_none());
    }

    #[test]
    fn a_session_that_did_not_change_is_written_again_to_renew_its_idle_timeout() {
        let sessions = sessions();
        let record = |seen| Record {
            created: 0,
            seen,
            language: Some("es".into()),
            data: KeptData::default(),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: None,
            style: None,
            slowdown: None,
            next: None,
        };
        let mut session = brought(sessions.types.clone(), true);
        session.language = Language::parse("es");
        session.stored_format = SESSION_FORMAT;

        session.stored = Some(record(now_millis()));
        assert!(matches!(
            sessions.closing(&session, true).unwrap().write,
            Write::Nothing
        ));

        session.stored = Some(record(now_millis() - 60_000));
        assert!(matches!(
            sessions.closing(&session, true).unwrap().write,
            Write::Replace(..)
        ));

        session.leave_time();
        assert!(matches!(
            sessions.closing(&session, true).unwrap().write,
            Write::Nothing
        ));
    }

    #[test]
    fn a_session_lives_no_longer_than_its_timeouts() {
        let sessions = sessions();
        let now = now_millis();
        let record = |created, seen| Record {
            created,
            seen,
            language: None,
            data: KeptData::default(),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: None,
            style: None,
            slowdown: None,
            next: None,
        };

        assert!(!sessions.expired(&record(now - 1000, now - 1000), now));
        assert!(sessions.expired(&record(now, now - millis(HOUR)), now), "idle");
        assert!(sessions.expired(&record(now - millis(HOUR * 12), now), now), "absolute");
    }

    #[test]
    fn a_download_ticket_is_spent_once_until_it_expires() {
        let mut session = brought(SessionTypes::default(), false);
        let (one, two) = ([1; 16], [2; 16]);

        assert!(session.spend(one, 2_000, 1_000));
        assert!(!session.spend(one, 2_000, 1_500), "spent");
        assert!(session.spend(two, 3_000, 1_500));
        assert!(session.spend(one, 4_000, 2_000), "expired, and forgotten");
        assert_eq!(session.spent, [(3_000, two), (4_000, one)]);
    }

    #[test]
    fn a_session_keeps_the_last_spent_tickets_alone() {
        let mut session = brought(SessionTypes::default(), false);
        let id = |n: usize| {
            let mut id = [0; 16];
            id[..8].copy_from_slice(&(n as u64).to_be_bytes());
            id
        };
        for n in 0..SPENT_LIMIT + 10 {
            assert!(session.spend(id(n), 61_000, 1_000));
        }
        assert_eq!(session.spent.len(), SPENT_LIMIT);
        assert_eq!(session.spent[0].1, id(10), "the oldest went first");
        assert!(!session.spend(id(SPENT_LIMIT + 9), 61_000, 1_000), "the last are kept");
        assert!(session.spend(id(0), 61_000, 1_000), "forgotten early");
    }

    #[test]
    fn a_spent_ticket_is_kept_whatever_the_answer_and_forgotten_once_it_expires() {
        let sessions = sessions();
        let mut session = brought(sessions.types.clone(), true);
        session.language = Language::parse("es");
        session.stored = Some(Record {
            created: 0,
            seen: 1_000,
            language: Some("en".into()),
            data: KeptData::default(),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: None,
            style: None,
            slowdown: None,
            next: None,
        });
        assert!(matches!(
            sessions.closing_at(&session, false, 1_000).unwrap().write,
            Write::Nothing
        ));

        assert!(session.spend([7; 16], 61_000, 1_000));
        let Write::Replace(bytes, _) = sessions.closing_at(&session, false, 1_000).unwrap().write else {
            panic!("a spent ticket is kept after an error too");
        };
        let record = known(&bytes);
        assert_eq!(record.spent, [(61_000, [7; 16])]);
        assert_eq!(
            record.language.as_deref(),
            Some("en"),
            "what the failed request changed is not kept"
        );

        // Once it expired, the session has nothing in it, and its record is kept empty, as its id's cookie says the
        // store keeps one (#236).
        session.language = None;
        session.stored = Some(Record {
            language: None,
            ..record
        });
        let closing = sessions.closing_at(&session, true, 61_000).unwrap();
        let Write::Replace(bytes, _) = closing.write else {
            panic!("a record kept is kept empty");
        };
        let record = known(&bytes);
        assert!(record.spent.is_empty() && record.language.is_none() && record.data == KeptData::default());
        assert!(closing.kept && !closing.send_id);
    }

    /// A record kept for a session whose id the request brought, with `destination`.
    fn with_destination(destination: Option<&str>) -> Record {
        Record {
            created: 0,
            seen: now_millis(),
            language: Some("en".into()),
            data: KeptData::default(),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: destination.map(str::to_owned),
            style: None,
            slowdown: None,
            next: None,
        }
    }

    #[test]
    fn a_destination_refused_as_it_fails_is_kept_and_the_newest_stands() {
        let sessions = sessions();
        let mut session = brought(sessions.types.clone(), true);
        session.found = true;
        session.stored_format = SESSION_FORMAT;
        session.stored = Some(with_destination(Some("/older")));
        session.destination = Some("/older".into());
        session.language = Language::parse("es");

        // A failed request that remembered nothing keeps nothing.
        assert!(matches!(
            sessions.closing(&session, false).unwrap().write,
            Write::Nothing
        ));

        // One that remembered as it failed keeps the destination, the newest, and nothing else it did.
        assert!(session.remember("/orders/7?tab=lines".into(), true, None));
        assert!(session.remember("/orders/8".into(), true, None));
        let Write::Replace(bytes, _) = sessions.closing(&session, false).unwrap().write else {
            panic!("the destination is kept after a refusal");
        };
        let record = known(&bytes);
        assert_eq!(record.destination.as_deref(), Some("/orders/8"), "the newest stands");
        assert_eq!(
            record.language.as_deref(),
            Some("en"),
            "what the failed request changed is not kept"
        );

        // A destination that is not a path of the application's is not remembered, and leaves the one before.
        assert!(!session.remember("//evil.example/".into(), true, None));
        assert_eq!(session.destination.as_deref(), Some("/orders/8"));
    }

    #[test]
    fn a_failed_request_that_remembered_for_a_kept_answer_keeps_the_older_destination() {
        let sessions = sessions();
        let mut session = brought(sessions.types.clone(), true);
        session.found = true;
        session.stored_format = SESSION_FORMAT;
        session.stored = Some(with_destination(Some("/older")));
        session.destination = Some("/older".into());

        // A handler's intercept, then the request failed after all.
        assert!(session.remember("/shop".into(), false, None));
        session.spend([7; 16], u64::MAX, 0);
        let Write::Replace(bytes, _) = sessions.closing(&session, false).unwrap().write else {
            panic!("the spent ticket is kept");
        };
        assert_eq!(known(&bytes).destination.as_deref(), Some("/older"));

        // Kept, the request keeps its own.
        let Write::Replace(bytes, _) = sessions.closing(&session, true).unwrap().write else {
            panic!("written");
        };
        assert_eq!(known(&bytes).destination.as_deref(), Some("/shop"));
    }

    #[test]
    fn a_destination_is_taken_once_kept_by_a_renewal_and_dropped_by_a_logout() {
        let mut session = brought(types(), true);
        assert_eq!(session.take_destination(None), None);

        session.remember("/orders/7".into(), false, None);
        session.renew();
        assert_eq!(session.take_destination(None).as_deref(), Some("/orders/7"));
        assert_eq!(session.take_destination(None), None, "taken once");

        session.remember("/orders/7".into(), true, None);
        session.end();
        assert_eq!(session.take_destination(None), None);
        assert!(!session.remembers);

        session.remember("/orders/7".into(), false, None);
        session.clear_destination();
        assert_eq!(session.take_destination(None), None);

        // One the store kept that is not a path of the application's, as a forged record holds, is dropped.
        session.destination = Some("/orders\r\nSet-Cookie: x=1".into());
        assert_eq!(session.take_destination(None), None);
        assert_eq!(session.destination, None);
    }

    #[test]
    fn under_a_base_path_a_destination_is_below_it() {
        let shop = BasePath::new("/shop").unwrap();
        let mut session = brought(types(), true);
        for foreign in ["/shopping", "/shopping/orders", "/blog/", "/", "/shop%2Forders"] {
            assert!(!session.remember(foreign.into(), false, Some(&shop)), "{foreign}");
            assert_eq!(session.destination, None, "{foreign}");
        }
        for local in ["/shop", "/shop/", "/shop/orders/7?tab=lines"] {
            assert!(session.remember(local.into(), false, Some(&shop)), "{local}");
            assert_eq!(session.take_destination(Some(&shop)).as_deref(), Some(local));
        }
        // One kept that is not below the base path, as another application's would be, is dropped when taken.
        session.destination = Some("/shopping/orders".into());
        assert_eq!(session.take_destination(Some(&shop)), None);
        assert_eq!(session.destination, None);
    }

    #[test]
    fn a_session_pinned_to_format_2_keeps_no_destination() {
        let pinned = Sessions {
            format: 2,
            ..sessions()
        };
        let mut session = brought(pinned.types.clone(), false);
        session.remember("/orders/7".into(), true, None);

        assert!(matches!(pinned.closing(&session, false).unwrap().write, Write::Nothing));
        assert!(matches!(pinned.closing(&session, true).unwrap().write, Write::Nothing));

        // The newest format keeps it, for a session that kept nothing else too.
        let newest = sessions();
        let Write::Save(bytes, _) = newest.closing(&session, false).unwrap().write else {
            panic!("kept for the destination alone");
        };
        assert_eq!(known(&bytes).destination.as_deref(), Some("/orders/7"));
    }

    #[test]
    fn a_record_with_a_destination_does_not_read_on_a_server_that_knows_format_2_alone() {
        let record = with_destination(Some("/orders/7?tab=lines"));
        let bytes = record.encode(3).unwrap();

        assert!(matches!(Record::decode(&bytes, 2), Read::Newer(3)));
        // Pinned to 2, the server writes what the older ones read, without the destination.
        match Record::decode(&record.encode(2).unwrap(), 2) {
            Read::Known(read, 2) => assert_eq!(read.destination, None),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_session_kept_in_the_browser_goes_in_a_cookie_of_its_own() {
        let sessions = Sessions {
            store: Box::new(SealedSessionStore::signed(vec![SealingKey::generate(1)])),
            ..sessions()
        };
        let states = crate::MemoryStore::new();
        let cell = SessionCell::new(RequestSession::new(sessions.types.clone(), false));
        cell.data::<Visit>().unwrap().visits = 1;

        let closing = sessions.closing(&cell.lock(), true).unwrap();
        let cookies = sessions.close(closing, &states).await.unwrap().cookies;

        let cookies: Vec<&str> = cookies.iter().map(|cookie| cookie.to_str().unwrap()).collect();
        assert_eq!(cookies.len(), 2, "{cookies:?}");
        assert!(
            cookies[0].starts_with("bails-session="),
            "the new id first: {cookies:?}"
        );
        assert!(cookies[1].starts_with("bails-session-data="), "{cookies:?}");
        assert!(
            cookies[1].ends_with("; Path=/; Secure; HttpOnly; SameSite=Lax"),
            "{cookies:?}"
        );

        let mut session = brought(sessions.types.clone(), true);
        session.carried = true;
        session.end();
        let closing = sessions.closing(&session, true).unwrap();
        let cookies = sessions.close(closing, &states).await.unwrap().cookies;

        assert_eq!(
            cookies[1].to_str().unwrap(),
            "bails-session-data=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax",
            "an ended session's cookie is removed"
        );
    }

    /// The headers of a request that brings `id`'s cookie, signed by `sessions`, saying whether the store `kept` it.
    fn bringing(sessions: &Sessions, id: &SessionId, kept: bool) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let value = security::session_id_cookie(&sessions.secrets[0], id, kept);
        headers.insert(
            http::header::COOKIE,
            HeaderValue::from_str(&format!("other=1; {SESSION_COOKIE}={value}")).unwrap(),
        );
        headers
    }

    #[tokio::test]
    async fn a_session_expired_by_the_applications_clock_or_unreadable_starts_anew_under_a_new_id() {
        let store = Arc::new(MemorySessionStore::new());
        let sessions = Sessions {
            store: Box::new(Arc::clone(&store)),
            ..sessions()
        };
        let old = Record {
            created: 0,
            seen: 0,
            language: Some("es".into()),
            data: KeptData::default(),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: None,
            style: None,
            slowdown: None,
            next: None,
        };
        let (expired, unreadable) = (SessionId::generate(), SessionId::generate());
        store
            .save(&expired, old.encode(SESSION_FORMAT).unwrap(), HOUR)
            .await
            .unwrap();
        // Of the newest format, with fields that do not fit it.
        store
            .save(&unreadable, Bytes::from_static(&[SESSION_FORMAT, 0xff, 0xff]), HOUR)
            .await
            .unwrap();

        for id in [&expired, &unreadable] {
            let (session, opened) = sessions.open(&bringing(&sessions, id, true)).await;
            opened.unwrap();
            assert!(!session.brought() && session.id() != id && session.stored.is_none());
            assert_eq!(store.load(id, None).await.unwrap(), None, "the store forgot it");

            let closing = sessions.closing(&session, true).unwrap();
            assert_eq!(closing.dropped.as_ref(), Some(id), "the old id's pages go");
            assert!(closing.ended.is_none() && closing.send_id && !closing.kept);
        }
    }

    #[tokio::test]
    async fn an_id_is_adopted_when_its_record_lives_or_its_cookie_says_it_has_none() {
        let store = Arc::new(MemorySessionStore::new());
        let sessions = Sessions {
            store: Box::new(Arc::clone(&store)),
            ..sessions()
        };
        let (kept, keeps_nothing, forgotten) = (SessionId::generate(), SessionId::generate(), SessionId::generate());
        let record = Record {
            created: now_millis(),
            seen: now_millis(),
            language: Some("es".into()),
            data: KeptData::default(),
            calls: None,
            spent: Vec::new(),
            client: None,
            destination: None,
            style: None,
            slowdown: None,
            next: None,
        };
        store
            .save(&kept, record.encode(SESSION_FORMAT).unwrap(), HOUR)
            .await
            .unwrap();

        let (session, _) = sessions.open(&bringing(&sessions, &kept, true)).await;
        assert!(session.brought() && session.id() == &kept && session.stored.is_some());
        let closing = sessions.closing(&session, true).unwrap();
        assert!(closing.kept && !closing.send_id && closing.dropped.is_none());

        let (session, _) = sessions.open(&bringing(&sessions, &keeps_nothing, false)).await;
        assert!(session.brought() && session.id() == &keeps_nothing && session.stored.is_none());
        assert!(!sessions.closing(&session, true).unwrap().send_id);

        // Its cookie says the store kept it, which no longer keeps it: a new id.
        let (session, _) = sessions.open(&bringing(&sessions, &forgotten, true)).await;
        assert!(!session.brought() && session.id() != &forgotten);
    }

    #[test]
    fn what_a_failed_request_did_to_the_session_is_not_kept() {
        let sessions = sessions();
        let mut session = brought(sessions.types.clone(), false);
        session.carried = true;
        let cell = SessionCell::new(session);
        cell.data::<Visit>().unwrap().visits = 3;
        cell.lock().renew();

        let closing = sessions.closing(&cell.lock(), false).unwrap();

        assert!(matches!(closing.write, Write::Nothing));
        assert!(!closing.send_id && closing.ended.is_none());
        assert!(closing.drop_carried, "a session's cookie that opened to nothing goes");
    }

    // The formats of the records (#233).

    /// The record of the fixtures, as a record of `format` keeps it: what came in a later format is left out.
    fn fixture(format: u8) -> Record {
        let client: ClientInfo = serde_json::from_value(serde_json::json!({
            "time_zone": "Europe/Madrid",
            "utc_offset": 60,
            "languages": ["es-ES", "en"],
            "screen": {"width": 1920, "height": 1080},
            "window": {"width": 1280, "height": 800},
            "pixel_ratio": 2.0,
            "dark": true,
            "reduced_motion": false,
            "touch": false,
        }))
        .unwrap();
        Record {
            created: 1_764_892_800_000,
            seen: 1_764_892_860_000,
            language: Some("es".into()),
            data: KeptData {
                own: Some(
                    postcard::to_allocvec(&Visit {
                        user: Some("ana".into()),
                        visits: 3,
                    })
                    .unwrap(),
                ),
                modules: match format {
                    7.. => vec![("two-factor".to_owned(), vec![1, 3, 98, 105, 97])],
                    _ => Vec::new(),
                },
            },
            calls: Some(r#"[{"focus":"name"}]"#.into()),
            spent: vec![(1_764_892_920_000, [7; 16])],
            client: (format >= 2).then_some(client),
            destination: (format >= 3).then(|| "/orders/7?tab=lines".to_owned()),
            style: (format >= 4).then(|| "dark".to_owned()),
            slowdown: (format >= 5).then_some(crate::slowdown::Slowdown {
                delay: crate::slowdown::AnswerDelay::Second,
                upload: crate::slowdown::UploadSpeed::Slow,
            }),
            next: (format >= 6)
                .then(|| r#"[["bails-messages",{"path":"","level":"Success","text":"Saved."}]]"#.to_owned()),
        }
    }

    #[test]
    fn a_record_of_every_format_reads_and_is_written_again_as_it_was() {
        for format in 1..=SESSION_FORMAT {
            let written = fixture(SESSION_FORMAT).encode(format).unwrap();
            let kept = crate::fixtures::kept(&format!("session-record-{format}.bin"), &written);

            assert_eq!(kept[0], format);
            match Record::decode(&kept, SESSION_FORMAT) {
                Read::Known(record, read) => {
                    assert_eq!(read, format);
                    assert_eq!(
                        *record,
                        fixture(format),
                        "format {format}: what came later has its default"
                    );
                }
                other => panic!("format {format}: {other:?}"),
            }
            assert_eq!(
                written, kept,
                "format {format}: an application that pins it writes it as it was; a change to the record needs a \
                 new format, and a fixture of its own"
            );
        }
    }

    #[test]
    fn a_record_of_a_newer_format_is_not_read_and_one_of_no_format_does_not_read() {
        let newest = fixture(SESSION_FORMAT).encode(SESSION_FORMAT).unwrap();

        // As a server of the version before reads it.
        assert!(matches!(
            Record::decode(&newest, SESSION_FORMAT - 1),
            Read::Newer(SESSION_FORMAT)
        ));
        assert!(matches!(
            Record::decode(&[SESSION_FORMAT + 1, 0xff], SESSION_FORMAT),
            Read::Newer(format) if format == SESSION_FORMAT + 1
        ));
        assert!(matches!(Record::decode(&[0xff], SESSION_FORMAT), Read::Newer(0xff)));
        for unreadable in [
            &[][..],
            &[0],
            &[0, 1, 2],
            &newest[..newest.len() - 1],
            &[&newest[..], &[0]].concat(),
        ] {
            assert!(
                matches!(Record::decode(unreadable, SESSION_FORMAT), Read::Unreadable(_)),
                "{unreadable:?}"
            );
        }
    }

    /// A record of `format` that lives, with nothing a request would change, in `store` under a new id.
    async fn kept_record(store: &MemorySessionStore, format: u8) -> (SessionId, Bytes) {
        let id = SessionId::generate();
        let record = Record {
            created: now_millis(),
            seen: now_millis(),
            calls: None,
            spent: Vec::new(),
            ..fixture(SESSION_FORMAT)
        };
        let bytes = record.encode(format).unwrap();
        store.save(&id, bytes.clone(), HOUR).await.unwrap();
        (id, bytes)
    }

    #[tokio::test]
    async fn a_record_of_an_older_format_is_written_again_in_the_one_the_application_writes() {
        let store = Arc::new(MemorySessionStore::new());
        let newest = Sessions {
            store: Box::new(Arc::clone(&store)),
            ..sessions()
        };
        let (id, _) = kept_record(&store, 1).await;

        let (session, _) = newest.open(&bringing(&newest, &id, true)).await;
        assert!(session.brought() && session.stored_format == 1);
        assert_eq!(session.stored.as_ref().unwrap().client, None, "format 1 has none");
        let closing = newest.closing(&session, true).unwrap();
        let Write::Replace(bytes, _) = closing.write else {
            panic!("written again, though nothing changed");
        };
        assert_eq!(bytes[0], SESSION_FORMAT);
        assert!(matches!(
            Record::decode(&bytes, SESSION_FORMAT),
            Read::Known(_, SESSION_FORMAT)
        ));

        // An application that pins format 1 reads the newest, and writes format 1 again only when something changed.
        let pinned = Sessions {
            store: Box::new(Arc::clone(&store)),
            format: 1,
            ..sessions()
        };
        let (id, _) = kept_record(&store, SESSION_FORMAT).await;
        let (session, _) = pinned.open(&bringing(&pinned, &id, true)).await;
        assert!(session.brought() && session.client.is_some());
        assert!(matches!(pinned.closing(&session, true).unwrap().write, Write::Nothing));

        let cell = SessionCell::new(session);
        cell.data::<Visit>().unwrap().visits += 1;
        let Write::Replace(bytes, _) = pinned.closing(&cell.lock(), true).unwrap().write else {
            panic!("written, as it changed");
        };
        assert_eq!(bytes[0], 1, "in the format pinned");
        let Read::Known(record, 1) = Record::decode(&bytes, 1) else {
            panic!("a server that reads format 1 alone reads it");
        };
        assert!(record.client.is_none(), "what came later is not written");
    }

    #[tokio::test]
    async fn a_record_of_a_newer_format_is_left_alone_and_the_request_gets_a_new_session() {
        let store = Arc::new(MemorySessionStore::new());
        let sessions = Sessions {
            store: Box::new(Arc::clone(&store)),
            ..sessions()
        };
        let states = crate::MemoryStore::new();
        let id = SessionId::generate();
        let newer = Bytes::from_static(&[SESSION_FORMAT + 1, 0xff, 0xff]);
        store.save(&id, newer.clone(), HOUR).await.unwrap();
        let key = StateKey {
            session: id.clone(),
            instance: InstanceId(1),
            version: 0,
            tab: None,
        };
        let token = states.save(&key, bytes("page"), HOUR).await.unwrap();

        for write in [false, true] {
            let (session, opened) = sessions.open(&bringing(&sessions, &id, true)).await;
            opened.unwrap();
            assert!(!session.brought() && session.id() != &id && session.stored.is_none() && session.left_alone);
            let cell = SessionCell::new(session);
            if write {
                cell.data::<Visit>().unwrap().visits = 1;
            }

            let closing = sessions.closing(&cell.lock(), true).unwrap();
            assert!(closing.dropped.is_none() && closing.ended.is_none() && closing.send_id);
            assert_eq!(matches!(closing.write, Write::Save(..)), write);
            let new_id = closing.id.clone();
            let closed = sessions.close(closing, &states).await.unwrap();
            assert!(closed.told.logged_out.is_none());

            assert_eq!(
                store.load(&id, None).await.unwrap(),
                Some(newer.clone()),
                "left as it was"
            );
            assert!(states.load(&id, &token).await.unwrap().is_some(), "its pages too");
            assert_eq!(store.load(&new_id, None).await.unwrap().is_some(), write);
        }
        assert!(!sessions.found_newer(SESSION_FORMAT + 1), "logged once, the first time");
    }

    #[tokio::test]
    async fn a_session_kept_in_the_browser_of_a_newer_format_is_left_in_its_cookie() {
        let key = SealingKey::new(1, [7; 32]);
        let store = SealedSessionStore::signed(vec![key]);
        let sessions = Sessions {
            store: Box::new(SealedSessionStore::signed(vec![SealingKey::new(1, [7; 32])])),
            ..sessions()
        };
        let id = SessionId::generate();
        let cookie = store
            .save(&id, Bytes::from_static(&[SESSION_FORMAT + 1, 1]), HOUR)
            .await
            .unwrap()
            .unwrap();
        let mut headers = bringing(&sessions, &id, true);
        let both = format!(
            "{}; {SESSION_DATA_COOKIE}={cookie}",
            headers[http::header::COOKIE].to_str().unwrap()
        );
        headers.insert(http::header::COOKIE, HeaderValue::from_str(&both).unwrap());

        let (session, _) = sessions.open(&headers).await;
        assert!(session.left_alone && !session.brought());
        let closing = sessions.closing(&session, true).unwrap();
        assert!(!closing.drop_carried, "its cookie is not removed");
    }
}
