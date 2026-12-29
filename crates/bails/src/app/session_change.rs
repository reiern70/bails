//! What `bails-test` does to a session between the requests of a test (#1610): what a handler can, kept as at the end of
//! its request.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use http::{HeaderMap, Request, Response, StatusCode};

use super::{App, Exchange, routes};
use crate::current::{self, Scope};
use crate::session::{SessionCell, SessionData, SessionGuard};
use crate::{Body, Error, ErrorKind, Language, Result, Style};

/// The session of the tester's browser, to read and to change as a handler does with its
/// [`EventContext`](crate::EventContext).
pub struct SessionChange<'a> {
    exchange: &'a Exchange,
}

impl SessionChange<'_> {
    /// The session's data, as [`EventContext::session`](crate::EventContext::session) gives it. The guard holds the
    /// session while it lives: let it go before the next call.
    ///
    /// # Panics
    ///
    /// When the application's [session data](crate::AppBuilder::session) is not an `S`.
    #[track_caller]
    pub fn data<S: SessionData>(&mut self) -> SessionGuard<'_, S> {
        match self.exchange.session.data() {
            Ok(data) => data,
            Err(error) => panic!("cannot read the session's data: {error}"),
        }
    }

    /// Gives the session a new id, keeping its data, as
    /// [`EventContext::renew_session`](crate::EventContext::renew_session) does at login.
    pub fn renew(&mut self) {
        self.exchange.session.lock().renew();
    }

    /// Gives the session a new id, keeping its data, at the login of `user`, as
    /// [`EventContext::renew_session_for`](crate::EventContext::renew_session_for) does.
    pub fn renew_for(&mut self, user: &str) {
        self.exchange.session.lock().renew_for(user);
    }

    /// Keeps `user` signed in after the session ends, as
    /// [`EventContext::stay_signed_in`](crate::EventContext::stay_signed_in) does.
    pub fn stay_signed_in(&mut self, user: &str) {
        self.exchange.session.lock().stay_signed_in(user);
    }

    /// Ends the session, as [`EventContext::end_session`](crate::EventContext::end_session) does at logout.
    pub fn end(&mut self) {
        self.exchange.session.lock().end();
    }

    /// The language the session keeps as the user's choice.
    pub fn language(&self) -> Option<Language> {
        self.exchange.session.lock().language().cloned()
    }

    /// Keeps `language` as the one the user chose, in the application's language cookie too when it has one, as
    /// [`EventContext::set_language`](crate::EventContext::set_language) does; `None` forgets the choice.
    ///
    /// # Panics
    ///
    /// When the language cookie cannot be written.
    #[track_caller]
    pub fn set_language(&mut self, language: Option<Language>) {
        let texts = &self.exchange.texts;
        let spoken = language.as_ref().and_then(|language| texts.speaks(language));
        if let Err(error) = self.exchange.session.cookies().keep_language(spoken.as_ref()) {
            panic!("cannot keep the language in its cookie: {error}");
        }
        self.exchange.session.lock().set_language(language);
    }

    /// The style of the session's pages.
    pub fn style(&self) -> Option<Style> {
        self.exchange.session.lock().style().cloned()
    }

    /// Keeps `style` as the style of the session's pages, as
    /// [`EventContext::set_style`](crate::EventContext::set_style) does.
    pub fn set_style(&mut self, style: Option<Style>) {
        self.exchange.session.lock().set_style(style);
    }
}

impl App {
    /// Runs `change` on the session `request` brings, or on a new one, and keeps what it did as at the end of a
    /// handler's request, which the session listeners hear: what `change` gave, and the headers of the answer, with its
    /// cookies. The request listeners hear nothing, as the application answers no request. For `bails-test`.
    #[doc(hidden)]
    pub async fn change_session<R>(
        &self,
        request: Request<()>,
        change: impl FnOnce(&mut SessionChange<'_>) -> R,
    ) -> Result<(R, HeaderMap)> {
        let inner = &self.inner;
        let (parts, ()) = request.into_parts();
        let (session, opened) = inner.sessions.open(&parts.headers).await;
        opened?;
        let texts = inner.texts.current(inner.development_poll());
        let (language, locale, cookies) = inner.language_and_cookies(&parts, &session, &texts);
        let exchange = Exchange {
            base: routes::base_url(&parts.uri),
            parts,
            session: Arc::new(SessionCell::new(session).keyed(inner.secret, true).answering(cookies)),
            ajax: false,
            language,
            locale,
            texts,
            resource: false,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked: None,
            started: None,
            prefix: None,
            base_path: inner.base.clone(),
            asked_at: None,
        };
        let scope = Scope::new(Arc::clone(inner), exchange, None);
        let changed = async {
            let exchange = &scope.exchange;
            let given = change(&mut SessionChange { exchange });
            inner.completing(exchange).await?;
            let response = inner.finish(exchange, Response::new(Body::empty()), true).await;
            if response.status() != StatusCode::OK {
                return Err(Error::new(
                    ErrorKind::Internal,
                    "the application could not keep the session, and logged why",
                ));
            }
            Ok((given, response.into_parts().0.headers))
        };
        current::scoped(Some(Arc::clone(&scope)), changed).await
    }
}
