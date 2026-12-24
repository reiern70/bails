//! The renders of the pages, spent at their first event (#176): each render's events count once.
//!
//! The state token of a render's events carries its id, signed for the session
//! ([`RenderKeys`](super::security::RenderKeys)). Before an event's handler runs, the application spends the render:
//! the first event of a render gets the number of the version it makes, higher than every one of the page's, so two
//! events never save their versions under one number; a later one, a double submit, the back button to a page whose
//! render was spent, or a tab duplicated with its render, runs no handler and waits a moment for what the first one
//! made, to send the browser there.
//!
//! A store that spends renders ([`StateStore::spends_renders`](crate::StateStore::spends_renders)) keeps them with the
//! versions, where every server finds them. Otherwise, as with a [`SealedStore`](crate::SealedStore), the application
//! keeps them in this server's memory, bounded: its last 16 per session and 10 000 in all, each with what its event
//! made when that is no larger than 2 KiB; or, given a [`SpentSet`] (#198), in that set, which the servers share. The
//! set gets a mark for each render, derived from the render, its version, its page and its session with the
//! application's secret, and a note of what its event made, no larger than 2 KiB either, sealed with a key derived from
//! the secret too, so the set reads none of it and makes none the application takes. The versions' numbers stay this
//! server's.
//!
//! A spent render is matched by its version and its id (#390), in a set too (#398); while the set's marks are pinned to
//! their format before, by its id alone as well, and an event its twin's mark took is answered with the version it came
//! from.
//!
//! A render's id tells when it was made (#218), and the application refuses, as expired, a render made longer than the
//! state's time to live ago, before it spends it, on every store: by then the store or the set may have forgotten it,
//! while an event that changed nothing kept its version. In its own memory it also remembers, for each page, when the
//! newest render it forgot for the limit of a session's renders was made, and refuses a render it does not remember made
//! no later than that, as a store that forgets renders for their number does.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::clock::Instant;

use bytes::Bytes;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::pages::Outcome;
use super::{Exchange, Inner};
use crate::push::Timer;
use crate::state::{RENDER_RANDOM_BITS, new_render_id, now_millis, random_bytes};
use crate::{
    Error, ErrorKind, InstanceId, RenderKey, Result, SessionId, Spend, SpentId, SpentSet, StateKey, StateToken,
    StoredState,
};

type HmacSha256 = Hmac<Sha256>;

/// How many spent renders the application keeps for each session, when the store does not keep them.
const RENDERS_PER_SESSION: usize = 16;

/// How many spent renders the application keeps in all, when the store does not keep them.
const RENDERS_IN_ALL: usize = 10_000;

/// The largest token, or address, of what an event made that the application keeps with its render, when the store
/// does not keep the render.
const MADE_LIMIT: usize = 2 * 1024;

/// How many pages' next version numbers the application keeps, when a [`SpentSet`] keeps the spent renders.
const PAGES_NUMBERED: usize = 10_000;

/// How many requests of renders spent before wait at once for what the first events made in a [`SpentSet`], each
/// looking in the set again and again: those past it look once.
const SHARED_WAITERS: usize = 64;

/// The first wait for what a render's first event made, which doubles up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_millis(10);

/// The longest wait between two looks for what a render's first event made.
const LONGEST_PAUSE: Duration = Duration::from_millis(250);

/// The first byte of a note in a [`SpentSet`]: its format.
const NOTE_FORMAT: u8 = 1;

/// The second byte of a note, sealed: what it holds.
const NOTE_TOKEN: u8 = 1;
const NOTE_WENT: u8 = 2;

const NONCE_LEN: usize = 12;

/// A render's id: when it was made, then random bits (#218); see [`RenderKey`].
pub(crate) fn new_render() -> u64 {
    new_render_id()
}

/// The error of a render that the application, its store or its set may have forgotten (#218): one made longer than the
/// state's time to live ago, or no later than the newest render of its page forgotten for the limits. Its page's state
/// is gone for it, as for a version gone, so its event runs nothing and the page reloads.
pub(crate) fn forgotten() -> Error {
    Error::new(
        ErrorKind::Expired,
        "the render is older than those its page remembers spent, so the page's state is gone for it",
    )
}

/// Whether the render `id` was made no further than `ttl` from now (#1611).
pub(crate) fn is_in_time(id: u64, ttl: Duration) -> bool {
    let ttl = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX);
    in_time(id >> RENDER_RANDOM_BITS, ttl, now_millis())
}

/// Whether a render made at `minted` is no further than `ttl` from `now`, before or after, all in milliseconds (#218).
fn in_time(minted: u64, ttl: u64, now: u64) -> bool {
    minted.saturating_add(ttl) >= now && minted <= now.saturating_add(ttl)
}

/// What spending an event's render gave.
pub(crate) enum Spent {
    /// The render's first event, which makes the version of this number.
    First(u32),
    /// The render was spent before: its first event makes what this one waits for.
    Again(Again),
    /// Every slot of the render's id holds another version's render (#390): the event runs nothing.
    Clashed,
}

/// A render spent before, and where its first event's version is.
pub(crate) struct Again {
    pub(crate) render: RenderKey,
    /// The token of the version the first event makes, which a store that spends renders knows at once.
    made: Option<StateToken>,
}

/// What becomes of an event without a session (#1611).
pub(crate) enum Turn {
    /// It runs, and what it did is noted under the version of this number.
    Runs(u32),
    /// It was sent before, and that one sent the browser to this address.
    Went(String),
    /// It was sent before, and answered with the page itself.
    Answered,
    /// It was sent before, and still runs.
    Running,
}

/// What a render's first event made, found.
pub(crate) enum Made {
    /// The version, with its token.
    Version(StateToken, StoredState),
    /// The address it sent the browser to, kept alone, when the version was too large to keep its token.
    Went(String),
}

/// A version the request spent a render for, until it saves what its event made: should it fail before, `state`, the
/// page as it was, is saved as that version, marked as failed, so the render's next event finds it and runs again.
/// `token` is the token of the version the render is of, which the store keeps instead when the event changed nothing
/// (#218).
pub(crate) struct Unsaved {
    pub(crate) key: StateKey,
    pub(crate) state: Bytes,
    pub(crate) render: RenderKey,
    pub(crate) token: StateToken,
    /// How long the store keeps what the event made.
    pub(crate) ttl: Duration,
}

/// Where the application spends the renders.
pub(crate) enum Renders {
    /// In the store, which [spends them](crate::StateStore::spends_renders).
    Store,
    /// In this server's memory.
    Memory(MemoryRenders),
    /// In a [`SpentSet`] the servers share (#198).
    Shared(SharedRenders),
}

impl Inner {
    /// Spends the render `render` of the version `stored` (#176), for an event of the request. A render made longer
    /// than the state's time to live ago is refused as expired, spending nothing (#218): the store, or the set, may
    /// have forgotten it, while its version lives on. So is one that reads as made later than that from now, the
    /// all-random id of an older Bails or the render of a server whose clock runs ahead: a store that forgot it would
    /// refuse every render of its page made before.
    ///
    /// The render of a page started again for `exchange`'s event (#1126) may be older: its instance is the render's own.
    pub(crate) async fn spend(&self, exchange: &Exchange, stored: &StateKey, render: u64) -> Result<Spent> {
        let render = RenderKey {
            session: stored.session.clone(),
            instance: stored.instance,
            version: stored.version,
            render,
        };
        let ttl = u64::try_from(self.state_ttl.as_millis()).unwrap_or(u64::MAX);
        if !exchange.is_restarted() && !in_time(render.minted(), ttl, now_millis()) {
            return Err(forgotten());
        }
        self.spend_for(render, self.state_ttl).await
    }

