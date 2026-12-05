//! The attributes of an element's Ajax calls (#186), as Wicket's `AjaxRequestAttributes`: how the client sends the
//! events of an element, written into its [`AJAX_ATTRIBUTE`](super::AJAX_ATTRIBUTE) as JSON, data the client reads,
//! never code.
//!
//! A component sets them for some of its element's events with
//! [`ComponentExt::ajax_attributes`](crate::ComponentExt::ajax_attributes), and the application for every event of
//! every page with [`AjaxRequestListener::update_ajax_attributes`](crate::AjaxRequestListener::update_ajax_attributes),
//! after the component's. `docs/ajax-protocol.md` says what the client does with each.

use std::time::Duration;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

/// The attributes of the Ajax calls of an element's event (#186): its [channel](Channel), its [throttle](Throttle),
/// whether the client prevents the browser's default action, how far the event goes, the call's timeout and the
/// children whose events it takes. Each is the client's default while it is not set, and an element whose calls have
/// none set gets no [`AJAX_ATTRIBUTE`](super::AJAX_ATTRIBUTE).
///
/// ```
/// use std::time::Duration;
///
/// use bails::ajax::{AjaxAttributes, Channel};
///
/// // A search box that sends what was typed once the user stopped typing for 300 ms, and drops a search that waits
/// // when a newer one comes.
/// let search = AjaxAttributes::new()
///     .debounce(Duration::from_millis(300))
///     .channel(Channel::drop("search"));
/// ```
///
/// Without the JavaScript client none of them means anything: links and forms work as they always do, and the
/// events the client sends are not sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AjaxAttributes {
    /// The channel the calls go through; none for the page's queue, in order.
    pub channel: Option<Channel>,
    /// How long the client holds an event before it sends it, sending only the last one of a burst; none to send each
    /// at once.
    pub throttle: Option<Throttle>,
    /// Whether the client prevents the browser's default action of the event, besides those it prevents always: a
    /// click on a link or a button, and a submit.
    pub prevent_default: bool,
    /// How far the event goes once the element's call is queued.
    pub propagation: EventPropagation,
    /// How long the client waits for the call's answer before the call is an error, in place of its `timeout` option;
    /// zero for no time limit.
    pub timeout: Option<Duration>,
    /// The CSS selector of the children whose events the element takes, as one behavior for a list's rows: the client
    /// sends the event only from a child that matches it, and the child's id with it
    /// ([`EventContext::child`](crate::EventContext::child)).
    pub child_selector: Option<String>,
}

impl AjaxAttributes {
    /// No attributes: every one is the client's default.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether every attribute is the client's default, so the element needs none written.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The calls go through `channel`.
    pub fn channel(mut self, channel: Channel) -> Self {
        self.channel = Some(channel);
        self
    }

    /// The client holds an event for `delay`, and sends the last one that came meanwhile when it is over: at most one
    /// call each `delay`, as Wicket's throttling without postponing. See [`Throttle`].
    ///
    /// # Panics
    ///
    /// When `delay` is zero: a mistake of the code.
    pub fn throttle(self, delay: Duration) -> Self {
        self.throttle_with(Throttle::new(delay))
    }

    /// The client holds an event until none came for `delay`, then sends the last one: a burst of typing makes one
    /// call, as Wicket's throttling that postpones its timer on each event. See [`Throttle`].
    ///
    /// # Panics
    ///
    /// When `delay` is zero: a mistake of the code.
    pub fn debounce(self, delay: Duration) -> Self {
        self.throttle_with(Throttle::new(delay).postponed())
    }

    /// The client holds the events as `throttle` says.
    pub fn throttle_with(mut self, throttle: Throttle) -> Self {
        self.throttle = Some(throttle);
        self
    }

    /// The client prevents the browser's default action of the event, as a key's in a field, or the context menu's.
    pub fn prevent_default(mut self) -> Self {
        self.prevent_default = true;
        self
    }

    /// The event goes as `propagation` says once the element's call is queued.
    pub fn propagation(mut self, propagation: EventPropagation) -> Self {
        self.propagation = propagation;
        self
    }

    /// The call is an error when no answer came after `timeout`; [`Duration::ZERO`] for no time limit.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// The element takes the events of its children that match `selector`, a CSS selector, as one behavior for every
    /// row of a list: see [`child_selector`](Self::child_selector).
    ///
    /// # Panics
    ///
    /// When `selector` is empty: a mistake of the code.
    pub fn child_selector(mut self, selector: impl Into<String>) -> Self {
        let selector = selector.into();
        assert!(
            !selector.trim().is_empty(),
            "a child selector is a CSS selector, not empty"
        );
        self.child_selector = Some(selector);
        self
    }

