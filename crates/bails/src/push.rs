//! Server push (#13): the server sends a page what changed without the browser asking, such as a message that came or
//! a payment that arrived, over server-sent events, in the format of the Ajax answers (`docs/ajax-protocol.md`).
//!
//! # Topics, sessions and pages
//!
//! A topic is declared once, as a [`TopicOf`] the type of its data, for what pushes to it and for what subscribes to it.
//! A page subscribes to topics through its components, [`ComponentExt::subscribe_to`](crate::ComponentExt::subscribe_to)
//! and [`ComponentExt::on_topic`](crate::ComponentExt::on_topic), while they are on the page: their elements get the
//! attribute [`PUSH_ATTRIBUTE`], with a token of the topic signed for the page and its session. A page with such elements opens a
//! connection to the server, which the JavaScript client keeps open, opens again after a break and closes when the page
//! goes. What is pushed goes to an [`Audience`]: the pages subscribed to a topic, every page of a session that has a
//! connection open, or one page.
//!
//! # What is pushed
//!
//! A [`Push`] is an Ajax answer, which the page applies as it applies the answers to its requests, in order with them:
//! scripts and style sheets, updates of elements, the focus, calls of the functions the page's scripts registered,
//! a redirect or a reload. It never carries the page's state or URL: a push makes no version of the page's state.
//! Besides, it brings messages for the page's own scripts (`Bails.onMessage`), and topics to fire: the elements
//! subscribed to such a topic with [`on_topic`](crate::ComponentExt::on_topic) send the event [`PUSH_EVENT`] to their
//! components, as Ajax events, whose handlers change the page's state and add the components to render again, as any
//! handler. That is how a page shows what changed from its own state and data: the handler runs in a request of the
//! page's own session, on whichever server, with the page's current state.
//!
//! A push to a topic goes to every page of every session subscribed to it, the same push to all: its updates and its
//! calls are the same markup and the same arguments for each page. What depends on the page or on the user goes by
//! [`fire_of`](Push::fire_of), so each page renders it for itself, or to the user's own topic, such as `user:42`.
//!
//! # Access
//!
//! A push is not a request of the page's, so the page's connection is asked by the [access rule](crate::access)
//! instead (#297): as it opens, as it opens again, and at a check each
//! [heartbeat](crate::AppBuilder::push_heartbeat) interval, whatever was pushed meanwhile. Refused, it ends, and the
//! page reloads, which is asked as any request; so a page stops getting pushes within an interval of the right being
//! taken away, or at once with [`Pusher::end_session`]. A page that reads slowly is checked before it gets more of what
//! waited for it (#1666). A check reads the session as the store keeps it then, but a
//! session kept in the browser's cookie is the one the connection opened with, and the request's extensions too: see
//! [Pushes](crate::access#pushes) for what that means for the rights a rule reads.
//!
//! # Several servers
//!
//! Each server delivers to the connections open to it. The servers behind one load balancer share a [`PushBus`],
//! which brings every push to every server, which hands it to its own connections: [`MemoryPushBus`], the default,
//! suits one server; `bails-redis` has one over Redis' publish and subscribe, `RedisPushBus`. A push has an id, which each server keeps
//! for a while with the push, so a connection that breaks and opens again, to the same server or to another, gets what
//! it missed (`Last-Event-ID`).
//!
//! # Catching up
//!
//! A page that loads again, as the new version of a page after an event, or after a reload, is a new page, whose
//! connection opens once it has loaded (#139). So that it misses nothing pushed meanwhile, the server writes into every
//! page that subscribes to topics its mark, [`MARK_META`], where its pushes stood when the page began to render,
//! before the page read its data, signed for the page and its session. The page's connection brings it, and gets first
//! what was pushed to the page since, or since the last push it got. When the server no longer keeps a push the page
//! wanted, the page reloads. A push the page's data already shows may so come again: what changes the page's state
//! goes by [`fire_of`](Push::fire_of), whose handler renders from the state and the data, and messages are written so that
//! showing one twice does no harm, or carry an id the page's script skips.
//!
//! # Who is connected
//!
//! A [`ConnectionListener`](crate::lifecycle::ConnectionListener) hears a page's connection open and end, and
//! [`Pusher::connection_count`] and [`Pusher::connections`] tell the connections of a topic, a session or a page now
//! (#1596): see [Connections](crate::lifecycle#connections).
//!
//! # Sending
//!
//! A handler pushes with [`EventContext::push`](crate::EventContext::push), once the event is handled; anything else,
//! such as a background task, with the application's [`Pusher`], [`App::pusher`](crate::App::pusher), which every
//! request's extensions hold too.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ajax::{AjaxResponse, Call};
use crate::app::push::Hub;
use crate::lifecycle::PageConnection;
use crate::{BoxFuture, ComponentPath, Error, ErrorKind, Result, SessionKey};

