//! What the application does with a page's requests, for each mounted page type: a fresh visit, a version of its
//! state shown again, an event, and a request for a component's resource (#27). Each loads the page's data for its
//! state, which lives for the request (#29).
//!
//! A version of a page's state is stored with the [`Feedback`] of the event that made it (#9): its messages and the
//! input a form refused, which the page shows whenever that version renders.

use std::any::{TypeId, type_name};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::future::ready;
use std::marker::PhantomData;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use http::{HeaderValue, Method, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::base::{self, BasePath};
use super::debug;
use super::downloads::ScriptlessDownload;
use super::expired::Restarted;
use super::host::KeptTree;
use super::noscript;
use super::push::Mark;
use super::renders::{Again, Made, Spent, Turn, new_render};
use super::routes::{
    EVENT_PARAM, MountId, RESOURCE_PARAM, Route, Routes, STATE_PARAM, STATEFUL_LINKS_PARAM, UrlParams, push_param,
    with_param,
};
use super::security::{AnswerLinkKeys, LINK_NONCE_LEN, MAX_PUSH_PARAMS, REQUEST_PAD_LEN, StatelessToken};
use super::stateless::{self, Handled, Source, StatelessUrls};
use super::updates::{Rendering, Wanted, inside, read};
use super::url_params::Written;
use super::{Exchange, Inner, compressed_json, html_response, security};
use crate::access::{Access, AccessContext, Requested, Target};
use crate::ajax::{
    AWAY_META, AjaxResponse, BASE_META, CALLS_META, Call, DebugSizes, FORK_META, LINK_KEY_SEPARATOR, PAGE_META,
    REPLACE_META, STATE_FIELD, TAB_STATE_META, TOKEN_FIELD, VALIDATE_EVENT, VEIL_META, Veil, client_url,
};
use crate::announce::AjaxAnswer;
use crate::component::shown;
use crate::download::Ordered;
use crate::event::{ByHandle, Removal, Requested as Requests, Sought};
use crate::form::{
    Feedback, FormPart, Message, MessagesOf, NEXT_PAGE_MESSAGES, PagePanels, Panels, PlainFeedback, Sent, SentTwice,
    TextFeedback, has_messages, outside_button, outside_path, warn_kept, warn_unshown,
};
use crate::given::Given;
use crate::handle::{Address, Handle};
use crate::head::WrittenHead;
use crate::hooks::{Kept, Seen};
use crate::html_attributes::{self, HtmlAttributes, Value};
use crate::inspect::Inspector;
use crate::lifecycle::{EventInfo, PageInfo, PageListener, PageStart, Rendered, ask_pages, tell_pages};
use crate::load::Focus;
use crate::push::{MARK_META, PUSH_ATTRIBUTE, Topic};
use crate::recording::Recording;
use crate::request_body::Taken;
use crate::resource::{Arrived, STATE_HEADER};
use crate::session::{EXPIRY_META, SessionCell, WARNING_META};
use crate::socket::{SOCKET_META, SOCKET_PATH};
use crate::state::{PAGE_STATE_FORMAT, encode_after, encoded_len, try_random_bytes};
use crate::visit::{AnswerVisitor, visit_for_answer};
use crate::{
    AjaxAnswerContext, Answer, Body, BoxFuture, Component, ComponentPath, DataPage, DuplicateTabs, Error, ErrorKind,
    Event, EventContext, EventUrls, HtmlWriter, InstanceId, Language, Loaded, Markup, PageContext, Params,
    RenderContext, RenderKey, ResourceContext, Result, SessionKey, StateKey, StateToken, StatelessEvents, StoredState,
};

/// The render an event's state token names (#176), and whether the request spent it already.
pub(crate) enum EventRender {
    /// Not spent yet: the page spends it once it found the event's target, shown and enabled. With the token of the
    /// version it is of.
    Unspent(u64, StateToken),
    /// Spent already, as a submit with files spends it before their bytes come (#177); with its version's token.
    Spent(Spent, StateToken),
    /// Beside an Ajax submit's upload on its way (#811), which spent the render or will: spent by none, and the event
    /// makes no version, so it must leave the page's state as it was. With the token of the version it is of.
    Beside(StateToken),
    /// As the page is left (#1219): spent by none, and what the event makes is saved over the version it is of, whose
    /// token this is.
    Leaving(StateToken),
    /// Spent by a submit sent again (#1043), on the version the submit before it made, for the version of this number;
    /// with the token of the version it is of.
    Next(u32, StateToken),
    /// Of a page that takes events without a session (#1611), not spent yet: the render's id, and the calls the
    /// components made as the page was made again. With the token the event brought.
    Stateless(u64, Vec<Call>, StateToken),
}

impl EventRender {
    /// The token of the version the render is of.
    fn token(&self) -> &StateToken {
        match self {
            Self::Unspent(_, token)
            | Self::Spent(_, token)
            | Self::Beside(token)
            | Self::Leaving(token)
            | Self::Next(_, token)
            | Self::Stateless(_, _, token) => token,
        }
    }
}

/// What the event that made a version did besides its state (#176), sealed after the state: kept only when it did one
/// of these.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Outcome {
    /// It sent the browser to this address, where a double submit goes too.
    Went(String),
    /// It failed, with an error, a panic or a refusal, before it made its version: the version is the page as it
    /// was, and a later event of the same render runs, as a try again.
    Failed,
}

/// How an event whose render was spent before goes on (#176).
enum Stale {
    /// The browser goes to what the render's first event made, or to a copy of the page.
    Answered(Response<Body>),
    /// The render's first event failed: this one runs, and makes the version of this number in its stead.
    Again(u32),
    /// The form takes a submit sent twice (#1043): it goes on from the version the first one made.
    Next(StateToken, StoredState),
}

/// How many submits of one render a form takes one after the other (#1043); the ones past them run nothing.
const SENT_TWICE_LIMIT: usize = 16;

/// The key of the warning a double submit's copy of the page shows, when the first event takes longer than the
/// [stale wait](crate::AppBuilder::stale_wait) (#176); [`STILL_PROCESSING`] unless the application's texts have it.
pub(crate) const STILL_PROCESSING_KEY: &str = "still-processing";

/// The warning a double submit's copy of the page shows, in English.
const STILL_PROCESSING: &str = "Your earlier request is still being processed.";

/// The key of the warning a page started again shows, when the version it was asked for had expired and the application
/// [recreates](crate::ExpiredPages::Recreate) such pages (#184); [`RECREATED`] unless the application's texts have it.
pub(crate) const RECREATED_KEY: &str = "page-recreated";

/// The warning a page started again shows, in English.
const RECREATED: &str = "This page had expired, so it was started again.";

/// The key of the warning a page that takes events without a session shows for one sent twice, whose first answer showed
/// what it did (#1611); [`ALREADY_ANSWERED`] unless the application's texts have it.
pub(crate) const ALREADY_ANSWERED_KEY: &str = "already-answered";

/// The warning for an event sent twice, in English.
const ALREADY_ANSWERED: &str = "This was sent already, and it was not done again.";

/// The wording, in English, of the warning `key` of Bails about a page; `None` when it has no such warning.
pub(crate) fn default_warning(key: &str) -> Option<&'static str> {
    match key {
        STILL_PROCESSING_KEY => Some(STILL_PROCESSING),
        RECREATED_KEY => Some(RECREATED),
        ALREADY_ANSWERED_KEY => Some(ALREADY_ANSWERED),
        _ => None,
    }
}

/// A mounted page type, with its types erased, so the routes can hold pages of any type.
pub(crate) trait PageHandler: Send + Sync {
    /// The page's type: its name and its id, for the page listeners (#181).
    fn page_type(&self) -> (&'static str, TypeId);

    /// Whether the page takes no events (#1381).
    fn is_stateless(&self) -> bool {
        false
    }

    /// Whether the page takes events without a session (#1611).
    fn takes_stateless_events(&self) -> bool {
        false
    }

    /// The page's own access (#160) for its connection for pushes (#297), at `route`, with `params`, the URL-encoded
    /// parameters its tokens carry, those [`DataPage::params`] gave for the state rendered: read as the URL's are, and
    /// [`Deny`](Access::Deny) when they no longer fit the page's, as after a deploy that changed them.
    fn connection_access(&self, route: &Route, params: Option<&str>, cx: &AccessContext<'_>) -> Access;

    /// A fresh visit to the page's URL: its state from its parameters, its data loaded, the state stored as version 0
    /// of a new instance, and the page rendered; with `notice`, the page shows the warning that it was started again
    /// as its version had expired (#184).
    fn fresh<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        notice: bool,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// The page started again from its URL's parameters as version 0 of `instance`, for an event whose version is gone
    /// (#1126): guarded as a fresh visit, and not saved.
    fn restart<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        instance: InstanceId,
    ) -> BoxFuture<'a, Result<Restarted>>;

    /// A stored version of the page's state, rendered again with its data loaded anew: a reload, or the back button.
    fn show<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        token: StateToken,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// A copy of a stored version of the page's state, as version 0 of a new instance (#318), where the answer sends the
    /// browser, which loads the copy's data as it shows it.
    fn fork<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// An event for the component at `target`: its data is loaded, its handler reads it and changes the state, which
    /// is stored as the next version, and the browser goes to the new version's URL, or to where the handler sent it.
    /// The data is dropped: the request that shows the new version loads it again for the changed state.
    ///
    /// An Ajax event whose handler keeps the page (#10) is answered with the new version's state and URL and the
    /// components the handler added, rendered from the changed state with its data loaded again here, before anything
    /// renders.
    ///
    /// After a login or a logout (#28), which give the session a new id and the page new tokens, or a change of the
    /// language, the browser goes on to the new version, by Ajax too: the whole page renders anew.
    ///
    /// The event spends `render` (#176) once its target is found, shown and enabled, before its handler runs: its first
    /// event makes the version of the number the spend gives. A render spent before runs no handler: the browser goes
    /// to what its first event made.
    ///
    /// An event whose handler left the page's state as it was and told nothing, on a page that shows no message, makes
    /// no version (#218): the store keeps the one it came from, as if it had just been saved, and the answer goes on
    /// with its token and a render of its own; the render's later events go to that version. A store that keeps none,
    /// or no longer has it, makes the event save its version as any other; so does a login, a logout, a change of the
    /// language, or a handler that sends the browser elsewhere.
    #[allow(clippy::too_many_arguments)]
    fn event<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        target: ComponentPath,
        event: Event,
        render: EventRender,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// An event of a page that takes them without a session (#1611), whose token was read as `token`: the page is made
    /// from the token's parameters, or else the URL's, guarded as a fresh visit and as an event, and the event runs on it
    /// as [`event`](Self::event) runs one, saving no version.
    #[allow(clippy::too_many_arguments)]
    fn stateless_event<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        url: UrlParams<'a>,
        token: (StatelessToken, StateToken),
        target: ComponentPath,
        event: Event,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// The page that takes events without a session (#1611) made again, for a component's resource or a lazy panel's
    /// content (#1652), as [`stateless_event`](Self::stateless_event) makes it: guarded as a component's resource, and
    /// as a fresh visit.
    fn remake<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        url: UrlParams<'a>,
        token: StatelessToken,
    ) -> BoxFuture<'a, Result<Restarted>>;

    /// A request for the resource `name` of the component at `target` (#27): its data is loaded, and the component
    /// answers from the state and the data. By `GET` the state it changes is dropped; by `POST` it is stored as a
    /// new version, of a number higher than every one of the page's (#176), whose state token for events the answer
    /// carries in the `Bails-State` header.
    #[allow(clippy::too_many_arguments)]
    fn resource<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        target: ComponentPath,
        name: &'a str,
        params: Params,
        body: Arrived,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// The content of the lazy panel at `target` (#771), loaded by its placeholder: the version's state with its data
    /// loaded, the panel rendered alone with its content, as an Ajax answer that changes nothing. It makes no version
    /// and spends no render, so the page's panels load at once, beside its queue of events.
    fn lazy<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        token: StateToken,
        target: ComponentPath,
    ) -> BoxFuture<'a, Result<Response<Body>>>;

    /// Which of the lazy panels at `targets` have their content ready (#1588), of the version's state with its data
    /// loaded. It renders nothing, makes no version and spends no render.
    fn lazy_ready<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        targets: Vec<ComponentPath>,
    ) -> BoxFuture<'a, Result<Response<Body>>>;
}

/// The [`PageHandler`] of page `P`.
pub(crate) struct PageType<P>(PhantomData<fn() -> P>);

impl<P> PageType<P> {
    pub(crate) fn new() -> Self {
        Self(PhantomData)
    }
}

impl<P: DataPage> PageHandler for PageType<P> {
    fn page_type(&self) -> (&'static str, TypeId) {
        page_type::<P>()
    }

    fn is_stateless(&self) -> bool {
        is_stateless::<P>()
    }

    fn takes_stateless_events(&self) -> bool {
        takes_stateless_events::<P>()
    }

    fn connection_access(&self, route: &Route, params: Option<&str>, cx: &AccessContext<'_>) -> Access {
        let params = match params
            .map(|params| route.encoded_params::<P::Params>(params))
            .transpose()
        {
            Ok(params) => params,
            Err(error) => {
                tracing::debug!(
                    "the parameters of a page's connection no longer fit the page, so it is refused: {error}"
                );
                return Access::Deny;
            }
        };
        P::access(params.as_ref(), cx)
    }

