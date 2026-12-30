//! The application's start and stop, and the sweep of its sessions (#181): see
//! [the lifecycle](crate::lifecycle#sessions).

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::task::{Context, Poll, Waker, ready};
use std::time::Duration;

use http::Extensions;

use super::push::Hub;
use super::{App, Inner, panics, security};
use crate::clock::Instant;
use crate::lifecycle::{SessionEnd, SessionEvent, tell_sessions};
use crate::push::{Push, Timer};
use crate::session::Told;
use crate::{BoxFuture, Result, SessionId, SessionKey};

/// How many sessions the sweep takes from the store at once.
const SWEEP_BATCH: usize = 256;

/// Whether the application stops, and what sweeps its sessions.
pub(crate) struct Running {
    /// How often the sessions are swept.
    sweep_every: Duration,
    /// How long each application listener may take to stop.
    stop_timeout: Duration,
    /// Whether the application stops, which the sweep waits for besides its timer.
    signal: Arc<Signal>,
    /// The runtime's timer, once the server's adapter gave it.
    timer: OnceLock<Timer>,
    /// Whether the sweep was given to the adapter.
    sweeping: AtomicBool,
}

impl Running {
    pub(crate) fn new(sweep_every: Duration, stop_timeout: Duration) -> Self {
        Self {
            sweep_every,
            stop_timeout,
            signal: Arc::default(),
            timer: OnceLock::new(),
            sweeping: AtomicBool::new(false),
        }
    }
}

/// That the application stops, for the futures that wait for it.
#[derive(Default)]
struct Signal {
    stopped: AtomicBool,
    wakers: Mutex<Vec<Waker>>,
}