/// The path of the connection a page receives its pushes through: `GET /_bails/push?t=<token>&t=<token>`, as server-sent
/// events.
pub const PUSH_PATH: &str = "/_bails/push";

/// The attribute of an element subscribed to topics: `data-bails-push="<token> <token>"`, a token per topic, signed for
/// the page and its session. A page with such elements opens a connection to [`PUSH_PATH`].
pub const PUSH_ATTRIBUTE: &str = "data-bails-push";

/// The attribute of the page's root element while its connection of pushes is open (#413), by server-sent events or a
/// WebSocket, which the JavaScript client sets: what a page shows only without a connection, such as a note that
/// nothing comes, a style sheet hides with `[data-bails-connected]`. Without JavaScript the page has none.
pub const CONNECTED_ATTRIBUTE: &str = "data-bails-connected";

/// The event an element subscribed to a topic with [`on_topic`](crate::ComponentExt::on_topic) sends to its component
/// when a push fires the topic: `data-bails-on-push="<url>"`, with the fields [`TOPIC_FIELD`] and [`DATA_FIELD`].
pub const PUSH_EVENT: &str = "push";

/// The field of a [`PUSH_EVENT`] that names the topic fired.
pub const TOPIC_FIELD: &str = "topic";

/// The field of a [`PUSH_EVENT`] that holds the data the push gave the topic, as JSON; missing when there is none.
pub const DATA_FIELD: &str = "data";

/// The query parameter of [`PUSH_PATH`] that holds a subscription's token; one per topic. A token of the same page,
/// mount and parameters as the last whole one before it may be cut to `<topic>~<signature>` (#1013).
pub const TOKEN_PARAM: &str = "t";

/// The query parameter of [`PUSH_PATH`] that holds the id of the last push the page got, when it opens its connection
/// again: what the header `Last-Event-ID` says when the browser opens it again by itself.
pub const LAST_PARAM: &str = "last";

/// The query parameter of [`PUSH_PATH`] that holds the page's push mark (#139), the content of its [`MARK_META`]: where
/// the server's pushes stood when the page began to render, so the page's connection gets first what was pushed to it
/// while it loaded.
pub const MARK_PARAM: &str = "mark";

/// The meta element whose content is the page's push mark (#139), written in a page that subscribes to topics.
pub const MARK_META: &str = "bails-push-mark";

/// A topic pages subscribe to, such as `people` or `user:42`: 1 to 200 ASCII letters, digits and `-`, `_`, `.`, `:`,
/// `/` and `@`.
///
/// A topic the code knows is better declared once with the type of its data, as a [`TopicOf`]. This one is for a name
/// known only at run time, which [`parse`](Self::parse) reads, and goes wherever a [`TopicOf`] does:
///
/// ```
/// use bails::push::{Push, Topic};
/// use bails::{ComponentExt, Container};
/// use serde_json::{Value, json};
///
/// # struct Board;
/// # fn of(name: &str) -> bails::Result<()> {
/// let topic = Topic::parse(name)?;
/// let push = Push::new().fire_of(topic.clone(), &json!({ "from": "Ana" }))?;
/// // The type of the handler's data says what the topic brings; `Value` is any JSON.
/// let notes = Container::empty().on_topic(topic, |_: &mut Board, cx, _data: Value| cx.add_self());
/// # let _ = (push, notes);
/// # Ok(())
/// # }
/// # of("notes").unwrap();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Topic(Cow<'static, str>);

impl Topic {
    /// The topic `name`.
    ///
    /// # Panics
    ///
    /// When `name` is no topic's: a mistake of the code. [`parse`](Self::parse) reads one that comes from elsewhere.
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        let name = name.into();
        assert!(is_topic(&name), "`{name}` is no topic's name: {TOPIC_RULE}");
        Self(name)
    }

    /// The topic `name`; an error of kind [`BadRequest`](ErrorKind::BadRequest) when it is no topic's.
    pub fn parse(name: &str) -> Result<Self> {
        if is_topic(name) {
            Ok(Self(Cow::Owned(name.to_owned())))
        } else {
            Err(Error::new(
                ErrorKind::BadRequest,
                format!("`{name}` is no topic's name: {TOPIC_RULE}"),
            ))
        }
    }

    /// The topic's name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

const TOPIC_RULE: &str = "1 to 200 ASCII letters, digits and `-`, `_`, `.`, `:`, `/` and `@`";