    fn fresh<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        notice: bool,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            // Before the page reads its data: what is pushed from now on, its connection gets (#139).
            let mark = app.hub.mark();
            if is_stateless::<P>() {
                exchange.session.lock().set_unstarted(true);
            }
            let (key, page, seen) =
                match start::<P>(app, route, exchange, (path, query), InstanceId::generate()).await? {
                    Started::Made(key, page, seen) => (key, page, seen),
                    Started::Answered(response) => return Ok(response),
                };
            // The request's work is done: the request listeners commit it before its state is written (#181).
            app.completing(exchange).await?;
            if is_stateless::<P>() {
                return unsaved::<P>(app, route, exchange, page, (&key, &seen), Feedback::new(), &mark).await;
            }
            let sealed = seal::<P>(app, route, &page.state, &seen, &mut Feedback::new(), None)?;
            let size = sealed.len();
            let token = app.save(&key, sealed).await?;
            tell::<P>(
                app,
                route,
                exchange,
                (key.instance, 0),
                &page.state,
                |listener, info| {
                    listener.saved(info);
                },
            );
            // The notice of a page started again shows once, in this render: it is not kept with the version (#184).
            let mut feedback = Feedback::new();
            if notice {
                feedback.push(Message::page_warning(RECREATED_KEY));
            }
            render::<P>(app, route, exchange, page, &token, (&key, size), &feedback, &mark).await
        })
    }

    fn restart<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        instance: InstanceId,
    ) -> BoxFuture<'a, Result<Restarted>> {
        Box::pin(async move {
            Ok(match start::<P>(app, route, exchange, (path, query), instance).await? {
                Started::Made(key, page, seen) => Restarted::Made(StoredState {
                    state: seal::<P>(app, route, &page.state, &seen, &mut Feedback::new(), None)?,
                    key,
                }),
                Started::Answered(response) => Restarted::Answered(response),
            })
        })
    }

    fn show<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        token: StateToken,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            let mark = app.hub.mark();
            let (state, _, feedback, _) = open::<P>(app, route, &stored.state)?;
            // The page and the application's rule are asked again, with the parameters of the stored state (#160).
            if let Some(answer) = admit::<P>(app, route, exchange, P::params(&state).as_ref(), Requested::Version)? {
                return Ok(answer);
            }
            let at = (stored.key.instance, stored.key.version);
            // The page listeners may refuse to show a stored version again, before its data load (#266).
            if listening(app) {
                let info = PageInfo::new::<P>(route.pattern(), at, &state, &exchange.parts.extensions);
                ask_pages(&app.page_listeners, |listener| listener.reopening(&info))?;
            }
            // Its `load` may send the browser elsewhere (#296): the version stays stored as it was, and is not rendered.
            // To the page itself with the same parameters too, which starts it again.
            let going = std::sync::Mutex::new(None);
            let page_url = exchange.page_url();
            let cx = PageContext::new(exchange, &app.routes, P::template(), stored.key.instance).showing(
                crate::page::Going {
                    to: &going,
                    page_url: &page_url,
                    base: exchange.base_path.as_ref(),
                    route,
                    itself: None,
                    asked_at: None,
                },
            );
            let page = load::<P>(state, &cx).await?;
            if let Some(url) = sent(&going) {
                return app.redirect(exchange, &url);
            }
            tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
                listener.loaded(info)
            });
            render::<P>(
                app,
                route,
                exchange,
                page,
                &token,
                (&stored.key, stored.state.len()),
                &feedback,
                &mark,
            )
            .await
        })
    }

    fn fork<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            let (state, seen, mut feedback, _) = open::<P>(app, route, &stored.state)?;
            let params = P::params(&state);
            if let Some(answer) = admit::<P>(app, route, exchange, params.as_ref(), Requested::Event)? {
                return Ok(answer);
            }
            // The page listeners may refuse to show the version again, and to make a page.
            if listening(app) {
                let at = (stored.key.instance, stored.key.version);
                let info = PageInfo::new::<P>(route.pattern(), at, &state, &exchange.parts.extensions);
                ask_pages(&app.page_listeners, |listener| listener.reopening(&info))?;
                let start = PageStart::new(
                    page_type::<P>(),
                    route.pattern(),
                    params.as_ref().map(|params| params as _),
                    &exchange.parts.extensions,
                );
                ask_pages(&app.page_listeners, |listener| listener.making(&start))?;
            }
            let base = base_url::<P>(app, route, exchange, &state)?;
            // Without what the version's event did (#176): no event of the copy made it.
            let sealed = seal::<P>(app, route, &state, &seen, &mut feedback, None)?;
            let key = StateKey {
                session: exchange.session_id(),
                instance: InstanceId::generate(),
                version: 0,
                tab: exchange.tab(),
            };
            let made = (key.instance, 0);
            tell::<P>(app, route, exchange, made, &state, |listener, info| listener.made(info));
            app.completing(exchange).await?;
            let token = app.save(&key, sealed).await?;
            tell::<P>(app, route, exchange, made, &state, |listener, info| {
                listener.saved(info)
            });
            app.redirect(exchange, &with_param(&base, STATE_PARAM, token.as_str()))
        })
    }

    fn event<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        target: ComponentPath,
        mut event: Event,
        render: EventRender,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            let (state, mut seen, before_feedback, before_outcome) = opened::<P>(app, route, exchange, &stored)?;
            // The page and the application's rule are asked before the page's data loads and before its component is
            // looked for, so a refused request learns nothing of them, and before the render is spent (#160).
            if let Some(answer) = admit::<P>(app, route, exchange, P::params(&state).as_ref(), Requested::Event)? {
                // A submit with files spent its render as they came (#177): it ran nothing, as one that failed.
                app.save_unsaved(exchange).await;
                return Ok(answer);
            }
            match &render {
                EventRender::Spent(Spent::Again(again), token) => {
                    // A submit with files that stopped before them cannot run again, even when the first failed.
                    return match stale::<P>(app, route, exchange, &stored, token, again, false, false).await? {
                        Stale::Answered(response) => Ok(response),
                        Stale::Again(_) | Stale::Next(..) => unreachable!("a stale submit with files runs no handler"),
                    };
                }
                EventRender::Spent(Spent::Clashed, token) => return own::<P>(app, route, exchange, &stored, token),
                EventRender::Spent(Spent::First(_), _)
                | EventRender::Unspent(..)
                | EventRender::Beside(_)
                | EventRender::Leaving(_)
                | EventRender::Next(..)
                | EventRender::Stateless(..) => {}
            }
            let beside = match &render {
                EventRender::Beside(token) => Some(token.clone()),
                _ => None,
            };
            let leaving = match &render {
                EventRender::Leaving(token) => Some(token.clone()),
                _ => None,
            };
            let mut targets = vec![target.clone()];
            targets.extend(outside_path(&event));
            let cx = PageContext::new(exchange, &app.routes, P::template(), stored.key.instance);
            // What the page says the event needs, when that is not all its data (#1655). The components that hear their
            // presence are known without it only when the version keeps them.
            let alone = (targets.len() == 1 && seen.heard.is_some()).then_some((&target, &event));
            let (mut page, mut root, mut partial) =
                hosted::<P>(app, &stored.key, state, &cx, Focus::Paths(&targets), alone).await?;
            let opened = (stored.key.instance, stored.key.version);
            tell::<P>(app, route, exchange, opened, &page.state, |listener, info| {
                listener.loaded(info)
            });
            let segments: Vec<&str> = target.segments().collect();
            let without_session = matches!(render, EventRender::Stateless(..));
            // The page started again does not show what the version that is gone did (#1126).
            let gone = |error: Error| match exchange.is_restarted() || without_session {
                true => Error::new(
                    ErrorKind::Expired,
                    "the page's state is gone, and the page started again has no such component",
                )
                .with_source(error),
                false => error,
            };
            // An event refused here, for a target that is not there, is hidden or is disabled, spends nothing (#176).
            let mut takes = None;
            let (sent_twice, processed) = match (
                locate(root.as_ref(), Markup::empty(), &target, &segments, &page, &mut takes),
                &render,
            ) {
                (Ok(sent_twice), _) if event.name() == "submit" => (sent_twice, takes),
                (Ok(_), _) => (SentTwice::Answered, None),
                // The submit before this one took the form away (#1043).
                (Err(_), EventRender::Next(_, token)) => {
                    app.save_unsaved(exchange).await;
                    return own::<P>(app, route, exchange, &stored, token);
                }
                // What hides it changed since the page was shown (#1851): the page as it is now says so.
                (Err(refused), _) if refused.hidden && !exchange.is_restarted() && !without_session => {
                    tracing::debug!(error = %refused.error, "the event ran nothing: the browser gets the page as it is now");
                    app.save_unsaved(exchange).await;
                    return own::<P>(app, route, exchange, &stored, render.token());
                }
                (Err(refused), _) => return Err(gone(refused.error)),
            };
            let outside = outside_button(root.as_ref(), &page, &target, &event).map_err(gone)?;
            // The form that takes the submit of the one inside it, whose other fields read what they load too (#1609).
            let processed = processed.map_or_else(
                || Ok(target.clone()),
                |depth| ComponentPath::parse(target.prefix(depth)),
            );
            let processed = processed.map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))?;
            if processed != target {
                targets.push(processed.clone());
                crate::configure::forget();
                crate::load::run(root.as_ref(), &page, &cx, Focus::Paths(&targets)).await?;
            }
            // The components the page holds before the event, which the event may remove (#766): as its version keeps
            // them, or found by walking the tree (#842).
            let before = match &seen.heard {
                Some(heard) => heard.0.clone(),
                None => crate::hooks::heard(root.as_ref(), &page)?,
            };
            // The page listeners may refuse the event before its handler runs and before it spends its render (#181).
            if listening(app) {
                let info = PageInfo::new::<P>(route.pattern(), opened, &page.state, &exchange.parts.extensions);
                let heard = EventInfo::new(&target, event.name(), false);
                ask_pages(&app.page_listeners, |listener| listener.handling(&info, &heard))?;
            }
            let came_from = render.token().clone();
            // One sent again goes on from a version whose URL the browser may not have (#1043).
            let shows_version = !matches!(render, EventRender::Next(..));
            let mut made_calls = Vec::new();
            let version = match render {
                EventRender::Spent(Spent::First(version), _) => version,
                EventRender::Spent(Spent::Again(_) | Spent::Clashed, _) => unreachable!("answered above"),
                EventRender::Beside(_) | EventRender::Leaving(_) => stored.key.version,
                EventRender::Next(version, _) => version,
                EventRender::Stateless(id, calls, _) => {
                    made_calls = calls;
                    match app.spend_stateless(exchange, &stored.key, id).await? {
                        Turn::Runs(version) => version,
                        Turn::Went(url) => return app.redirect(exchange, &url),
                        turn => {
                            drop(root);
                            let warning = match turn {
                                Turn::Running => STILL_PROCESSING_KEY,
                                _ => ALREADY_ANSWERED_KEY,
                            };
                            return stateless::warned::<P>(app, route, exchange, (page, seen), made_calls, warning)
                                .await;
                        }
                    }
                }
                EventRender::Unspent(id, token) => {
                    let (version, render) = match app.spend(exchange, &stored.key, id).await? {
                        Spent::First(version) => {
                            let render = RenderKey {
                                session: stored.key.session.clone(),
                                instance: stored.key.instance,
                                version: stored.key.version,
                                render: id,
                            };
                            (version, render)
                        }
                        Spent::Again(again) => {
                            let takes = sent_twice != SentTwice::Answered;
                            match stale::<P>(app, route, exchange, &stored, &token, &again, true, takes).await? {
                                Stale::Answered(response) => return Ok(response),
                                Stale::Next(token, made) => {
                                    drop(root);
                                    let event = match sent_twice {
                                        SentTwice::Refused => event.again(),
                                        _ => event,
                                    };
                                    let (made, render) =
                                        match follow::<P>(app, route, exchange, (token, made), again.render).await? {
                                            Followed::Answered(response) => return Ok(response),
                                            Followed::Spent(made, render) => (made, render),
                                        };
                                    return self.event(app, route, exchange, made, target, event, render).await;
                                }
                                // The first failed: this one tries again, and its version takes the place of the page
                                // as it was, which the first left.
                                Stale::Again(version) => (version, again.render),
                            }
                        }
                        Spent::Clashed => return own::<P>(app, route, exchange, &stored, &token),
                    };
                    let key = StateKey {
                        version,
                        ..stored.key.clone()
                    };
                    app.unsaved(exchange, key, stored.state.clone(), render, token);
                    // From now on, a double submit waits for what this event makes: it runs to its end.
                    app.detach(exchange);
                    version
                }
            };
            // Only now does the application keep the files of the submit: nothing refuses the event any more.
            event.keep_files()?;
            // A form that refuses its input puts the stored state back: the version it makes is the stored one with
            // other feedback, which may take what the limit leaves (#379).
            let room = feedback_room(
                app.state_limit,
                &stored.state,
                &before_feedback,
                before_outcome.as_ref(),
            );
            let mut cx = EventContext::new(exchange, &app.routes, processed.clone(), &event, &exchange.texts)
                .for_page(stored.key.instance, &app.hub, app.push.sockets)
                .of_version(came_from)
                .with_room(room);
            if event.is_sent_twice() {
                let mut shown = before_feedback.clone();
                shown.reword(&exchange.texts, &exchange.language, &exchange.locale)?;
                cx = cx.with_shown(shown);
            }
            // The handler, its listeners and the hooks after it reach the partial page answer without a context (#781).
            let mut scope = crate::current::answered().filter(|_| exchange.ajax);
            if let Some(scope) = &scope {
                scope.open_target();
            }
            dispatch(
                root.as_ref(),
                Markup::empty(),
                &processed,
                &segments[..processed.depth()],
                Sent {
                    event: &event,
                    outside: outside.as_ref(),
                    form: &target,
                },
                &mut page,
                &mut cx,
            )
            .await?;
            // A handler that failed the event answers with its error, and keeps nothing it did (#186).
            if let Some(error) = cx.take_failure() {
                return Err(error);
            }
            // The handler may have changed what the components' configure steps hang on (#765).
            crate::configure::forget();
            // What the handler announced, its listeners hear (#185), any of which may read the page's data.
            if partial && !cx.announcements().is_empty() {
                page.data = P::load(
                    &page.state,
                    &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
                )
                .await?;
                partial = false;
                root = P::build(&page);
            }
            crate::announce::deliver(root.as_ref(), &mut page, &mut cx, &app.hears)?;
            if let Some(error) = cx.take_failure() {
                return Err(error);
            }
            // The push mark taken before the page's data was loaded, when that data is the render's too.
            let mut fresh = None;
            // The components that repaint in every Ajax answer that updates components hear that one is made (#1404).
            if app.announce_ajax_answers && exchange.ajax && cx.updates_components() {
                cx.announce(AjaxAnswer::new(event.name(), &target));
                crate::configure::forget();
                let mut loaded = None;
                if partial {
                    // The render reads this data too when the listeners leave alone what it was loaded from (#1697),
                    // unless a request listener has yet to commit what the handler wrote.
                    if !app.may_commit {
                        loaded = Some((app.hub.mark(), loaded_from::<P>(exchange, &page.state)?));
                    }
                    page.data = P::load(
                        &page.state,
                        &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
                    )
                    .await?;
                    partial = false;
                    root = P::build(&page);
                }
                crate::announce::deliver(root.as_ref(), &mut page, &mut cx, &app.hears)?;
                if let Some(error) = cx.take_failure() {
                    return Err(error);
                }
                if let Some((mark, from)) = loaded
                    && from == loaded_from::<P>(exchange, &page.state)?
                {
                    fresh = Some(mark);
                }
            }
            // The handler may have changed what the access rule's answers for the components hang on (#160).
            if let Some(scope) = crate::current::answered() {
                scope.answers().forget();
            }
            if let Some(scope) = &scope {
                cx.targeted(scope.take_target(false));
            }
            // The components the event removed, added or brought back hear it (#766), unless the state goes back.
            // With the page's data loaded again when a widget hears its rows (#782), which the render then reads.
            if cx.is_rejected() {
                fresh = None;
            } else {
                let calls;
                (calls, fresh) = presences::<P>(
                    app,
                    route,
                    exchange,
                    &stored,
                    &before,
                    (&mut page, partial, fresh),
                    &mut seen,
                )
                .await?;
                cx.hooks_called(calls);
            }
            if let Some(scope) = scope.take() {
                cx.targeted(scope.take_target(true));
            }
            // The messages for handles find their components on the page as the event leaves it (#1844).
            if cx.has_messages_by_handle() {
                if partial && fresh.is_none() {
                    page.data = P::load(
                        &page.state,
                        &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
                    )
                    .await?;
                }
                cx.place_messages(|sought| {
                    let carriers = carriers_near::<P>(&page, sought.handle, &sought.from)?;
                    sought.handle.one(&carriers, &sought.from)
                })?;
            }
            let closes_popup = cx.closes_popup();
            let redirect = cx.take_redirect();
            let opens = cx.take_opens();
            let destination = cx.take_destination();
            let kept_calls = cx.kept_calls();
            let requested = cx.take_requested().filter(|_| exchange.ajax);
            let language = cx.language().clone();
            let restyled = cx.restyled();
            let rejected = cx.is_rejected();
            let mut feedback = cx.take_feedback();
            let pushes = cx.take_pushes();
            let download = cx.take_download();
            let compression = cx.compression_asked();
            drop(cx);
            drop(root);

            if without_session {
                let handled = Handled {
                    stored,
                    page,
                    seen,
                    fresh,
                    target,
                    event,
                    feedback,
                    rejected,
                    renders_anew: language != exchange.language || restyled,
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
                };
                return stateless::answer::<P>(app, route, exchange, handled).await;
            }
            if let Some(mut url) = redirect {
                if let Some(opens) = opens {
                    url = version_url(exchange.ajax, &url, opens.open(app, exchange).await?.as_str());
                }
                // The page the browser goes to makes the calls that follow it (#63), and the session remembers where it
                // was going when the handler intercepted (#270). Another site's page makes none (#372): the calls
                // would wait for the user's next page of the application's, maybe much later, so they are dropped.
                keep_for_next(exchange, &url, kept_calls, destination);
                // The version the event made keeps where it sent the browser, so a double submit goes there too, to
                // another site's page as well (#176).
                let key = StateKey {
                    session: exchange.session_id(),
                    instance: stored.key.instance,
                    version,
                    tab: exchange.tab(),
                };
                // The browser follows no redirect of a page it left (#1219).
                let went = leaving.is_none().then(|| Outcome::Went(url.clone()));
                let sealed = seal::<P>(app, route, &page.state, &seen, &mut feedback, went.as_ref())?;
                let made = (key.instance, version);
                if listening(app) {
                    let changed = changed(
                        &stored.state,
                        (&before_feedback, before_outcome.as_ref()),
                        &sealed,
                        (&feedback, went.as_ref()),
                    );
                    let heard = EventInfo::new(&target, event.name(), false);
                    tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
                        listener.event_handled(info, &heard, changed);
                    });
                }
                // The request listeners commit the event's work before anything of it is written (#181): should they
                // fail, it fails as its handler would, and its render's next event runs again (#176).
                app.completing(exchange).await?;
                // A call beside an upload saves nothing: the browser leaves the page and its upload (#811).
                if beside.is_none() {
                    let token = app.save_made(exchange, &key, sealed, Some(&url)).await?;
                    if let Some(left) = leaving.as_ref().filter(|_| !exchange.is_restarted()) {
                        app.note_left(&key.session, left, &token);
                    }
                }
                tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
                    listener.saved(info)
                });
                app.push_all(pushes);
                return if closes_popup {
                    app.close_popup(exchange, &url)
                } else {
                    app.redirect(exchange, &url)
                };
            }
            // After a login or a logout, the next version is kept under the session's new id, and the whole page
            // renders anew, with the new tokens, as after a change of the language.
            let renewed = exchange.session.lock().moved() || language != exchange.language || restyled;
            // The browser shows the version that is gone, so the page started again renders whole too (#1126).
            let anew = renewed || exchange.is_restarted();
            let Asked {
                wanted,
                by_handle,
                visits,
                for_messages,
            } = Asked::of(requested.filter(|_| !anew), rejected)?;
            if rejected {
                // A form refused its input after writing some of it: the state goes back to the stored one.
                page.state = open::<P>(app, route, &stored.state)?.0;
            }
            let key = StateKey {
                session: exchange.session_id(),
                instance: stored.key.instance,
                version,
                tab: exchange.tab(),
            };
            let sealed = seal::<P>(app, route, &page.state, &seen, &mut feedback, None)?;
            let size = sealed.len();
            // An event that left the page's state as it was and told nothing, on a page that shows no message, makes
            // no new version (#218): the store keeps the one it came from, as if it had just been saved, and the page
            // goes on with its token. A message, even one the page shows already, is new, and is saved with its
            // version, as is what the event left for its answer, which the answer's render names after the new
            // version (#405); and after a login, a logout or a change of the language, a new version is saved, under
            // the session's id.
            let unchanged = !anew && feedback.tells_nothing() && sealed == stored.state;
            // A call beside an upload makes no version (#811): what it changed would be lost once the upload's answer
            // comes, made from the state the two went with.
            if beside.is_some() && !unchanged {
                if app.mode == crate::Mode::Development {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!(
                            "the handler of `{}` on `{target}`, a call beside an upload, changed the page's state, its \
                             messages or its session: such a call must leave them as they were (#811)",
                            event.name()
                        ),
                    ));
                }
                tracing::warn!(
                    event = event.name(),
                    target = %target,
                    "a call beside an upload changed the page's state, its messages or its session: the change is \
                     not kept (#811)"
                );
            }
            let mut made = (key.instance, version);
            if listening(app) && !unchanged {
                let changed = changed(
                    &stored.state,
                    (&before_feedback, before_outcome.as_ref()),
                    &sealed,
                    (&feedback, None),
                );
                let heard = EventInfo::new(&target, event.name(), false);
                tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
                    listener.event_handled(info, &heard, changed);
                });
            }
            app.completing(exchange).await?;
            let kept = if let Some(token) = &beside {
                Some(token.clone())
            } else if unchanged && leaving.is_some() {
                leaving.clone()
            } else if unchanged {
                app.keep_made(exchange).await?
            } else {
                None
            };
            if kept.is_some() {
                made.1 = stored.key.version;
            }
            // The browser shows the version already, at the URL it has, which may be the page's own (#1862).
            let moves = kept.is_none() || !shows_version;
            if listening(app) && unchanged {
                let heard = EventInfo::new(&target, event.name(), false);
                tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
                    listener.event_handled(info, &heard, false);
                });
            }
            let token = match kept {
                Some(token) => token,
                None => {
                    let token = app.save_made(exchange, &key, sealed, None).await?;
                    if let Some(left) = leaving.as_ref().filter(|_| !exchange.is_restarted()) {
                        app.note_left(&key.session, left, &token);
                    }
                    tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
                        listener.saved(info)
                    });
                    token
                }
            };
            // The event is handled: what its handler pushed goes (#13).
            app.push_all(pushes);
            let base = base_url::<P>(app, route, exchange, &page.state)?;
            let url = version_url(exchange.ajax, &base, token.as_str());
            // A redirect, a login, a logout or a change of the language drops the download the handler ordered (#179).
            let mut download = download.filter(|_| !renewed);
            let Some(wanted) = wanted else {
                // The page's new version, which the browser loads, makes the calls that follow it (#63).
                exchange.session.lock().keep_calls(kept_calls);
                let mut response = app.redirect(exchange, &url)?;
                if let Some(mut download) = download.filter(|_| !exchange.ajax) {
                    // Without the client, the answer is the file, read from the new version, and the browser stays on
                    // the page.
                    if download.unfound().is_some() {
                        let cx = PageContext::new(exchange, &app.routes, P::template(), key.instance);
                        let page = load::<P>(page.state, &cx).await?;
                        by_handles::<P>(Wanted::default(), &ByHandle::default(), Some(&mut download), &page, &cx)?;
                    }
                    let download = ScriptlessDownload::new(download.url(&base, token.as_str()), key.instance);
                    response.extensions_mut().insert(download);
                }
                return Ok(response);
            };

            // Before the components read the data they render: the mark of a page that subscribes only now (#139).
            let (mark, page) = match fresh {
                Some(mark) => (mark, page),
                None => {
                    let mark = app.hub.mark();
                    (
                        mark,
                        load::<P>(
                            page.state,
                            &PageContext::new(exchange, &app.routes, P::template(), key.instance),
                        )
                        .await?,
                    )
                }
            };
            let cx = PageContext::new(exchange, &app.routes, P::template(), key.instance);
            let Some(wanted) = by_handles::<P>(wanted, &by_handle, download.as_mut(), &page, &cx)? else {
                // A handle named the page's root: the page renders anew, as when its path does.
                exchange.session.lock().keep_calls(kept_calls);
                return app.redirect(exchange, &url);
            };
            let pushed = PushPage::of::<P>(&app.routes, route, &page.state)?;
            let urls = PageUrls::new(&base, token.as_str(), &exchange.session, key.instance, pushed, false)?;
            let updating = Updating {
                stored: &stored,
                made,
                size,
                target: &target,
                event: event.name(),
                feedback: &feedback,
                urls: &urls,
            };
            let version = url.clone();
            let updated = updated::<P>(
                app,
                route,
                exchange,
                &page,
                (wanted, visits, for_messages),
                updating,
                |answer| {
                    // A call beside an upload leaves the page on its version, which the upload's answer moves on (#811).
                    answer.state = beside.is_none().then(|| urls.events.clone());
                    answer.url = moves.then(|| url.clone());
                    answer.mark = signed_mark(app, exchange, &urls, &mark);
                    if let Some(download) = &download {
                        let session = exchange
                            .session
                            .key()
                            .ok_or_else(|| Error::new(ErrorKind::Internal, "a download is ordered within a session"))?;
                        answer.download = Some(app.download_order(
                            exchange,
                            &session,
                            key.instance,
                            download,
                            &base,
                            token.as_str(),
                        )?);
                    }
                    Ok(())
                },
            )
            .await?;
            let Some((mut answer, root)) = updated else {
                // The page renders anew instead (#158), as when the handler asks for the whole page.
                exchange.session.lock().keep_calls(kept_calls);
                return app.redirect(exchange, &url);
            };
            // The address bar moves on to the new version in place: the back button no longer reaches the old (#591).
            if made.1 != stored.key.version && answer.url.is_some() && answer.redirect.is_none() && !answer.reload {
                app.replaced(&stored.key).await;
            }
            // The client writes the URL of a long token from the answer's state, which holds the token already (#999).
            if is_long(token.as_str()) && answer.url.as_deref() == Some(version.as_str()) {
                answer.url = None;
                answer.base = Some(base);
            }
            keep::<P>(app, &StateKey { version: made.1, ..key }, page, root);
            let compression = compression
                .or_else(|| app.page_compression.get(&TypeId::of::<P>()).copied())
                .unwrap_or(app.compression);
            Ok(compressed_json(&answer, compression, &exchange.parts.headers))
        })
    }

    fn stateless_event<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        url: UrlParams<'a>,
        (token, brought): (StatelessToken, StateToken),
        target: ComponentPath,
        event: Event,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            let source = Source::new(&token, &url);
            let params = token.page_params::<P>(route, url)?;
            let (stored, made) = match remade::<P>(app, route, exchange, (params, source), token.instance).await? {
                (Restarted::Made(stored), made) => (stored, made),
                (Restarted::Answered(response), _) => return Ok(response),
            };
            let render = EventRender::Stateless(token.render, made, brought);
            self.event(app, route, exchange, stored, target, event, render).await
        })
    }

    fn remake<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        url: UrlParams<'a>,
        token: StatelessToken,
    ) -> BoxFuture<'a, Result<Restarted>> {
        Box::pin(async move {
            let source = Source::new(&token, &url);
            let params = token.page_params::<P>(route, url)?;
            if let Some(answer) = admit::<P>(app, route, exchange, Some(&params), Requested::ComponentResource)? {
                return Ok(Restarted::Answered(answer));
            }
            let (made, _) = remade::<P>(app, route, exchange, (params, source), token.instance).await?;
            Ok(made)
        })
    }

    fn lazy<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        token: StateToken,
        target: ComponentPath,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            let (state, _, feedback, _) = opened::<P>(app, route, exchange, &stored)?;
            let own = P::params(&state);
            if let Some(answer) = admit::<P>(app, route, exchange, own.as_ref(), Requested::ComponentResource)? {
                return Ok(answer);
            }
            let page = load::<P>(
                state,
                &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
            )
            .await?;
            let at = (stored.key.instance, stored.key.version);
            tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
                listener.loaded(info)
            });
            crate::configure::forget();
            let root = P::build(&page);
            // A content that is not ready any more leaves its placeholder in place, which goes on asking (#1588).
            let ready = crate::load::run(
                root.as_ref(),
                &page,
                &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
                Focus::Lazy(&target),
            )
            .await?;
            let base = base_url::<P>(app, route, exchange, &page.state)?;
            let instance = stored.key.instance;
            let urls = if takes_stateless_events::<P>() && security::is_stateless_token(token.as_str()) {
                let urls = StatelessUrls::of::<P>(app, route, exchange, &base, instance, &page.state)?;
                Urls::Stateless(Box::new(urls))
            } else {
                let pushed = PushPage::of::<P>(&app.routes, route, &page.state)?;
                let urls = PageUrls::new(&base, token.as_str(), &exchange.session, instance, pushed, false)?;
                Urls::Kept(Box::new(urls))
            };
            let recording = inspecting(app, exchange);
            let rendering = Rendering {
                mode: app.mode,
                urls: urls.events(),
                routes: &app.routes,
                texts: &exchange.texts,
                language: &exchange.language,
                feedback: &feedback,
                page: PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
                listeners: &app.ajax_listeners,
                components: &app.component_listeners,
                forward_panics: app.forward_panics,
                poll: app.poll_interval,
                lazy: ready.then_some(&target),
                recording: recording.as_ref(),
            };
            let mut wanted = Wanted::default();
            wanted.add(target.clone(), false);
            tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
                listener.render_started(info, Rendered::Ajax);
            });
            let answer = wanted.answer(root.as_ref(), &page, &rendering)?;
            if let Some(broken) = urls.broken::<P>() {
                return Err(broken);
            }
            let forms = app.head.forms(&rendering.page);
            tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
                listener.render_finished(info, Rendered::Ajax);
            });
            let Some(mut answer) = answer else {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!("the lazy panel at `{target}` cannot be rendered alone"),
                ));
            };
            inspect::<P>(exchange, &page.state, recording.as_ref());
            if app.debug.is_some_and(|aids| aids.bar) {
                answer.rendered = recording.map(Recording::into_render);
            }
            answer.head = app
                .head
                .ajax(std::mem::take(&mut answer.head), route, app.mode, &forms)?;
            let compression = app
                .page_compression
                .get(&TypeId::of::<P>())
                .copied()
                .unwrap_or(app.compression);
            Ok(compressed_json(&answer, compression, &exchange.parts.headers))
        })
    }

    fn lazy_ready<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        targets: Vec<ComponentPath>,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            let (state, ..) = opened::<P>(app, route, exchange, &stored)?;
            let own = P::params(&state);
            if let Some(answer) = admit::<P>(app, route, exchange, own.as_ref(), Requested::ComponentResource)? {
                return Ok(answer);
            }
            let cx = PageContext::new(exchange, &app.routes, P::template(), stored.key.instance);
            let page = load::<P>(state, &cx).await?;
            let at = (stored.key.instance, stored.key.version);
            tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
                listener.loaded(info)
            });
            crate::configure::forget();
            let ready = crate::load::ready(P::build(&page).as_ref(), &page, &cx, &targets)?;
            crate::configure::forget();
            let answer = crate::lazy::ReadyPanels {
                ready: ready.iter().map(ComponentPath::as_str).collect(),
            };
            let compression = app
                .page_compression
                .get(&TypeId::of::<P>())
                .copied()
                .unwrap_or(app.compression);
            Ok(compressed_json(&answer, compression, &exchange.parts.headers))
        })
    }

    fn resource<'a>(
        &'a self,
        app: &'a Inner,
        route: &'a Route,
        exchange: &'a Exchange,
        stored: StoredState,
        target: ComponentPath,
        name: &'a str,
        params: Params,
        body: Arrived,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        Box::pin(async move {
            // The page the browser shows stays as it is, so the version a `POST` makes keeps its feedback (#9).
            let (state, mut seen, mut feedback, _) = opened::<P>(app, route, exchange, &stored)?;
            // The page and the application's rule are asked before the page's data loads (#160).
            let own = P::params(&state);
            if let Some(answer) = admit::<P>(app, route, exchange, own.as_ref(), Requested::ComponentResource)? {
                return Ok(answer);
            }
            let mut page = load::<P>(
                state,
                &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
            )
            .await?;
            let opened = (stored.key.instance, stored.key.version);
            tell::<P>(app, route, exchange, opened, &page.state, |listener, info| {
                listener.loaded(info)
            });
            // The page listeners may refuse the resource before the component answers (#181).
            if listening(app) {
                let info = PageInfo::new::<P>(route.pattern(), opened, &page.state, &exchange.parts.extensions);
                let heard = EventInfo::new(&target, name, true);
                ask_pages(&app.page_listeners, |listener| listener.handling(&info, &heard))?;
            }
            let targets = [target.clone()];
            let root = built::<P>(
                &page,
                &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
                Focus::Paths(&targets),
            )
            .await?;
            let segments: Vec<&str> = target.segments().collect();
            let mut cx = ResourceContext::new(
                &exchange.parts,
                &exchange.session,
                Taken::default(),
                (&exchange.language, &exchange.locale),
                &app.routes,
                &exchange.texts,
                &app.uploads,
            )
            .with_language_prefix(app.language_prefix)
            .at(target.clone())
            .of_page(stored.key.instance)
            .arrived(body, app.body_limit as u64);
            // A `POST` may change the state, and so the components the page holds (#766).
            let posted = exchange.parts.method == Method::POST;
            let before = if !posted {
                Vec::new()
            } else if let Some(heard) = &seen.heard {
                heard.0.clone()
            } else {
                crate::hooks::heard(root.as_ref(), &page)?
            };
            let answer = dispatch_resource(
                root.as_ref(),
                Markup::empty(),
                &target,
                &segments,
                name,
                &params,
                &mut page,
                &mut cx,
            )
            .await?;
            drop(cx);
            drop(root);

            let mut response = answer.into_response(&exchange.parts, app.routes.sites())?;
            if posted {
                // The resource's answer updates no part of the page: what the hooks call is not made.
                presences::<P>(
                    app,
                    route,
                    exchange,
                    &stored,
                    &before,
                    (&mut page, false, None),
                    &mut seen,
                )
                .await?;
                app.completing(exchange).await?;
                // A number of its own (#176): a resource's `POST` spends no render of the page, which may post again.
                let key = StateKey {
                    session: exchange.session_id(),
                    instance: stored.key.instance,
                    version: app.next_version(exchange, &stored.key).await?,
                    tab: exchange.tab(),
                };
                let token = app
                    .save(&key, seal::<P>(app, route, &page.state, &seen, &mut feedback, None)?)
                    .await?;
                tell::<P>(
                    app,
                    route,
                    exchange,
                    (key.instance, key.version),
                    &page.state,
                    |listener, info| {
                        listener.saved(info);
                    },
                );
                let token = exchange.session.render_keys().event_token(token.as_str(), new_render());
                let token = HeaderValue::from_str(&token)
                    .map_err(|error| Error::internal("a state token cannot be a header's value", error))?;
                response.headers_mut().insert(STATE_HEADER, token);
            }
            Ok(response)
        })
    }
}