    /// Spends `render`, which is to be remembered for `ttl`, whenever it was made.
    async fn spend_for(&self, render: RenderKey, ttl: Duration) -> Result<Spent> {
        Ok(match &self.renders {
            Renders::Store => match self.store.spend(&render, ttl).await? {
                Spend::First { version } => Spent::First(version),
                Spend::Spent { token, .. } => Spent::Again(Again {
                    made: Some(token),
                    render,
                }),
                Spend::Clashed => {
                    tracing::warn!(
                        "a render's id, in each of its slots, is held by spent renders of other versions of its page \
                         (#390): its event runs nothing, and the browser gets the version it came from"
                    );
                    Spent::Clashed
                }
            },
            Renders::Memory(renders) => match renders.spend(&render, ttl)? {
                Some(version) => Spent::First(version),
                None => Spent::Again(Again { made: None, render }),
            },
            Renders::Shared(shared) => {
                if shared.spend(&render, ttl).await? {
                    Spent::First(shared.numbers.next(&render)?)
                } else {
                    Spent::Again(Again { made: None, render })
                }
            }
        })
    }

    /// The number of a version made without an event, by a resource's `POST` or in a double submit's stead, from a
    /// render of its own, which nothing else spends.
    pub(crate) async fn next_version(&self, exchange: &Exchange, stored: &StateKey) -> Result<u32> {
        if let Renders::Shared(shared) = &self.renders {
            // Nothing else brings the render: the set need not know it.
            return shared.numbers.next(&RenderKey {
                session: stored.session.clone(),
                instance: stored.instance,
                version: stored.version,
                render: new_render(),
            });
        }
        loop {
            if let Spent::First(version) = self.spend(exchange, stored, new_render()).await? {
                return Ok(version);
            }
        }
    }

    /// Notes that the request spent `render`, of the version of `token`, for the version `key`, whose state is `state`
    /// until the request saves another.
    pub(crate) fn unsaved(
        &self,
        exchange: &Exchange,
        key: StateKey,
        state: Bytes,
        render: RenderKey,
        token: StateToken,
    ) {
        *exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner) = Some(Unsaved {
            key,
            state,
            render,
            token,
            ttl: self.state_ttl,
        });
    }

    /// Spends the render `id` of a page that takes events without a session (#1611), of the version `stored`, for as long
    /// as such events run. The store keeps no state of the page: under the version's number goes a note of what the event
    /// did, that it failed until it is [`answered_stateless`](Self::answered_stateless).
    pub(crate) async fn spend_stateless(&self, exchange: &Exchange, stored: &StateKey, id: u64) -> Result<Turn> {
        let render = RenderKey {
            session: stored.session.clone(),
            instance: stored.instance,
            version: stored.version,
            render: id,
        };
        let (version, render) = match self.spend_for(render.clone(), self.stateless_events_ttl).await? {
            Spent::First(version) => (version, render),
            Spent::Clashed => return Ok(Turn::Answered),
            Spent::Again(again) => match self.made(exchange, &again).await? {
                None => return Ok(Turn::Running),
                Some(Made::Went(url)) => return Ok(Turn::Went(url)),
                Some(Made::Version(_, made)) => match postcard::from_bytes(&made.state) {
                    Ok(Outcome::Failed) => (made.key.version, again.render),
                    Ok(Outcome::Went(url)) if !url.is_empty() => return Ok(Turn::Went(url)),
                    _ => return Ok(Turn::Answered),
                },
            },
        };
        *exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner) = Some(Unsaved {
            key: StateKey {
                version,
                ..stored.clone()
            },
            state: Bytes::new(),
            render,
            token: StateToken::new(""),
            ttl: self.stateless_events_ttl,
        });
        self.detach(exchange);
        Ok(Turn::Runs(version))
    }

    /// Spends the one-time URL `id` of a download that an event of the page `instance`, which has no session, ordered
    /// (#1652), as a render of that page, for `ttl`: whether it was not spent before.
    pub(crate) async fn spend_download(&self, instance: InstanceId, id: u64, ttl: Duration) -> Result<bool> {
        let render = RenderKey {
            session: crate::state::stateless(instance),
            instance,
            version: 0,
            render: id,
        };
        Ok(matches!(self.spend_for(render, ttl).await?, Spent::First(_)))
    }

    /// Notes that the event whose render the request [spent](Self::spend_stateless) is done: it sent the browser to `url`,
    /// or, with none, answered with the page itself.
    pub(crate) async fn answered_stateless(&self, exchange: &Exchange, url: Option<&str>) -> Result<()> {
        let unsaved = exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some(unsaved) = unsaved else {
            return Ok(());
        };
        let outcome = Outcome::Went(url.unwrap_or_default().to_owned());
        let note =
            postcard::to_allocvec(&outcome).map_err(|error| Error::internal("cannot encode the outcome", error))?;
        let token = self.store.save(&unsaved.key, note.into(), unsaved.ttl).await?;
        self.note_made(&unsaved.render, &token, url, unsaved.ttl).await;
        Ok(())
    }

    /// Saves the version a render's first event made, `state` under `key`, which `went` sent the browser on from.
    /// From then on, the handler's work is done: should the request fail after this, as in rendering its Ajax answer,
    /// the version stays, and the render's next event goes there.
    pub(crate) async fn save_made(
        &self,
        exchange: &Exchange,
        key: &StateKey,
        state: Bytes,
        went: Option<&str>,
    ) -> Result<StateToken> {
        let unsaved = exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner).take();
        let token = self.save(key, state).await?;
        if let Some(unsaved) = unsaved {
            self.note_made(&unsaved.render, &token, went, unsaved.ttl).await;
        }
        Ok(token)
    }

    /// Keeps the version the request's render is of, instead of saving a new one, when its event left it as it was
    /// (#218): the store keeps it as if it had just been saved, and the render's later events go to it, as to what its
    /// first event made. Gives the version's token, or none when the store keeps no versions, or no longer has this
    /// one: the request then saves what its event made, as any. Should the store fail, the request fails, and its
    /// version is saved as the page was, marked as failed, as after any failure.
    pub(crate) async fn keep_made(&self, exchange: &Exchange) -> Result<Option<StateToken>> {
        let (render, token) = {
            let unsaved = exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner);
            match unsaved.as_ref() {
                Some(unsaved) => (unsaved.render.clone(), unsaved.token.clone()),
                None => return Ok(None),
            }
        };
        let Some(kept) = self.store.keep(&render, &token, self.state_ttl).await? else {
            return Ok(None);
        };
        exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner).take();
        self.note_made(&render, &kept, None, self.state_ttl).await;
        Ok(Some(kept))
    }

    /// Notes what the first event of `render` made, when the application keeps the spent renders: the version of
    /// `token`, which `went` sent the browser on from. A set that fails to note it is logged: the event's work is done,
    /// and a later event of the render waits for it, then goes to the page as it was.
    async fn note_made(&self, render: &RenderKey, token: &StateToken, went: Option<&str>, ttl: Duration) {
        match &self.renders {
            Renders::Store => {}
            Renders::Memory(renders) => renders.made(render, token, went),
            Renders::Shared(shared) => {
                if let Err(error) = shared.note(render, token, went, ttl).await {
                    tracing::warn!(
                        error = %error,
                        "what an event made could not be noted in the spent set (#198): a double submit of it waits, \
                         then shows the page as it was"
                    );
                }
            }
        }
    }

    /// Saves the version the request spent a render for as the page was, marked as failed, when the request failed,
    /// panicked or was refused after it spent the render and before it saved what its event made: nothing of its
    /// handler was saved, so a later event of the render, which finds it at once, runs, as a try again.
    pub(crate) async fn save_unsaved(&self, exchange: &Exchange) {
        let unsaved = exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some(unsaved) = unsaved else {
            return;
        };
        let failed = match super::pages::failed(&unsaved.state) {
            Ok(failed) => failed,
            Err(error) => {
                tracing::warn!(error = %error, "the page's version, as it was, could not be made for the event that failed");
                return;
            }
        };
        match self.store.save(&unsaved.key, failed, unsaved.ttl).await {
            Ok(token) => self.note_made(&unsaved.render, &token, None, unsaved.ttl).await,
            Err(error) => tracing::warn!(
                error = %error,
                "the page's version, as it was, could not be saved for the event that failed"
            ),
        }
    }

    /// What the first event of the render `again` made: looked for until it is there, for up to the
    /// [stale wait](crate::AppBuilder::stale_wait), with the runtime's [`Timer`]. Without one, it looks once; and so
    /// does a request that would look in a [`SpentSet`] while [`SHARED_WAITERS`] others do.
    pub(crate) async fn made(&self, exchange: &Exchange, again: &Again) -> Result<Option<Made>> {
        let waiting = match &self.renders {
            Renders::Shared(shared) => match shared.wait() {
                Some(waiting) => Some(waiting),
                None => return self.find_made(again).await,
            },
            _ => None,
        };
        let timer = exchange.parts.extensions.get::<Timer>();
        let deadline = Instant::now() + self.stale_wait;
        let mut pause = FIRST_PAUSE;
        let made = loop {
            if let Some(made) = self.find_made(again).await? {
                break Some(made);
            }
            let Some(timer) = timer else {
                break None;
            };
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break None;
            }
            timer.sleep(pause.min(left)).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        };
        drop(waiting);
        Ok(made)
    }

    async fn find_made(&self, again: &Again) -> Result<Option<Made>> {
        let kept = match (&again.made, &self.renders) {
            (Some(token), _) => Some(Kept::Token(token.clone())),
            (None, Renders::Memory(renders)) => renders.made_by(&again.render),
            (None, Renders::Shared(shared)) => shared.noted(&again.render).await?,
            (None, Renders::Store) => None,
        };
        let token = match kept {
            Some(Kept::Token(token)) => token,
            Some(Kept::Went(url)) => return Ok(Some(Made::Went(url))),
            None => return Ok(None),
        };
        if let Some(stored) = self.store.load(&again.render.session, &token).await? {
            return Ok(Some(Made::Version(token, stored)));
        }
        // The store named the version of the number the render's first event took, which that event may have left
        // unsaved, keeping the version it came from instead (#218): asked again, the store names the version kept.
        if matches!(self.renders, Renders::Store)
            && let Spend::Spent { token: kept, .. } = self.store.spend(&again.render, self.state_ttl).await?
            && kept != token
        {
            return Ok(self
                .store
                .load(&again.render.session, &kept)
                .await?
                .map(|stored| Made::Version(kept, stored)));
        }
        Ok(None)
    }
}