const fn is_topic(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 200 {
        return false;
    }
    let mut at = 0;
    while at < bytes.len() {
        if !(bytes[at].is_ascii_alphanumeric() || matches!(bytes[at], b'-' | b'_' | b'.' | b':' | b'/' | b'@')) {
            return false;
        }
        at += 1;
    }
    true
}

/// A topic whose pushes bring a `T` (#1708), declared once, for what pushes to it and for what subscribes to it:
///
/// ```
/// use bails::push::{Audience, Push, TopicOf};
/// use bails::{ComponentExt, Container};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct Stock {
///     left: u32,
/// }
///
/// const STOCK: TopicOf<Stock> = TopicOf::new("stock");
///
/// struct Shop {
///     left: u32,
/// }
///
/// let left = Container::empty().on_topic(STOCK, |shop: &mut Shop, cx, stock| {
///     shop.left = stock.left;
///     cx.add_self();
/// });
///
/// let push = Push::new().fire_of(STOCK, &Stock { left: 3 })?;
/// let audience = Audience::from(STOCK); // Or `STOCK` itself: `pusher.send(STOCK, push)`.
/// # let _ = (left, push, audience);
/// # Ok::<(), bails::Error>(())
/// ```
///
/// A topic that only says that something changed is a `TopicOf<()>`, and one whose data is any JSON a
/// `TopicOf<serde_json::Value>`. A [`Topic`] whose name is known only at run time converts to one of any type.
pub struct TopicOf<T> {
    name: Cow<'static, str>,
    data: PhantomData<fn() -> T>,
}

impl<T> TopicOf<T> {
    /// The topic `name`.
    ///
    /// # Panics
    ///
    /// When `name` is no topic's: a mistake of the code, which a constant's declaration tells as the crate compiles.
    ///
    /// ```compile_fail
    /// const NEWS: bails::push::TopicOf<()> = bails::push::TopicOf::new("the news");
    /// # let _ = NEWS;
    /// ```
    pub const fn new(name: &'static str) -> Self {
        assert!(
            is_topic(name),
            "a topic's name is 1 to 200 ASCII letters, digits and `-`, `_`, `.`, `:`, `/` and `@`"
        );
        Self {
            name: Cow::Borrowed(name),
            data: PhantomData,
        }
    }

    /// The topic of `id` alone, such as a user's: `user:42` for `42` of `user`.
    ///
    /// # Panics
    ///
    /// As [`Topic::new`], when `id` holds characters no topic's name has, or is too long.
    pub fn at(&self, id: impl fmt::Display) -> Self {
        Self {
            name: Topic::new(format!("{}:{id}", self.name)).0,
            data: PhantomData,
        }
    }

    /// The topic's name.
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl<T> Clone for TopicOf<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            data: PhantomData,
        }
    }
}

impl<T> fmt::Debug for TopicOf<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TopicOf").field(&self.name).finish()
    }
}

impl<T> From<TopicOf<T>> for Topic {
    fn from(topic: TopicOf<T>) -> Self {
        Self(topic.name)
    }
}

/// A topic whose name is known only at run time, of the type the code that uses it says.
impl<T> From<Topic> for TopicOf<T> {
    fn from(topic: Topic) -> Self {
        Self {
            name: topic.0,
            data: PhantomData,
        }
    }
}

impl<T> From<TopicOf<T>> for Cow<'static, str> {
    fn from(topic: TopicOf<T>) -> Self {
        topic.name
    }
}

impl<T> From<TopicOf<T>> for Audience {
    fn from(topic: TopicOf<T>) -> Self {
        Self::Topic(topic.into())
    }
}

/// What a push gave `topic`, of a `T`, as the browser sent it back.
pub(crate) fn read<T: DeserializeOwned>(topic: &TopicOf<T>, data: &serde_json::Value) -> Result<T> {
    T::deserialize(data).map_err(|error| {
        Error::new(
            ErrorKind::BadRequest,
            format!("the data of a push to `{}` is not of its topic's type", topic.as_str()),
        )
        .with_source(error)
    })
}

impl fmt::Display for Topic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Topic {
    type Error = Error;

    fn try_from(name: String) -> Result<Self> {
        Self::parse(&name)
    }
}

impl From<Topic> for String {
    fn from(topic: Topic) -> Self {
        topic.0.into_owned()
    }
}

/// What names one page the browser shows, an instance of a page in a session, to the application: a handler's page,
/// [`EventContext::page_key`](crate::EventContext::page_key), which a background task the handler starts pushes to.
/// It names the page without letting anyone act as its session; a login, which renews the session's id, gives the page
/// another.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PageKey(String);

