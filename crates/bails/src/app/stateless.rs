//! Pages that start no session and store no state: those that take no events (#1381), and those whose events make the
//! page again from its URL (#1611).

use std::any::{Any, type_name};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, PoisonError};

use http::Response;

use super::document::NoEvents;
use super::downloads::ScriptlessDownload;
use super::pages::{
    Asked, Opens, Updating, base_url, by_handles, first_version, keep_for_next, load, sent, tell, unsaved, updated,
};
use super::push::Mark;
use super::renders::{forgotten, is_in_time, new_render};
use super::routes::{EVENT_PARAM, MountId, RESOURCE_PARAM, Route, STATE_PARAM, UrlParams, push_param};
use super::security::{self, AnswerLinkKeys, LINK_NONCE_LEN, LinkKeys, MAX_STATELESS_PARAMS, StatelessToken};
use super::updates::Wanted;
use super::url_params::Written;
use super::{Exchange, Inner, compressed_json};
use crate::ajax::{Call, LINK_KEY_SEPARATOR};
use crate::component::EventUrls;
use crate::download::Ordered;
use crate::event::{ByHandle, Requested};
use crate::form::{Feedback, Message};
use crate::hooks::Kept;
use crate::lifecycle::EventInfo;
use crate::push::{Audience, Push, Topic};
use crate::state::try_random_bytes;
use crate::{
    Body, ComponentPath, DataPage, Error, ErrorKind, Event, InstanceId, Loaded, Mode, PageContext, Result, SessionKey,
    StatelessEvents, StoredState,
};

/// Why a request to a page without a session is refused.
pub(super) const NOT_OWN_PAGE: &str = "the request does not say that a page of the application sent it";

/// The key of no session, which none has: what a page without a session signs its links and its forms' limits for.
pub(super) fn no_session() -> SessionKey {
    SessionKey::new(String::new())
}

/// Has the page's URL, and those of its events when it takes them without a session, and keeps what was first asked
/// besides them, which only a stored page answers.
pub(super) struct StatelessUrls<'a> {
    base: &'a str,
    asked: NoEvents,
    events: Option<Events>,
}

/// What the URLs of the events of a render of a page without a session are written from (#1611).
struct Events {
    secret: [u8; 32],
    mount: MountId,
    token: String,
    links: LinkKeys,
    nonce: [u8; LINK_NONCE_LEN],
    /// The keys of the render's links, made at the first.
    answer_links: OnceLock<AnswerLinkKeys>,
    /// Whether the render wrote the token or the URL of an event, so its answer is good for one browser alone.
    written: AtomicBool,
}

impl<'a> StatelessUrls<'a> {
    /// The URLs of a render of `state`, of the page `instance` at `base`.
    pub(super) fn of<P: DataPage>(
        app: &Inner,
        route: &Route,
        exchange: &Exchange,
        base: &'a str,
        instance: InstanceId,
        state: &P::State,
    ) -> Result<Self> {
        let events = match P::stateless_events() {
            StatelessEvents::Refused => None,
            _ => {
                let mount = route.mount_id();
                let params = params_part::<P>(app, route, state)?;
                Some(Events {
                    secret: app.secret,
                    mount,
                    token: security::stateless_token(&app.secret, mount, instance, new_render(), &params),
                    links: app.stateless_link_keys(exchange, instance),
                    nonce: try_random_bytes().map_err(|error| {
                        Error::internal("the operating system gave no random bytes for the answer", error)
                    })?,
                    answer_links: OnceLock::new(),
                    written: AtomicBool::new(false),
                })
            }
        };
        Ok(Self {
            base,
            asked: NoEvents::default(),
            events,
        })
    }

    /// The error of a component of the page `name` that asked for what only a stored page answers, if one did.
    pub(super) fn broken(&self, name: &str) -> Option<Error> {
        let asked = self.asked.0.get()?;
        Some(Error::new(
            ErrorKind::Internal,
            format!("{asked}, but the page `{name}` says it is stateless"),
        ))
    }

    /// The state token of the render's events, when it wrote one.
    pub(super) fn written_token(&self) -> Option<&str> {
        self.events
            .as_ref()
            .filter(|events| events.written.load(Ordering::Relaxed))
            .map(|events| events.token.as_str())
    }