/// Asks page `P`'s own access, with `params`, then the application's rule (#160), about the request of `exchange`, of
/// the kind `requested`, before anything of the page runs: nothing when it may go on; else its answer, the way to the
/// sign-in page, or the error of its refusal.
fn admit<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    params: Option<&P::Params>,
    requested: Requested,
) -> Result<Option<Response<Body>>> {
    let (cx, access) = asked::<P>(app, route, exchange, params, requested);
    match requested {
        Requested::ComponentResource => app.access.answer_resource(app, exchange, access, &cx),
        _ => app.access.answer_page(app, exchange, access, &cx),
    }
}

/// What the page and the application's access rule answer the request (#160).
fn asked<'a, P: DataPage>(
    app: &Inner,
    route: &'a Route,
    exchange: &'a Exchange,
    params: Option<&P::Params>,
    requested: Requested,
) -> (AccessContext<'a>, Access) {
    let (name, type_id) = page_type::<P>();
    let target = Target {
        name,
        type_id,
        resource: false,
    };
    let sign_in = app.access.is_sign_in_page(type_id);
    let cx = AccessContext::new(exchange, Some(target), route.pattern(), requested, sign_in);
    let access = app.access.page(P::access(params, &cx), &cx);
    (cx, access)
}

/// A page started from its URL's parameters.
enum Started<P: DataPage> {
    /// Version 0 of its instance, not saved yet, with the components it was made with.
    Made(StateKey, Loaded<P::State, P::Data>, crate::hooks::Kept),
    /// It was refused, or sent the browser elsewhere.
    Answered(Response<Body>),
}

/// Starts the page of the URL's parameters, `path` and `query`, as version 0 of `instance`, and loads its data.
async fn start<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    (path, query): UrlParams<'_>,
    instance: InstanceId,
) -> Result<Started<P>> {
    let params = route.params::<P::Params>(path, query)?;
    start_of::<P>(app, route, exchange, params, instance).await
}

/// The page of `params`, which takes events without a session (#1611), made again as version 0 of `instance`, which no
/// store keeps; and what its components call meanwhile, which is for a page that renders whole: the browser made the
/// calls of the page it shows.
async fn remade<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    (params, source): (P::Params, Source),
    instance: InstanceId,
) -> Result<(Restarted, Vec<Call>)> {
    let kept = exchange.session.lock().take_calls();
    let started = start_of::<P>(app, route, exchange, params, instance).await;
    let made = {
        let mut session = exchange.session.lock();
        let made = session.take_calls();
        session.keep_calls(kept);
        made
    };
    let (key, page, seen) = match started? {
        Started::Made(key, page, seen) => (key, page, seen),
        Started::Answered(response) => return Ok((Restarted::Answered(response), made)),
    };
    let stored = StoredState {
        state: seal::<P>(app, route, &page.state, &seen, &mut Feedback::new(), None)?,
        key: StateKey {
            session: crate::state::stateless(instance),
            tab: None,
            ..key
        },
    };
    exchange.keep_remade(source, page.state);
    Ok((Restarted::Made(stored), made))
}

/// Starts the page of `params`, as [`start`] does.
async fn start_of<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    params: P::Params,
    instance: InstanceId,
) -> Result<Started<P>> {
    // The page and the application's rule may refuse it, or send the browser to sign in, before anything of it
    // runs (#160).
    if let Some(answer) = admit::<P>(app, route, exchange, Some(&params), Requested::Visit)? {
        return Ok(Started::Answered(answer));
    }
    // The page listeners may refuse the page before anything of it runs (#181).
    if listening(app) {
        let start = PageStart::new(
            page_type::<P>(),
            route.pattern(),
            Some(&params),
            &exchange.parts.extensions,
        );
        ask_pages(&app.page_listeners, |listener| listener.making(&start))?;
    }
    if is_stateless::<P>() {
        exchange.session.page_answer().allow_shared();
    }
    // The page's `init` and `load` may send the browser elsewhere, to another page or on to where an intercept
    // found it going (#270, #296): nothing of the page is kept or rendered then. Never to the page itself with
    // the parameters of this visit, as the URL they write tells.
    let going = std::sync::Mutex::new(None);
    let page_url = exchange.page_url();
    let itself = route.url(&params).ok();
    let cx = PageContext::new(exchange, &app.routes, P::template(), instance).showing(crate::page::Going {
        to: &going,
        page_url: &page_url,
        base: exchange.base_path.as_ref(),
        route,
        itself: itself.as_deref(),
        asked_at: exchange.asked_at.as_ref(),
    });
    let state = P::init(params, &cx).await?;
    if let Some(url) = sent(&going) {
        return Ok(Started::Answered(app.redirect(exchange, &url)?));
    }
    let page = load::<P>(state, &cx).await?;
    if let Some(url) = sent(&going) {
        return Ok(Started::Answered(app.redirect(exchange, &url)?));
    }
    let key = first_version(exchange, instance);
    tell::<P>(
        app,
        route,
        exchange,
        (key.instance, 0),
        &page.state,
        |listener, info| {
            listener.made(info);
        },
    );
    let seen = initialized::<P>(exchange, &page)?;
    Ok(Started::Made(key, page, seen))
}

pub(super) fn first_version(exchange: &Exchange, instance: InstanceId) -> StateKey {
    StateKey {
        session: exchange.session_id(),
        instance,
        version: 0,
        tab: exchange.tab(),
    }
}

/// Initializes every component of the new page `page` (#766), whose render makes their calls.
fn initialized<P: DataPage>(exchange: &Exchange, page: &Loaded<P::State, P::Data>) -> Result<crate::hooks::Kept> {
    crate::configure::forget();
    let mut calls = Vec::new();
    let seen = crate::hooks::made(P::build(page).as_ref(), page, &mut calls)?;
    exchange.session.lock().keep_calls(calls);
    Ok(seen)
}

/// The page a handler opens on a state of its own (#1136), with its type erased.
pub(crate) trait Opens: Send {
    /// Saves the state as version 0 of a new instance, and gives its token.
    fn open<'a>(self: Box<Self>, app: &'a Inner, exchange: &'a Exchange) -> BoxFuture<'a, Result<StateToken>>
    where
        Self: 'a;
}

/// The [`Opens`] of page `P`, with the parameters of its URL.
pub(crate) struct Opening<P: DataPage> {
    pub(crate) params: P::Params,
    pub(crate) state: P::State,
}

impl<P: DataPage> Opens for Opening<P> {
    fn open<'a>(self: Box<Self>, app: &'a Inner, exchange: &'a Exchange) -> BoxFuture<'a, Result<StateToken>>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let Self { params, state } = *self;
            let (route, _) = app.routes.written_of::<P>(&params)?;
            if listening(app) {
                let start = PageStart::new(
                    page_type::<P>(),
                    route.pattern(),
                    Some(&params),
                    &exchange.parts.extensions,
                );
                ask_pages(&app.page_listeners, |listener| listener.making(&start))?;
            }
            let page_url = app.routes.url(route, &params)?;
            drop(params);
            // What the handler's own page answered for its components is not the new page's.
            let forget = || {
                if let Some(scope) = crate::current::answered() {
                    scope.answers().forget();
                }
            };
            forget();
            let key = first_version(exchange, InstanceId::generate());
            // A page its access refuses, or whose `load` sends the browser on, is saved as it is: the request that
            // shows it is answered so.
            let (_, access) = asked::<P>(app, route, exchange, P::params(&state).as_ref(), Requested::Version);
            let (state, seen) = if access == Access::Allow {
                let going = std::sync::Mutex::new(None);
                let cx =
                    PageContext::new(exchange, &app.routes, P::template(), key.instance).showing(crate::page::Going {
                        to: &going,
                        page_url: &page_url,
                        base: exchange.base_path.as_ref(),
                        route,
                        itself: None,
                        asked_at: None,
                    });
                let page = load::<P>(state, &cx).await?;
                let seen = match sent(&going) {
                    Some(_) => crate::hooks::Kept::default(),
                    None => initialized::<P>(exchange, &page)?,
                };
                (page.state, seen)
            } else {
                (state, crate::hooks::Kept::default())
            };
            forget();
            let made = (key.instance, 0);
            tell::<P>(app, route, exchange, made, &state, |listener, info| listener.made(info));
            let sealed = seal::<P>(app, route, &state, &seen, &mut Feedback::new(), None)?;
            let token = app.save(&key, sealed).await?;
            tell::<P>(app, route, exchange, made, &state, |listener, info| {
                listener.saved(info)
            });
            Ok(token)
        })
    }
}

/// The page's URL for `state` without Bails' own parameters: the URL of the parameters the page gives for it
/// ([`DataPage::params`]), or else the request's, as the URL listeners map them (#181).
pub(super) fn base_url<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    state: &P::State,
) -> Result<String> {
    match P::params(state) {
        Some(params) => app.routes.url(route, &params),
        None => Ok(exchange.page_url()),
    }
}

/// Where a page about to be shown sent the browser instead (#270, #296), if it did.
pub(super) fn sent(going: &std::sync::Mutex<Option<String>>) -> Option<String> {
    going.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
}

/// The tree for `page`, with what its components in `focus` load for the request (#769).
async fn built<P: DataPage>(
    page: &Loaded<P::State, P::Data>,
    cx: &PageContext<'_>,
    focus: Focus<'_>,
) -> Result<Box<dyn Component<Loaded<P::State, P::Data>>>> {
    crate::configure::forget();
    let root = P::build(page);
    crate::load::run(root.as_ref(), page, cx, focus).await?;
    Ok(root)
}

/// Keeps the tree and data of version `key` of a [kept](crate::PageHost::Kept) page (#767).
fn keep<P: DataPage>(
    app: &Inner,
    key: &StateKey,
    page: Loaded<P::State, P::Data>,
    root: Box<dyn Component<Loaded<P::State, P::Data>>>,
) {
    if app.kept.contains(&TypeId::of::<P>()) {
        let data = page.into_data();
        app.kept_trees.put::<P>(key.clone(), KeptTree { data, root });
    }
}

/// A page, its tree, and whether its data is only what its event needs.
type Hosted<P> = (
    Loaded<<P as DataPage>::State, <P as DataPage>::Data>,
    Box<dyn Component<Loaded<<P as DataPage>::State, <P as DataPage>::Data>>>,
    bool,
);

/// The page and tree of version `key`, for an event: kept ones when there are (#767), else loaded and built anew, with
/// what the page [says](DataPage::load_for_event) that the event sent to `alone` needs, and whether that is not all its
/// data (#1655).
async fn hosted<P: DataPage>(
    app: &Inner,
    key: &StateKey,
    state: P::State,
    cx: &PageContext<'_>,
    focus: Focus<'_>,
    alone: Option<(&ComponentPath, &Event)>,
) -> Result<Hosted<P>> {
    let kept = app
        .kept
        .contains(&TypeId::of::<P>())
        .then(|| app.kept_trees.take::<P>(key))
        .flatten();
    let Some(KeptTree { data, root }) = kept else {
        let part = match alone {
            Some((target, event)) => P::load_for_event(&state, target, &cx.with_event(event)).await?,
            None => None,
        };
        let partial = part.is_some();
        let page = match part {
            Some(data) => Loaded::new(state, data),
            None => load::<P>(state, cx).await?,
        };
        let root = built::<P>(&page, cx, focus).await?;
        return Ok((page, root, partial));
    };
    let page = Loaded::new(state, data);
    crate::configure::forget();
    crate::load::run(root.as_ref(), &page, cx, focus).await?;
    Ok((page, root, false))
}

/// What the page's data is loaded from that the listeners of an Ajax answer may change: the state and the session,
/// encoded, to tell whether they did (#1697).
#[derive(PartialEq)]
struct LoadedFrom {
    state: Vec<u8>,
    session: crate::session::ReadByLoad,
}

fn loaded_from<P: DataPage>(exchange: &Exchange, state: &P::State) -> Result<LoadedFrom> {
    let state =
        postcard::to_allocvec(state).map_err(|error| Error::internal("cannot encode the page's state", error))?;
    let session = exchange.session.lock().read_by_load()?;
    Ok(LoadedFrom { state, session })
}

/// The page's data for `state`, loaded for this request, with the state.
pub(super) async fn load<P: DataPage>(state: P::State, cx: &PageContext<'_>) -> Result<Loaded<P::State, P::Data>> {
    if is_stateless::<P>() {
        cx.allow_shared();
    }
    let data = P::load(&state, cx).await?;
    Ok(Loaded::new(state, data))
}

/// Walks from `component` down the `rest` of the path and sends the event to the component at its end. Every
/// component on the way, and the target, must be visible and enabled. On the way it notes the templates the target
/// sits in, for its texts, and asks each component, once it is known to be visible and enabled, for the values it gives
/// the ones inside it, the target's own included, for the handler (#230).
///
/// A `submit` to a form is processed by Bails, which needs the form's markup to walk its fields (#9); when the form
/// takes the input, the event goes on to the form's `on_event`, for its Ajax behavior (#10).
fn dispatch<'a, S: Send + Sync>(
    component: &'a dyn Component<S>,
    markup: &'a Markup,
    path: &'a ComponentPath,
    rest: &'a [&'a str],
    sent: Sent<'a, S>,
    state: &'a mut S,
    cx: &'a mut EventContext<'_>,
) -> BoxFuture<'a, Result<()>> {
    let event = sent.event;
    let here = path.prefix(path.depth() - rest.len());
    if !crate::configure::usable(component, here, state) {
        let error = Error::new(
            ErrorKind::Forbidden,
            format!("the component at `{path}`, or one of its parents, is hidden or disabled"),
        );
        return Box::pin(ready(Err(error)));
    }
    component.provide(state, &mut Given::new(cx.given_mut(), path.depth() - rest.len()));
    match rest.split_first() {
        None => match component.form_part() {
            Some(FormPart::Form(form)) if event.name() == "submit" => Box::pin(async move {
                crate::form::submit(component, markup, form, sent, state, cx).await?;
                if cx.is_rejected() {
                    return Ok(());
                }
                // The form took the input: its Ajax behavior for `submit`, if it has one, answers next (#10).
                component.on_event(event, state, cx).await
            }),
            // A validating form checks its input as the user types, and takes nothing (#186).
            Some(FormPart::Form(form)) if event.name() == VALIDATE_EVENT && form.validates_as_typed() => {
                Box::pin(crate::form::validate(component, markup, form, event, state, cx))
            }
            part => {
                if let Some(FormPart::Field(_)) = part {
                    cx.set_field_markup(markup);
                }
                component.on_event(event, state, cx)
            }
        },
        Some((id, rest)) => match crate::configure::asking(markup, here, || component.child(markup, state, id)) {
            Some(child) if !shown(component, here, markup, child.markup(), state) => {
                Box::pin(ready(Err(hidden_enclosure(path))))
            }
            Some(child) => {
                if let Some(FormPart::Form(_)) = component.form_part() {
                    // The fields in the form are named after their paths from it.
                    cx.in_form(path.depth() - rest.len() - 1);
                }
                cx.scope_mut().down(markup, child.markup());
                Box::pin(async move { dispatch(child.component(), child.markup(), path, rest, sent, state, cx).await })
            }
            None => Box::pin(ready(Err(Error::new(
                ErrorKind::NotFound,
                format!("no component at `{path}`"),
            )))),
        },
    }
}