impl PageKey {
    pub(crate) fn new(key: String) -> Self {
        Self(key)
    }

    /// The key as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PageKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The pages a push goes to, those with a connection open.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    /// The pages subscribed to the topic, of every session.
    Topic(Topic),
    /// Every page of the session, whatever it subscribed to: the session's key, [`SessionKey`].
    Session(SessionKey),
    /// The page.
    Page(PageKey),
}

impl Audience {
    /// The pages subscribed to the topic `name`.
    ///
    /// # Panics
    ///
    /// As [`Topic::new`].
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const NOTES: TopicOf<Note> = TopicOf::new(\"notes\")`, and write `Audience::from(NOTES)`, \
                or `NOTES` alone where an audience is taken; for a name known only at run time, `Audience::from(Topic::parse(name)?)`"
    )]
    pub fn topic(name: impl Into<Cow<'static, str>>) -> Self {
        Self::Topic(Topic::new(name))
    }
}

impl From<Topic> for Audience {
    fn from(topic: Topic) -> Self {
        Self::Topic(topic)
    }
}

impl From<SessionKey> for Audience {
    fn from(session: SessionKey) -> Self {
        Self::Session(session)
    }
}

impl From<PageKey> for Audience {
    fn from(page: PageKey) -> Self {
        Self::Page(page)
    }
}

/// What is pushed to a page: an Ajax answer without the page's state and URL, messages for the page's scripts, and
/// topics to fire. Sent as JSON, one object of the protocol (`docs/ajax-protocol.md`, "Push").
///
/// The page applies it in this order, in order with the answers to its requests: `redirect` or `reload`; then the
/// answer's `head`, `updates`, `removals`, `focus` and `append`; then the `messages`, to the `Bails.onMessage` listeners; then the
/// topics of `fire`, whose elements send their events.
///
/// A push to a topic, or to a session, is the same for every page it reaches: what depends on the page or the user goes
/// by [`fire_of`](Self::fire_of), so each page renders it for itself.
///
/// ```
/// # use bails::push::{Push, TopicOf};
/// # use serde_json::json;
/// #[derive(serde::Serialize)]
/// struct Added {
///     name: String,
/// }
///
/// const PEOPLE: TopicOf<Added> = TopicOf::new("people");
///
/// let push = Push::new()
///     .call("notify", vec![json!("Ana added Bob.")])
///     .fire_of(PEOPLE, &Added { name: "Bob".to_owned() })?;
/// # Ok::<(), bails::Error>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Push {
    /// The Ajax answer, applied as an answer to a request is; its [`state`](AjaxResponse::state),
    /// [`url`](AjaxResponse::url), [`mark`](AjaxResponse::mark) and [`download`](AjaxResponse::download) are never
    /// sent.
    #[serde(flatten)]
    pub answer: AjaxResponse,

    /// Messages for the page's scripts, `Bails.onMessage`, in order: any JSON, such as the messages of Advanced
    /// Widgets' data table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<serde_json::Value>,

    /// The topics to fire, in order: the elements subscribed to each with
    /// [`on_topic`](crate::ComponentExt::on_topic) send the event [`PUSH_EVENT`] to their components.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fire: Vec<Fire>,

    /// Whether the connection ends here: the page does not open it again, as when its session ended.
    #[serde(default, skip_serializing_if = "is_false")]
    pub end: bool,

    /// Whether the push tells that the page's session ended (#793): a page that switched the session guard off
    /// ([`RenderContext::session_guard_off`](crate::RenderContext::session_guard_off)) ignores it.
    #[serde(default, rename = "sessionEnd", skip_serializing_if = "is_false")]
    pub session_end: bool,
}

impl Push {
    /// A push of nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// A push of `answer`, without its state, URL, push mark and download: a push makes no version of the page's state,
    /// and orders no download (#179).
    pub fn answer(answer: AjaxResponse) -> Self {
        Self {
            answer: AjaxResponse {
                state: None,
                url: None,
                mark: None,
                download: None,
                ..answer
            },
            ..Self::default()
        }
    }

    /// The same push, which also takes the element of the component at `path`, the one with its
    /// [markup id](ComponentPath::markup_id), out of the pages that have it (#1393). The state of those pages stays as
    /// it is, so what they show has to come from data the row left too.
    pub fn remove(mut self, path: &ComponentPath) -> Self {
        self.answer.removals.push(path.markup_id());
        self
    }

    /// The same push, which also calls the function the page's scripts registered under `name`, with `args`.
    pub fn call(mut self, name: impl Into<String>, args: Vec<serde_json::Value>) -> Self {
        self.answer.append.push(Call {
            name: name.into(),
            args,
        });
        self
    }