/// What a render's first event made, as this server keeps it.
#[derive(Clone)]
enum Kept {
    Token(StateToken),
    Went(String),
}

/// The spent renders this server keeps, when the store does not.
pub(crate) struct MemoryRenders {
    kept: Mutex<SpentKept>,
}

#[derive(Default)]
struct SpentKept {
    sessions: HashMap<SessionId, SessionRenders>,
    /// The renders by when they were spent, each by its session and its serial number, to forget the oldest past the
    /// limit; one forgotten for its session's limit stays here until it comes up, or the queue is cleaned.
    order: VecDeque<(SessionId, u64)>,
    serial: u64,
    count: usize,
    /// The sessions whose renders were all forgotten for the limit of all of them while they were in time, oldest
    /// first, which the server keeps for when they were made (#218); past [`RENDERS_IN_ALL`], the oldest goes, and when
    /// its newest forgotten render was made goes to `forgotten`.
    floored: VecDeque<SessionId>,
    /// When the newest render was made among those of the sessions this server forgot whole (#218), which a render it
    /// does not keep, made no later, was, of whichever session.
    forgotten: Option<u64>,
}

#[derive(Default)]
struct SessionRenders {
    renders: VecDeque<SpentRender>,
    /// The session's last pages.
    pages: VecDeque<PageRenders>,
    /// When the newest render was made among those forgotten whose page this server no longer remembers (#218),
    /// which a render it does not keep, made no later, was, of whichever page of the session.
    forgotten: Option<u64>,
}

/// What this server remembers of a page's renders besides those it keeps.
struct PageRenders {
    instance: InstanceId,
    /// The last version number given, so two renders of one version do not make versions of one number.
    next: u32,
    /// When the newest render forgotten for the limits was made (#218), which a render not kept, made no later, was.
    forgotten: Option<u64>,
}

impl SessionRenders {
    /// Forgets the render spent longest ago, and notes when it was made for its page, or, when the server no longer
    /// remembers the page, for the session.
    fn forget_oldest(&mut self) {
        let Some(spent) = self.renders.pop_front() else {
            return;
        };
        match self.pages.iter_mut().find(|page| page.instance == spent.instance) {
            Some(page) => page.forgotten = page.forgotten.max(Some(spent.minted())),
            None => self.forgotten = self.forgotten.max(Some(spent.minted())),
        }
    }

    /// When the newest render the session forgot was made, of whichever page.
    fn newest_forgotten(&self) -> Option<u64> {
        self.pages
            .iter()
            .map(|page| page.forgotten)
            .fold(self.forgotten, Option::max)
    }
}

struct SpentRender {
    serial: u64,
    instance: InstanceId,
    /// The version it is of (#390).
    version: u32,
    render: u64,
    made: Option<Kept>,
    expires: Instant,
}

impl SpentRender {
    /// When the render was made (#218).
    fn minted(&self) -> u64 {
        self.render >> RENDER_RANDOM_BITS
    }

    /// Whether it is `render`, of a page of its session: of its page and its version, with its id (#390).
    fn is(&self, render: &RenderKey) -> bool {
        self.instance == render.instance && self.version == render.version && self.render == render.render
    }
}

impl MemoryRenders {
    pub(crate) fn new() -> Self {
        Self {
            kept: Mutex::new(SpentKept::default()),
        }
    }