/// Walks from `component` down the `rest` of the path, as [`dispatch`] does, to the target of an event, without sending
/// it: every component on the way, and the target, must be there, visible and enabled, before the event spends its
/// render (#176). Gives what becomes of a submit sent twice to the target, a form (#1043), and puts in `takes` the depth
/// of the outermost form around it that [takes its submits](crate::form::FormHandler::takes_inner_submits), no
/// independent form between them (#1609).
fn locate<S: Send + Sync>(
    component: &dyn Component<S>,
    markup: &Markup,
    path: &ComponentPath,
    rest: &[&str],
    state: &S,
    takes: &mut Option<usize>,
) -> std::result::Result<SentTwice, Unlocated> {
    let depth = path.depth() - rest.len();
    let here = path.prefix(depth);
    let configured = crate::configure::configured(component, here, state);
    if !configured.is_visible() || !configured.is_enabled() {
        return Err(Unlocated {
            error: Error::new(
                ErrorKind::Forbidden,
                format!("the component at `{path}`, or one of its parents, is hidden or disabled"),
            ),
            hidden: !configured.is_visible() && !configured.refused,
        });
    }
    if let Some(FormPart::Form(form)) = component.form_part() {
        if form.independent() {
            *takes = None;
        }
        if takes.is_none() && !rest.is_empty() && form.takes_inner_submits() {
            *takes = Some(depth);
        }
    }
    match rest.split_first() {
        None => Ok(match component.form_part() {
            Some(FormPart::Form(form)) => form.sent_twice(),
            _ => SentTwice::Answered,
        }),
        Some((id, rest)) => match crate::configure::asking(markup, here, || component.child(markup, state, id)) {
            Some(child) if !shown(component, here, markup, child.markup(), state) => Err(Unlocated {
                error: hidden_enclosure(path),
                hidden: true,
            }),
            Some(child) => locate(child.component(), child.markup(), path, rest, state, takes),
            None => Err(Unlocated {
                error: Error::new(ErrorKind::NotFound, format!("no component at `{path}`")),
                hidden: false,
            }),
        },
    }
}

/// Why [`locate`] refuses an event.
struct Unlocated {
    error: Error,
    /// Whether the page hides the target, or what is around it, and not the application's access rule or a listener.
    hidden: bool,
}

/// Answers an event whose render was spent before (#176), a double submit, without running its handler: the browser
/// goes to what the render's first event made, or to where that event sent it. Should the first event take longer
/// than the [stale wait](crate::AppBuilder::stale_wait), it goes to a copy of the page as it was, `stored`, with a
/// warning that the earlier request is still being processed. Should the first have failed, this one runs, when it
/// `may_run`, as a try again; else the browser goes to the page as it was. An event that `goes_on`, a submit of a form
/// that takes it twice (#1043), does so from the version the first made, unless that sent the browser elsewhere.
#[allow(clippy::too_many_arguments)]
async fn stale<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    stored: &StoredState,
    token: &StateToken,
    again: &Again,
    may_run: bool,
    goes_on: bool,
) -> Result<Stale> {
    let came_from = stored.key.version;
    let (state, token) = match app.made(exchange, again).await? {
        Some(Made::Went(url)) => return Ok(Stale::Answered(app.redirect(exchange, &url)?)),
        // A render's event never makes a version older than the render's: that is a twin's, matched by id alone (#390).
        Some(Made::Version(_, made)) if made.key.version < came_from => {
            tracing::warn!(
                version = came_from,
                spent = made.key.version,
                "an event's render was found spent with what a render of an older version made (#390): it runs \
                 nothing, and the browser gets the version it came from"
            );
            return Ok(Stale::Answered(own::<P>(app, route, exchange, stored, token)?));
        }
        Some(Made::Version(token, made)) => {
            let (state, _, _, outcome) = open::<P>(app, route, &made.state)?;
            match outcome {
                Some(Outcome::Went(url)) => return Ok(Stale::Answered(app.redirect(exchange, &url)?)),
                // A version of the number of the one the event came from is never what its render's first event left.
                Some(Outcome::Failed) if may_run && made.key.version > came_from => {
                    return Ok(Stale::Again(made.key.version));
                }
                None if goes_on => return Ok(Stale::Next(token, made)),
                Some(Outcome::Failed) | None => (state, token),
            }
        }
        None => {
            let (state, seen, mut feedback, _) = open::<P>(app, route, &stored.state)?;
            feedback.push(Message::page_warning(STILL_PROCESSING_KEY));
            feedback.reword(&exchange.texts, &exchange.language, &exchange.locale)?;
            let key = StateKey {
                session: exchange.session_id(),
                instance: stored.key.instance,
                version: app.next_version(exchange, &stored.key).await?,
                tab: exchange.tab(),
            };
            let token = app
                .save(&key, seal::<P>(app, route, &state, &seen, &mut feedback, None)?)
                .await?;
            (state, token)
        }
    };
    let base = base_url::<P>(app, route, exchange, &state)?;
    let url = version_url(exchange.ajax, &base, token.as_str());
    Ok(Stale::Answered(app.redirect(exchange, &url)?))
}

/// Where a submit sent twice goes on from (#1043).
enum Followed {
    /// Nowhere: it runs nothing.
    Answered(Response<Body>),
    /// The version the submit before it made, whose next render it spent.
    Spent(StoredState, EventRender),
}

/// Spends the next render of `made`, the version the first submit of `render` made, for a submit sent twice (#1043).
/// When another one spent it, this one waits for what that made, and goes on from there.
async fn follow<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    (mut token, mut made): (StateToken, StoredState),
    mut render: RenderKey,
) -> Result<Followed> {
    for _ in 0..SENT_TWICE_LIMIT {
        let next = render.next(made.key.version);
        let (version, next) = match app.spend(exchange, &made.key, next.render).await? {
            Spent::First(version) => (version, next),
            Spent::Again(again) => match stale::<P>(app, route, exchange, &made, &token, &again, true, true).await? {
                Stale::Answered(response) => return Ok(Followed::Answered(response)),
                Stale::Again(version) => (version, again.render),
                Stale::Next(after, version) => {
                    (token, made, render) = (after, version, again.render);
                    continue;
                }
            },
            Spent::Clashed => break,
        };
        let key = StateKey {
            version,
            ..made.key.clone()
        };
        app.unsaved(exchange, key, made.state.clone(), next, token.clone());
        app.detach(exchange);
        return Ok(Followed::Spent(made, EventRender::Next(version, token)));
    }
    Ok(Followed::Answered(own::<P>(app, route, exchange, &made, &token)?))
}

/// Answers an event with the version it came from, running nothing (#390).
fn own<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    stored: &StoredState,
    token: &StateToken,
) -> Result<Response<Body>> {
    let (state, _, _, _) = open::<P>(app, route, &stored.state)?;
    let base = base_url::<P>(app, route, exchange, &state)?;
    app.redirect(exchange, &version_url(exchange.ajax, &base, token.as_str()))
}

/// The error of a request to the component at `path`, which sits in a hidden enclosure, or below one (#158): the page
/// does not show it, as a component in a hidden one.
fn hidden_enclosure(path: &ComponentPath) -> Error {
    Error::new(
        ErrorKind::Forbidden,
        format!("the component at `{path}`, or one of its parents, sits in a hidden enclosure"),
    )
}

/// Walks from `component` down the `rest` of the path, as [`dispatch`] does for an event, and asks the component at
/// its end for its resource `name`. Every component on the way, and the target, must be visible and enabled; each is
/// asked for the values it gives, as [`dispatch`] asks them (#230).
#[allow(clippy::too_many_arguments)]
fn dispatch_resource<'a, S: Send + Sync>(
    component: &'a dyn Component<S>,
    markup: &'a Markup,
    path: &'a ComponentPath,
    rest: &'a [&'a str],
    name: &'a str,
    params: &'a Params,
    state: &'a mut S,
    cx: &'a mut ResourceContext<'_>,
) -> BoxFuture<'a, Result<Answer>> {
    let here = path.prefix(path.depth() - rest.len());
    if !crate::configure::usable(component, here, state) {
        let error = Error::new(
            ErrorKind::Forbidden,
            format!("the component at `{path}`, or one of its parents, is hidden or disabled"),
        );
        return Box::pin(ready(Err(error)));
    }
    component.provide(state, &mut Given::new(cx.given_mut(), path.depth() - rest.len()));
    match rest.split_first() {
        // Everything was checked: the component says how it takes the body, which is read or streamed only now (#178).
        None => Box::pin(async move {
            let form = cx.take_body(component.resource_body(name)).await?;
            if form.is_empty() {
                return component.on_resource(name, params, state, cx).await;
            }
            let params: Params = params
                .iter()
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .chain(form)
                .collect();
            component.on_resource(name, &params, state, cx).await
        }),
        Some((id, rest)) => match crate::configure::asking(markup, here, || component.child(markup, state, id)) {
            Some(child) if !shown(component, here, markup, child.markup(), state) => {
                Box::pin(ready(Err(hidden_enclosure(path))))
            }
            Some(child) => {
                cx.scope_mut().down(markup, child.markup());
                Box::pin(async move {
                    dispatch_resource(child.component(), child.markup(), path, rest, name, params, state, cx).await
                })
            }
            None => Box::pin(ready(Err(Error::new(
                ErrorKind::NotFound,
                format!("no component at `{path}`"),
            )))),
        },
    }
}

/// The page's state as stored: the path the page is mounted at, then the state, so a token cannot bring one page's
/// state to another, then the feedback of the event that made it (#9), then, only when that event sent the browser to
/// another page, where to, for a double submit to go there too (#176). Its data is not.
/// Whether the application has page listeners (#181), so that a request builds nothing for them otherwise.
fn listening(app: &Inner) -> bool {
    !app.page_listeners.is_empty()
}

/// The name and the type of page `P`, for the page listeners.
fn page_type<P: DataPage>() -> (&'static str, TypeId) {
    (type_name::<P>(), TypeId::of::<P>())
}

/// Tells the page listeners, with `tell`, of the version `at` of page `P`, whose state is `state` (#181).
pub(super) fn tell<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    at: (InstanceId, u32),
    state: &P::State,
    tell: impl Fn(&dyn PageListener, &PageInfo<'_>),
) {
    if !listening(app) {
        return;
    }
    let info = PageInfo::new::<P>(route.pattern(), at, state, &exchange.parts.extensions);
    tell_pages(&app.page_listeners, app.forward_panics, |listener| {
        tell(listener, &info)
    });
}

/// Whether the state a version holds changed (#181): the state's part of `before`, sealed with the feedback and the
/// outcome of `before_rest`, against that of `after`, sealed with those of `after_rest`, without encoding the state
/// again.
fn changed(
    before: &[u8],
    before_rest: (&Feedback, Option<&Outcome>),
    after: &[u8],
    after_rest: (&Feedback, Option<&Outcome>),
) -> bool {
    /// The bytes of the state in `sealed`: after its format and the page's route, and before the feedback and the
    /// outcome.
    fn state_part<'s>(sealed: &'s [u8], (feedback, outcome): (&Feedback, Option<&Outcome>)) -> Option<&'s [u8]> {
        let (_, rest): (&str, &[u8]) = postcard::take_from_bytes(sealed.get(1..)?).ok()?;
        let feedback = feedback.kept_as(sealed[0]);
        let trailing = match outcome {
            Some(outcome) => postcard::to_allocvec(&(&feedback, outcome)),
            None => postcard::to_allocvec(&feedback),
        }
        .ok()?
        .len();
        rest.get(..rest.len().checked_sub(trailing)?)
    }
    state_part(before, before_rest) != state_part(after, after_rest)
}

/// What an Ajax event's handler asked the answer for, apart.
pub(super) struct Asked {
    /// `None` when the page renders anew.
    pub(super) wanted: Option<Wanted>,
    pub(super) by_handle: ByHandle,
    pub(super) visits: Vec<(Address, AnswerVisitor)>,
    pub(super) for_messages: Vec<(ComponentPath, MessagesOf)>,
}

impl Asked {
    /// Of an event that `rejected` its input, or not.
    pub(super) fn of(mut requested: Option<Requests>, rejected: bool) -> Result<Self> {
        let (mut by_handle, mut visits, mut for_messages) = Default::default();
        if let Some(requested) = &mut requested {
            by_handle = std::mem::take(&mut requested.by_handle);
            visits = std::mem::take(&mut requested.visits);
            for_messages = std::mem::take(&mut requested.for_messages);
            if rejected {
                // The state goes back, so what the handler took out of it is there again (#1393).
                requested.removals.clear();
            }
        }
        Ok(Self {
            wanted: requested.map(Wanted::read).transpose()?.flatten(),
            by_handle,
            visits,
            for_messages,
        })
    }
}

/// Keeps what the page at `url`, where a handler sent the browser, is to know: the calls that follow it (#63), and where
/// the browser was going when the handler intercepted (#270). Another site's page makes none (#372): the calls would wait
/// for the user's next page of the application's, maybe much later, so they are dropped.
pub(super) fn keep_for_next(exchange: &Exchange, url: &str, calls: Vec<Call>, destination: Option<String>) {
    let mut session = exchange.session.lock();
    if !crate::app::sites::is_absolute(url) {
        session.keep_calls(calls);
    } else if !calls.is_empty() {
        tracing::debug!(
            calls = calls.len(),
            "the browser leaves for another site, so the calls kept for the next page are dropped"
        );
    }
    if let Some(destination) = destination {
        session.remember(destination, false, exchange.base_path.as_ref());
    }
}

/// The event an Ajax answer updates the page after.
pub(super) struct Updating<'a> {
    /// The version the event came from.
    pub(super) stored: &'a StoredState,
    pub(super) made: (InstanceId, u32),
    /// The bytes the version takes in its store.
    pub(super) size: usize,
    pub(super) target: &'a ComponentPath,
    pub(super) event: &'a str,
    pub(super) feedback: &'a Feedback,
    pub(super) urls: &'a dyn EventUrls,
}

/// What a handler asked its Ajax answer for: its components, by path and by visit, and those of the messages.
type ToRender = (Wanted, Vec<(Address, AnswerVisitor)>, Vec<(ComponentPath, MessagesOf)>);

/// The Ajax answer that updates `page` with what its event asked for, and the tree it was rendered from; `complete`
/// gives it the page's tokens and URL before the application's Ajax listeners see it. `None` when the page renders anew
/// instead (#158).
pub(super) async fn updated<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    page: &Loaded<P::State, P::Data>,
    (wanted, visits, for_messages): ToRender,
    updating: Updating<'_>,
    complete: impl FnOnce(&mut AjaxResponse) -> Result<()>,
) -> Result<Option<(AjaxResponse, Tree<P>)>> {
    let Updating {
        stored,
        made,
        size,
        target,
        event,
        feedback,
        urls,
    } = updating;
    let cx = PageContext::new(exchange, &app.routes, P::template(), stored.key.instance);
    let wanted = by_visits::<P>(wanted, visits, page, target)?;
    let carriers = |handle: Handle, sender: &ComponentPath| carriers_near::<P>(page, handle, sender);
    // The application's Ajax listeners see what the handler asked for, and add to it (#152).
    let mut listened = AjaxAnswerContext::new::<P>(
        PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
        &page.state,
        event,
        target,
        feedback.messages(),
        wanted,
        &carriers,
    );
    for listener in &app.ajax_listeners {
        listener.on_before_respond(&mut listened);
    }
    let mut wanted = listened.take_wanted()?;
    for path in removals::<P>(app, route, exchange, stored, wanted.take_removing()).await? {
        wanted.remove(path);
    }
    for_event_messages::<P>(&mut wanted, for_messages, page, feedback, &cx)?;
    let updated: Vec<ComponentPath> = wanted.updates().cloned().collect();
    let root = built::<P>(page, &cx, Focus::Paths(&updated)).await?;
    let recording = inspecting(app, exchange);
    let rendering = Rendering {
        mode: app.mode,
        urls,
        routes: &app.routes,
        texts: &exchange.texts,
        language: &exchange.language,
        feedback,
        page: PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
        listeners: &app.ajax_listeners,
        components: &app.component_listeners,
        forward_panics: app.forward_panics,
        poll: app.poll_interval,
        lazy: None,
        recording: recording.as_ref(),
    };
    tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
        listener.render_started(info, Rendered::Ajax);
    });
    let answer = wanted.answer(root.as_ref(), page, &rendering)?;
    let forms = app.head.forms(&rendering.page);
    tell::<P>(app, route, exchange, made, &page.state, |listener, info| {
        listener.render_finished(info, Rendered::Ajax);
    });
    let Some(mut answer) = answer else {
        return Ok(None);
    };
    // The application's head items and decorators, as on the page, so the page and its updates agree (#182).
    answer.head = app
        .head
        .ajax(std::mem::take(&mut answer.head), route, app.mode, &forms)?;
    // The page stays, so it makes the calls kept for the next page it shows, before the handler's (#63).
    let mut calls = exchange.session.lock().take_calls();
    calls.append(&mut answer.append);
    answer.append = calls;
    complete(&mut answer)?;
    inspect::<P>(exchange, &page.state, recording.as_ref());
    // What the debug bar shows of the page now, in development alone (#184).
    if app.debug.is_some_and(|aids| aids.bar) {
        answer.debug = Some(debug_sizes(exchange, size, made.1));
        answer.figures = debug::Figure::shown(&app.debug_figures);
        answer.rendered = recording.map(Recording::into_render);
    }
    if !app.ajax_listeners.is_empty() {
        let settled = answer.head.clone();
        for listener in &app.ajax_listeners {
            listener.on_after_respond(&listened, &mut answer);
        }
        // What the listeners added is checked as the rest (#182), and where they send the browser as any redirect (#374).
        answer.head = app
            .head
            .check(std::mem::take(&mut answer.head), &settled, app.mode, &forms)?;
        if let Some(url) = answer.redirect.take() {
            answer.redirect = Some(app.routes.sites().fit(&url)?);
        }
    }
    if answer.redirect.is_none() && !answer.reload {
        warn_unshown(feedback.messages());
        exchange.session.lock().renders();
    }
    Ok(Some((answer, root)))
}

/// Adds to `wanted` what the handler `asked` for by [handles](crate::Handle) (#1373), and gives `download` the path of
/// the component whose resource it is (#1376): found in the tree of `page`, the page as the event leaves it, those that
/// carry them nearest to the component that asked. `None` when one of those to render is the page's root: the whole
/// page.
pub(super) fn by_handles<P: DataPage>(
    wanted: Wanted,
    asked: &ByHandle,
    download: Option<&mut Ordered>,
    page: &Loaded<P::State, P::Data>,
    cx: &PageContext<'_>,
) -> Result<Option<Wanted>> {
    let download = download.and_then(Ordered::unfound);
    if asked.is_empty() && download.is_none() {
        return Ok(Some(wanted));
    }
    crate::configure::forget();
    let root = P::build(page);
    let panels = Panels::of_page(root.as_ref(), page, (cx.locale().clone(), cx.style()));
    let found = found_by_handles(wanted, asked, download, &panels);
    crate::configure::forget();
    found
}

/// [`by_handles`], of the page whose components are those of `panels`, which looks each handle up once.
fn found_by_handles(
    mut wanted: Wanted,
    asked: &ByHandle,
    download: Option<(Sought, &mut Option<ComponentPath>)>,
    panels: &dyn PagePanels,
) -> Result<Option<Wanted>> {
    let near = |sought: &Sought| panels.carriers_near(sought.handle, &sought.from);
    let nearest = |sought: &Sought| sought.handle.nearest(&near(sought)?, &sought.from);
    let one = |sought: &Sought| sought.handle.one(&near(sought)?, &sought.from);
    for (sought, inner) in &asked.updates {
        // One in a closed dialog is as its path: left out with the dialog's update, an error without it (#1714).
        let paths = if near(sought)?.is_empty() {
            let closed = panels.closed_carriers(sought.handle)?;
            sought.handle.nearest(&closed, &sought.from)?
        } else {
            nearest(sought)?
        };
        for path in paths {
            let path = inside(path, inner.as_deref())?;
            if path.is_root() {
                return Ok(None);
            }
            wanted.add(path, false);
        }
    }
    if let Some(sought) = &asked.focus {
        wanted.focus(one(sought)?, false);
    }
    for (placed, from) in &asked.places {
        wanted.place(placed, &|handle| handle.one(&panels.carriers_near(handle, from)?, from))?;
    }
    let mut calls = Vec::with_capacity(asked.calls.len());
    for call in &asked.calls {
        for path in nearest(&call.sought)? {
            let path = inside(path, call.inner.as_deref())?;
            let id = panels.element_id(&path).unwrap_or_else(|| path.markup_id());
            let name = call.name.clone();
            let args = (call.args)(&id);
            calls.push((call.at, Call { name, args }));
        }
    }
    wanted.call_among(calls);
    if let Some((sought, found)) = download {
        *found = Some(one(&sought)?);
    }
    Ok(Some(wanted))
}