    /// The same push, which also calls the function the page's scripts registered under `name`, with `args`, before it
    /// applies its updates (#186), as [`EventContext::prepend_call`](crate::EventContext::prepend_call) does.
    pub fn prepend_call(mut self, name: impl Into<String>, args: Vec<serde_json::Value>) -> Self {
        self.answer.prepend.push(Call {
            name: name.into(),
            args,
        });
        self
    }

    /// The same push, which also brings `message` to the page's scripts, `Bails.onMessage`.
    pub fn message(mut self, message: serde_json::Value) -> Self {
        self.messages.push(message);
        self
    }

    /// The same push, which also fires `topic` with `data`: the elements subscribed to it with
    /// [`on_push`](crate::ComponentExt::on_push) send their events, whose handlers get `data` (`null` for none).
    ///
    /// # Panics
    ///
    /// As [`Topic::new`].
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const NOTES: TopicOf<Note> = TopicOf::new(\"notes\")`, and write `.fire_of(NOTES, &note)?`; \
                for a name known only at run time, `.fire_of(Topic::parse(name)?, &data)?`"
    )]
    pub fn fire(mut self, topic: impl Into<Cow<'static, str>>, data: serde_json::Value) -> Self {
        self.fire.push(Fire {
            topic: Topic::new(topic),
            data,
        });
        self
    }

    /// The same push, which also fires `topic` with `data`: the elements subscribed to it with
    /// [`on_topic`](crate::ComponentExt::on_topic) send their events, whose handlers get `data`. The topic is a
    /// [`TopicOf`] the data's type, or a [`Topic`] whose name is known only at run time.
    ///
    /// # Errors
    ///
    /// When `data` cannot be written as JSON.
    pub fn fire_of<T: Serialize>(mut self, topic: impl Into<TopicOf<T>>, data: &T) -> Result<Self> {
        let topic = topic.into();
        let data = serde_json::to_value(data).map_err(|error| {
            Error::new(
                ErrorKind::Internal,
                format!("the data of a push to `{}` is no JSON", topic.as_str()),
            )
            .with_source(error)
        })?;
        self.fire.push(Fire {
            topic: topic.into(),
            data,
        });
        Ok(self)
    }

    /// A push that reloads the page.
    pub fn reload() -> Self {
        Self::answer(AjaxResponse {
            reload: true,
            ..AjaxResponse::default()
        })
    }

    /// A push that sends the browser to `url`: a page of the application's, or another site's, written whole,
    /// `https://other.example/`, of an origin the application lists with
    /// [`AppBuilder::redirect_origins`](crate::AppBuilder::redirect_origins) (#374), which goes as it was parsed and
    /// without a `Referer`.
    ///
    /// Each server checks the push as the bus brings it, before any page gets it, as it does any push with a
    /// [`redirect`](AjaxResponse::redirect), however it was made: one to another site's URL of an origin the server
    /// does not list, one a browser takes for another host's without naming a scheme, `//other.example/` or
    /// `/\other.example/` (#339), and one of what is not a page, `javascript:` (#372), are dropped whole, and an error
    /// is logged with the push's id and the URL's origin alone. The client goes nowhere for such a URL either, and says
    /// so in the browser's console.
    pub fn redirect(url: impl Into<String>) -> Self {
        Self::answer(AjaxResponse {
            redirect: Some(url.into()),
            ..AjaxResponse::default()
        })
    }

    /// A push that ends the page's connection, which the page does not open again.
    pub(crate) fn end() -> Self {
        Self {
            end: true,
            ..Self::default()
        }
    }

    /// A push that reloads the page and ends its connection (#297): the access rule refused the connection, and the
    /// page's reload is asked as any request.
    pub(crate) fn refused() -> Self {
        Self {
            end: true,
            ..Self::reload()
        }
    }
}

/// A topic a push fires, with its data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fire {
    /// The topic.
    pub topic: Topic,
    /// The data, which the handlers get; `null` for none.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub data: serde_json::Value,
}

/// A push on its way: its id, where it goes and what it is, as the [`PushBus`] carries it between the servers, as JSON
/// or otherwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pushed {
    /// The push's id, which the sender gave it: the page tells it, when its connection opens again, so it gets the
    /// pushes after it.
    pub id: String,
    /// The pages it goes to.
    pub to: Audience,
    /// What it is.
    pub push: Push,
    /// Whether it closes the connections of the pages it goes to, which open them again at once, asked the access rule
    /// anew (#297): what [`Pusher::end_session`] sends, and nothing else may, as [`Pushed::new`] never says it. A bus
    /// carries it as the rest; its push is never sent to a page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) reconnect: bool,
    /// The page of `to` it does not go to (#1879), as the one that sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) but: Option<PageKey>,
    /// Whether it says that the browser left the page it goes to (#1881), for the connection listeners of the server the
    /// page was connected to; it is never sent to a page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) left: bool,
}