    /// Spends `render`: the number of the version its event makes, or `None` when it was spent before. A render it does
    /// not keep, made no later than the newest one it forgot for the limits, of its page, or of a page of its session
    /// it no longer remembers, or of a session it forgot whole, is refused as expired (#218).
    fn spend(&self, render: &RenderKey, ttl: Duration) -> Result<Option<u32>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = &mut *kept;
        let now = Instant::now();
        // The application refuses a render made before this, whatever the server remembers of it.
        let oldest = now_millis().saturating_sub(u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX));
        let all = kept.forgotten;
        let session = kept.sessions.entry(render.session.clone()).or_default();
        while session.renders.front().is_some_and(|spent| spent.expires <= now) {
            session.renders.pop_front();
            kept.count -= 1;
        }
        if session.renders.iter().any(|spent| spent.is(render)) {
            return Ok(None);
        }
        let at = match session.pages.iter().position(|page| page.instance == render.instance) {
            Some(at) => at,
            None => {
                // A page the server forgets leaves when its newest forgotten render was made to its session.
                if session.pages.len() == RENDERS_PER_SESSION
                    && let Some(gone) = session.pages.pop_front()
                {
                    session.forgotten = session.forgotten.max(gone.forgotten);
                }
                session.pages.push_back(PageRenders {
                    instance: render.instance,
                    next: 0,
                    forgotten: None,
                });
                session.pages.len() - 1
            }
        };
        let floor = session.pages[at].forgotten.max(session.forgotten).max(all);
        if floor.is_some_and(|floor| render.minted() <= floor) {
            return Err(forgotten());
        }
        let next = &mut session.pages[at].next;
        let version = (*next).max(render.version).checked_add(1).ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the page instance has had as many versions as their numbers can count",
            )
        })?;
        *next = version;
        kept.serial += 1;
        session.renders.push_back(SpentRender {
            serial: kept.serial,
            instance: render.instance,
            version: render.version,
            render: render.render,
            made: None,
            expires: now + ttl,
        });
        kept.count += 1;
        if session.renders.len() > RENDERS_PER_SESSION {
            session.forget_oldest();
            kept.count -= 1;
        }
        kept.order.push_back((render.session.clone(), kept.serial));
        kept.forget_past_limit(oldest);
        Ok(Some(version))
    }

    /// Notes what the first event of `render` made: the version of `token`, which `went` sent the browser on from.
    fn made(&self, render: &RenderKey, token: &StateToken, went: Option<&str>) {
        let made = if token.as_str().len() <= MADE_LIMIT {
            Kept::Token(token.clone())
        } else if let Some(url) = went.filter(|url| url.len() <= MADE_LIMIT) {
            Kept::Went(url.to_owned())
        } else {
            return;
        };
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(spent) = kept
            .sessions
            .get_mut(&render.session)
            .and_then(|session| session.renders.iter_mut().find(|spent| spent.is(render)))
        {
            spent.made = Some(made);
        }
    }

    fn made_by(&self, render: &RenderKey) -> Option<Kept> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.sessions
            .get(&render.session)?
            .renders
            .iter()
            .find(|spent| spent.is(render))?
            .made
            .clone()
    }
}

impl SpentKept {
    /// Forgets the renders spent longest ago past the limit of all of them; a session whose renders are all forgotten
    /// goes with them, or, while one made at `oldest` or later was, is kept for when they were made.
    fn forget_past_limit(&mut self, oldest: u64) {
        while self.count > RENDERS_IN_ALL {
            let Some((id, serial)) = self.order.pop_front() else {
                break;
            };
            let Some(session) = self.sessions.get_mut(&id) else {
                continue;
            };
            if session.renders.front().is_some_and(|spent| spent.serial == serial) {
                session.forget_oldest();
                self.count -= 1;
            }
            if session.renders.is_empty() {
                self.forget_session(id, oldest);
            }
        }
        if self.order.len() > 2 * RENDERS_IN_ALL {
            let sessions = &self.sessions;
            self.order.retain(|(id, serial)| {
                sessions
                    .get(id)
                    .is_some_and(|session| session.renders.iter().any(|spent| spent.serial == *serial))
            });
        }
    }
}

impl SpentKept {
    /// Forgets the session `id`, whose renders are all forgotten (#218): at once when the newest of them was made
    /// before `oldest`, as the application refuses every render made before then; otherwise once [`RENDERS_IN_ALL`]
    /// sessions more were, and then when its newest forgotten render was made goes to every session's.
    fn forget_session(&mut self, id: SessionId, oldest: u64) {
        let newest = self.sessions.get(&id).and_then(SessionRenders::newest_forgotten);
        if newest.is_none_or(|newest| newest < oldest) {
            self.sessions.remove(&id);
            return;
        }
        self.floored.push_back(id);
        while self.floored.len() > RENDERS_IN_ALL {
            let Some(id) = self.floored.pop_front() else {
                break;
            };
            // A session that spent renders since is not forgotten.
            if self.sessions.get(&id).is_some_and(|session| session.renders.is_empty()) {
                let newest = self.sessions.remove(&id).and_then(|session| session.newest_forgotten());
                self.forgotten = self.forgotten.max(newest);
            }
        }
    }
}

/// The spent renders in a [`SpentSet`] the servers share (#198), and the numbers of the versions, which this server
/// gives.
pub(crate) struct SharedRenders {
    set: Box<dyn SpentSet>,
    /// The HMAC that derives the marks, keyed with the application's secret and fed its label.
    marks: HmacSha256,
    /// The cipher that seals the notes, with a key derived from the secret.
    notes: ChaCha20Poly1305,
    pub(crate) numbers: PageNumbers,
    /// How many requests look in the set for what a render's first event made.
    waiting: AtomicUsize,
    /// The [format of the marks](crate::state::SPENT_MARK_FORMAT) it spends (#398).
    format: u8,
}

impl SharedRenders {
    pub(crate) fn new(set: Box<dyn SpentSet>, secret: &[u8; 32], format: u8) -> Self {
        let mut marks = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
        marks.update(b"bails spent render\0");
        let mut key = HmacSha256::new_from_slice(secret).expect("HMAC takes keys of any length");
        key.update(b"bails spent note\0");
        let key: [u8; 32] = key.finalize().into_bytes().into();
        Self {
            set,
            marks,
            notes: ChaCha20Poly1305::new_from_slice(&key).expect("the key has 32 bytes"),
            numbers: PageNumbers::default(),
            waiting: AtomicUsize::new(0),
            format,
        }
    }

    /// The marks of `render` in the set, each the first 16 bytes of an HMAC of its session's id, framed with its
    /// length, its page instance, the version it is of and its id, so the set learns none of them, and no two renders
    /// of a page share a mark (#398); then, while the marks are pinned to format 1, the mark of format 1, of the same
    /// without the version, which the servers of before spend.
    fn marks(&self, render: &RenderKey) -> Vec<SpentId> {
        let mut marks = vec![self.mark(render, Some(render.version))];
        if self.format < 2 {
            marks.push(self.mark(render, None));
        }
        marks
    }

    fn mark(&self, render: &RenderKey, version: Option<u32>) -> SpentId {
        let mut mac = self.marks.clone();
        let session = render.session.as_str().as_bytes();
        mac.update(&(session.len() as u64).to_be_bytes());
        mac.update(session);
        mac.update(&render.instance.0.to_be_bytes());
        if let Some(version) = version {
            mac.update(&version.to_be_bytes());
        }
        mac.update(&render.render.to_be_bytes());
        let bytes: [u8; 32] = mac.finalize().into_bytes().into();
        SpentId::from_bytes(bytes[..16].try_into().expect("16 bytes"))
    }