    /// `other`'s attributes over these: each that `other` sets wins.
    pub(crate) fn merge(&mut self, other: &AjaxAttributes) {
        if other.channel.is_some() {
            self.channel.clone_from(&other.channel);
        }
        if other.throttle.is_some() {
            self.throttle.clone_from(&other.throttle);
        }
        self.prevent_default |= other.prevent_default;
        if other.propagation != EventPropagation::default() {
            self.propagation = other.propagation;
        }
        if other.timeout.is_some() {
            self.timeout = other.timeout;
        }
        if other.child_selector.is_some() {
            self.child_selector.clone_from(&other.child_selector);
        }
    }
}

impl Serialize for AjaxAttributes {
    /// The short names of the client's `attrs`, after Wicket's: `ch`, `tr`, `pd`, `sp`, `rt` and `sel`; an attribute at
    /// the client's default is left out.
    fn serialize<Z: Serializer>(&self, serializer: Z) -> Result<Z::Ok, Z::Error> {
        let mut map = serializer.serialize_map(None)?;
        if let Some(channel) = &self.channel {
            map.serialize_entry("ch", &channel.to_string())?;
        }
        if let Some(throttle) = &self.throttle {
            map.serialize_entry("tr", throttle)?;
        }
        if self.prevent_default {
            map.serialize_entry("pd", &true)?;
        }
        if let Some(propagation) = self.propagation.name() {
            map.serialize_entry("sp", propagation)?;
        }
        if let Some(timeout) = self.timeout {
            map.serialize_entry("rt", &millis(timeout))?;
        }
        if let Some(selector) = &self.child_selector {
            map.serialize_entry("sel", selector)?;
        }
        map.end()
    }
}

/// The milliseconds of `duration`, at most `u64::MAX`.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// A channel of Ajax calls (#186), as Wicket's: its name, and what an event does while another call of the channel
/// waits or is on its way.
///
/// Every channel goes through the page's one queue: a page sends one call at a time, each with the state token of the
/// answer before it, so the version a call acts on is the one the page shows, and a render's events count once (#176).
/// Wicket sends the calls of different channels at once; Bails does not, and a channel only chooses which events of it
/// the client drops before they go.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Channel {
    name: String,
    kind: ChannelKind,
}

/// What an event does while another call of its [`Channel`] waits or is on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    /// It waits its turn, after the others: every event is sent, in order. The default.
    #[default]
    Queue,
    /// It takes the place of the call of the channel that waits, which is not sent; the call on its way goes on. Only
    /// the newest of a burst is sent, as a search while the user types.
    Drop,
    /// It is not sent while a call of the channel waits or is on its way: the first goes, and those that come before
    /// its answer do not, as clicks on a button that saves.
    Active,
}

impl Channel {
    /// The channel `name`, whose events wait their turn.
    ///
    /// # Panics
    ///
    /// When `name` is empty, longer than 64 bytes, or holds characters other than ASCII letters, digits, `-`, `_`, `.`
    /// and `:`: a mistake of the code.
    pub fn queue(name: impl Into<String>) -> Self {
        Self::new(name, ChannelKind::Queue)
    }

    /// The channel `name`, whose newest event takes the place of the one that waits.
    ///
    /// # Panics
    ///
    /// As [`queue`](Self::queue).
    pub fn drop(name: impl Into<String>) -> Self {
        Self::new(name, ChannelKind::Drop)
    }

    /// The channel `name`, whose events are not sent while one of it waits or is on its way.
    ///
    /// # Panics
    ///
    /// As [`queue`](Self::queue).
    pub fn active(name: impl Into<String>) -> Self {
        Self::new(name, ChannelKind::Active)
    }

    /// The channel `name` of `kind`.
    ///
    /// # Panics
    ///
    /// As [`queue`](Self::queue).
    pub fn new(name: impl Into<String>, kind: ChannelKind) -> Self {
        let name = name.into();
        assert!(
            !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':')),
            "`{name}` is no channel's name: 1 to 64 ASCII letters, digits, `-`, `_`, `.` and `:`"
        );
        Self { name, kind }
    }

    /// The channel's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What its events do while another of its calls waits or is on its way.
    pub fn kind(&self) -> ChannelKind {
        self.kind
    }
}

/// `<name>|<kind>`, as the client reads it: `search|drop`.
impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.kind {
            ChannelKind::Queue => "queue",
            ChannelKind::Drop => "drop",
            ChannelKind::Active => "active",
        };
        write!(f, "{}|{kind}", self.name)
    }
}

/// How the client holds an element's events before it sends them (#186), as Wicket's `ThrottlingSettings`: for
/// `delay`, the newest of those that came meanwhile taking the place of the one held, which is not sent.
///
/// Events held under the same id, by default the element and its event, wait together: an id of one's own throttles
/// the events of several elements as one. An event's fields are read when it happens, so the call sends what the last
/// one read: what was typed last.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Throttle {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(rename = "d", serialize_with = "serialize_millis")]
    delay: Duration,
    #[serde(rename = "p", skip_serializing_if = "std::ops::Not::not")]
    postpone: bool,
}

fn serialize_millis<Z: Serializer>(delay: &Duration, serializer: Z) -> Result<Z::Ok, Z::Error> {
    serializer.serialize_u64(millis(*delay))
}