/// The paths of the components `asked` to leave the page (#1393). Those named by [handles](crate::Handle) are found on
/// the page of the `stored` version, which the browser shows: the event may have taken them out of the state.
async fn removals<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    stored: &StoredState,
    asked: Vec<Removal>,
) -> Result<Vec<ComponentPath>> {
    let mut carriers: HashMap<(Handle, ComponentPath), Vec<ComponentPath>> = HashMap::new();
    if asked.iter().any(|removal| removal.component.handle().is_some()) {
        let state = opened_again::<P>(app, route, exchange, stored).await?;
        let old = load::<P>(
            state,
            &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
        )
        .await?;
        crate::configure::forget();
        let root = P::build(&old);
        for removal in &asked {
            if let Address::Handle(handle) = removal.component
                && let Entry::Vacant(entry) = carriers.entry((handle, removal.from.clone()))
            {
                entry.insert(crate::hooks::nearest_carriers(
                    root.as_ref(),
                    &old,
                    handle,
                    &removal.from,
                )?);
            }
        }
        crate::configure::forget();
    }
    let mut paths = Vec::with_capacity(asked.len());
    for removal in asked {
        let found = match &removal.component {
            Address::Path(path) => vec![read(path)?],
            Address::Handle(handle) => {
                let carriers = carriers
                    .get(&(*handle, removal.from.clone()))
                    .map_or(&[][..], Vec::as_slice);
                if removal.lenient && carriers.is_empty() {
                    continue;
                }
                handle.nearest(carriers, &removal.from)?
            }
        };
        for path in found {
            let path = inside(path, removal.inner.as_deref())?;
            if path.is_root() {
                return Err(Error::new(
                    ErrorKind::Internal,
                    "the Ajax answer cannot take the page's root out of the page",
                ));
            }
            paths.push(path);
        }
    }
    Ok(paths)
}

/// The paths of the components of `page` that carry `handle` (#1373) nearest to `sender`.
fn carriers_near<P: DataPage>(
    page: &Loaded<P::State, P::Data>,
    handle: Handle,
    sender: &ComponentPath,
) -> Result<Vec<ComponentPath>> {
    crate::configure::forget();
    let found = crate::hooks::nearest_carriers(P::build(page).as_ref(), page, handle, sender);
    crate::configure::forget();
    found
}

/// Has the visitors of the handler (#1378) add to `wanted`, each with the components below those it starts from: at a
/// path, or at a [handle](crate::Handle), nearest to `sender`.
fn by_visits<P: DataPage>(
    mut wanted: Wanted,
    visits: Vec<(Address, AnswerVisitor)>,
    page: &Loaded<P::State, P::Data>,
    sender: &ComponentPath,
) -> Result<Wanted> {
    if visits.is_empty() {
        return Ok(wanted);
    }
    crate::configure::forget();
    let root = P::build(page);
    for (from, mut visitor) in visits {
        let from = match from {
            Address::Path(path) => vec![read(&path)?],
            Address::Handle(handle) => {
                let carriers = crate::hooks::nearest_carriers(root.as_ref(), page, handle, sender)?;
                handle.nearest(&carriers, sender)?
            }
        };
        visit_for_answer(root.as_ref(), page, &from, &mut visitor, &mut wanted)?;
    }
    crate::configure::forget();
    Ok(wanted)
}

/// Adds to `wanted` the components that asked to render when the event left `feedback` they show (#1528), unless a
/// panel `wanted` renders shows it.
fn for_event_messages<P: DataPage>(
    wanted: &mut Wanted,
    asked: Vec<(ComponentPath, MessagesOf)>,
    page: &Loaded<P::State, P::Data>,
    feedback: &Feedback,
    cx: &PageContext<'_>,
) -> Result<()> {
    if feedback.messages().is_empty() || asked.iter().all(|(path, _)| wanted.renders(path)) {
        return Ok(());
    }
    crate::configure::forget();
    let kept = Message::of_next_page(cx.peek_next_page(NEXT_PAGE_MESSAGES));
    let root = P::build(page);
    for (path, of) in asked {
        if wanted.renders(&path) {
            continue;
        }
        let rendered: Vec<ComponentPath> = wanted.updates().cloned().collect();
        let panels = Panels::of_page(root.as_ref(), page, (cx.locale().clone(), cx.style())).rendered(&rendered);
        if has_messages(&panels, &path, &of, feedback, &kept)? {
            wanted.add_for_messages(path);
        }
    }
    crate::configure::forget();
    Ok(())
}

/// Runs the presence hooks of the components an event removed from the page, added to it or brought back to it (#766):
/// `before` the paths of the components of the `stored` version, `page` the page after the event. The paths that
/// left go into `seen`; what the hooks call is returned. The tree of the stored version is built again, with its
/// data loaded again, only when a component left.
///
/// When a widget hears the presence of its rows (#782), the page's data is loaded again first, so the rows are those
/// the new version shows, compared with those `seen` kept: the push mark taken before is returned, and the page's
/// data is fresh for its render. So it is when the page holds only a part of its data (#1655), unless its components
/// are all [deaf](Component::is_deaf). Data that is `fresh` already, with its mark, is not loaded again (#1697).
async fn presences<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    stored: &StoredState,
    before: &[u64],
    (page, partial, mut fresh): (&mut Loaded<P::State, P::Data>, bool, Option<Mark>),
    seen: &mut Kept,
) -> Result<(Vec<Call>, Option<Mark>)> {
    crate::configure::forget();
    // One walk of the tree after the event finds what it holds (#842), unless a widget hears its rows: their data is
    // loaded again, and the tree walked again.
    let root = P::build(page);
    let hears = partial && !root.is_deaf();
    let mut now = crate::hooks::present(root.as_ref(), page, false)?;
    drop(root);
    if hears || now.hears_rows {
        if fresh.is_none() {
            // Before the components read the data they render: the mark of a page that subscribes only now (#139).
            fresh = Some(app.hub.mark());
            page.data = P::load(
                &page.state,
                &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
            )
            .await?;
        }
        crate::configure::forget();
        now = crate::hooks::present(P::build(page).as_ref(), page, true)?;
    }
    let page = &*page;
    let root = P::build(page);
    let changed = crate::hooks::Changed::between(before, &now.paths);
    let rows = now.rows;
    let mut rows_changed = crate::hooks::RowsChanged::between(&seen.rows, &rows);
    let mut calls = Vec::new();
    rows_changed.remove(root.as_ref(), page, exchange.ajax, &mut calls)?;
    if changed.removes() || rows_changed.removes() {
        let state = opened_again::<P>(app, route, exchange, stored).await?;
        let old = load::<P>(
            state,
            &PageContext::new(exchange, &app.routes, P::template(), stored.key.instance),
        )
        .await?;
        let old_root = P::build(&old);
        changed.remove(old_root.as_ref(), &old, exchange.ajax, &mut calls)?;
        rows_changed.remove(old_root.as_ref(), &old, exchange.ajax, &mut calls)?;
    }
    changed.add(root.as_ref(), page, &mut seen.paths, exchange.ajax, &mut calls)?;
    rows_changed.add(root.as_ref(), page, &mut seen.paths, exchange.ajax, &mut calls)?;
    changed.leave(&mut seen.paths);
    rows_changed.leave(&mut seen.paths);
    seen.rows = rows;
    seen.heard = crate::hooks::kept_heard(now.paths.iter().map(String::as_str));
    crate::configure::forget();
    Ok((calls, fresh))
}

/// A version of the page's state, as its store keeps it, in the format the application writes (#233): see
/// [`PAGE_STATE_FORMAT`].
///
/// A form keeps its refused input within the room the state leaves (#379); should what it keeps still not fit, as when
/// a form's error handler added long messages, the input is dropped, in `feedback` too, so the fields show empty, and
/// the page answers with its messages. Only a state that passes the limit by itself is an error.
pub(super) fn seal<P: DataPage>(
    app: &Inner,
    route: &Route,
    state: &P::State,
    seen: &Kept,
    feedback: &mut Feedback,
    outcome: Option<&Outcome>,
) -> Result<Bytes> {
    let seal = |feedback: &Feedback| {
        seal_state(
            app.page_state_format,
            route.pattern(),
            (state, seen),
            (feedback, outcome),
            app.state_limit,
        )
    };
    let sealed = match seal(feedback) {
        Err(error) if feedback.drop_input() => {
            tracing::debug!(%error, "the input a form refused does not fit in the page's state, so it is dropped");
            seal(feedback)?
        }
        sealed => sealed?,
    };
    // The statistics keep the largest states, by their pages' routes (#184).
    if let Some(stats) = &app.request_stats {
        stats.state(route.shared_pattern(), sealed.len());
    }
    Ok(sealed)
}

/// The bytes the feedback of a version of `limit` bytes at most may take, when the version is the one
/// `stored`, whose feedback is `feedback` and whose outcome is `outcome`, with other feedback and no outcome
/// (#379): format 1 writes the feedback and the outcome last, each as `postcard` encodes it alone.
fn feedback_room(limit: usize, stored: &[u8], feedback: &Feedback, outcome: Option<&Outcome>) -> usize {
    let format = stored.first().copied().unwrap_or(PAGE_STATE_FORMAT);
    let used = stored
        .len()
        .saturating_sub(encoded_len(&feedback.kept_as(format)))
        .saturating_sub(outcome.map_or(0, encoded_len));
    limit.saturating_sub(used)
}

/// The version of the page of route `pattern` whose state is `state`, in `format`, at most `limit` bytes long.
fn seal_state<S: Serialize>(
    format: u8,
    pattern: &str,
    (state, seen): (&S, &Kept),
    (feedback, outcome): (&Feedback, Option<&Outcome>),
    limit: usize,
) -> Result<Bytes> {
    debug_assert!((1..=PAGE_STATE_FORMAT).contains(&format), "format {format}");
    // The format's number, then the route, the state, from format 2 the paths the page held (#766), from format 3 the
    // rows it shows (#782), from format 6 the paths of those that hear their presence (#842), the feedback, whose
    // messages keep their texts from format 4 (#361), those Bails adds itself from format 5 (#1087), and the outcome.
    let (paths, rows, heard) = (&seen.paths, &seen.rows, &seen.heard);
    let feedback = &feedback.kept_as(format);
    match (format, outcome) {
        (1, None) => encode_after(vec![format], &(pattern, state, feedback), limit),
        (1, Some(outcome)) => encode_after(vec![format], &(pattern, state, feedback, outcome), limit),
        (2, None) => encode_after(vec![format], &(pattern, state, paths, feedback), limit),
        (2, Some(outcome)) => encode_after(vec![format], &(pattern, state, paths, feedback, outcome), limit),
        (3..=5, None) => encode_after(vec![format], &(pattern, state, paths, rows, feedback), limit),
        (3..=5, Some(outcome)) => encode_after(vec![format], &(pattern, state, paths, rows, feedback, outcome), limit),
        (_, None) => encode_after(vec![format], &(pattern, state, paths, rows, heard, feedback), limit),
        (_, Some(outcome)) => encode_after(
            vec![format],
            &(pattern, state, paths, rows, heard, feedback, outcome),
            limit,
        ),
    }
}

/// `sealed`, a version [`seal`] made, as the version of an event that failed (#176): the page as it was, which a later
/// event of the same render runs from again.
pub(crate) fn failed(sealed: &[u8]) -> Result<Bytes> {
    let outcome =
        postcard::to_allocvec(&Outcome::Failed).map_err(|error| Error::internal("cannot encode the outcome", error))?;
    Ok(Bytes::from([sealed, &outcome].concat()))
}

/// The state, the feedback and what else the event that made it did, that [`seal`] stored; an error of kind
/// [`Expired`](ErrorKind::Expired) when they belong to another page, no longer fit the page's state, or are of a
/// newer format than this version of Bails reads (#233), which is logged once.
pub(super) fn open<P: DataPage>(app: &Inner, route: &Route, bytes: &[u8]) -> Result<Opened<P::State>> {
    let opened = unseal::<P::State>(route.pattern(), bytes);
    if let Err(Unsealed::Newer(format)) = &opened
        && !app.newer_page_found.swap(true, Ordering::Relaxed)
    {
        tracing::warn!(
            "the store keeps a version of a page's state of format {format}, newer than {PAGE_STATE_FORMAT}, the \
             newest this version of Bails reads: a server of a newer version wrote it, as in a rolling deploy. The \
             page has expired here, and the version is left as it is; see `bails::session`, rolling deploys. Logged \
             once"
        );
    }
    opened.map_err(|unsealed| unsealed.error(route.pattern()))
}

/// As [`open`], the page of the request's `stored` version; that of a page without a session with the state `init` made,
/// what Serde skips in it included (#1864), the first time.
fn opened<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    stored: &StoredState,
) -> Result<Opened<P::State>> {
    let mut opened = open::<P>(app, route, &stored.state)?;
    if let Some(state) = exchange.take_remade() {
        opened.0 = state;
    }
    Ok(opened)
}

/// The state of the request's `stored` version, once [`opened`] gave it to the event; that of a page without a session
/// made by `init` once more, as what Serde skips in it is kept nowhere (#1864).
pub(super) async fn opened_again<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    stored: &StoredState,
) -> Result<P::State> {
    match exchange.remade_params::<P>(route)? {
        Some(params) => {
            let cx = PageContext::new(exchange, &app.routes, P::template(), stored.key.instance);
            P::init(params, &cx).await
        }
        None => Ok(open::<P>(app, route, &stored.state)?.0),
    }
}

/// Why a version of a page's state did not open (#233).
#[derive(Debug)]
enum Unsealed {
    /// It is of a newer format than this version of Bails reads.
    Newer(u8),
    /// It names no format, or is not one of the page's.
    Other,
    /// It no longer fits the page's state.
    Unfit(postcard::Error),
}

impl Unsealed {
    /// The error of kind [`Expired`](ErrorKind::Expired) it is, for the page of route `pattern`.
    fn error(self, pattern: &str) -> Error {
        match self {
            Self::Newer(format) => Error::new(
                ErrorKind::Expired,
                format!("the state is of format {format}, newer than {PAGE_STATE_FORMAT}"),
            ),
            Self::Other => Error::new(ErrorKind::Expired, format!("the state is not one of `{pattern}`")),
            Self::Unfit(error) => {
                Error::new(ErrorKind::Expired, "the stored state no longer fits the page's state").with_source(error)
            }
        }
    }
}

/// The state of type `S`, the feedback and the outcome of the version `bytes` of the page of route `pattern`, of any
/// format this version of Bails knows (#233); a version of a newer format is not read at all.
fn unseal<S: DeserializeOwned>(pattern: &str, bytes: &[u8]) -> Result<Opened<S>, Unsealed> {
    let (format, rest) = match bytes.split_first() {
        None | Some((0, _)) => return Err(Unsealed::Other),
        Some((&format, _)) if format > PAGE_STATE_FORMAT => return Err(Unsealed::Newer(format)),
        Some((&format, rest)) => (format, rest),
    };
    let (page, rest): (&str, &[u8]) = postcard::take_from_bytes(rest).map_err(|_| Unsealed::Other)?;
    if page != pattern {
        return Err(Unsealed::Other);
    }
    let ((state, seen, feedback), outcome): ((S, Kept, Feedback), &[u8]) = match format {
        1 => {
            let ((state, feedback), outcome): ((S, PlainFeedback), &[u8]) =
                postcard::take_from_bytes(rest).map_err(Unsealed::Unfit)?;
            ((state, Kept::default(), feedback.into()), outcome)
        }
        2 => {
            let ((state, paths, feedback), outcome): ((S, Seen, PlainFeedback), &[u8]) =
                postcard::take_from_bytes(rest).map_err(Unsealed::Unfit)?;
            let kept = Kept {
                paths,
                ..Kept::default()
            };
            ((state, kept, feedback.into()), outcome)
        }
        3 => {
            let ((state, paths, rows, feedback), outcome): ((S, Seen, _, PlainFeedback), &[u8]) =
                postcard::take_from_bytes(rest).map_err(Unsealed::Unfit)?;
            ((state, Kept::before_heard(paths, rows), feedback.into()), outcome)
        }
        4 => {
            let ((state, paths, rows, feedback), outcome): ((S, Seen, _, TextFeedback), &[u8]) =
                postcard::take_from_bytes(rest).map_err(Unsealed::Unfit)?;
            ((state, Kept::before_heard(paths, rows), feedback.into()), outcome)
        }
        5 => {
            let ((state, paths, rows, feedback), outcome) = postcard::take_from_bytes(rest).map_err(Unsealed::Unfit)?;
            ((state, Kept::before_heard(paths, rows), feedback), outcome)
        }
        _ => {
            let ((state, paths, rows, heard, feedback), outcome) =
                postcard::take_from_bytes(rest).map_err(Unsealed::Unfit)?;
            ((state, Kept { paths, rows, heard }, feedback), outcome)
        }
    };
    let outcome = match outcome {
        [] => None,
        outcome => Some(postcard::from_bytes(outcome).map_err(Unsealed::Unfit)?),
    };
    Ok((state, seen, feedback, outcome))
}

/// A version's state, the paths its page held (#766), the rows it shows (#782) and the paths of those that hear their
/// presence (#842), its feedback and its outcome.
type Opened<S> = (S, Kept, Feedback, Option<Outcome>);

/// The event URLs of a page: its URL with the component's path and the event, `/counter?e=increment.click`. The
/// state token goes in the request's body (`bails-state`), so it is not repeated in every URL of the page.
///
/// A component's resource URL holds the token of the version being rendered, as a `GET` must bring it:
/// `/customers/42?s=7f3a.4&r=orders.rows` (#27).
///
/// The events of the render bring its state token for events (#176), `<state token>~<render>`: the page's meta, its
/// forms' hidden fields and its links' URLs, which work without the client (#131), hold it.
struct PageUrls<'a> {
    base: &'a str,
    /// The token of the version of the page's state being rendered.
    state: &'a str,
    /// The state token of the render's events: the version's, with the render's id, signed for the session (#176).
    events: String,
    /// The page's session, which its push tokens are signed for (#13).
    session: &'a SessionCell,
    /// The page instance, which its push tokens name (#13).
    instance: InstanceId,
    /// The page's mount and parameters, which its push tokens name too (#297).
    page: PushPage<'a>,
    /// The session's request token, masked with the answer's pad (#210), which the meta element and the forms write for
    /// a post without the client (#131).
    request: String,
    /// The nonce of the keys of the answer's links (#210).
    nonce: [u8; LINK_NONCE_LEN],
    /// The keys of the page's links (#131), with the answer's nonce, made at its first link and dropped with the render
    /// (#168).
    links: OnceLock<AnswerLinkKeys>,
    /// Whether the links leave the state token out, long as it is, for the client to add (#999).
    stateless_links: bool,
    /// Whether a link to a component's resource was written without the state token (#1014).
    stateless_resource: AtomicBool,
    /// Whether the page subscribes to a topic: it made a push token (#139).
    subscribes: AtomicBool,
}

impl<'a> PageUrls<'a> {
    /// The URLs of one answer, with a pad for its request token and a nonce for its links' keys of its own (#210), drawn
    /// from the operating system's generator: an error, which fails the answer, when it gives none, as the answer has no
    /// other way to write them. `stateful_links` has the links hold the state token however long it is.
    fn new(
        base: &'a str,
        state: &'a str,
        session: &'a SessionCell,
        instance: InstanceId,
        page: PushPage<'a>,
        stateful_links: bool,
    ) -> Result<Self> {
        let random = |error| Error::internal("the operating system gave no random bytes for the answer", error);
        let pad: [u8; REQUEST_PAD_LEN] = try_random_bytes().map_err(random)?;
        let nonce = try_random_bytes().map_err(random)?;
        Ok(Self {
            base,
            state,
            events: session.render_keys().event_token(state, new_render()),
            session,
            instance,
            page,
            request: session.request_token(&pad),
            nonce,
            links: OnceLock::new(),
            stateless_links: is_long(state) && !stateful_links,
            stateless_resource: AtomicBool::new(false),
            subscribes: AtomicBool::new(false),
        })
    }

    /// Where a browser without the client goes to get the page with links that hold its state (#999), when what was
    /// rendered has links that do not.
    fn stateful_url(&self) -> Option<String> {
        let written = self.links.get().is_some() || self.stateless_resource.load(Ordering::Relaxed);
        (self.stateless_links && written).then(|| stateful(self.base, self.state))
    }
}

/// Whether the state token `token` is too long to be written once for each link of a page (#999), as one that holds the
/// state itself; a store on the server gives tokens of some 30 characters.
fn is_long(token: &str) -> bool {
    token.len() > 64
}

/// The URL of the version `token` of the page at `base`, whose links are to hold the state token however long (#999).
fn stateful(base: &str, token: &str) -> String {
    with_param(&with_param(base, STATE_PARAM, token), STATEFUL_LINKS_PARAM, "1")
}