    /// What the events' URLs are written from, which the render now holds.
    fn writing(&self) -> Option<&Events> {
        let events = self.events.as_ref()?;
        events.written.store(true, Ordering::Relaxed);
        Some(events)
    }
}

impl EventUrls for StatelessUrls<'_> {
    fn event_url(&self, path: &ComponentPath, event: &str) -> String {
        if self.writing().is_none() {
            return self.asked.event_url(path, event);
        }
        let mut url = self.base.to_owned();
        push_param(&mut url, EVENT_PARAM, &[path.as_ref(), ".", event]);
        url
    }

    fn link_url(&self, path: &ComponentPath, event: &str) -> String {
        let Some(events) = self.writing() else {
            return self.asked.event_url(path, event);
        };
        let mut url = self.base.to_owned();
        push_param(&mut url, STATE_PARAM, &[&events.token]);
        push_param(&mut url, EVENT_PARAM, &[path.as_ref(), ".", event]);
        url.push(LINK_KEY_SEPARATOR);
        events
            .answer_links
            .get_or_init(|| events.links.of_answer(&events.nonce))
            .write_key(path.as_ref(), event, &mut url);
        url
    }

    fn resource_url(&self, path: &ComponentPath, name: &str) -> String {
        let Some(events) = self.writing() else {
            return self.asked.resource_url(path, name);
        };
        let mut url = self.base.to_owned();
        push_param(&mut url, STATE_PARAM, &[&events.token]);
        push_param(&mut url, RESOURCE_PARAM, &[path.as_ref(), ".", name]);
        url
    }

    fn state_token(&self) -> Option<&str> {
        self.events.as_ref().map(|events| events.token.as_str())
    }

    fn event_state_token(&self) -> Option<&str> {
        self.writing().map(|events| events.token.as_str())
    }

    fn takes_events(&self) -> bool {
        self.events.is_some()
    }

    fn page_url(&self) -> &str {
        self.base
    }

    fn file_grant(&self, control: &str, limits: &str) -> Option<String> {
        self.file_grant_at(&ComponentPath::root(), control, limits)
    }

    fn file_grant_at(&self, path: &ComponentPath, control: &str, _limits: &str) -> Option<String> {
        self.asked
            .0
            .get_or_init(|| format!("the file field `{control}`, the component `{path}`, takes files"));
        None
    }

    fn form_grant(&self, form: &str, limits: &str) -> Option<String> {
        let events = self.writing()?;
        Some(security::form_grant(
            &events.secret,
            &no_session(),
            events.mount,
            form,
            limits,
        ))
    }

    fn push_token(&self, topic: &Topic) -> Option<String> {
        self.push_token_at(&ComponentPath::root(), topic)
    }

    fn push_token_at(&self, path: &ComponentPath, topic: &Topic) -> Option<String> {
        self.asked
            .0
            .get_or_init(|| format!("the component `{path}` subscribes to the topic {topic:?}"));
        None
    }
}

/// The parameters' part of the state token of a render of `state` (#1611): those [`DataPage::params`] gives, sealed when
/// the page's URLs are.
fn params_part<P: DataPage>(app: &Inner, route: &Route, state: &P::State) -> Result<String> {
    let Some(params) = P::params(state) else {
        if P::stateless_events() == StatelessEvents::KeptInUrl {
            let error = Error::new(
                ErrorKind::Internal,
                format!(
                    "the page `{}` says that its URL keeps what its events leave, but its `params` gives none",
                    type_name::<P>()
                ),
            );
            if app.mode == Mode::Development {
                return Err(error);
            }
            tracing::error!("{error}: what its events leave is lost");
        }
        return Ok(security::params_part(None));
    };
    let params = Written::of(&params)
        .map_err(|error| Error::internal(format!("cannot write the parameters of `{}`", route.pattern()), error))?
        .encoded();
    let part = match app.routes.sealed_push_params(route, &params) {
        Some(sealed) => format!("x{sealed}"),
        None => security::params_part(Some(&params)),
    };
    if part.len() > MAX_STATELESS_PARAMS {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the parameters of `{}` take more than the {MAX_STATELESS_PARAMS} bytes the events of a page without a \
                 session carry",
                route.pattern()
            ),
        ));
    }
    Ok(part)
}

