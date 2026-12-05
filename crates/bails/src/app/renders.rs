//! The renders of the pages, spent at their first event (#176): each render's events count once.
//!
//! The state token of a render's events carries its id, signed for the session
//! ([`RenderKeys`](super::security::RenderKeys)). Before an event's handler runs, the application spends the render:
//! the first event of a render gets the number of the version it makes, higher than every one of the page's, so two
//! events never save their versions under one number; a later one, a double submit, the back button to a page whose
//! render was spent, or a tab duplicated with its render, runs no handler and waits a moment for what the first one
//! made, to send the browser there.
//!
//! A store that spends renders ([`StateStore::spends_renders`]) keeps them with the versions, where every server finds
//! them. Otherwise, as with a [`SealedStore`](crate::SealedStore), the application keeps them in this server's memory,
//! bounded: its last 16 per session and 10 000 in all, each with what its event made when that is no larger than 2 KiB.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bytes::Bytes;

use super::{Exchange, Inner};
use crate::push::Timer;
use crate::state::random_bytes;
use crate::{Error, ErrorKind, InstanceId, RenderKey, Result, SessionId, Spend, StateKey, StateToken, StoredState};

/// How many spent renders the application keeps for each session, when the store does not keep them.
const RENDERS_PER_SESSION: usize = 16;

/// How many spent renders the application keeps in all, when the store does not keep them.
const RENDERS_IN_ALL: usize = 10_000;

/// The largest token, or address, of what an event made that the application keeps with its render, when the store
/// does not keep the render.
const MADE_LIMIT: usize = 2 * 1024;

/// The first wait for what a render's first event made, which doubles up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_millis(10);

/// The longest wait between two looks for what a render's first event made.
const LONGEST_PAUSE: Duration = Duration::from_millis(250);

/// A render's id: random, so no one guesses another's.
pub(crate) fn new_render() -> u64 {
    u64::from_ne_bytes(random_bytes())
}

/// What spending an event's render gave.
pub(crate) enum Spent {
    /// The render's first event, which makes the version of this number.
    First(u32),
    /// The render was spent before: its first event makes what this one waits for.
    Again(Again),
}

/// A render spent before, and where its first event's version is.
pub(crate) struct Again {
    pub(crate) render: RenderKey,
    /// The token of the version the first event makes, which a store that spends renders knows at once.
    made: Option<StateToken>,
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
pub(crate) struct Unsaved {
    pub(crate) key: StateKey,
    pub(crate) state: Bytes,
    pub(crate) render: RenderKey,
}

impl Inner {
    /// Spends the render `render` of the version `stored` (#176), for an event of the request.
    pub(crate) async fn spend(&self, stored: &StateKey, render: u64) -> Result<Spent> {
        let render = RenderKey {
            session: stored.session.clone(),
            instance: stored.instance,
            version: stored.version,
            render,
        };
        Ok(match &self.renders {
            None => match self.store.spend(&render, self.state_ttl).await? {
                Spend::First { version } => Spent::First(version),
                Spend::Spent { token, .. } => Spent::Again(Again {
                    made: Some(token),
                    render,
                }),
            },
            Some(renders) => match renders.spend(&render, self.state_ttl)? {
                Some(version) => Spent::First(version),
                None => Spent::Again(Again { made: None, render }),
            },
        })
    }

    /// The number of a version made without an event, by a resource's `POST` or in a double submit's stead, from a
    /// render of its own, which nothing else spends.
    pub(crate) async fn next_version(&self, stored: &StateKey) -> Result<u32> {
        loop {
            if let Spent::First(version) = self.spend(stored, new_render()).await? {
                return Ok(version);
            }
        }
    }

    /// Notes that the request spent `render` for the version `key`, whose state is `state` until the request saves
    /// another.
    pub(crate) fn unsaved(&self, exchange: &Exchange, key: StateKey, state: Bytes, render: RenderKey) {
        *exchange.unsaved.lock().unwrap_or_else(PoisonError::into_inner) = Some(Unsaved { key, state, render });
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
        if let (Some(unsaved), Some(renders)) = (unsaved, &self.renders) {
            renders.made(&unsaved.render, &token, went);
        }
        Ok(token)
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
        match self.save(&unsaved.key, failed).await {
            Ok(token) => {
                if let Some(renders) = &self.renders {
                    renders.made(&unsaved.render, &token, None);
                }
            }
            Err(error) => tracing::warn!(
                error = %error,
                "the page's version, as it was, could not be saved for the event that failed"
            ),
        }
    }