impl Pushed {
    /// `push` on its way to `to`, with a new id.
    pub fn new(to: Audience, push: Push) -> Self {
        Self {
            id: crate::state::hex(&crate::state::random_bytes::<8>()),
            to,
            push,
            reconnect: false,
            but: None,
            left: false,
        }
    }

    /// The same push, which does not go to `page`, though it is among those of [`to`](field@Self::to) (#1879).
    pub fn but(self, page: PageKey) -> Self {
        Self {
            but: Some(page),
            ..self
        }
    }

    /// What closes the connections of the pages `to` goes to, which open them again at once (#297).
    pub(crate) fn reconnect(to: Audience) -> Self {
        Self {
            reconnect: true,
            ..Self::new(to, Push::new())
        }
    }

    /// What says that the browser left `page` (#1881).
    pub(crate) fn left(page: PageKey) -> Self {
        Self {
            left: true,
            ..Self::new(page.into(), Push::new())
        }
    }

    /// Whether it closes the connections of the pages it goes to, which open them again at once (#297).
    pub(crate) fn reconnects(&self) -> bool {
        self.reconnect
    }
}

/// What a [`PushBus`] hands the pushes it brings to: the application, which delivers each to the pages it has
/// connections of.
pub type Deliver = Arc<dyn Fn(Arc<Pushed>) + Send + Sync>;

/// Brings every push to every server that shares it, the one that sends it too (#13): in memory for one server
/// ([`MemoryPushBus`]), or over a broadcast channel for several, such as Redis' publish and subscribe (`bails-redis`).
pub trait PushBus: Send + Sync + 'static {
    /// Sends `pushed` to every server on the bus, this one too, each of which hands it to what it
    /// [listens](Self::listen) with. It does not wait: a bus over the network sends it in the background, and logs
    /// what fails. A push is not kept: a server that is not listening misses it.
    fn publish(&self, pushed: Arc<Pushed>);

    /// Hands every push published on the bus from now on, by any server, to `deliver`, in the order the bus brings
    /// them. The application calls it once, when it is built.
    fn listen(&self, deliver: Deliver);
}

/// A bus shared with the code that made it, as two applications of a test, which play two servers.
impl<T: PushBus + ?Sized> PushBus for Arc<T> {
    fn publish(&self, pushed: Arc<Pushed>) {
        (**self).publish(pushed);
    }

    fn listen(&self, deliver: Deliver) {
        (**self).listen(deliver);
    }
}

/// Brings the pushes to the applications in the same process, at once: the default, which suits one server. Two
/// applications that share one, in an `Arc`, play two servers behind a load balancer, as in tests.
#[derive(Default)]
pub struct MemoryPushBus {
    listeners: Mutex<Vec<Deliver>>,
}

impl MemoryPushBus {
    /// A bus nobody listens to yet.
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for MemoryPushBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let listeners = self.listeners.lock().unwrap_or_else(PoisonError::into_inner).len();
        f.debug_struct("MemoryPushBus").field("listeners", &listeners).finish()
    }
}

impl PushBus for MemoryPushBus {
    fn publish(&self, pushed: Arc<Pushed>) {
        let listeners = self.listeners.lock().unwrap_or_else(PoisonError::into_inner).clone();
        for deliver in listeners {
            deliver(Arc::clone(&pushed));
        }
    }

    fn listen(&self, deliver: Deliver) {
        self.listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(deliver);
    }
}

/// Sends pushes to pages, from anywhere: a background task, a resource, a page's `load`. The application gives it,
/// [`App::pusher`](crate::App::pusher), and puts it into every request's extensions. A handler pushes with
/// [`EventContext::push`](crate::EventContext::push) instead, once the event is handled. Clones are cheap and send
/// through the same bus.
#[derive(Clone)]
pub struct Pusher {
    bus: Arc<dyn PushBus>,
    /// This server's connections.
    hub: Weak<Hub>,
}

impl Pusher {
    pub(crate) fn new(bus: Arc<dyn PushBus>, hub: Weak<Hub>) -> Self {
        Self { bus, hub }
    }

    /// Sends `push` to the pages of `to` that have a connection open, on every server: a [`TopicOf`] or a
    /// [`Topic`], a [`SessionKey`] or a [`PageKey`]. It does not wait, and a page that has no connection open misses it.
    pub fn send(&self, to: impl Into<Audience>, push: Push) {
        self.publish(Pushed::new(to.into(), push));
    }