/// The URL of the version `token` of the page at `base` that an event's answer gives: for a browser without the client,
/// the one whose links work there (#999).
pub(crate) fn version_url(ajax: bool, base: &str, token: &str) -> String {
    if !ajax && is_long(token) {
        stateful(base, token)
    } else {
        with_param(base, STATE_PARAM, token)
    }
}

impl EventUrls for PageUrls<'_> {
    fn event_url(&self, path: &ComponentPath, event: &str) -> String {
        let path = path.as_ref();
        let mut url = String::with_capacity(self.base.len() + path.len() + event.len() + 4);
        url.push_str(self.base);
        push_param(&mut url, EVENT_PARAM, &[path, ".", event]);
        url
    }

    /// Written once, into a buffer of its size: the separator and the key need no percent-encoding (#168).
    fn link_url(&self, path: &ComponentPath, event: &str) -> String {
        let links = self
            .links
            .get_or_init(|| self.session.link_keys(self.instance).of_answer(&self.nonce));
        let path = path.as_ref();
        let mut url = String::with_capacity(self.base.len() + self.events.len() + path.len() + event.len() + 32);
        url.push_str(self.base);
        if !self.stateless_links {
            push_param(&mut url, STATE_PARAM, &[&self.events]);
        }
        push_param(&mut url, EVENT_PARAM, &[path, ".", event]);
        url.push(LINK_KEY_SEPARATOR);
        links.write_key(path, event, &mut url);
        url
    }

    fn request_token(&self) -> Option<&str> {
        Some(&self.request)
    }

    fn file_grant(&self, control: &str, limits: &str) -> Option<String> {
        Some(self.session.file_grant(self.instance, control, limits))
    }

    fn form_grant(&self, form: &str, limits: &str) -> Option<String> {
        Some(self.session.form_grant(self.page.mount, form, limits))
    }

    fn resource_url(&self, path: &ComponentPath, name: &str) -> String {
        let url = with_param(self.base, STATE_PARAM, self.state);
        with_param(&url, RESOURCE_PARAM, &format!("{path}.{name}"))
    }

    fn client_resource_url(&self, path: &ComponentPath, name: &str) -> String {
        if is_long(self.state) {
            with_param(self.base, RESOURCE_PARAM, &format!("{path}.{name}"))
        } else {
            self.resource_url(path, name)
        }
    }

    fn resource_link_url(&self, path: &ComponentPath, name: &str) -> String {
        if !self.stateless_links {
            return self.resource_url(path, name);
        }
        self.stateless_resource.store(true, Ordering::Relaxed);
        with_param(&self.client_resource_url(path, name), STATE_PARAM, "")
    }

    fn state_token(&self) -> Option<&str> {
        Some(self.state)
    }

    fn event_state_token(&self) -> Option<&str> {
        Some(&self.events)
    }

    fn page_url(&self) -> &str {
        self.base
    }

    fn push_token(&self, topic: &Topic) -> Option<String> {
        let Some(params) = &self.page.params else {
            if cfg!(debug_assertions) && !self.page.told.swap(true, Ordering::Relaxed) {
                tracing::error!(
                    route = self.page.route,
                    "the page's parameters take more than {MAX_PUSH_PARAMS} bytes in a push token: it subscribes to \
                     no topic, and gets no pushes"
                );
            }
            return None;
        };
        self.subscribes.store(true, Ordering::Relaxed);
        Some(self.session.push_token(self.instance, self.page.mount, params, topic))
    }
}

/// What the push tokens of a render name of its page besides its instance (#297): its mount, and the parameters
/// [`DataPage::params`] gives for the state rendered, never the request's, with which a connection's checks ask the
/// page's access as an event's do.
struct PushPage<'a> {
    /// The page's route, for the log of parameters too long for a token.
    route: &'a str,
    mount: MountId,
    /// The parameters' part of the tokens; `None` when the parameters are too long for a token.
    params: Option<String>,
    /// Whether the log said so already in this render.
    told: AtomicBool,
}

impl<'a> PushPage<'a> {
    /// What the push tokens of a render of `state`, of page `P` at `route`, name of it.
    fn of<P: DataPage>(routes: &Routes, route: &'a Route, state: &P::State) -> Result<Self> {
        let params = P::params(state)
            .map(|params| Written::of(&params).map(|written| written.encoded()))
            .transpose()
            .map_err(|error| Error::internal(format!("cannot write the parameters of `{}`", route.pattern()), error))?;
        Ok(Self {
            route: route.pattern(),
            mount: route.mount_id(),
            params: match params
                .as_deref()
                .and_then(|params| routes.sealed_push_params(route, params))
            {
                Some(sealed) => security::sealed_push_params(&sealed),
                None => security::push_params(params.as_deref()),
            },
            told: AtomicBool::new(false),
        })
    }
}

/// Renders the page, whose push mark is `mark` (#139), taken before it read its data: its version `at`, which the store
/// keeps in `size` bytes.
#[allow(clippy::too_many_arguments)]
async fn render<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    loaded: Loaded<P::State, P::Data>,
    token: &StateToken,
    (key, size): (&StateKey, usize),
    feedback: &Feedback,
    mark: &Mark,
) -> Result<Response<Body>> {
    let at = (key.instance, key.version);
    let root = begun::<P>(app, route, exchange, at, &loaded).await?;
    let base = base_url::<P>(app, route, exchange, &loaded.state)?;
    let urls = Urls::Kept(Box::new(PageUrls::new(
        &base,
        token.as_str(),
        &exchange.session,
        at.0,
        PushPage::of::<P>(&app.routes, route, &loaded.state)?,
        exchange.stateful_links(),
    )?));
    let response = draw::<P>(
        app,
        route,
        exchange,
        (&loaded, &root),
        (&base, &urls),
        (at, size),
        feedback,
        mark,
    )?;
    keep::<P>(app, key, loaded, root);
    Ok(response)
}

/// The tree of page `P`.
type Tree<P> = Box<dyn Component<Loaded<<P as DataPage>::State, <P as DataPage>::Data>>>;

/// Tells that the page's version `at` starts to render, and builds its tree.
async fn begun<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    at: (InstanceId, u32),
    page: &Loaded<P::State, P::Data>,
) -> Result<Tree<P>> {
    tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
        listener.render_started(info, Rendered::Page);
    });
    let cx = PageContext::new(exchange, &app.routes, P::template(), at.0);
    built::<P>(page, &cx, Focus::Page).await
}

/// Whether page `P` starts no session and saves no version for a visit (#1381).
fn is_stateless<P: DataPage>() -> bool {
    P::stateless() || takes_stateless_events::<P>()
}

/// Whether page `P` takes events without a session (#1611).
fn takes_stateless_events<P: DataPage>() -> bool {
    P::stateless_events() != StatelessEvents::Refused
}

/// Renders a [stateless](DataPage::stateless) page (#1381), whose version `key` is not saved, with `feedback`. One that
/// writes what only a stored page answers fails in development; in production it is logged, and saved and rendered as any
/// other.
pub(super) async fn unsaved<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    page: Loaded<P::State, P::Data>,
    (key, seen): (&StateKey, &Kept),
    mut feedback: Feedback,
    mark: &Mark,
) -> Result<Response<Body>> {
    let at = (key.instance, key.version);
    let root = begun::<P>(app, route, exchange, at, &page).await?;
    let base = base_url::<P>(app, route, exchange, &page.state)?;
    let urls = Urls::Stateless(Box::new(StatelessUrls::of::<P>(
        app,
        route,
        exchange,
        &base,
        at.0,
        &page.state,
    )?));
    let drawn = draw::<P>(
        app,
        route,
        exchange,
        (&page, &root),
        (&base, &urls),
        (at, 0),
        &feedback,
        mark,
    );
    let Some(broken) = urls.broken::<P>() else {
        return drawn;
    };
    if app.mode == crate::Mode::Development {
        return Err(broken);
    }
    drop(root);
    tracing::error!("{broken}: it is stored as any other");
    exchange.session.lock().set_unstarted(false);
    exchange.session.mark_read();
    let sealed = seal::<P>(app, route, &page.state, seen, &mut feedback, None)?;
    let size = sealed.len();
    let token = app.save(key, sealed).await?;
    tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
        listener.saved(info);
    });
    if exchange.ajax {
        // The page in the browser has no request token, which a stored one needs (#1611).
        return app.redirect(exchange, &version_url(true, &base, token.as_str()));
    }
    render::<P>(app, route, exchange, page, &token, (key, size), &feedback, mark).await
}

/// The URLs a page's render writes.
enum Urls<'a> {
    /// Those of a version the store keeps.
    Kept(Box<PageUrls<'a>>),
    /// Those of a page that takes no events (#1381).
    Stateless(Box<StatelessUrls<'a>>),
}

impl<'a> Urls<'a> {
    fn events(&self) -> &(dyn EventUrls + 'a) {
        match self {
            Self::Kept(urls) => &**urls,
            Self::Stateless(urls) => &**urls,
        }
    }

    fn kept(&self) -> Option<&PageUrls<'a>> {
        match self {
            Self::Kept(urls) => Some(urls),
            Self::Stateless(_) => None,
        }
    }

    /// The state token of the render's events; `None` when it takes none.
    fn event_token(&self) -> Option<&str> {
        match self {
            Self::Kept(urls) => Some(&urls.events),
            Self::Stateless(urls) => urls.written_token(),
        }
    }

    /// The error of a render of the stateless page `P` that asked for what only a stored page answers.
    fn broken<P: 'static>(&self) -> Option<Error> {
        match self {
            Self::Kept(_) => None,
            Self::Stateless(urls) => urls.broken(type_name::<P>()),
        }
    }
}

/// Writes the answer that shows the version `at` of the page, of `size` bytes, from its tree.
#[allow(clippy::too_many_arguments)]
fn draw<P: DataPage>(
    app: &Inner,
    route: &Route,
    exchange: &Exchange,
    (page, root): (&Loaded<P::State, P::Data>, &Tree<P>),
    (base, urls): (&str, &Urls<'_>),
    (at, size): ((InstanceId, u32), usize),
    feedback: &Feedback,
    mark: &Mark,
) -> Result<Response<Body>> {
    let kept = urls.kept();
    let context = PageContext::new(exchange, &app.routes, P::template(), at.0);
    let panels = Panels::of_page(root.as_ref(), page, (context.locale().clone(), context.style()));
    let recording = inspecting(app, exchange);
    let mut cx = RenderContext::new(ComponentPath::root(), app.mode, urls.events())
        .with_recording(recording.as_ref())
        .with_poll(app.poll_interval)
        .with_size_hint(route.size_hint())
        .with_texts(&exchange.texts, exchange.language.clone())
        .with_routes(&app.routes)
        .with_listeners(&app.ajax_listeners)
        .with_component_listeners(&app.component_listeners, app.forward_panics)
        .with_feedback(feedback)
        .with_panels(&panels)
        .with_page(PageContext::new(exchange, &app.routes, P::template(), at.0))
        .with_nonce(exchange.nonce())
        .with_head_places()
        .whole_page();
    cx.render_root(root.as_ref(), page)?;
    if let Some(broken) = urls.broken::<P>() {
        return Err(broken);
    }
    warn_unshown(feedback.messages());
    warn_kept(type_name::<P>(), &exchange.session);
    let asked = cx.take_head();
    // An Ajax event of a page without a session may be answered with the page itself (#1611).
    let by_ajax =
        exchange.ajax && exchange.parts.method == Method::POST && kept.is_none() && urls.events().takes_events();
    let updated = match by_ajax {
        true => app
            .head
            .ajax(asked.items().to_vec(), route, app.mode, &app.head.forms(&context))?,
        false => Vec::new(),
    };
    let head = app.head.page(asked, cx.written(), route, app.mode, exchange.nonce())?;
    let mut html_attributes = cx.take_html_attributes();
    let veil = cx.take_veil().or(app.veil).map(Veil::content);
    // In development, the page subscribes to the application's own topic, to reload when a file changes (#255).
    let live = match kept {
        Some(urls) => app
            .live_reload
            .as_ref()
            .and_then(|live| urls.push_token(&live.topic))
            .map(|token| (token, None)),
        None => app.live_tokens(exchange, mark).map(|(token, mark)| {
            // Its token is of the session's.
            exchange.session.mark_read();
            (token, Some(mark))
        }),
    };
    let mut live_mark = None;
    if let Some((token, mark)) = live {
        html_attributes.append(PUSH_ATTRIBUTE, &token, " ");
        live_mark = mark;
    }
    // The calls kept for the next page the browser shows are this page's to make, once (#63).
    let mut calls = exchange.session.lock().take_calls();
    let append = match by_ajax {
        true => std::mem::take(&mut calls),
        false => Vec::new(),
    };
    // A socket takes events of a session's page alone (#1611).
    let socketed = kept.is_some() || live_mark.is_some() && urls.event_token().is_none();
    let socket = (app.push.sockets && socketed).then(|| exchange.based(SOCKET_PATH));
    let mark = kept.map_or(live_mark, |urls| signed_mark(app, exchange, urls, mark));
    // A page that switched the session guard off neither watches its session nor warns (#793).
    let guard = app.session_end.as_ref().filter(|_| kept.is_some() && !cx.unguarded());
    let expiry = guard.map(|page| page.meta.as_str());
    let warning = guard.and_then(|page| page.warning_meta(&exchange.texts, &exchange.language));
    let tab = kept.and_then(|_| tab_metas::<P>(app, exchange, at.0, base));
    let mut html = with_html_attributes(cx.finish(), &html_attributes);
    tell::<P>(app, route, exchange, at, &page.state, |listener, info| {
        listener.render_finished(info, Rendered::Page);
    });
    if exchange.texts.default_language().is_some() {
        html = with_language(html, &exchange.language);
    }
    if app.noscript_notice {
        html = noscript::with_notice(html, &noscript::notice(&exchange.texts, &exchange.language));
    }
    exchange.session.lock().renders();
    inspect::<P>(exchange, &page.state, recording.as_ref());
    // The development aids (#184), never in production.
    let debug = app.debug.map(|aids| {
        let figures = match aids.bar {
            true => debug::Figure::shown(&app.debug_figures),
            false => Vec::new(),
        };
        let sizes = debug_sizes(exchange, size, at.1);
        let rendered = recording.filter(|_| aids.bar).map(Recording::into_render);
        aids.markup(sizes, &figures, rendered.as_ref(), exchange.nonce(), app.base.as_ref())
    });
    let html = with_meta(
        html,
        urls.event_token(),
        kept.and_then(PageUrls::stateful_url).as_deref(),
        kept.map(|urls| urls.request.as_str()),
        socket.as_deref(),
        mark.as_deref(),
        (expiry, warning.as_deref()),
        &calls,
        (
            tab.as_ref()
                .map(|(page, away, fork)| (page.as_str(), away.as_str(), *fork)),
            app.state_per_tab,
            veil.as_deref(),
            app.replace_updates,
        ),
        (&head, debug.as_deref()),
        exchange.nonce(),
        app.base.as_ref(),
    );
    route.rendered(html.len());
    if by_ajax {
        let answer = AjaxResponse {
            state: urls.events().state_token().map(str::to_owned),
            url: Some(base.to_owned()),
            head: updated,
            page: Some(html),
            append,
            ..AjaxResponse::default()
        };
        return Ok(compressed_json(
            &answer,
            app.compression_of::<P>(),
            &exchange.parts.headers,
        ));
    }
    let mut response = html_response(StatusCode::OK, html);
    let for_error = super::ShownError::of(&exchange.parts).is_some();
    exchange
        .session
        .page_answer()
        .give(&mut response, for_error, urls.event_token().is_none());
    Ok(response)
}

/// The page's push `mark`, signed for its session and instance, when what `urls` rendered subscribes the page to
/// topics: from it, the page's connection catches up (#139).
fn signed_mark(app: &Inner, exchange: &Exchange, urls: &PageUrls<'_>, mark: &Mark) -> Option<String> {
    urls.subscribes.load(Ordering::Relaxed).then(|| {
        let session = SessionKey::new(security::session_key(&app.secret, &exchange.session_id()));
        security::push_mark(&app.secret, &session, urls.instance, &mark.to_string())
    })
}

/// The public id of page `P`'s `instance` and where the client sends it when a second tab shows it (#180), from the
/// page's bookmarkable URL `base`: the application's home page, or `base` itself, as the application or the page chose;
/// none when the page's duplicates stay. With whether the tab gets a copy of the page (#318). The URL is written as
/// every URL of Bails is, as the URL listeners map it (#181); should they fail to write the home page's, the page is
/// not failed for it, and a second tab goes to `base`.
fn tab_metas<P: 'static>(
    app: &Inner,
    exchange: &Exchange,
    instance: InstanceId,
    base: &str,
) -> Option<(String, String, bool)> {
    let tabs = app.duplicate_tabs.of(TypeId::of::<P>());
    let away = match tabs {
        DuplicateTabs::Allow => return None,
        DuplicateTabs::Home => match app.routes.home_url() {
            Ok(home) => home.unwrap_or_else(|| base.to_owned()),
            Err(error) => {
                tracing::warn!(
                    "a second tab of {} goes to the page's own URL, as the home page's could not be written: {error}",
                    type_name::<P>()
                );
                base.to_owned()
            }
        },
        DuplicateTabs::Recreate | DuplicateTabs::Fork => base.to_owned(),
    };
    let session = SessionKey::new(security::session_key(&app.secret, &exchange.session_id()));
    Some((
        security::tab_page_id(&app.secret, &session, instance),
        away,
        tabs == DuplicateTabs::Fork,
    ))
}

/// The recording of a render for the debug bar's panel (#1394); `None` without the bar.
fn recording(app: &Inner) -> Option<Recording> {
    app.debug.is_some_and(|aids| aids.bar).then(Recording::default)
}

/// The recording of a render for the debug bar's panel, or for a test's [`Inspector`] (#1599); `None` without either.
fn inspecting(app: &Inner, exchange: &Exchange) -> Option<Recording> {
    let inspected = exchange.parts.extensions.get::<Inspector>().is_some();
    recording(app).or_else(|| inspected.then(Recording::default))
}

/// Tells the request's [`Inspector`], if any, the page's `state` and what was rendered of it (#1599).
fn inspect<P: DataPage>(exchange: &Exchange, state: &P::State, recording: Option<&Recording>) {
    if let (Some(inspector), Some(recording)) = (exchange.parts.extensions.get::<Inspector>(), recording) {
        inspector.put::<P>(state, recording);
    }
}

/// What the debug bar of an application in development shows of the page (#184): its version `version`, kept in `size`
/// bytes, and the size of the session's data.
fn debug_sizes(exchange: &Exchange, size: usize, version: u32) -> DebugSizes {
    DebugSizes {
        state: size,
        session: exchange.session.lock().data_size(),
        version,
    }
}

/// A page's public id, where a second tab that shows it goes (#180), and whether it gets a copy there (#318).
type TabMetas<'a> = (&'a str, &'a str, bool);

/// Puts the page's state token, with its render's id (#176), where a browser without the client gets the page with links
/// that hold it (#999), the session's request token, the path of its WebSocket when the application takes
/// them (#14), its push mark when it subscribes to topics (#139), the session's idle timeout when the application has a
/// page for the sessions that end on their own (#577), the calls the page makes once loaded (#63), its public
/// id and where a second tab that shows it goes (#180), whether its events bring the tab's id (#576), its veil (#462), whether its updates replace (#852), the
/// JavaScript client's `<script>`, and the `head` items of the application (#182) and of its components (#60) with the
/// markup of its templates' `<bails:head>`s (#36), written, into the page's `<head>`: where its `<bails:head-items/>`
/// is (#1579), or before `</head>`; without one,
/// after the doctype, where the browser puts them into the head it makes. The items moved to the end of the `<body>`
/// go before its last `</body>`, or at the end of the page without one. The client's script is not deferred, so the
/// page's scripts after it find `window.Bails`. The client's script and the head items carry `nonce`, the answer's,
/// under a Content Security Policy (#183); the client reads its own, the page's, for the items Ajax answers bring.
#[allow(clippy::too_many_arguments)]
fn with_meta<'t>(
    html: String,
    state: impl Into<Option<&'t str>>,
    stateful: Option<&str>,
    request_token: impl Into<Option<&'t str>>,
    socket: Option<&str>,
    mark: Option<&str>,
    (expiry, warning): (Option<&str>, Option<&str>),
    calls: &[Call],
    (tab, per_tab, veil, replace): (Option<TabMetas<'_>>, bool, Option<&str>, bool),
    (head, debug): (&WrittenHead, Option<&str>),
    nonce: Option<&str>,
    base: Option<&BasePath>,
) -> String {
    let mut meta = HtmlWriter::new();
    let calls = (!calls.is_empty()).then(|| serde_json::to_string(calls).expect("calls are JSON"));
    let metas = [
        (STATE_FIELD, state.into()),
        (TOKEN_FIELD, request_token.into()),
        (SOCKET_META, socket),
        (BASE_META, base.map(BasePath::as_str)),
        (MARK_META, mark),
        (EXPIRY_META, expiry),
        (WARNING_META, warning),
        (CALLS_META, calls.as_deref()),
        (PAGE_META, tab.map(|(page, ..)| page)),
        (AWAY_META, tab.map(|(_, away, _)| away)),
        (FORK_META, tab.filter(|(.., fork)| *fork).map(|_| "1")),
        (TAB_STATE_META, per_tab.then_some("1")),
        (VEIL_META, veil),
        (REPLACE_META, replace.then_some("1")),
    ];
    for (name, content) in metas {
        let Some(content) = content else {
            continue;
        };
        write_meta(&mut meta, name, content);
    }
    if let Some(url) = stateful {
        meta.markup("<noscript><meta http-equiv=\"refresh\"");
        meta.attribute("content", &format!("0;url={url}"));
        meta.markup("></noscript>");
    }
    write_client(&mut meta, nonce, base);
    if let Some(debug) = debug {
        meta.push_raw(debug);
    }
    let (mut html, place) = head.fill_places(html);
    let mut end = place.unwrap_or_else(|| head_end(&html));
    if !head.import_map.is_empty() {
        // Before the first module, which may be the template's own; else first among the items (#1386).
        match first_module(&html[..end]) {
            Some(at) => {
                html.insert_str(at, &head.import_map);
                end += head.import_map.len();
            }
            None => meta.push_raw(&head.import_map),
        }
    }
    meta.push_raw(&head.head);
    if !head.body.is_empty() {
        let end = rfind_ignoring_case(&html, "</body>").unwrap_or(html.len());
        html.insert_str(end, &head.body);
    }
    html.insert_str(end, meta.as_str());
    html
}