impl Inner {
    /// What the state `token` of an event of the page at `route`, which takes events without a session, names (#1611); an
    /// error of kind [`Expired`](ErrorKind::Expired) for one of another page, or made too long ago.
    pub(super) fn read_stateless(&self, route: &Route, token: &str) -> Result<StatelessToken> {
        let read = security::read_stateless_token(&self.secret, route.mount_id(), token)
            .ok_or_else(|| Error::new(ErrorKind::Expired, "the state token is not one of the page's"))?;
        if !is_in_time(read.render, self.stateless_events_ttl) {
            return Err(forgotten());
        }
        Ok(read)
    }

    /// The keys of the links of the page `instance`, which takes events without a session (#1611): for the session the
    /// browser has once it got the answer, or for none.
    pub(super) fn stateless_link_keys(&self, exchange: &Exchange, instance: InstanceId) -> LinkKeys {
        match self.has_session(exchange) {
            true => exchange.session.link_keys(instance),
            false => LinkKeys::new(&self.secret, &no_session(), instance),
        }
    }

    /// The key of the session the browser has once it got the answer, or of none.
    fn stateless_session(&self, exchange: &Exchange) -> SessionKey {
        let key = self.has_session(exchange).then(|| exchange.session.key()).flatten();
        key.unwrap_or_else(no_session)
    }

    /// Whether the browser has a session once it got the answer: it brought one, or the request starts one.
    fn has_session(&self, exchange: &Exchange) -> bool {
        let starts = || {
            let mut session = exchange.session.lock();
            // The page that is rendered makes these: they start no session.
            let calls = session.take_calls();
            let starts = self
                .sessions
                .closing(&session, true)
                .is_ok_and(|closing| closing.kept());
            session.keep_calls(calls);
            starts
        };
        !exchange.new_session() || starts()
    }
}

impl StatelessToken {
    /// The parameters the page `P` at `route` is made again from (#1611): the token's, or else those of the request's
    /// URL.
    pub(super) fn page_params<P: DataPage>(&self, route: &Route, (path, query): UrlParams<'_>) -> Result<P::Params> {
        match &self.params {
            Some(params) => route.encoded_params(params),
            None => route.params(path, query),
        }
    }
}

/// The page without a session a request makes again (#1864): from what, and the state `init` made, until the event or
/// the resource takes it.
pub(crate) struct Remade {
    source: Source,
    state: Option<Box<dyn Any + Send>>,
}

/// What the parameters of a page without a session are read from: its state token, and the request's URL.
pub(super) struct Source {
    params: Option<String>,
    path: Vec<(String, String)>,
    query: Vec<(String, String)>,
}

impl Source {
    pub(super) fn new(token: &StatelessToken, (path, query): &UrlParams<'_>) -> Self {
        let own = token.params.is_none();
        Self {
            params: token.params.clone(),
            path: if own { path.clone() } else { Vec::new() },
            query: if own { query.to_vec() } else { Vec::new() },
        }
    }
}

impl Exchange {
    /// Keeps the `state` of the page made again from `source`.
    pub(super) fn keep_remade<S: Send + 'static>(&self, source: Source, state: S) {
        *self.remade.lock().unwrap_or_else(PoisonError::into_inner) = Some(Remade {
            source,
            state: Some(Box::new(state)),
        });
    }

    /// Takes the state of the page the request made again, the first time.
    pub(super) fn take_remade<S: 'static>(&self) -> Option<S> {
        let mut remade = self.remade.lock().unwrap_or_else(PoisonError::into_inner);
        let state = remade.as_mut()?.state.take()?;
        state.downcast().ok().map(|state| *state)
    }

    /// The parameters the page `P` at `route` was made again from, when the request made it so.
    pub(super) fn remade_params<P: DataPage>(&self, route: &Route) -> Result<Option<P::Params>> {
        let remade = self.remade.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(Remade { source, .. }) = remade.as_ref() else {
            return Ok(None);
        };
        match &source.params {
            Some(params) => route.encoded_params(params),
            None => route.params(source.path.clone(), &source.query),
        }
        .map(Some)
    }
}