impl Signal {
    /// Stops: `false` when it stopped before.
    fn stop(&self) -> bool {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return false;
        }
        let wakers = std::mem::take(&mut *self.wakers.lock().unwrap_or_else(PoisonError::into_inner));
        wakers.into_iter().for_each(Waker::wake);
        true
    }

    /// Ready once it stopped.
    fn poll_stopped(&self, cx: &mut Context<'_>) -> Poll<()> {
        if self.stopped.load(Ordering::Acquire) {
            return Poll::Ready(());
        }
        let mut wakers = self.wakers.lock().unwrap_or_else(PoisonError::into_inner);
        // A task that waits again replaces its waker, so the list stays as long as the tasks that wait.
        wakers.retain(|waker| !waker.will_wake(cx.waker()));
        wakers.push(cx.waker().clone());
        drop(wakers);
        // It may have stopped while the waker was added.
        if self.stopped.load(Ordering::Acquire) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

impl App {
    /// Tells the application listeners that the application was built.
    pub(super) fn started(&self) {
        for named in &self.inner.application_listeners {
            if let Err(panic) = panics::catch_now(|| named.listener.started(self), self.inner.forward_panics) {
                tracing::error!(listener = named.name, "an application listener {panic}");
            }
        }
    }

    /// Gives the application the runtime's `timer` (#181), for its sweep of the sessions ([`sweeping`](Self::sweeping))
    /// and the timeout of its application listeners' [`stopping`](crate::lifecycle::ApplicationListener::stopping).
    /// The server's adapter gives it, as `bails-axum` does; the first timer given stays.
    pub fn set_timer(&self, timer: Timer) {
        let _ = self.inner.running.timer.set(timer);
    }

    /// The sweep of the application's sessions (#181): [`sweep_sessions`](Self::sweep_sessions) every
    /// [`session_sweep`](crate::AppBuilder::session_sweep), until the application [stops](Self::stop) or is dropped.
    /// The server's adapter runs it on a task of its own, as `bails-axum` does at the first request. It also tells the
    /// [connection listeners](crate::AppBuilder::connection_listener) of each page that did not connect again within
    /// its time (#1596), as [`sweep_connections`](Self::sweep_connections) does.
    ///
    /// Given once: `None` after, before a [timer](Self::set_timer) was given, and when the application has no session
    /// listeners, no [resumable pages](crate::AppBuilder::resumable_pages) and no connection listeners, whom alone it
    /// is for. A failure of a sweep is logged, and the next one runs.
    pub fn sweeping(&self) -> Option<BoxFuture<'static, ()>> {
        let running = &self.inner.running;
        let sessions = !self.inner.session_listeners.is_empty() || self.inner.sessions.resume.is_some();
        let connections = self.inner.hub.heard.heard();
        if !sessions && !connections {
            return None;
        }
        if running.sweeping.load(Ordering::Acquire) {
            return None;
        }
        let timer = running.timer.get()?.clone();
        if running.sweeping.swap(true, Ordering::AcqRel) {
            return None;
        }
        let mut sweeps = Vec::new();
        if sessions {
            sweeps.push(self.sweeping_sessions(timer.clone()));
        }
        if connections {
            sweeps.push(self.sweeping_connections(timer));
        }
        Some(Box::pin(poll_fn(move |cx| {
            sweeps.retain_mut(|sweep| sweep.as_mut().poll(cx).is_pending());
            if sweeps.is_empty() {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })))
    }

    fn sweeping_sessions(&self, timer: Timer) -> BoxFuture<'static, ()> {
        let running = &self.inner.running;
        let every = running.sweep_every;
        let signal = Arc::clone(&running.signal);
        let inner: Weak<Inner> = Arc::downgrade(&self.inner);
        Box::pin(async move {
            loop {
                let mut sleep = timer.sleep(every);
                let stopped = poll_fn(|cx| {
                    if signal.poll_stopped(cx).is_ready() {
                        return Poll::Ready(true);
                    }
                    sleep.as_mut().poll(cx).map(|()| false)
                })
                .await;
                // The sweep holds the application only while it sweeps, so an application dropped ends it.
                let Some(inner) = inner.upgrade().filter(|_| !stopped) else {
                    break;
                };
                let app = App { inner };
                match panics::catch(app.sweep_sessions(), app.inner.forward_panics).await {
                    Ok(Ok(_)) => {}
                    Ok(Err(error)) => tracing::warn!("the sweep of the sessions failed: {error}"),
                    Err(panic) => tracing::error!("the sweep of the sessions {panic}"),
                }
            }
        })
    }

    /// Tells of the pages that did not connect again, each as its time is up (#1596).
    fn sweeping_connections(&self, timer: Timer) -> BoxFuture<'static, ()> {
        let signal = Arc::clone(&self.inner.running.signal);
        let hub: Weak<Hub> = Arc::downgrade(&self.inner.hub);
        let mut sleep: Option<(Instant, BoxFuture<'static, ()>)> = None;
        Box::pin(poll_fn(move |cx| {
            loop {
                if signal.poll_stopped(cx).is_ready() {
                    return Poll::Ready(());
                }
                let Some(hub) = hub.upgrade() else {
                    return Poll::Ready(());
                };
                let Some(until) = hub.heard.next_due(cx.waker()) else {
                    sleep = None;
                    return Poll::Pending;
                };
                let (due, waited) = match &mut sleep {
                    Some(sleep) if sleep.0 == until => sleep,
                    _ => sleep.insert((until, timer.sleep(until.saturating_duration_since(Instant::now())))),
                };
                ready!(waited.as_mut().poll(cx));
                // The timer's word that the time is up is taken, as its clock may not be this one.
                hub.heard.end_due((*due).max(Instant::now()));
                hub.heard.tell();
                sleep = None;
            }
        }))
    }

    /// Tells the [connection listeners](crate::AppBuilder::connection_listener) of the pages whose connection broke and
    /// that did not connect again within the application's [`push_grace`](crate::AppBuilder::push_grace) (#1596), and
    /// gives how many. [`sweeping`](Self::sweeping), which the server's adapter runs, tells of each as its time is up;
    /// an application served otherwise calls this itself, now and then.
    pub fn sweep_connections(&self) -> usize {
        self.sweep_connections_after(Duration::ZERO)
    }

    /// [`sweep_connections`](Self::sweep_connections) as if `later` had passed (#1883): a test of an application built
    /// elsewhere, with its [`push_grace`](crate::AppBuilder::push_grace) of 15 seconds or another, closes a page's
    /// connection and hears it leave without waiting.
    ///
    /// ```
    /// # use std::time::Duration;
    /// # let app = bails::App::builder().build();
    /// // tester.disconnect();
    /// assert_eq!(app.sweep_connections_after(Duration::from_secs(14)), 0);
    /// app.sweep_connections_after(Duration::from_secs(15));
    /// ```
    pub fn sweep_connections_after(&self, later: Duration) -> usize {
        let ended = self.inner.hub.heard.end_due(Instant::now() + later);
        self.inner.hub.heard.tell();
        ended
    }

    /// Takes from the session store the sessions it forgot on its own (#181), whose time ran out or which it let go to
    /// keep within its limit ([`SessionStore::take_expired`](crate::SessionStore::take_expired)), tells the session
    /// listeners of their end, and removes the states of their pages, or sets them aside for their user's next login
    /// with [resumable pages](crate::AppBuilder::resumable_pages) (#578). Gives how many it took.
    ///
    /// The server's adapter runs it every [`session_sweep`](crate::AppBuilder::session_sweep) when the application has
    /// session listeners or resumable pages ([`sweeping`](Self::sweeping)); an application served otherwise calls it
    /// itself. Each
    /// session's end is taken by one sweep alone, on one of the servers that share the store. A failure to remove the
    /// states of a session's pages is logged, and they expire with their time.
    pub async fn sweep_sessions(&self) -> Result<usize> {
        let inner = &self.inner;
        let mut swept = 0;
        loop {
            let taken = inner.sessions.store.take_expired(SWEEP_BATCH).await?;
            let count = taken.len();
            if count > 0 {
                tracing::debug!(sessions = count, "swept sessions that ended on their own");
            }
            for (id, forgotten) in taken {
                inner.tell_ended(&id, SessionEnd::from(forgotten), None);
                if let Err(error) = inner.sessions.let_go(inner.store.as_ref(), &id).await {
                    tracing::warn!("the states of the pages of a session that ended were not let go: {error}");
                }
            }
            swept += count;
            if count < SWEEP_BATCH {
                return Ok(swept);
            }
        }
    }

    /// Ends the session `session` names, whoever's it is and from wherever this runs (#1876), as when an administrator
    /// signs a user out: what it keeps is gone, and the states of its pages, on every server that shares the stores. Its
    /// pages that have a connection for pushes load again at once, on any server, and the others at their next request,
    /// all as a visitor's who never signed in: the [access rule](crate::access) sends them to sign in. With a
    /// [session guard](crate::AppBuilder::session_guard), they go to its page. The session listeners hear
    /// [`SessionEnd::Revoked`].
    ///
    /// The key is the one [`PageConnection::session_key`](crate::lifecycle::PageConnection::session_key), the
    /// [session listeners](crate::lifecycle#sessions) and the contexts give. A handler has the application from
    /// [`current::request`](crate::current::request):
    ///
    /// ```
    /// use bails::{Error, ErrorKind, Result, SessionKey, current};
    ///
    /// /// What an administrator's button does with the key of a row.
    /// async fn sign_out(session: &SessionKey) -> Result<bool> {
    ///     let request = current::request().ok_or_else(|| Error::new(ErrorKind::Internal, "no request"))?;
    ///     request.app().end_session(session).await
    /// }
    /// ```
    ///
    /// `false` when no session that lives has the key: it ended already, or a login renewed it, which gave it another.
    /// A user who [stays signed in](crate::SignInStore) is signed in again by their browser, unless the application
    /// forgets that in its store too. The request's own session ends with
    /// [`EventContext::end_session`](crate::EventContext::end_session).
    ///
    /// It looks through the ids of the store's sessions ([`SessionStore::find`](crate::SessionStore::find)), so it is no
    /// work for each request. An error when the store fails, or cannot tell, as a
    /// [`SealedSessionStore`](crate::SealedSessionStore), whose sessions the browsers keep.
    pub async fn end_session(&self, session: &SessionKey) -> Result<bool> {
        let inner = &self.inner;
        let store = &inner.sessions.store;
        let is = |id: &SessionId| inner.session_key(id) == *session;
        let Some(id) = store.find(&is).await? else {
            return Ok(false);
        };
        if !store.take(&id).await? {
            return Ok(false);
        }
        inner.tell_ended(&id, SessionEnd::Revoked, None);
        inner.pusher.send(session.clone(), Push::refused());
        inner.store.remove_session(&id).await?;
        Ok(true)
    }

    /// Stops the application (#181): its sweep of the sessions ends, its connection listeners hear every page still
    /// connected end, as [`Stopped`](crate::lifecycle::ConnectionEnd::Stopped) (#1596), and its application listeners'
    /// [`stopping`](crate::lifecycle::ApplicationListener::stopping) run, in order, each within the application's
    /// [`stop_timeout`](crate::AppBuilder::stop_timeout) when it has a [timer](Self::set_timer). The server calls it
    /// once it answers no more requests, as after Axum's graceful shutdown (`bails-axum`). The first call runs them; a
    /// later one returns at once.
    pub async fn stop(&self) {
        let running = &self.inner.running;
        if !running.signal.stop() {
            return;
        }
        self.inner.hub.heard.stop();
        self.inner.hub.heard.tell();
        let timeout = running.stop_timeout;
        let timer = running.timer.get();
        for named in &self.inner.application_listeners {
            let mut stopping = panics::catch(named.listener.stopping(self), self.inner.forward_panics);
            let mut limit = timer.map(|timer| timer.sleep(timeout));
            let stopped = poll_fn(|cx| {
                if let Poll::Ready(stopped) = Pin::new(&mut stopping).poll(cx) {
                    return Poll::Ready(Some(stopped));
                }
                match limit.as_mut().map(|limit| limit.as_mut().poll(cx)) {
                    Some(Poll::Ready(())) => Poll::Ready(None),
                    _ => Poll::Pending,
                }
            })
            .await;
            match stopped {
                Some(Ok(Ok(()))) => {}
                Some(Ok(Err(error))) => {
                    tracing::warn!(listener = named.name, "an application listener failed to stop: {error}");
                }
                Some(Err(panic)) => tracing::error!(listener = named.name, "an application listener {panic}"),
                None => tracing::warn!(
                    listener = named.name,
                    "an application listener did not stop within {timeout:?}, so it was left"
                ),
            }
        }
    }
}