/// The error page `html`, whose `<html>` subscribes with `token`, and which catches up from `mark` (#291); as it is
/// without an `<html>`.
pub(super) fn with_live_reload(
    html: String,
    token: &str,
    mark: &str,
    nonce: Option<&str>,
    base: Option<&BasePath>,
) -> String {
    if html_tag(&html).is_none() {
        return html;
    }
    let mut attributes = HtmlAttributes::default();
    attributes.append(PUSH_ATTRIBUTE, token, " ");
    let html = with_html_attributes(html, &attributes);
    let mut head = HtmlWriter::new();
    for (name, content) in [(BASE_META, base.map(BasePath::as_str)), (MARK_META, Some(mark))] {
        if let Some(content) = content {
            write_meta(&mut head, name, content);
        }
    }
    write_client(&mut head, nonce, base);
    with_head_markup(html, head.as_str())
}

/// Writes `<meta name="<name>" content="<content>">`.
fn write_meta(out: &mut HtmlWriter, name: &str, content: &str) {
    out.markup("<meta");
    out.attribute("name", name);
    out.attribute("content", content);
    out.markup(">");
}

/// Writes the `<script>` of the client.
fn write_client(out: &mut HtmlWriter, nonce: Option<&str>, base: Option<&BasePath>) {
    out.markup("<script");
    out.attribute("src", &base::join(base, client_url()));
    if let Some(nonce) = nonce {
        out.attribute("nonce", nonce);
    }
    out.markup("></script>");
}

/// `html` with `markup` at the end of its head, or after its doctype without one.
fn with_head_markup(mut html: String, markup: &str) -> String {
    html.insert_str(head_end(&html), markup);
    html
}

/// Where the head of `html` ends, or its doctype without one.
pub(crate) fn head_end(html: &str) -> usize {
    find_ignoring_case(html, "</head>").unwrap_or_else(|| {
        let start = html.len() - html.trim_start().len();
        if starts_with_ignoring_case(&html[start..], "<!doctype") {
            html[start..].find('>').map_or(0, |end| start + end + 1)
        } else {
            0
        }
    })
}

/// Where the first module of `head`, a `<script type="module">` or a `<link rel="modulepreload">`, starts (#1386);
/// not one in a comment, in the text of another element, or in a `<noscript>` or a `<template>`.
fn first_module(head: &str) -> Option<usize> {
    let mut at = 0;
    loop {
        at += head[at..].find('<')?;
        let rest = &head[at + 1..];
        if rest.starts_with("!--") {
            at += rest.find("-->")? + 1;
            continue;
        }
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            at += 1;
            continue;
        }
        let length = rest.find(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/'))?;
        let name = &rest[..length];
        let tag = read_attributes(head, at + 1 + length)?;
        let value = |name: &str| {
            let range = tag.attribute(head, name)?.value.clone()?;
            Some(head[range].trim())
        };
        let module = (name.eq_ignore_ascii_case("script")
            && value("type").is_some_and(|kind| kind.eq_ignore_ascii_case("module")))
            || (name.eq_ignore_ascii_case("link")
                && value("rel").is_some_and(|rel| {
                    rel.split_ascii_whitespace()
                        .any(|rel| rel.eq_ignore_ascii_case("modulepreload"))
                }));
        if module {
            return Some(at);
        }
        at = tag.end;
        if ["script", "style", "title", "noscript", "template"]
            .iter()
            .any(|held| name.eq_ignore_ascii_case(held))
        {
            at += find_ignoring_case(&head[at..], &format!("</{name}"))?;
        }
    }
}

/// Gives the page's `<html>` the `lang` of `language`, the one the request is answered in (#252), and `dir="rtl"` too
/// when it is written right to left, unless the start tag has a `lang` of its own: a page that speaks one language
/// only says which. `language` is one of the application's, never what the request asked for, and is written escaped
/// as any attribute. A page without `<html>`, or whose `<html>` comes after other elements, is left as it is.
pub(crate) fn with_language(mut html: String, language: &Language) -> String {
    let Some(tag) = html_tag(&html) else {
        return html;
    };
    if tag.has(&html, "lang") {
        return html;
    }
    let mut attributes = HtmlWriter::new();
    attributes.attribute("lang", &language.to_string());
    if language.is_right_to_left() && !tag.has(&html, "dir") {
        attributes.attribute("dir", "rtl");
    }
    html.insert_str(tag.name_end, attributes.as_str());
    html
}

/// Gives the page's `<html>` the attributes its components gave it while it rendered (#262): a value set takes the
/// place of the template's, words appended go after the template's value, but those it holds already. Each value is
/// written escaped, between double quotes. A page without `<html>`, or whose `<html>` comes after other elements, is
/// left as it is.
pub(crate) fn with_html_attributes(mut html: String, attributes: &HtmlAttributes) -> String {
    if attributes.is_empty() {
        return html;
    }
    let Some(tag) = html_tag(&html) else {
        return html;
    };
    // The template's attributes the components change, from the last, so the places of the others hold; then the
    // new ones, after the element's name.
    let mut changed: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut added = HtmlWriter::new();
    for (name, value) in attributes.iter() {
        let Some(own) = tag.attribute(&html, name) else {
            match value {
                Value::Set(value) | Value::Append(value, _) => added.attribute(name, value),
            }
            continue;
        };
        let mut written = HtmlWriter::new();
        match value {
            Value::Set(value) => written.attribute(name, value),
            Value::Append(value, separator) => {
                // The template's value is written already: only a double quote of one in single quotes, or unquoted,
                // is escaped to go between double quotes; the words appended are escaped as any value.
                let template = own.value.clone().map_or("", |at| &html[at]).replace('"', "&quot;");
                let appended = html_attributes::appended(&template, value, separator);
                written.push_raw(" ");
                written.push_raw(name);
                written.push_raw("=\"");
                written.push_raw(&appended);
                written.push_raw("\"");
            }
        }
        changed.push((own.whole.clone(), written.as_str().to_owned()));
    }
    changed.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
    for (at, written) in changed {
        // The attribute's own text, without the white space before it, which the written one brings.
        html.replace_range(at, written.trim_start());
    }
    html.insert_str(tag.name_end, added.as_str());
    html
}

/// The `<html>` start tag that opens a page: where its name ends, and its attributes.
struct HtmlTag {
    name_end: usize,
    /// Where the tag ends, after its `>`.
    end: usize,
    attributes: Vec<TagAttribute>,
}

/// An attribute of the page's `<html>` start tag, by where it is in the page.
struct TagAttribute {
    /// The attribute, from its name to the end of its value.
    whole: std::ops::Range<usize>,
    name: std::ops::Range<usize>,
    /// Its value, without the quotes around it; `None` for an attribute without one.
    value: Option<std::ops::Range<usize>>,
}

impl HtmlTag {
    /// The first attribute named `name`, in ASCII letters of either case, as a browser takes it.
    fn attribute(&self, html: &str, name: &str) -> Option<&TagAttribute> {
        self.attributes
            .iter()
            .find(|attribute| html[attribute.name.clone()].eq_ignore_ascii_case(name))
    }

    /// Whether the tag has an attribute named `name`.
    fn has(&self, html: &str, name: &str) -> bool {
        self.attribute(html, name).is_some()
    }
}

/// The `<html>` start tag of `html`, when nothing but white space, the doctype and comments comes before it (#252); its
/// attributes read as a browser reads them, so a `>` in a quoted value does not end it.
fn html_tag(html: &str) -> Option<HtmlTag> {
    let blank = |c: char| c.is_ascii_whitespace();
    let mut at = 0;
    loop {
        let rest = html[at..].trim_start_matches(|c: char| blank(c) || c == '\u{feff}');
        at = html.len() - rest.len();
        if rest.starts_with("<!--") {
            at += rest.find("-->")? + "-->".len();
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            at += rest.find('>')? + 1;
        } else {
            break;
        }
    }
    if !starts_with_ignoring_case(&html[at..], "<html") {
        return None;
    }
    let name_end = at + "<html".len();
    if !html[name_end..].starts_with(|c: char| blank(c) || c == '>' || c == '/') {
        return None;
    }
    read_attributes(html, name_end)
}

/// The start tag of `html` whose name ends at `name_end`, its attributes read as a browser reads them.
fn read_attributes(html: &str, name_end: usize) -> Option<HtmlTag> {
    let blank = |c: char| c.is_ascii_whitespace();
    // Where `from` goes on past the characters `skip` takes.
    let past = |from: usize, skip: &dyn Fn(char) -> bool| html.len() - html[from..].trim_start_matches(skip).len();
    let mut attributes = Vec::new();
    let mut at = name_end;
    loop {
        at = past(at, &|c| blank(c) || c == '/');
        let first = html[at..].chars().next()?;
        if first == '>' {
            return Some(HtmlTag {
                name_end,
                end: at + 1,
                attributes,
            });
        }
        // A name is at least its first character, `=` too, as a browser reads it.
        let rest = &html[at..];
        let length = rest[first.len_utf8()..]
            .find(|c: char| blank(c) || matches!(c, '=' | '>' | '/'))
            .map_or(rest.len(), |end| end + first.len_utf8());
        let start = at;
        let name = at..at + length;
        at = past(at + length, &blank);
        let mut value = None;
        if html[at..].starts_with('=') {
            let from = past(at + 1, &blank);
            let rest = &html[from..];
            match rest.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let end = from + 1 + rest[1..].find(quote)?;
                    value = Some(from + 1..end);
                    at = end + 1;
                }
                _ => {
                    let end = from + rest.find(|c: char| blank(c) || c == '>').unwrap_or(rest.len());
                    value = Some(from..end);
                    at = end;
                }
            }
        }
        let end = if value.is_some() { at } else { name.end };
        attributes.push(TagAttribute {
            whole: start..end,
            name,
            value,
        });
    }
}