    /// What the first event of the render `again` made: looked for until it is there, for up to the
    /// [stale wait](crate::AppBuilder::stale_wait), with the runtime's [`Timer`]. Without one, it looks once.
    pub(crate) async fn made(&self, exchange: &Exchange, again: &Again) -> Result<Option<Made>> {
        let timer = exchange.parts.extensions.get::<Timer>();
        let deadline = Instant::now() + self.stale_wait;
        let mut pause = FIRST_PAUSE;
        loop {
            if let Some(made) = self.find_made(again).await? {
                return Ok(Some(made));
            }
            let Some(timer) = timer else {
                return Ok(None);
            };
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            timer.sleep(pause.min(left)).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }

    async fn find_made(&self, again: &Again) -> Result<Option<Made>> {
        let token = match (&again.made, &self.renders) {
            (Some(token), _) => token.clone(),
            (None, Some(renders)) => match renders.made_by(&again.render) {
                Some(Kept::Token(token)) => token,
                Some(Kept::Went(url)) => return Ok(Some(Made::Went(url))),
                None => return Ok(None),
            },
            (None, None) => return Ok(None),
        };
        Ok(self
            .store
            .load(&again.render.session, &token)
            .await?
            .map(|stored| Made::Version(token, stored)))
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
    kept: Mutex<Renders>,
}

#[derive(Default)]
struct Renders {
    sessions: HashMap<SessionId, SessionRenders>,
    /// The renders by when they were spent, each by its session and its serial number, to forget the oldest past the
    /// limit; one forgotten for its session's limit stays here until it comes up, or the queue is cleaned.
    order: VecDeque<(SessionId, u64)>,
    serial: u64,
    count: usize,
}

#[derive(Default)]
struct SessionRenders {
    renders: VecDeque<SpentRender>,
    /// The next version's number of each of the session's last pages, so two renders of one version do not make
    /// versions of one number.
    pages: VecDeque<(InstanceId, u32)>,
}

struct SpentRender {
    serial: u64,
    instance: InstanceId,
    render: u64,
    made: Option<Kept>,
    expires: Instant,
}

impl MemoryRenders {
    pub(crate) fn new() -> Self {
        Self {
            kept: Mutex::new(Renders::default()),
        }
    }

    /// Spends `render`: the number of the version its event makes, or `None` when it was spent before.
    fn spend(&self, render: &RenderKey, ttl: Duration) -> Result<Option<u32>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = &mut *kept;
        let now = Instant::now();
        let session = kept.sessions.entry(render.session.clone()).or_default();
        while session.renders.front().is_some_and(|spent| spent.expires <= now) {
            session.renders.pop_front();
            kept.count -= 1;
        }
        if session
            .renders
            .iter()
            .any(|spent| spent.instance == render.instance && spent.render == render.render)
        {
            return Ok(None);
        }
        let next = match session
            .pages
            .iter_mut()
            .find(|(instance, _)| *instance == render.instance)
        {
            Some((_, next)) => next,
            None => {
                if session.pages.len() == RENDERS_PER_SESSION {
                    session.pages.pop_front();
                }
                session.pages.push_back((render.instance, 0));
                &mut session.pages.back_mut().expect("just pushed").1
            }
        };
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
            render: render.render,
            made: None,
            expires: now + ttl,
        });
        kept.count += 1;
        if session.renders.len() > RENDERS_PER_SESSION {
            session.renders.pop_front();
            kept.count -= 1;
        }
        kept.order.push_back((render.session.clone(), kept.serial));
        kept.forget_past_limit();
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
        if let Some(spent) = kept.sessions.get_mut(&render.session).and_then(|session| {
            session
                .renders
                .iter_mut()
                .find(|spent| spent.instance == render.instance && spent.render == render.render)
        }) {
            spent.made = Some(made);
        }
    }

    fn made_by(&self, render: &RenderKey) -> Option<Kept> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.sessions
            .get(&render.session)?
            .renders
            .iter()
            .find(|spent| spent.instance == render.instance && spent.render == render.render)?
            .made
            .clone()
    }
}

impl Renders {
    /// Forgets the renders spent longest ago past the limit of all of them.
    fn forget_past_limit(&mut self) {
        while self.count > RENDERS_IN_ALL {
            let Some((id, serial)) = self.order.pop_front() else {
                break;
            };
            let Some(session) = self.sessions.get_mut(&id) else {
                continue;
            };
            if session.renders.front().is_some_and(|spent| spent.serial == serial) {
                session.renders.pop_front();
                self.count -= 1;
            }
            if session.renders.is_empty() {
                self.sessions.remove(&id);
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

    #[test]
    fn a_session_keeps_its_last_16_renders_and_the_server_its_last_10_000() {
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        for id in 0..=RENDERS_PER_SESSION as u64 {
            renders.spend(&render(&session, 1, 0, id), HOUR).unwrap();
        }
        assert_eq!(
            renders
                .spend(&render(&session, 1, 0, RENDERS_PER_SESSION as u64), HOUR)
                .unwrap(),
            None
        );
        assert!(renders.spend(&render(&session, 1, 0, 0), HOUR).unwrap().is_some());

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

    #[test]
    fn a_spent_render_is_forgotten_once_its_time_passed() {
        let renders = MemoryRenders::new();
        let session = SessionId::generate();
        renders.spend(&render(&session, 1, 0, 1), Duration::ZERO).unwrap();
        assert_eq!(renders.spend(&render(&session, 1, 0, 1), HOUR).unwrap(), Some(2));
    }
}