    /// Sends `push` as [`send`](Self::send) does, but not to `page` (#1879): for what the page `page` did itself, which
    /// it shows already. A handler has [`EventContext::push_to_others`](crate::EventContext::push_to_others).
    pub fn send_but(&self, page: &PageKey, to: impl Into<Audience>, push: Push) {
        self.publish(Pushed::new(to.into(), push).but(page.clone()));
    }

    pub(crate) fn publish(&self, pushed: Pushed) {
        self.bus.publish(Arc::new(pushed));
    }

    /// Ends the connections of the pages of `session` on every server, at once (#297): for when the user's rights
    /// changed without a login or a logout, which end them by themselves. Each page opens its connection again at
    /// once, and the [access rule](crate::access) is asked about it as it opens: allowed, it gets first what was
    /// pushed to it meanwhile (#139); refused, it reloads, and its reload is asked as any request. Without it, the rule
    /// is asked again at the connection's next check, within the [heartbeat's](crate::AppBuilder::push_heartbeat)
    /// interval. The connections of other sessions stay as they are.
    ///
    /// The session's key is the one [`PageContext::session_key`](crate::PageContext::session_key) and the
    /// [session listeners](crate::lifecycle#sessions) give.
    ///
    /// Only it closes connections so: a [`Push`] of the application's cannot say it,
    ///
    /// ```compile_fail
    /// use bails::push::Push;
    /// let push = Push {
    ///     reconnect: true,
    ///     ..Push::new()
    /// };
    /// ```
    ///
    /// nor a [`Pushed`] the application makes, whose mark of it is Bails' own:
    ///
    /// ```compile_fail
    /// use bails::push::{Audience, Push, Pushed, TopicOf};
    /// const ORDERS: TopicOf<()> = TopicOf::new("orders");
    /// let pushed = Pushed {
    ///     reconnect: true,
    ///     ..Pushed::new(Audience::from(ORDERS), Push::new())
    /// };
    /// ```
    pub fn end_session(&self, session: &SessionKey) {
        self.publish(Pushed::reconnect(session.clone().into()));
    }

    /// How many connections the pages of `to` have open to this server now (#1596), by server-sent events and
    /// WebSockets alike: those of a topic, of a session, by its [`SessionKey`], or of a page. A page has one, but
    /// for a moment when it connects again before the server finds its last one broken, and none while it
    /// [comes back](crate::lifecycle#connections).
    ///
    /// The connections open to the other servers of a [`PushBus`] are not counted, as a bus carries pushes alone:
    /// see [Several servers](crate::lifecycle#connections-on-several-servers).
    pub fn connection_count(&self, to: impl Into<Audience>) -> usize {
        self.hub.upgrade().map_or(0, |hub| hub.count(&to.into()))
    }

    /// The connections the pages of `to` have open to this server now, the oldest first (#1596), as
    /// [`connection_count`](Self::connection_count) counts them.
    ///
    /// ```
    /// use bails::App;
    /// use bails::push::TopicOf;
    ///
    /// const CHAT: TopicOf<String> = TopicOf::new("chat");
    ///
    /// let app = App::builder().build();
    /// for page in app.pusher().connections(CHAT) {
    ///     println!("{} has {} open", page.session_key(), page.route());
    /// }
    /// ```
    pub fn connections(&self, to: impl Into<Audience>) -> Vec<PageConnection> {
        self.hub
            .upgrade()
            .map_or_else(Vec::new, |hub| hub.connected(&to.into()))
    }
}

impl fmt::Debug for Pusher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pusher").finish_non_exhaustive()
    }
}

/// The runtime's timer, which the connections of the pages need for their heartbeats, so that proxies keep them open
/// and the server finds those that broke, and to check their sessions now and then. The core of Bails runs on any
/// runtime, so the server's adapter gives it, in the requests' extensions: `bails-axum` gives Tokio's. Without one,
/// a connection sends no heartbeats.
///
/// ```
/// # use bails::push::Timer;
/// # use std::time::Duration;
/// // With Tokio, as `bails-axum` does:
/// // let timer = Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
/// let timer = Timer::new(|_duration: Duration| Box::pin(std::future::pending()));
/// # let _ = timer;
/// ```
#[derive(Clone)]
pub struct Timer(Arc<dyn Fn(Duration) -> BoxFuture<'static, ()> + Send + Sync>);

impl Timer {
    /// The timer whose `sleep` gives a future that is ready once the duration has passed.
    pub fn new(sleep: impl Fn(Duration) -> BoxFuture<'static, ()> + Send + Sync + 'static) -> Self {
        Self(Arc::new(sleep))
    }

    /// A future that is ready once `duration` has passed.
    pub fn sleep(&self, duration: Duration) -> BoxFuture<'static, ()> {
        (self.0)(duration)
    }
}