/// Where `html` first holds `tag`, which starts with `<`, in ASCII letters of either case; without lowercasing a copy
/// of the whole page (#141).
fn find_ignoring_case(html: &str, tag: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = html[from..].find('<') {
        let at = from + found;
        if starts_with_ignoring_case(&html[at..], tag) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// Where `html` last holds `tag`, which starts with `<`, in ASCII letters of either case.
fn rfind_ignoring_case(html: &str, tag: &str) -> Option<usize> {
    let mut to = html.len();
    while let Some(at) = html[..to].rfind('<') {
        if starts_with_ignoring_case(&html[at..], tag) {
            return Some(at);
        }
        to = at;
    }
    None
}

/// Whether `html` starts with `prefix`, in ASCII letters of either case.
fn starts_with_ignoring_case(html: &str, prefix: &str) -> bool {
    html.as_bytes()
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
}

#[cfg(test)]
impl PageHandler for () {
    fn page_type(&self) -> (&'static str, TypeId) {
        ("()", TypeId::of::<()>())
    }

    fn connection_access(&self, _: &Route, _: Option<&str>, _: &AccessContext<'_>) -> Access {
        Access::Deny
    }

    fn fresh<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: Vec<(String, String)>,
        _: &'a [(String, String)],
        _: bool,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn restart<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: Vec<(String, String)>,
        _: &'a [(String, String)],
        _: InstanceId,
    ) -> BoxFuture<'a, Result<Restarted>> {
        unreachable!("the tests start no page")
    }

    fn show<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: StoredState,
        _: StateToken,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn fork<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: StoredState,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn event<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: StoredState,
        _: ComponentPath,
        _: Event,
        _: EventRender,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn stateless_event<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: UrlParams<'a>,
        _: (StatelessToken, StateToken),
        _: ComponentPath,
        _: Event,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn remake<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: UrlParams<'a>,
        _: StatelessToken,
    ) -> BoxFuture<'a, Result<Restarted>> {
        unreachable!("a route of the routes' tests")
    }

    fn lazy_ready<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: StoredState,
        _: Vec<ComponentPath>,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn lazy<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: StoredState,
        _: StateToken,
        _: ComponentPath,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }

    fn resource<'a>(
        &'a self,
        _: &'a Inner,
        _: &'a Route,
        _: &'a Exchange,
        _: StoredState,
        _: ComponentPath,
        _: &'a str,
        _: Params,
        _: Arrived,
    ) -> BoxFuture<'a, Result<Response<Body>>> {
        unreachable!("a route of the routes' tests")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;
    use crate::form::{Level, Naming};

    // The formats of the pages' states (#233).

    /// The state of the fixtures' page.
    type Cart = (u32, Vec<String>);

    /// The feedback of the fixtures.
    fn feedback() -> Feedback {
        let mut feedback = Feedback::new();
        let path = ComponentPath::parse("form:name").unwrap();
        feedback.push(Message::new(path.clone(), Level::Error, "Required"));
        feedback.set_input(vec![(path, vec![String::new()])]);
        feedback
    }

    /// The feedback of the fixtures from format 4 on, with a text in a text.
    fn feedback_with_text() -> Feedback {
        let mut feedback = feedback();
        let text = crate::Text::new("heard").with("what", crate::Text::new("a-page").with("count", 2));
        let path = ComponentPath::parse("form:save").unwrap();
        let mut scope = crate::text::Scope::default();
        scope.enter(&crate::Markup::root(&[], "templates/cart.html"));
        scope.push(false);
        scope.push(true);
        feedback.push(Message::new(path.clone(), Level::Success, text).asked_by(&path, &scope));
        feedback
    }

    /// The feedback of the fixtures from format 5 on, with a message of a refused input.
    fn feedback_with_refusal() -> Feedback {
        let mut feedback = feedback_with_text();
        let path = ComponentPath::parse("form:age").unwrap();
        let scope = crate::text::Scope::at(2);
        let label = Naming::Label {
            own: Some(crate::Text::new("age")),
            path: path.clone(),
            scope: scope.clone(),
        };
        let refusal = Message::new(
            path.clone(),
            Level::Error,
            crate::Text::new("too-small").with("min", 18),
        )
        .asked_by(&path, &scope)
        .built_in(vec![
            ("label".into(), label),
            ("unit".into(), Naming::Text("years".into())),
        ]);
        feedback.push(refusal);
        feedback
    }

    #[test]
    fn a_warning_of_bails_is_in_the_language_of_the_render_that_shows_it() {
        let texts = crate::Texts::builder()
            .add("en", "title = Cart")
            .add("es", "title = Carrito\nstill-processing = Aún en curso.")
            .default_language("en")
            .build()
            .unwrap();
        let warning = Message::page_warning(STILL_PROCESSING_KEY);
        let said = |tag: &str| {
            let language = Language::parse(tag).unwrap();
            warning.text_in(&texts, &language, &language).unwrap()
        };

        assert_eq!(said("en"), STILL_PROCESSING);
        assert_eq!(said("es"), "Aún en curso.");
    }

    #[test]
    fn a_message_of_bails_is_kept_as_its_wording_in_the_formats_before_5() {
        let mut built_in = Feedback::new();
        built_in.push(Message::page_warning(RECREATED_KEY));
        let language = Language::default();
        built_in.reword(crate::Texts::none(), &language, &language).unwrap();
        let mut plain = Feedback::new();
        plain.push(Message::new(ComponentPath::root(), Level::Warning, RECREATED));
        for format in 1..=4 {
            let sealed = seal_state(format, "/cart", (&(1u32,), &Kept::default()), (&built_in, None), 1024).unwrap();

            assert_eq!(unseal::<(u32,)>("/cart", &sealed).unwrap().2, plain);
        }
    }

    #[test]
    fn a_text_of_a_message_is_kept_as_its_wording_in_the_formats_before_4() {
        let path = ComponentPath::root();
        let mut texts = Feedback::new();
        texts.push(Message::new(path.clone(), Level::Info, crate::Text::new("thanks")).worded("Thanks!".into()));
        let mut plain = Feedback::new();
        plain.push(Message::new(path, Level::Info, "Thanks!"));
        for format in 1..=3 {
            let seal =
                |feedback| seal_state(format, "/cart", (&(1u32,), &Kept::default()), (feedback, None), 1024).unwrap();
            let sealed = seal(&texts);

            assert_eq!(sealed, seal(&plain));
            assert_eq!(unseal::<(u32,)>("/cart", &sealed).unwrap().2, plain);
            assert!(!changed(&sealed, (&texts, None), &seal(&plain), (&plain, None)));
        }
    }

    #[test]
    fn a_version_of_every_format_reads_and_is_written_again_as_it_was() {
        let cart: Cart = (7, vec!["pears".into(), "figs".into()]);
        let went = Outcome::Went("/orders/7".into());
        let row = crate::hooks::KeptRow::new("42", vec![("name".into(), "Ada".into())]);
        let seen = Kept {
            paths: Seen(vec![3, 1 << 40]),
            rows: crate::hooks::Rows(vec![("people".into(), vec![row])]),
            heard: Some(Seen(vec![2, 1 << 50])),
        };
        for format in 1..=PAGE_STATE_FORMAT {
            let feedback = match format {
                ..4 => feedback(),
                4 => feedback_with_text(),
                _ => feedback_with_refusal(),
            };
            let written = seal_state(format, "/cart/{id}", (&cart, &seen), (&feedback, Some(&went)), 1024).unwrap();
            let kept = crate::fixtures::kept(&format!("page-state-{format}.bin"), &written);

            assert_eq!(kept[0], format);
            let (state, read_seen, read, outcome) = unseal::<Cart>("/cart/{id}", &kept).unwrap();
            // Format 1 keeps no paths (#766), format 2 no rows (#782), those before 6 no paths of those that hear (#842).
            let seen = match format {
                1 => Kept::default(),
                2 => Kept {
                    paths: seen.paths.clone(),
                    ..Kept::default()
                },
                3..=5 => Kept {
                    heard: None,
                    ..seen.clone()
                },
                _ => seen.clone(),
            };
            assert_eq!(
                (state, read_seen, read, outcome),
                (cart.clone(), seen, feedback, Some(Outcome::Went("/orders/7".into())))
            );
            assert_eq!(&written[..], kept, "format {format}: a change to it needs a new format");
        }
    }

    #[test]
    fn what_an_event_left_for_its_answer_is_not_kept_with_the_version() {
        let cart: Cart = (7, Vec::new());
        let mut left = feedback();
        left.leave("note".into(), serde_json::json!({"body": "<b>Saved</b>"}));
        assert!(!left.tells_nothing() && left != feedback());
        assert_eq!(
            left.left_for_answer("note").collect::<Vec<_>>(),
            [&serde_json::json!({"body": "<b>Saved</b>"})]
        );
        assert_eq!(left.left_for_answer("other").count(), 0);

        let written = seal_state(
            PAGE_STATE_FORMAT,
            "/cart/{id}",
            (&cart, &Kept::default()),
            (&left, None),
            1024,
        )
        .unwrap();
        let plain = seal_state(
            PAGE_STATE_FORMAT,
            "/cart/{id}",
            (&cart, &Kept::default()),
            (&feedback(), None),
            1024,
        )
        .unwrap();
        assert_eq!(written, plain);
        let (_, _, read, _) = unseal::<Cart>("/cart/{id}", &written).unwrap();
        assert_eq!(read.left_for_answer("note").count(), 0);
        assert_eq!(read, feedback());
    }

    #[test]
    fn a_version_of_a_newer_format_is_not_read() {
        let sealed = seal_state(
            PAGE_STATE_FORMAT,
            "/cart",
            (&(1u32,), &Kept::default()),
            (&Feedback::new(), None),
            64,
        )
        .unwrap();
        let mut newer = sealed.to_vec();
        newer[0] = PAGE_STATE_FORMAT + 1;

        assert!(unseal::<(u32,)>("/cart", &sealed).is_ok());
        assert!(matches!(
            unseal::<(u32,)>("/cart", &newer),
            Err(Unsealed::Newer(format)) if format == PAGE_STATE_FORMAT + 1
        ));
        for other in [&[][..], &[0], &[PAGE_STATE_FORMAT]] {
            assert!(
                matches!(unseal::<(u32,)>("/cart", other), Err(Unsealed::Other)),
                "{other:?}"
            );
        }
        assert!(matches!(unseal::<(u32,)>("/other", &sealed), Err(Unsealed::Other)));
        let error = Unsealed::Newer(9).error("/cart");
        assert_eq!(error.kind(), ErrorKind::Expired);
    }

    #[test]
    fn a_failed_version_and_whether_the_state_changed_read_past_the_format() {
        let feedback = Feedback::new();
        let sealed = seal_state(
            PAGE_STATE_FORMAT,
            "/cart",
            (&(1u32,), &Kept::default()),
            (&feedback, None),
            64,
        )
        .unwrap();
        let other = seal_state(
            PAGE_STATE_FORMAT,
            "/cart",
            (&(2u32,), &Kept::default()),
            (&feedback, None),
            64,
        )
        .unwrap();

        let failed = failed(&sealed).unwrap();
        let (state, _, _, outcome) = unseal::<(u32,)>("/cart", &failed).unwrap();
        assert_eq!((state, outcome), ((1,), Some(Outcome::Failed)));
        assert!(!changed(
            &sealed,
            (&feedback, None),
            &failed,
            (&feedback, Some(&Outcome::Failed))
        ));
        assert!(changed(&sealed, (&feedback, None), &other, (&feedback, None)));
    }

    /// What a page of no decorator writes of `head`.
    fn written(head: crate::Head<'_>) -> WrittenHead {
        let route = super::super::routes::Route::for_test::<()>("/");
        crate::head::PageHead::default()
            .page(head, "", &route, crate::Mode::Production, None)
            .unwrap()
    }

    /// The client's `<script>`, as the pages get it.
    fn script() -> String {
        format!("<script src=\"{}\"></script>", client_url())
    }

    #[test]
    fn the_import_map_goes_before_the_first_module() {
        let first = |head: &str| first_module(head);
        assert_eq!(first("<meta charset=utf-8><script src=/a.js></script>"), None);
        assert_eq!(
            first("<!-- <script type=module> --><title><script type=module></title>"),
            None
        );
        assert_eq!(
            first("<script>'<script type=module>'</script><noscript><script type=module></noscript>"),
            None
        );
        assert_eq!(first("<meta content='<script type=module>'> < 3"), None);
        assert_eq!(
            first("<title>x</title><SCRIPT src=/a.js TYPE=Module></script>"),
            Some(16)
        );
        assert_eq!(
            first("<link rel=icon href=/i><link rel='x modulepreload' href=/a>"),
            Some(23)
        );

        let mut head = crate::Head::new();
        head.script("/a.js");
        head.add(crate::HeadItem::import_map(
            &crate::head::ImportMap::new().import("a", "/a.js"),
        ));
        let head = written(head);
        let map =
            "<script type=\"importmap\" data-bails-head=\"type importmap\">{\"imports\":{\"a\":\"/a.js\"}}</script>";
        assert_eq!(head.import_map, map);
        let page = |html: &str| {
            with_meta(
                html.to_owned(),
                None,
                None,
                None,
                None,
                None,
                (None, None),
                &[],
                (None, false, None, false),
                (&head, None),
                None,
                None,
            )
        };
        let own = "<script type=\"module\" src=\"/own.js\"></script>";
        assert!(page(&format!("<html><head>{own}</head></html>")).starts_with(&format!("<html><head>{map}{own}")));
        assert!(page("<html><head></head></html>").contains(&format!("{}{map}<script type=\"module\"", script())));
        assert!(page(&format!("<!doctype html><p>x</p>{own}")).contains(&format!("{}{map}<script", script())));
    }

    #[test]
    fn the_tokens_and_the_client_go_into_the_head() {
        let page = "<!DOCTYPE html><html><HEAD><title>x</title></HEAD><body></body></html>";

        let html = with_meta(
            page.to_owned(),
            "1.2",
            None,
            "t&k",
            None,
            None,
            (None, None),
            &[],
            (None, false, None, false),
            (&WrittenHead::default(), None),
            None,
            None,
        );

        assert_eq!(
            html,
            format!(
                "<!DOCTYPE html><html><HEAD><title>x</title><meta name=\"bails-state\" content=\"1.2\">\
                 <meta name=\"bails-token\" content=\"t&amp;k\">{}</HEAD><body></body></html>",
                script()
            )
        );
    }

    #[test]
    fn the_path_of_the_socket_and_the_push_mark_follow_the_tokens() {
        let html = with_meta(
            "<html><head></head></html>".to_owned(),
            "1",
            None,
            "t",
            Some(SOCKET_PATH),
            Some("1f.2a.~mac"),
            (None, None),
            &[],
            (None, false, None, false),
            (&WrittenHead::default(), None),
            None,
            None,
        );

        assert_eq!(
            html,
            format!(
                "<html><head><meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">\
                 <meta name=\"bails-socket\" content=\"/_bails/socket\">\
                 <meta name=\"bails-push-mark\" content=\"1f.2a.~mac\">{}</head></html>",
                script()
            )
        );
    }

    #[test]
    fn the_calls_a_page_makes_once_loaded_go_after_the_tokens_as_json() {
        let calls = [
            Call {
                name: "notify".into(),
                args: vec![serde_json::json!({ "text": "<Saved & done>" })],
            },
            Call {
                name: "scrollToTop".into(),
                args: Vec::new(),
            },
        ];

        let html = with_meta(
            "<html><head></head></html>".to_owned(),
            "1",
            None,
            "t",
            None,
            None,
            (None, None),
            &calls,
            (None, false, None, false),
            (&WrittenHead::default(), None),
            None,
            None,
        );

        assert_eq!(
            html,
            format!(
                "<html><head><meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">\
                 <meta name=\"bails-calls\" content=\"[{{&quot;name&quot;:&quot;notify&quot;,&quot;args&quot;:\
                 [{{&quot;text&quot;:&quot;&lt;Saved &amp; done&gt;&quot;}}]}},{{&quot;name&quot;:&quot;scrollToTop&quot;}}]\">\
                 {}</head></html>",
                script()
            )
        );
    }

    #[test]
    fn the_head_items_follow_the_client() {
        let mut head = crate::Head::new();
        head.style("/a.css").script("/a.js");
        let head = written(head);

        let html = with_meta(
            "<html><head></head></html>".to_owned(),
            "1",
            None,
            "t",
            None,
            None,
            (None, None),
            &[],
            (None, false, None, false),
            (&head, None),
            None,
            None,
        );

        assert_eq!(
            html,
            format!(
                "<html><head><meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">{}\
                 <link rel=\"stylesheet\" href=\"/a.css\" data-bails-head=\"/a.css\">\
                 <script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\"></script></head></html>",
                script()
            )
        );
    }

    #[test]
    fn the_items_at_the_body_end_go_before_its_last_end_tag() {
        let mut head = crate::Head::new();
        head.add(crate::HeadItem::script("/a.js").at_body_end());
        head.style("/a.css");
        let head = written(head);
        let item = "<script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\"></script>";
        let style = "<link rel=\"stylesheet\" href=\"/a.css\" data-bails-head=\"/a.css\">";
        let meta = "<meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">";

        assert_eq!(
            with_meta(
                "<html><head></head><BODY><p>&lt;/body&gt;</p></body></BODY></html>".to_owned(),
                "1",
                None,
                "t",
                None,
                None,
                (None, None),
                &[],
                (None, false, None, false),
                (&head, None),
                None,
                None,
            ),
            format!(
                "<html><head>{meta}{}{style}</head><BODY><p>&lt;/body&gt;</p></body>{item}</BODY></html>",
                script()
            )
        );
        assert_eq!(
            with_meta(
                "<p>x</p>".to_owned(),
                "1",
                None,
                "t",
                None,
                None,
                (None, None),
                &[],
                (None, false, None, false),
                (&head, None),
                None,
                None,
            ),
            format!("{meta}{}{style}<p>x</p>{item}", script()),
            "without a </body>, at the end"
        );
    }

    #[test]
    fn the_head_is_found_where_it_was_found_by_lowercasing_the_page() {
        // Where `with_meta` put the head's items before #141: in a lowercased copy of the whole page.
        fn lowercased(html: &str) -> usize {
            let lower = html.to_ascii_lowercase();
            lower.find("</head>").unwrap_or_else(|| {
                let start = lower.len() - lower.trim_start().len();
                if lower[start..].starts_with("<!doctype") {
                    lower[start..].find('>').map_or(0, |end| start + end + 1)
                } else {
                    0
                }
            })
        }
        let pages = [
            "<html><head></head></html>",
            "<html><HEAD></HEAD></html>",
            "<html><Head><title>Ñandú</title></hEaD><body></body></html>",
            "<html><head><header></header></head></html>",
            "<html><body><header>x</header></body></html>",
            "<p>中文 < </hea </head</p></HEAD>",
            "\n<!doctype html><p>x</p>",
            "\u{3000}\t<!DocType html><p>x</p>",
            "<!DOCTYPE html",
            "<p>x</p>",
            "<p>x</p><",
            "",
        ];
        for page in pages {
            let mut head = crate::Head::new();
            head.style("/a.css");
            let head = written(head);
            let meta = with_meta(
                String::new(),
                "1",
                None,
                "t",
                None,
                None,
                (None, None),
                &[],
                (None, false, None, false),
                (&head, None),
                None,
                None,
            );
            let at = lowercased(page);

            assert_eq!(
                with_meta(
                    page.to_owned(),
                    "1",
                    None,
                    "t",
                    None,
                    None,
                    (None, None),
                    &[],
                    (None, false, None, false),
                    (&head, None),
                    None,
                    None,
                ),
                format!("{}{meta}{}", &page[..at], &page[at..]),
                "{page:?}"
            );
        }
    }

    #[test]
    fn without_a_head_the_tokens_and_the_client_go_after_the_doctype() {
        assert_eq!(
            with_meta(
                "\n<!doctype html><p>x</p>".to_owned(),
                "1",
                None,
                "t",
                None,
                None,
                (None, None),
                &[],
                (None, false, None, false),
                (&WrittenHead::default(), None),
                None,
                None,
            ),
            format!(
                "\n<!doctype html><meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">{}<p>x</p>",
                script()
            )
        );
        assert_eq!(
            with_meta(
                "<p>x</p>".to_owned(),
                "1",
                None,
                "t",
                None,
                None,
                (None, None),
                &[],
                (None, false, None, false),
                (&WrittenHead::default(), None),
                None,
                None,
            ),
            format!(
                "<meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\">{}<p>x</p>",
                script()
            )
        );
        assert_eq!(
            with_meta(
                "<p>x</p>".to_owned(),
                "1",
                None,
                "t",
                None,
                None,
                (None, None),
                &[],
                (None, false, None, true),
                (&WrittenHead::default(), None),
                None,
                None,
            ),
            format!(
                "<meta name=\"bails-state\" content=\"1\"><meta name=\"bails-token\" content=\"t\"><meta \
                 name=\"bails-replace\" content=\"1\">{}<p>x</p>",
                script()
            )
        );
    }

    #[test]
    fn the_html_tag_gets_the_language_unless_it_has_its_own() {
        let es = Language::parse("es").unwrap();
        let lang = |page: &str, language: &Language| with_language(page.to_owned(), language);
        assert_eq!(
            lang("<!DOCTYPE html>\n<html>\n<head></head></html>", &es),
            "<!DOCTYPE html>\n<html lang=\"es\">\n<head></head></html>"
        );
        assert_eq!(
            lang(
                "\u{feff}  <!-- a <html> --><!doctype html><HTML class=\"x\"><body></body></HTML>",
                &es
            ),
            "\u{feff}  <!-- a <html> --><!doctype html><HTML lang=\"es\" class=\"x\"><body></body></HTML>"
        );
        assert_eq!(lang("<html/>", &es), "<html lang=\"es\"/>");
        assert_eq!(
            lang("<html lang=\"en\"><body></body></html>", &es),
            "<html lang=\"en\"><body></body></html>"
        );
        assert_eq!(
            lang("<html data-x=\"a>b\" LANG=en>", &es),
            "<html data-x=\"a>b\" LANG=en>",
            "a > in a quoted value does not end the tag"
        );
        assert_eq!(
            lang("<html data-lang='lang'>", &es),
            "<html lang=\"es\" data-lang='lang'>"
        );
        assert_eq!(
            lang("<html xml:lang=\"en\">", &es),
            "<html lang=\"es\" xml:lang=\"en\">"
        );
        // Right to left, unless the tag says otherwise.
        let ar = Language::parse("ar-EG").unwrap();
        assert_eq!(lang("<html>", &ar), "<html lang=\"ar-EG\" dir=\"rtl\">");
        assert_eq!(lang("<html dir=\"ltr\">", &ar), "<html lang=\"ar-EG\" dir=\"ltr\">");
        // No `<html>` to write it on, or one that comes too late or never ends.
        for page in [
            "<p>x</p>",
            "<htmlx>",
            "<p></p><html>",
            "<html class=\"x",
            "<html",
            "<!-- <html>",
            "",
        ] {
            assert_eq!(lang(page, &es), page);
        }
    }

    #[test]
    fn the_html_tag_gets_the_attributes_its_components_gave_it() {
        let write = |page: &str, give: &dyn Fn(&mut HtmlAttributes)| {
            let mut attributes = HtmlAttributes::default();
            give(&mut attributes);
            with_html_attributes(page.to_owned(), &attributes)
        };
        // New attributes after the element's name, escaped; the template's are kept.
        assert_eq!(
            write(
                "<!DOCTYPE html>\n<html class=\"page\">\n<head></head></html>",
                &|html| {
                    html.set("data-theme", "a\"<b>&", crate::Mode::Development);
                }
            ),
            "<!DOCTYPE html>\n<html data-theme=\"a&quot;&lt;b&gt;&amp;\" class=\"page\">\n<head></head></html>"
        );
        // Words appended to the template's value, each once; a value set takes the place of the template's.
        assert_eq!(
            write(
                "<html class=\"page dark\" data-x='old' hidden><body></body></html>",
                &|html| {
                    html.append("class", "dark theme", " ");
                    html.set("data-x", "new", crate::Mode::Development);
                    html.append("hidden", "yes", " ");
                }
            ),
            "<html class=\"page dark theme\" data-x=\"new\" hidden=\"yes\"><body></body></html>"
        );
        // An unquoted value, or one in single quotes, appended to; the name matched in either case.
        assert_eq!(
            write("<HTML CLASS=page data-y='say \"hi\"'>", &|html| {
                html.append("class", "x", " ");
                html.append("data-y", "<there>", " ");
            }),
            "<HTML class=\"page x\" data-y=\"say &quot;hi&quot; &lt;there&gt;\">"
        );
        // Words after a `;`, each escaped alone, so the separator cuts no entity, neither the template's nor theirs.
        assert_eq!(
            write("<html data-z=\"a&amp;b; c\">", &|html| {
                html.append("data-z", "c;d\"e&f", "; ");
                html.append("data-w", "g&h; i\"", "; ");
            }),
            "<html data-w=\"g&amp;h; i&quot;\" data-z=\"a&amp;b; c; d&quot;e&amp;f\">"
        );
        // A `>` in a quoted value does not end the tag.
        assert_eq!(
            write("<html data-x=\"a>b\" class=\"c\">", &|html| html
                .append("class", "d", " ")),
            "<html data-x=\"a>b\" class=\"c d\">"
        );
        // Then the language, unless the tag has its own.
        let es = Language::parse("es").unwrap();
        assert_eq!(
            with_language(write("<html>", &|html| html.append("class", "x", " ")), &es),
            "<html lang=\"es\" class=\"x\">"
        );
        // No `<html>` to write them on, or one that comes too late or never ends: the page as it is.
        for page in ["<p>x</p>", "<p></p><html>", "<html class=\"x", "<html", ""] {
            assert_eq!(write(page, &|html| html.append("class", "y", " ")), page);
        }
        // Nothing given, nothing changed.
        assert_eq!(write("<html  class=a >", &|_| {}), "<html  class=a >");
    }

    #[test]
    fn a_language_is_written_right_to_left_by_its_script() {
        for rtl in ["ar", "he", "fa-IR", "ur", "ckb", "az-Arab", "pa-PK"] {
            assert!(Language::parse(rtl).unwrap().is_right_to_left(), "{rtl}");
        }
        for ltr in ["en", "es-PA", "de", "az", "ms", "pa", "uz-Latn", "zh-Hant", "und"] {
            assert!(!Language::parse(ltr).unwrap().is_right_to_left(), "{ltr}");
        }
    }

    #[test]
    fn a_link_and_an_event_url_are_written_as_before_168_in_one_buffer() {
        let secret = [5; 32];
        let session = crate::session::for_tests::<()>().keyed(secret, true);
        let instance = InstanceId::generate();
        let key = SessionKey::new(security::session_key(&secret, session.lock().id()));
        for base in ["/counter", "/customers/7?tab=orders", "/a%20b?q=x%26y"] {
            let page = PushPage {
                route: "/",
                mount: MountId(0),
                params: Some("n".to_owned()),
                told: AtomicBool::new(false),
            };
            let urls = PageUrls::new(base, "7f3a.4", &session, instance, page, false).unwrap();
            let links = security::LinkKeys::new(&secret, &key, instance).of_answer(&urls.nonce);
            for (path, event) in [("increment", "click"), ("rows:1999:cells:4:link", "click"), ("a", "b")] {
                let path: ComponentPath = path.parse().unwrap();
                let target = format!("{path}.{event}");
                let mut key = String::new();
                links.write_key(path.as_ref(), event, &mut key);
                // As #131 wrote them: a URL with the state, then a second one with the event and its key; the state
                // is that of the render's events since #176.
                let link = with_param(
                    &with_param(base, STATE_PARAM, &urls.events),
                    EVENT_PARAM,
                    &format!("{target}{LINK_KEY_SEPARATOR}{key}"),
                );
                assert_eq!(urls.link_url(&path, event), link);
                assert_eq!(urls.event_url(&path, event), with_param(base, EVENT_PARAM, &target));
                assert!(session.link_keys(instance).is_key(&target, &key), "{target}");
            }
            assert!(urls.events.starts_with("7f3a.4~"), "{}", urls.events);
            let (token, _) = session.render_keys().open(&urls.events).unwrap();
            assert_eq!(token, "7f3a.4");
            assert_eq!(urls.state_token(), Some("7f3a.4"));
            assert_eq!(urls.event_state_token(), Some(urls.events.as_str()));
        }
    }

    #[test]
    fn a_links_url_holds_its_events_url_byte_for_byte() {
        let secret = [5; 32];
        let session = crate::session::for_tests::<()>().keyed(secret, true);
        let instance = InstanceId::generate();
        let bases = [
            "/counter",
            "/customers/7?tab=orders&utm_source=mail%20x",
            "/a%20b?q=x%26y%3Dz~w&page=2",
            "/caf%C3%A9?q=%E2%82%AC+%2B&empty=&flag",
        ];
        for base in bases {
            let page = PushPage {
                route: "/",
                mount: MountId(0),
                params: Some("n".to_owned()),
                told: AtomicBool::new(false),
            };
            let urls = PageUrls::new(base, "7f3a.4", &session, instance, page, false).unwrap();
            for (path, event) in [
                ("increment", "click"),
                ("rows:1999:cells:4:link", "click"),
                ("a_b-c", "key-up"),
            ] {
                let path: ComponentPath = path.parse().unwrap();
                let link = urls.link_url(&path, event);
                assert_eq!(
                    crate::ajax::link_event_url(&link),
                    Some(urls.event_url(&path, event)),
                    "{link}"
                );
            }
        }
    }

    #[test]
    fn each_answer_masks_the_request_token_and_keys_its_links_with_random_bytes_of_its_own() {
        use base64::Engine;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;

        let secret = [5; 32];
        let session = crate::session::for_tests::<()>().keyed(secret, true);
        let instance = InstanceId::generate();
        let answer = || {
            let page = PushPage {
                route: "/",
                mount: MountId(0),
                params: Some("n".to_owned()),
                told: AtomicBool::new(false),
            };
            PageUrls::new("/counter", "7f3a.4", &session, instance, page, false).unwrap()
        };
        let (first, second) = (answer(), answer());
        let pad = |urls: &PageUrls<'_>| URL_SAFE_NO_PAD.decode(&urls.request).unwrap()[..16].to_vec();
        assert_ne!(pad(&first), pad(&second), "two answers, two pads: none is used again");
        assert_ne!(first.request, second.request);
        assert_ne!(first.nonce, second.nonce, "two answers, two nonces");
        let path: ComponentPath = "rows:7:more".parse().unwrap();
        let key = |urls: &PageUrls<'_>| {
            let link = urls.link_url(&path, "click");
            link.rsplit_once(LINK_KEY_SEPARATOR).unwrap().1.to_owned()
        };
        assert_ne!(key(&first), key(&second), "two answers, two keys for a link");
        for urls in [&first, &second] {
            let id = session.lock().id().clone();
            assert!(
                security::is_request_token(&secret, &id, &urls.request),
                "each answer's token is good"
            );
            assert_eq!(
                urls.request_token(),
                Some(urls.request.as_str()),
                "the forms write the answer's token"
            );
            assert_eq!(key(urls), key(urls), "one nonce for all of an answer's links");
            assert!(session.link_keys(instance).is_key("rows:7:more.click", &key(urls)));
        }
    }
}