impl Inner {
    /// The key of the session of `id` (#66).
    fn session_key(&self, id: &SessionId) -> SessionKey {
        SessionKey::new(security::session_key(&self.secret, id))
    }

    /// Tells the session listeners that the session of `id` ended, as `end` says, in the request of `extensions`.
    pub(super) fn tell_ended(&self, id: &SessionId, end: SessionEnd, extensions: Option<&Extensions>) {
        if self.session_listeners.is_empty() {
            return;
        }
        let event = SessionEvent::new(self.session_key(id), &self.sessions.types, extensions);
        tell_sessions(&self.session_listeners, self.forward_panics, |listener| {
            listener.ended(&event, end);
        });
    }

    /// Tells the session listeners what the request of `extensions` did to its session, once it was written.
    pub(super) fn tell_closed(&self, told: &Told, extensions: &Extensions) {
        if self.session_listeners.is_empty() {
            return;
        }
        if let Some(ended) = &told.logged_out {
            self.tell_ended(ended, SessionEnd::Logout, Some(extensions));
        }
        let Some((id, saved)) = &told.saved else {
            return;
        };
        let event = SessionEvent::new(self.session_key(id), &self.sessions.types, Some(extensions)).saved(Some(saved));
        let tell = |tell: &dyn Fn(&dyn crate::lifecycle::SessionListener)| {
            tell_sessions(&self.session_listeners, self.forward_panics, tell);
        };
        if let Some(previous) = &told.renewed {
            let previous = self.session_key(previous);
            tell(&|listener| listener.renewed(&event, &previous));
        }
        if told.created {
            tell(&|listener| listener.created(&event));
        }
        if told.language_changed {
            tell(&|listener| listener.language_changed(&event));
        }
    }
}