    /// Spends `render` in the set: `true` for its first event, when it is the first to spend each of its
    /// [marks](Self::marks), the next spent only after the one before was new. An error of the set refuses the event:
    /// its handler does not run unspent.
    async fn spend(&self, render: &RenderKey, ttl: Duration) -> Result<bool> {
        for mark in self.marks(render) {
            let first = self.set.spend(&mark, ttl).await.map_err(|error| {
                Error::new(ErrorKind::Internal, "the spent set cannot spend a render").with_source(error)
            })?;
            if !first {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Notes in the set what the first event of `render` made, under each of its [marks](Self::marks), as
    /// [`MemoryRenders::made`] keeps it: the token of its version, or else the address `went` sent the browser to,
    /// when it is no larger than [`MADE_LIMIT`]; else nothing.
    async fn note(&self, render: &RenderKey, token: &StateToken, went: Option<&str>, ttl: Duration) -> Result<()> {
        let (kind, made) = if token.as_str().len() <= MADE_LIMIT {
            (NOTE_TOKEN, token.as_str())
        } else if let Some(url) = went.filter(|url| url.len() <= MADE_LIMIT) {
            (NOTE_WENT, url)
        } else {
            return Ok(());
        };
        for mark in self.marks(render) {
            let note = self.seal(&mark, kind, made);
            self.set.note(&mark, note, ttl).await.map_err(|error| {
                Error::new(ErrorKind::Internal, "the spent set cannot note what an event made").with_source(error)
            })?;
        }
        Ok(())
    }

    /// What the set noted for `render`, under the first of its [marks](Self::marks) that has a note: `None` while
    /// none has, and for a note that does not open, which is logged.
    async fn noted(&self, render: &RenderKey) -> Result<Option<Kept>> {
        for mark in self.marks(render) {
            let Some(note) = self.set.noted(&mark).await.map_err(|error| {
                Error::new(ErrorKind::Internal, "the spent set cannot give what an event made").with_source(error)
            })?
            else {
                continue;
            };
            let kept = self.open(&mark, &note);
            if kept.is_none() {
                tracing::warn!(
                    "a note of the spent set (#198) does not open: it is not the application's, and is ignored"
                );
            }
            return Ok(kept);
        }
        Ok(None)
    }

    /// `made`, of kind `kind`, sealed for the mark `mark`: the format, a random nonce, then `kind` and `made` encrypted
    /// with ChaCha20-Poly1305, which authenticates the format and the mark too, so a note does not open for another
    /// render.
    fn seal(&self, mark: &SpentId, kind: u8, made: &str) -> Bytes {
        let nonce: [u8; NONCE_LEN] = random_bytes();
        let mut plain = Vec::with_capacity(1 + made.len());
        plain.push(kind);
        plain.extend_from_slice(made.as_bytes());
        let aad = [&[NOTE_FORMAT][..], mark.as_str().as_bytes()].concat();
        let sealed = self
            .notes
            .encrypt(&Nonce::from(nonce), Payload { msg: &plain, aad: &aad })
            .expect("encryption in memory does not fail");
        let mut note = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
        note.push(NOTE_FORMAT);
        note.extend_from_slice(&nonce);
        note.extend_from_slice(&sealed);
        Bytes::from(note)
    }

    /// What `note` holds, when it is one [`seal`](Self::seal) made for `mark`.
    fn open(&self, mark: &SpentId, note: &[u8]) -> Option<Kept> {
        let [NOTE_FORMAT, rest @ ..] = note else {
            return None;
        };
        let (nonce, sealed) = rest.split_at_checked(NONCE_LEN)?;
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        let aad = [&[NOTE_FORMAT][..], mark.as_str().as_bytes()].concat();
        let plain = self
            .notes
            .decrypt(&Nonce::from(nonce), Payload { msg: sealed, aad: &aad })
            .ok()?;
        let (kind, made) = plain.split_first()?;
        let made = String::from_utf8(made.to_vec()).ok()?;
        match *kind {
            NOTE_TOKEN => Some(Kept::Token(StateToken::new(made))),
            NOTE_WENT => Some(Kept::Went(made)),
            _ => None,
        }
    }

    /// A place among the requests that wait for what a render's first event made, while fewer than
    /// [`SHARED_WAITERS`] do; it is given back when dropped.
    fn wait(&self) -> Option<Waiting<'_>> {
        let waiting = Waiting(&self.waiting);
        (self.waiting.fetch_add(1, Ordering::AcqRel) < SHARED_WAITERS).then_some(waiting)
    }
}

/// A request's place among those that wait for what a render's first event made in a [`SpentSet`].
struct Waiting<'a>(&'a AtomicUsize);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The next version number of this server's last pages, when a [`SpentSet`] keeps the spent renders: a page's first
/// events on this server take numbers each higher than the last, as with the renders in its memory. Another server
/// may give a version of the same page the same number: a store that keeps the state in the page keeps each version
/// in its own token, never under its number, so neither takes the other's place.
#[derive(Default)]
pub(crate) struct PageNumbers {
    kept: Mutex<Numbered>,
}

#[derive(Default)]
struct Numbered {
    pages: HashMap<(SessionId, InstanceId), (u32, u64)>,
    /// The pages by when they took a number, each with its serial number, to forget the oldest past the limit.
    order: VecDeque<((SessionId, InstanceId), u64)>,
    serial: u64,
}

impl PageNumbers {
    /// The number of the version the first event of `render` makes: higher than the version rendered and than the
    /// last this server gave the page.
    pub(crate) fn next(&self, render: &RenderKey) -> Result<u32> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = &mut *kept;
        let page = (render.session.clone(), render.instance);
        let last = kept.pages.get(&page).map_or(0, |(last, _)| *last);
        let version = last.max(render.version).checked_add(1).ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the page instance has had as many versions as their numbers can count",
            )
        })?;
        kept.serial += 1;
        kept.pages.insert(page.clone(), (version, kept.serial));
        kept.order.push_back((page, kept.serial));
        while kept.pages.len() > PAGES_NUMBERED || kept.order.len() > 2 * PAGES_NUMBERED {
            let Some((page, serial)) = kept.order.pop_front() else {
                break;
            };
            if kept.pages.get(&page).is_some_and(|(_, last)| *last == serial) {
                kept.pages.remove(&page);
            }
        }
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    fn render(session: &SessionId, instance: u64, version: u32, render: u64) -> RenderKey {
        RenderKey {
            session: session.clone(),
            instance: InstanceId(instance),
            version,
            render,
        }
    }

    #[test]
    fn a_render_is_spent_once_and_gets_a_number_of_its_own() {
        let renders = MemoryRenders::new();
        let session = SessionId::generate();

        assert_eq!(renders.spend(&render(&session, 1, 3, 7), HOUR).unwrap(), Some(4));
        assert_eq!(renders.spend(&render(&session, 1, 3, 7), HOUR).unwrap(), None);
        // Another render of the same version, another tab: the next number.
        assert_eq!(renders.spend(&render(&session, 1, 3, 8), HOUR).unwrap(), Some(5));
        assert_eq!(renders.spend(&render(&session, 1, 9, 9), HOUR).unwrap(), Some(10));
        // Another page, another session.
        assert_eq!(renders.spend(&render(&session, 2, 3, 7), HOUR).unwrap(), Some(4));
        let other = SessionId::generate();
        assert_eq!(renders.spend(&render(&other, 1, 3, 7), HOUR).unwrap(), Some(4));
    }

    #[test]
    fn two_renders_of_a_page_made_in_one_millisecond_are_spent_once_each() {
        // As an Ajax answer and the next one make them (#388): their ids differ in their random bits alone.
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        let now = now_millis();
        let first = render(&session, 1, 3, crate::state::render_id(now, 1));
        let second = render(&session, 1, 4, crate::state::render_id(now, 2));

        assert_eq!(renders.spend(&first, HOUR).unwrap(), Some(4));
        renders.made(&first, &StateToken::new("1.4"), None);
        assert_eq!(renders.spend(&second, HOUR).unwrap(), Some(5));
        renders.made(&second, &StateToken::new("1.5"), None);

        assert_eq!(renders.spend(&first, HOUR).unwrap(), None);
        assert_eq!(renders.spend(&second, HOUR).unwrap(), None);
        assert!(matches!(renders.made_by(&first), Some(Kept::Token(token)) if token.as_str() == "1.4"));
        assert!(matches!(renders.made_by(&second), Some(Kept::Token(token)) if token.as_str() == "1.5"));
    }

    #[test]
    fn renders_of_two_versions_that_share_an_id_are_spent_once_each_and_keep_what_each_made() {
        // As two servers may make them in one millisecond (#390).
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        let id = crate::state::render_id(now_millis(), 7);
        let older = render(&session, 1, 3, id);
        let newer = render(&session, 1, 5, id);

        assert_eq!(renders.spend(&older, HOUR).unwrap(), Some(4));
        renders.made(&older, &StateToken::new("1.4"), None);
        assert!(renders.made_by(&newer).is_none());
        assert_eq!(renders.spend(&newer, HOUR).unwrap(), Some(6));
        renders.made(&newer, &StateToken::new("1.6"), None);

        assert_eq!(renders.spend(&older, HOUR).unwrap(), None);
        assert_eq!(renders.spend(&newer, HOUR).unwrap(), None);
        assert!(matches!(renders.made_by(&older), Some(Kept::Token(token)) if token.as_str() == "1.4"));
        assert!(matches!(renders.made_by(&newer), Some(Kept::Token(token)) if token.as_str() == "1.6"));
    }

    #[test]
    fn what_an_event_made_is_kept_with_its_render_when_it_is_small() {
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        let spent = render(&session, 1, 0, 1);
        renders.spend(&spent, HOUR).unwrap();
        assert!(renders.made_by(&spent).is_none());

        renders.made(&spent, &StateToken::new("1.1"), None);
        assert!(matches!(renders.made_by(&spent), Some(Kept::Token(token)) if token.as_str() == "1.1"));

        let large = StateToken::new("x".repeat(MADE_LIMIT + 1));
        renders.made(&spent, &large, Some("/paid"));
        assert!(matches!(renders.made_by(&spent), Some(Kept::Went(url)) if url == "/paid"));

        let other = render(&session, 1, 0, 2);
        renders.spend(&other, HOUR).unwrap();
        renders.made(&other, &large, None);
        assert!(renders.made_by(&other).is_none());
    }

    /// The render `id` of version 0 of page `instance`, made `minted` milliseconds after a moment of 2026.
    fn made(session: &SessionId, instance: u64, minted: u64, id: u64) -> RenderKey {
        render(
            session,
            instance,
            0,
            crate::state::render_id(1_780_000_000_000 + minted, id),
        )
    }

    #[test]
    fn a_render_is_in_time_within_the_states_time_to_live_of_now_before_or_after() {
        let (now, ttl) = (1_780_000_000_000, 60_000);
        for minted in [now, now - ttl, now + ttl] {
            assert!(in_time(minted, ttl, now), "{minted}");
        }
        for minted in [0, now - ttl - 1, now + ttl + 1, u64::MAX >> RENDER_RANDOM_BITS] {
            assert!(!in_time(minted, ttl, now), "{minted}");
        }
        // The all-random id of an older Bails reads as made centuries from now, or before 2000, nearly always.
        let old = RenderKey {
            session: SessionId::generate(),
            instance: InstanceId(1),
            version: 0,
            render: 0x9f3c_5e0a_17b2_44d1,
        };
        assert!(!in_time(old.minted(), ttl, now));
    }

    #[test]
    fn a_session_keeps_its_last_16_renders_and_the_server_its_last_10_000() {
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        let early = made(&session, 2, 0, 99);
        for id in 0..=RENDERS_PER_SESSION as u64 {
            renders.spend(&made(&session, 1, id, id), HOUR).unwrap();
        }
        let last = RENDERS_PER_SESSION as u64;
        assert_eq!(renders.spend(&made(&session, 1, last, last), HOUR).unwrap(), None);
        // The render forgotten, and one of its page made no later, are refused, never spent anew (#218).
        for older in [made(&session, 1, 0, 0), made(&session, 1, 0, 99)] {
            assert_eq!(renders.spend(&older, HOUR).unwrap_err().kind(), ErrorKind::Expired);
        }
        assert!(renders.spend(&made(&session, 1, last + 1, 99), HOUR).unwrap().is_some());
        // Another page of the session forgot nothing.
        assert!(renders.spend(&early, HOUR).unwrap().is_some());

        let sessions: Vec<SessionId> = (0..RENDERS_IN_ALL / 10 + 1).map(|_| SessionId::generate()).collect();
        for session in &sessions {
            for id in 0..10 {
                renders.spend(&render(session, 1, 0, id), HOUR).unwrap();
            }
        }
        let kept = renders.kept.lock().unwrap();
        assert_eq!(kept.count, RENDERS_IN_ALL);
        assert_eq!(
            kept.sessions
                .values()
                .map(|session| session.renders.len())
                .sum::<usize>(),
            RENDERS_IN_ALL
        );
        assert!(kept.order.len() <= 2 * RENDERS_IN_ALL);
        assert!(
            !kept.sessions.contains_key(&sessions[0]),
            "the first session's renders were spent longest ago"
        );
    }

    /// The render `id` of version 0 of page `instance` of `session`, made `after` milliseconds after `now`.
    fn fresh(session: &SessionId, instance: u64, (now, after): (u64, u64), id: u64) -> RenderKey {
        render(session, instance, 0, crate::state::render_id(now + after, id))
    }

    #[test]
    fn a_page_the_server_no_longer_remembers_leaves_when_its_forgotten_renders_were_made_to_its_session() {
        let (renders, now) = (MemoryRenders::new(), now_millis());
        let session = SessionId::generate();
        let first = fresh(&session, 1, (now, 0), 1);
        renders.spend(&first, HOUR).unwrap();
        // A render of each of 16 pages more: the first page is forgotten, then its render.
        for instance in 2..=17 {
            renders
                .spend(&fresh(&session, instance, (now, instance), 1), HOUR)
                .unwrap();
        }

        for older in [first, fresh(&session, 1, (now, 0), 2), fresh(&session, 2, (now, 0), 2)] {
            assert_eq!(
                renders.spend(&older, HOUR).unwrap_err().kind(),
                ErrorKind::Expired,
                "a render made no later than one forgotten, of whichever page of the session"
            );
        }
        assert!(
            renders
                .spend(&fresh(&session, 1, (now, 100), 3), HOUR)
                .unwrap()
                .is_some()
        );
        assert!(
            renders
                .spend(&fresh(&SessionId::generate(), 1, (now, 0), 1), HOUR)
                .unwrap()
                .is_some(),
            "another session forgot nothing"
        );
    }

    #[test]
    fn a_session_whose_renders_were_all_forgotten_while_in_time_is_kept_for_when_they_were_made() {
        let (renders, now) = (MemoryRenders::new(), now_millis());
        let session = SessionId::generate();
        let early = fresh(&session, 1, (now, 0), 1);
        renders.spend(&early, HOUR).unwrap();
        // Ten thousand renders of other sessions: the session's is forgotten.
        let spend_others = |count: usize, after: u64| {
            for _ in 0..count {
                renders
                    .spend(&fresh(&SessionId::generate(), 1, (now, after), 1), HOUR)
                    .unwrap();
            }
        };
        spend_others(RENDERS_IN_ALL, 10);
        assert!(renders.kept.lock().unwrap().sessions[&session].renders.is_empty());
        assert_eq!(renders.spend(&early, HOUR).unwrap_err().kind(), ErrorKind::Expired);

        // Ten thousand sessions more forgotten whole: the first goes, and when its render was made with it to all.
        spend_others(RENDERS_IN_ALL + 1, 20);
        {
            let kept = renders.kept.lock().unwrap();
            assert!(!kept.sessions.contains_key(&session));
            assert!(kept.floored.len() <= RENDERS_IN_ALL);
            assert!(kept.forgotten.is_some());
        }
        assert_eq!(renders.spend(&early, HOUR).unwrap_err().kind(), ErrorKind::Expired);
        assert!(
            renders
                .spend(&fresh(&session, 1, (now, 30), 3), HOUR)
                .unwrap()
                .is_some()
        );

        // Renders made longer ago than the state's time to live: their sessions go at once.
        let renders = MemoryRenders::new();
        let old = SessionId::generate();
        renders.spend(&render(&old, 1, 0, 7), HOUR).unwrap();
        for _ in 0..RENDERS_IN_ALL {
            renders.spend(&render(&SessionId::generate(), 1, 0, 7), HOUR).unwrap();
        }
        let kept = renders.kept.lock().unwrap();
        assert!(!kept.sessions.contains_key(&old));
        assert!(kept.floored.is_empty() && kept.forgotten.is_none());
    }

    #[test]
    fn a_spent_render_is_forgotten_once_its_time_passed() {
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        renders.spend(&render(&session, 1, 0, 1), Duration::ZERO).unwrap();
        assert_eq!(renders.spend(&render(&session, 1, 0, 1), HOUR).unwrap(), Some(2));
    }

    /// A spent set in memory, shared by its clones.
    #[derive(Clone, Default)]
    struct Set(std::sync::Arc<Mutex<HashMap<SpentId, Option<Bytes>>>>);

    impl SpentSet for Set {
        fn spend<'a>(&'a self, id: &'a SpentId, _ttl: Duration) -> crate::BoxFuture<'a, Result<bool>> {
            let mut marks = self.0.lock().unwrap();
            let first = !marks.contains_key(id);
            marks.entry(id.clone()).or_insert(None);
            Box::pin(std::future::ready(Ok(first)))
        }

        fn note<'a>(&'a self, id: &'a SpentId, note: Bytes, _ttl: Duration) -> crate::BoxFuture<'a, Result<()>> {
            if let Some(kept) = self.0.lock().unwrap().get_mut(id) {
                *kept = Some(note);
            }
            Box::pin(std::future::ready(Ok(())))
        }

        fn noted<'a>(&'a self, id: &'a SpentId) -> crate::BoxFuture<'a, Result<Option<Bytes>>> {
            let note = self.0.lock().unwrap().get(id).cloned().flatten();
            Box::pin(std::future::ready(Ok(note)))
        }
    }

    fn shared(set: &Set, secret: u8) -> SharedRenders {
        pinned(set, secret, crate::state::SPENT_MARK_FORMAT)
    }

    fn pinned(set: &Set, secret: u8, format: u8) -> SharedRenders {
        SharedRenders::new(Box::new(set.clone()), &[secret; 32], format)
    }

    /// A server of a version of Bails before #398, which spends and notes under the mark of format 1 alone.
    struct Old<'a>(&'a Set, SharedRenders);

    impl<'a> Old<'a> {
        fn new(set: &'a Set) -> Self {
            Self(set, pinned(set, 1, 1))
        }

        async fn spend(&self, render: &RenderKey) -> bool {
            self.0.spend(&self.1.mark(render, None), HOUR).await.unwrap()
        }

        async fn note(&self, render: &RenderKey, token: &str) {
            let mark = self.1.mark(render, None);
            let note = self.1.seal(&mark, NOTE_TOKEN, token);
            self.0.note(&mark, note, HOUR).await.unwrap();
        }

        async fn noted(&self, render: &RenderKey) -> Option<String> {
            let mark = self.1.mark(render, None);
            match self.1.open(&mark, &self.0.noted(&mark).await.unwrap()?) {
                Some(Kept::Token(token)) => Some(token.as_str().to_owned()),
                _ => None,
            }
        }
    }

    async fn noted(renders: &SharedRenders, render: &RenderKey) -> Option<String> {
        match renders.noted(render).await.unwrap() {
            Some(Kept::Token(token)) => Some(token.as_str().to_owned()),
            _ => None,
        }
    }

    #[test]
    fn a_mark_names_one_render_of_one_version_of_one_page_of_one_session_and_one_secret() {
        let set = Set::default();
        let renders = shared(&set, 1);
        let session = SessionId::generate();
        let mark = renders.mark(&render(&session, 1, 0, 7), Some(0));

        assert_eq!(renders.marks(&render(&session, 1, 0, 7)), std::slice::from_ref(&mark));
        assert_eq!(
            mark,
            shared(&set, 1).mark(&render(&session, 1, 0, 7), Some(0)),
            "another server makes the same"
        );
        for other in [
            renders.mark(&render(&session, 1, 3, 7), Some(3)),
            renders.mark(&render(&session, 1, 0, 7), None),
            renders.mark(&render(&session, 1, 0, 8), Some(0)),
            renders.mark(&render(&session, 2, 0, 7), Some(0)),
            renders.mark(&render(&SessionId::generate(), 1, 0, 7), Some(0)),
            shared(&set, 2).mark(&render(&session, 1, 0, 7), Some(0)),
        ] {
            assert_ne!(mark, other);
        }
        assert!(!mark.as_str().contains(session.as_str()));
        assert_eq!(
            pinned(&set, 1, 1).marks(&render(&session, 1, 0, 7)),
            [mark, renders.mark(&render(&session, 1, 0, 7), None)],
            "pinned, the version's first, then the id's"
        );
    }

    #[test]
    fn the_marks_are_a_fixed_function_of_the_render_and_the_secret() {
        // The same on every server and in every version of Bails (#398), worked out apart from this code.
        let renders = shared(&Set::default(), 1);
        let clicked = |version| {
            render(
                &SessionId::new("0123456789abcdef0123456789abcdef"),
                3,
                version,
                0x0123_4567_89ab_cdef,
            )
        };
        assert_eq!(
            renders.mark(&clicked(5), None).as_str(),
            "2b410648a9166f95686c8704ccf57d4d"
        );
        assert_eq!(
            renders.mark(&clicked(5), Some(5)).as_str(),
            "24f89f14de2ef4439a395e800065eed6"
        );
        assert_eq!(
            renders.mark(&clicked(6), Some(6)).as_str(),
            "ae5b46ca4602944a75fba6bbb23f246d"
        );
        assert_eq!(renders.mark(&clicked(6), None), renders.mark(&clicked(5), None));
    }

    #[test]
    fn a_note_opens_for_its_mark_alone_and_hides_what_it_holds() {
        let set = Set::default();
        let renders = shared(&set, 1);
        let session = SessionId::generate();
        let (one, two) = (
            renders.mark(&render(&session, 1, 0, 1), Some(0)),
            renders.mark(&render(&session, 1, 0, 2), Some(0)),
        );
        let note = renders.seal(&one, NOTE_TOKEN, "secret-state-token");

        assert!(
            matches!(renders.open(&one, &note), Some(Kept::Token(token)) if token.as_str() == "secret-state-token")
        );
        assert!(
            !note.windows(6).any(|window| window == b"secret"),
            "the set reads the token"
        );
        assert!(
            renders.open(&two, &note).is_none(),
            "a note moved to another render opened"
        );
        assert!(
            shared(&set, 2).open(&one, &note).is_none(),
            "another secret opened a note"
        );
        for at in 0..note.len() {
            let mut changed = note.to_vec();
            changed[at] ^= 1;
            assert!(
                renders.open(&one, &changed).is_none(),
                "a note changed at byte {at} opened"
            );
        }
        assert!(renders.open(&one, &note[..note.len() - 1]).is_none());
        assert!(renders.open(&one, b"").is_none());
        assert!(renders.open(&one, &[NOTE_FORMAT]).is_none());
        let went = renders.seal(&one, NOTE_WENT, "https://example.com/paid");
        assert!(matches!(renders.open(&one, &went), Some(Kept::Went(url)) if url == "https://example.com/paid"));
    }

    #[tokio::test]
    async fn a_render_is_spent_once_over_the_servers_and_what_its_event_made_is_noted() {
        let set = Set::default();
        let (here, there) = (shared(&set, 1), shared(&set, 1));
        let session = SessionId::generate();
        let clicked = render(&session, 1, 0, 7);

        assert!(here.spend(&clicked, HOUR).await.unwrap());
        assert!(!there.spend(&clicked, HOUR).await.unwrap());
        assert!(there.noted(&clicked).await.unwrap().is_none());

        here.note(&clicked, &StateToken::new("t1"), None, HOUR).await.unwrap();
        assert!(matches!(there.noted(&clicked).await.unwrap(), Some(Kept::Token(token)) if token.as_str() == "t1"));
        // A failed event's page as it was, then its try again: the last is kept.
        here.note(&clicked, &StateToken::new("t2"), None, HOUR).await.unwrap();
        assert!(matches!(there.noted(&clicked).await.unwrap(), Some(Kept::Token(token)) if token.as_str() == "t2"));

        let large = StateToken::new("x".repeat(MADE_LIMIT + 1));
        here.note(&clicked, &large, Some("/paid"), HOUR).await.unwrap();
        assert!(matches!(there.noted(&clicked).await.unwrap(), Some(Kept::Went(url)) if url == "/paid"));
        let other = render(&session, 1, 0, 8);
        here.spend(&other, HOUR).await.unwrap();
        here.note(&other, &large, None, HOUR).await.unwrap();
        assert!(there.noted(&other).await.unwrap().is_none());
        assert!(
            set.0
                .lock()
                .unwrap()
                .values()
                .flatten()
                .all(|note| note.len() <= crate::state::SPENT_NOTE_LIMIT)
        );

        // What the set holds that the application did not seal is no note.
        let forged = render(&session, 1, 0, 9);
        here.spend(&forged, HOUR).await.unwrap();
        set.note(
            &here.marks(&forged)[0],
            Bytes::from_static(b"\x01https://evil.example"),
            HOUR,
        )
        .await
        .unwrap();
        assert!(there.noted(&forged).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn renders_of_two_versions_that_share_an_id_are_spent_once_each_over_the_servers_and_keep_their_notes() {
        // As two servers may make them in one millisecond (#398).
        let set = Set::default();
        let (here, there) = (shared(&set, 1), shared(&set, 1));
        let session = SessionId::generate();
        let id = crate::state::render_id(now_millis(), 7);
        let (older, newer) = (render(&session, 1, 3, id), render(&session, 1, 5, id));

        assert!(here.spend(&older, HOUR).await.unwrap());
        assert!(there.spend(&newer, HOUR).await.unwrap());
        assert!(!there.spend(&older, HOUR).await.unwrap());
        assert!(!here.spend(&newer, HOUR).await.unwrap());

        here.note(&older, &StateToken::new("1.4"), None, HOUR).await.unwrap();
        assert!(noted(&there, &newer).await.is_none());
        there.note(&newer, &StateToken::new("1.6"), None, HOUR).await.unwrap();
        assert_eq!(noted(&there, &older).await.as_deref(), Some("1.4"));
        assert_eq!(noted(&here, &newer).await.as_deref(), Some("1.6"));
    }

    #[tokio::test]
    async fn a_pinned_server_sees_the_spends_of_an_old_server_and_of_an_unpinned_one_and_they_see_its() {
        let set = Set::default();
        let (old, pin, new) = (Old::new(&set), pinned(&set, 1, 1), shared(&set, 1));
        let session = SessionId::generate();
        let clicked = |id| render(&session, 1, 3, id);

        // An old server's first, then a pinned one's.
        assert!(old.spend(&clicked(1)).await);
        assert!(!pin.spend(&clicked(1), HOUR).await.unwrap());
        old.note(&clicked(1), "1.4").await;
        assert_eq!(noted(&pin, &clicked(1)).await.as_deref(), Some("1.4"));

        // A pinned server's first, then an old one's and an unpinned one's.
        assert!(pin.spend(&clicked(2), HOUR).await.unwrap());
        assert!(!old.spend(&clicked(2)).await);
        assert!(!new.spend(&clicked(2), HOUR).await.unwrap());
        pin.note(&clicked(2), &StateToken::new("1.5"), None, HOUR)
            .await
            .unwrap();
        assert_eq!(old.noted(&clicked(2)).await.as_deref(), Some("1.5"));
        assert_eq!(noted(&new, &clicked(2)).await.as_deref(), Some("1.5"));

        // An unpinned server's first, then a pinned one's.
        assert!(new.spend(&clicked(3), HOUR).await.unwrap());
        assert!(!pin.spend(&clicked(3), HOUR).await.unwrap());
        new.note(&clicked(3), &StateToken::new("1.6"), None, HOUR)
            .await
            .unwrap();
        assert_eq!(noted(&pin, &clicked(3)).await.as_deref(), Some("1.6"));

        // A pinned server takes a twin of an old server's render for it, as an old one does: spent once in all.
        let id = crate::state::render_id(now_millis(), 7);
        assert!(old.spend(&render(&session, 1, 3, id)).await);
        assert!(!pin.spend(&render(&session, 1, 5, id), HOUR).await.unwrap());
        assert!(!pin.spend(&render(&session, 1, 5, id), HOUR).await.unwrap());
    }

    #[test]
    fn the_waiters_on_a_set_are_bounded() {
        let renders = shared(&Set::default(), 1);
        let places: Vec<_> = (0..SHARED_WAITERS).map(|_| renders.wait().expect("a place")).collect();
        assert!(renders.wait().is_none());
        drop(places);
        assert_eq!(renders.waiting.load(Ordering::Acquire), 0);
        assert!(renders.wait().is_some());
    }

    #[test]
    fn a_server_numbers_a_pages_versions_and_keeps_its_last_pages() {
        let numbers = PageNumbers::default();
        let session = SessionId::generate();

        assert_eq!(numbers.next(&render(&session, 1, 3, 7)).unwrap(), 4);
        assert_eq!(numbers.next(&render(&session, 1, 3, 8)).unwrap(), 5);
        assert_eq!(numbers.next(&render(&session, 1, 9, 9)).unwrap(), 10);
        assert_eq!(numbers.next(&render(&session, 2, 3, 7)).unwrap(), 4);
        assert_eq!(numbers.next(&render(&SessionId::generate(), 1, 3, 7)).unwrap(), 4);
        assert!(numbers.next(&render(&session, 3, u32::MAX, 1)).is_err());

        for page in 0..2 * PAGES_NUMBERED as u64 {
            numbers.next(&render(&session, 100 + page, 0, 1)).unwrap();
        }
        let kept = numbers.kept.lock().unwrap();
        assert_eq!(kept.pages.len(), PAGES_NUMBERED);
        assert!(kept.order.len() <= 2 * PAGES_NUMBERED);
        assert!(!kept.pages.contains_key(&(session.clone(), InstanceId(1))));
    }
}