/// What an event of a page without a session did (#1611), for its answer.
pub(super) struct Handled<P: DataPage> {
    /// The page as the event found it, which no store keeps.
    pub(super) stored: StoredState,
    pub(super) page: Loaded<P::State, P::Data>,
    pub(super) seen: Kept,
    /// Whether the page's data was loaded again after the event.
    pub(super) fresh: Option<Mark>,
    pub(super) target: ComponentPath,
    pub(super) event: Event,
    pub(super) feedback: Feedback,
    pub(super) rejected: bool,
    /// Whether the event changed the language or the style the page renders in.
    pub(super) renders_anew: bool,
    pub(super) redirect: Option<String>,
    pub(super) opens: Option<Box<dyn Opens>>,
    pub(super) destination: Option<String>,
    pub(super) closes_popup: bool,
    pub(super) requested: Option<Requested>,
    /// The calls the components made as the page was made again.
    pub(super) made_calls: Vec<Call>,
    /// The calls the handler made.
    pub(super) kept_calls: Vec<Call>,
    pub(super) pushes: Vec<(Audience, Push)>,
    /// The download the handler ordered.
    pub(super) download: Option<Ordered>,
    pub(super) compression: Option<crate::Compression>,
}

/// Answers an event of page `P`, which takes them without a session (#1611): by sending the browser where the handler
/// did, by updating the page, by sending the browser to the page's URL, or, when that would lose what there is to show,
/// with the page itself.
pub(super) async fn answer<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    handled: Handled<P>,
) -> Result<Response<Body>> {
    let Handled {
        stored,
        mut page,
        seen,
        fresh,
        target,
        event,
        mut feedback,
        rejected,
        renders_anew,
        redirect,
        opens,
        destination,
        closes_popup,
        requested,
        made_calls,
        kept_calls,
        pushes,
        download,
        compression,
    } = handled;
    if rejected {
        // A form refused its input after writing some of it: the state goes back.
        page = Loaded::new(
            super::pages::opened_again::<P>(app, route, exchange, &stored).await?,
            page.into_data(),
        );
    }
    let changed = super::pages::seal::<P>(app, route, &page.state, &seen, &mut feedback, None)? != stored.state;
    // Whether the page's URL does not give the state the event left.
    let state_lost = changed && (P::stateless_events() == StatelessEvents::Lost || P::params(&page.state).is_none());
    if state_lost && redirect.is_none() && download.as_ref().is_some_and(Ordered::is_of_component) {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the handler of `{}` on `{target}` changes the state and orders a download of a component's resource, \
                 which is made from the page's URL, but the page `{}` says that what its events leave is lost",
                event.name(),
                type_name::<P>()
            ),
        ));
    }
    let at = (stored.key.instance, stored.key.version);
    tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
        listener.event_handled(info, &EventInfo::new(&target, event.name(), false), changed);
    });

    if let Some(mut url) = redirect {
        if let Some(opens) = opens {
            // The page opened is a stored one, of a session.
            exchange.session.lock().set_unstarted(false);
            url = super::pages::version_url(exchange.ajax, &url, opens.open(app, exchange).await?.as_str());
        }
        keep_for_next(exchange, &url, kept_calls, destination);
        app.completing(exchange).await?;
        app.answered_stateless(exchange, Some(&url)).await?;
        app.push_all(pushes);
        return match closes_popup {
            true => app.close_popup(exchange, &url),
            false => app.redirect(exchange, &url),
        };
    }

    let base = base_url::<P>(app, route, exchange, &page.state)?;
    let anew = renders_anew || exchange.session.lock().moved();
    let mut download = download.filter(|_| !anew);
    // What the page's URL alone would not show.
    let lost = !feedback.tells_nothing() || !kept_calls.is_empty() || state_lost;
    app.completing(exchange).await?;
    if let Some(mut download) = download.take_if(|_| !exchange.ajax) {
        // Without the client, the answer is the file, and the browser stays on the page.
        let urls = StatelessUrls::of::<P>(app, route, exchange, &base, at.0, &page.state)?;
        if download.unfound().is_some() {
            let cx = PageContext::new(exchange, &app.routes, P::template(), at.0);
            let page = load::<P>(page.state, &cx).await?;
            by_handles::<P>(Wanted::default(), &ByHandle::default(), Some(&mut download), &page, &cx)?;
        }
        let url = download.url(&base, urls.state_token().unwrap_or_default());
        app.answered_stateless(exchange, Some(&base)).await?;
        app.push_all(pushes);
        let mut response = app.redirect(exchange, &base)?;
        response.extensions_mut().insert(ScriptlessDownload::new(url, at.0));
        return Ok(response);
    }
    let kept = renders_anew || !lost;
    app.answered_stateless(exchange, kept.then_some(base.as_str())).await?;
    app.push_all(pushes);
    if exchange.ajax {
        let Asked {
            wanted,
            by_handle,
            visits,
            for_messages,
        } = Asked::of(requested.filter(|_| !anew), rejected)?;
        let cx = || PageContext::new(exchange, &app.routes, P::template(), at.0);
        if let Some(wanted) = wanted {
            if fresh.is_none() {
                page = load::<P>(page.state, &cx()).await?;
            }
            if let Some(wanted) = by_handles::<P>(wanted, &by_handle, download.as_mut(), &page, &cx())? {
                let urls = StatelessUrls::of::<P>(app, route, exchange, &base, at.0, &page.state)?;
                let updating = Updating {
                    stored: &stored,
                    made: at,
                    size: 0,
                    target: &target,
                    event: event.name(),
                    feedback: &feedback,
                    urls: &urls,
                };
                let asked = (wanted, visits, for_messages);
                let answer = updated::<P>(app, route, exchange, &page, asked, updating, |answer| {
                    answer.state = urls.state_token().map(str::to_owned);
                    answer.url = Some(base.clone());
                    if let Some(download) = &download {
                        let state = urls.state_token().unwrap_or_default();
                        let session = app.stateless_session(exchange);
                        answer.download = Some(app.download_order(exchange, &session, at.0, download, &base, state)?);
                    }
                    Ok(())
                })
                .await?;
                if let Some(broken) = urls.broken(type_name::<P>()) {
                    return Err(broken);
                }
                if let Some((answer, _)) = answer {
                    let compression = compression.unwrap_or_else(|| app.compression_of::<P>());
                    return Ok(compressed_json(&answer, compression, &exchange.parts.headers));
                }
            }
        }
    }
    if kept {
        return app.redirect(exchange, &base);
    }
    {
        let mut session = exchange.session.lock();
        session.keep_calls(made_calls);
        session.keep_calls(kept_calls);
    }
    whole::<P>(app, route, exchange, (at.0, page.state, seen), feedback).await
}