impl fmt::Debug for Timer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Timer").finish_non_exhaustive()
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const PEOPLE: TopicOf<serde_json::Value> = TopicOf::new("people");

    #[test]
    fn a_topic_has_a_name_of_its_own_characters() {
        assert_eq!(
            Topic::new("user:42/orders@shop_1.x-y").as_str(),
            "user:42/orders@shop_1.x-y"
        );
        for bad in ["", "a b", "a~b", "ü", &"x".repeat(201)] {
            assert_eq!(Topic::parse(bad).unwrap_err().kind(), ErrorKind::BadRequest, "{bad}");
        }
        assert!(serde_json::from_str::<Topic>("\"a b\"").is_err());
        assert_eq!(serde_json::to_string(&Topic::new("people")).unwrap(), "\"people\"");
    }

    #[test]
    #[should_panic(expected = "no topic's name")]
    fn a_malformed_topic_is_a_mistake_of_the_code() {
        Topic::new("two words");
    }

    #[test]
    fn a_push_is_an_answer_with_messages_and_topics_to_fire() {
        let push = Push::new()
            .call("notify", vec![json!("Saved.")])
            .prepend_call("remember", vec![])
            .message(json!({ "tableId": "people", "typeId": "reload" }))
            .fire_of(PEOPLE, &json!({ "added": "Bob" }))
            .and_then(|push| push.fire_of(TopicOf::new("count"), &()))
            .unwrap();

        assert_eq!(
            serde_json::to_value(&push).unwrap(),
            json!({
                "v": 1,
                "prepend": [{ "name": "remember" }],
                "append": [{ "name": "notify", "args": ["Saved."] }],
                "messages": [{ "tableId": "people", "typeId": "reload" }],
                "fire": [{ "topic": "people", "data": { "added": "Bob" } }, { "topic": "count" }]
            })
        );
        let read: Push = serde_json::from_value(serde_json::to_value(&push).unwrap()).unwrap();
        assert_eq!(read, push);
    }

    #[test]
    fn a_push_carries_no_state_and_no_url() {
        let push = Push::answer(AjaxResponse {
            state: Some("7f3a.4".into()),
            url: Some("/counter?s=7f3a.4".into()),
            focus: Some("bails-name".into()),
            ..AjaxResponse::default()
        });

        assert_eq!(
            serde_json::to_value(&push).unwrap(),
            json!({ "v": 1, "focus": "bails-name" })
        );
        assert_eq!(
            serde_json::to_value(Push::reload()).unwrap(),
            json!({ "v": 1, "reload": true })
        );
        assert_eq!(
            serde_json::to_value(Push::redirect("/login")).unwrap(),
            json!({ "v": 1, "redirect": "/login" })
        );
        assert_eq!(
            serde_json::to_value(Push::end()).unwrap(),
            json!({ "v": 1, "end": true })
        );
    }

    #[test]
    fn a_push_on_its_way_names_its_audience() {
        let pushed = Pushed::new(Audience::from(PEOPLE), Push::reload());
        let other = Pushed::new(Audience::from(PEOPLE), Push::reload());

        assert_eq!(pushed.id.len(), 16);
        assert_ne!(pushed.id, other.id);
        let json = serde_json::to_value(&pushed).unwrap();
        assert_eq!(json["to"], json!({ "topic": "people" }));
        assert_eq!(serde_json::from_value::<Pushed>(json).unwrap(), pushed);
        assert_eq!(
            serde_json::to_value(Audience::Page(PageKey::new("k".into()))).unwrap(),
            json!({ "page": "k" })
        );
    }

    #[test]
    fn a_memory_bus_brings_every_push_to_every_listener() {
        let bus = MemoryPushBus::new();
        let got = Arc::new(Mutex::new(Vec::new()));
        for name in ["one", "two"] {
            let got = Arc::clone(&got);
            bus.listen(Arc::new(move |pushed: Arc<Pushed>| {
                got.lock().unwrap().push((name, pushed.id.clone()));
            }));
        }

        let pushed = Arc::new(Pushed::new(Audience::from(PEOPLE), Push::new()));
        Pusher::new(Arc::new(bus), Weak::new()).bus.publish(Arc::clone(&pushed));

        assert_eq!(
            *got.lock().unwrap(),
            [("one", pushed.id.clone()), ("two", pushed.id.clone())]
        );
    }
}