impl Throttle {
    /// Events held for `delay` from the first, then the newest sent: at most one call each `delay`.
    ///
    /// # Panics
    ///
    /// When `delay` is zero: a mistake of the code.
    pub fn new(delay: Duration) -> Self {
        assert!(!delay.is_zero(), "a throttle holds events for some time, not for none");
        Self {
            id: None,
            delay,
            postpone: false,
        }
    }

    /// Each event starts the delay again, so the newest is sent once none came for `delay`: a debounce, as Wicket's
    /// `postponeTimerOnUpdate`.
    pub fn postponed(mut self) -> Self {
        self.postpone = true;
        self
    }

    /// The events of every element whose throttle has the id `id` are held together.
    ///
    /// # Panics
    ///
    /// When `id` is empty or longer than 64 bytes: a mistake of the code.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        let id = id.into();
        assert!(
            !id.is_empty() && id.len() <= 64,
            "`{id}` is no throttle's id: 1 to 64 bytes"
        );
        self.id = Some(id);
        self
    }

    /// How long an event is held.
    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// Whether each event starts the delay again.
    pub fn is_postponed(&self) -> bool {
        self.postpone
    }

    /// The id the events are held under; `None` for the element and its event.
    pub fn held_as(&self) -> Option<&str> {
        self.id.as_deref()
    }
}

/// How far an event goes once the element's call is queued (#186), as Wicket's `EventPropagation`.
///
/// The client listens on the document, so an event reaches it once it has gone through the elements between its target
/// and the document: the page's own listeners on them heard it already. Of the elements with the event's attribute,
/// it sends the call of the closest one to the target by default; Wicket's default sends those around it too, as
/// [`Bubble`](Self::Bubble) does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EventPropagation {
    /// The call of the closest element alone; the event goes on to the window. Bails' default.
    #[default]
    Closest,
    /// The calls of the elements around it with the event's attribute too, each after the one inside it, as long as
    /// their attributes say [`Bubble`](Self::Bubble) as well: Wicket's default.
    Bubble,
    /// The call of the closest element alone, and the event stops at the document: the window's listeners do not hear
    /// it, as `stopPropagation()`.
    Stop,
    /// As [`Stop`](Self::Stop), and the document's listeners added after the client's do not hear it either, as
    /// `stopImmediatePropagation()`.
    StopImmediate,
}

impl EventPropagation {
    /// Its name in the client's `sp`; `None` for the default.
    fn name(self) -> Option<&'static str> {
        match self {
            Self::Closest => None,
            Self::Bubble => Some("bubble"),
            Self::Stop => Some("stop"),
            Self::StopImmediate => Some("stop-immediate"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(attributes: &AjaxAttributes) -> String {
        serde_json::to_string(attributes).unwrap()
    }

    #[test]
    fn writes_only_what_is_set_with_the_clients_names() {
        assert!(AjaxAttributes::new().is_default());
        assert_eq!(json(&AjaxAttributes::new()), "{}");
        let attributes = AjaxAttributes::new()
            .channel(Channel::drop("search"))
            .debounce(Duration::from_millis(300))
            .prevent_default()
            .propagation(EventPropagation::StopImmediate)
            .timeout(Duration::from_secs(5))
            .child_selector("tr > td");
        assert_eq!(
            json(&attributes),
            r#"{"ch":"search|drop","tr":{"d":300,"p":true},"pd":true,"sp":"stop-immediate","rt":5000,"sel":"tr > td"}"#
        );
        let throttle = AjaxAttributes::new()
            .throttle_with(Throttle::new(Duration::from_millis(250)).id("rows"))
            .channel(Channel::queue("a"))
            .propagation(EventPropagation::Bubble)
            .timeout(Duration::ZERO);
        assert_eq!(
            json(&throttle),
            r#"{"ch":"a|queue","tr":{"id":"rows","d":250},"sp":"bubble","rt":0}"#
        );
        assert_eq!(Channel::active("save").to_string(), "save|active");
    }

    #[test]
    fn a_merge_keeps_what_the_other_does_not_set() {
        let mut attributes = AjaxAttributes::new()
            .channel(Channel::queue("a"))
            .timeout(Duration::from_secs(1))
            .prevent_default();
        attributes.merge(&AjaxAttributes::new().channel(Channel::active("b")));
        assert_eq!(attributes.channel, Some(Channel::active("b")));
        assert_eq!(attributes.timeout, Some(Duration::from_secs(1)));
        assert!(attributes.prevent_default);
    }

    #[test]
    #[should_panic(expected = "no channel's name")]
    fn a_channel_needs_a_name() {
        let _ = Channel::queue("a|b");
    }

    #[test]
    #[should_panic(expected = "not for none")]
    fn a_throttle_needs_a_delay() {
        let _ = AjaxAttributes::new().debounce(Duration::ZERO);
    }

    #[test]
    #[should_panic(expected = "not empty")]
    fn a_child_selector_needs_a_selector() {
        let _ = AjaxAttributes::new().child_selector(" ");
    }
}