/// Answers an event sent twice, which runs nothing, with the page as its URL makes it and the warning `key` (#1611).
pub(super) async fn warned<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    (page, seen): (Loaded<P::State, P::Data>, Kept),
    calls: Vec<Call>,
    key: &'static str,
) -> Result<Response<Body>> {
    exchange.session.lock().keep_calls(calls);
    let mut feedback = Feedback::new();
    feedback.push(Message::page_warning(key));
    feedback.reword(&exchange.texts, &exchange.language, &exchange.locale)?;
    whole::<P>(
        app,
        route,
        exchange,
        (InstanceId::generate(), page.state, seen),
        feedback,
    )
    .await
}

/// The page of `state` with `feedback`, its data loaded anew, as the answer to an event.
async fn whole<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    (instance, state, seen): (InstanceId, P::State, Kept),
    feedback: Feedback,
) -> Result<Response<Body>> {
    let mark = app.hub.mark();
    let going = std::sync::Mutex::new(None);
    let page_url = exchange.page_url();
    let cx = PageContext::new(exchange, &app.routes, P::template(), instance).showing(crate::page::Going {
        to: &going,
        page_url: &page_url,
        base: exchange.base_path.as_ref(),
        route,
        itself: None,
        asked_at: None,
    });
    let page = load::<P>(state, &cx).await?;
    if let Some(url) = sent(&going) {
        return app.redirect(exchange, &url);
    }
    let key = first_version(exchange, instance);
    unsaved::<P>(app, route, exchange, page, (&key, &seen), feedback, &mark).await
}
