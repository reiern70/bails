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

use crate::handle::{Address, Handle, Named};
use crate::{RenderContext, Result as BailsResult};

/// The attributes of the Ajax calls of an element's event (#186): its [channel](Channel), its [throttle](Throttle),
/// whether the client prevents the browser's default action, how far the event goes, the call's timeout, the children
/// whose events it takes, the parameters it sends besides the event's own, whether it sends the fields of its form or
/// of its element, and the element that shows it is on its way. Each is the client's default while it is not set, and
/// an element whose calls have none set gets no
/// [`AJAX_ATTRIBUTE`](super::AJAX_ATTRIBUTE).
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
    /// The parameters the calls send after the event's own fields, each a name and a value: the handler reads them with
    /// [`EventContext::param`](crate::EventContext::param). See [`param`](Self::param).
    pub params: Vec<(String, String)>,
    /// The names of the functions of the page's script whose parameters the calls send, read when the call is queued.
    /// See [`dynamic_params`](Self::dynamic_params).
    pub dynamic_params: Vec<String>,
    /// Whether the calls send the fields of the form the element is in, or is, as a submit would but without its files.
    /// See [`form_fields`](Self::form_fields).
    pub form_fields: bool,
    /// Whether the calls send the fields inside the element, without a form. See
    /// [`element_fields`](Self::element_fields).
    pub element_fields: bool,
    /// The id of the `<form>` whose fields the calls send, its files too (#1154): they submit it.
    pub(crate) submits: Option<String>,
    /// The id of the element that shows the calls wait or are on their way, in place of the page's veil. See
    /// [`indicator`](Self::indicator).
    pub indicator: Option<String>,
    /// Whether the calls leave the page as it is while they wait or are on their way: neither busy nor veiled. See
    /// [`no_veil`](Self::no_veil).
    pub no_veil: bool,
    /// The ids of the elements the calls veil in place of the page, at most [`VEILS_LIMIT`]. See
    /// [`veil`](Self::veil).
    pub veils: Vec<String>,
    /// The handle of the component whose element is the [`indicator`](Self::indicator), in place of its id, and those
    /// of the components whose elements the calls [`veil`](Self::veil) besides the others (#1377).
    pub(crate) by_handle: (Option<Handle>, Vec<Handle>),
    /// Whether a call aborts the form's upload on its way before it goes. See [`cancels_upload`](Self::cancels_upload).
    pub cancels_upload: bool,
    /// Whether a call goes beside a form's upload on its way, without waiting for it. See
    /// [`beside_upload`](Self::beside_upload).
    pub beside_upload: bool,
    /// Whether only scripts send the event, with `Bails.fire`. See [`fired_by_script`](Self::fired_by_script).
    pub fired_by_script: bool,
}

/// The most elements an element's calls veil by id (#784).
pub const VEILS_LIMIT: usize = 16;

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
    /// row of a list: see [`child_selector`](Self::child_selector). The handler tells the child by its id, with
    /// [`EventContext::child`](crate::EventContext::child): a row that is a component writes it when it asks for it,
    /// with [`ComponentExt::with_markup_id`](crate::ComponentExt::with_markup_id) (#140).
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

    /// The calls' events never wait for the session's [slowdown](crate::slowdown) (#419): they send Bails' own
    /// [`EXEMPT_PARAM`](crate::slowdown::EXEMPT_PARAM), as the components that change the slowdown do.
    pub fn unslowed(mut self) -> Self {
        self.params
            .push((crate::slowdown::EXEMPT_PARAM.to_owned(), "true".to_owned()));
        self
    }

    /// The calls send the parameter `name` with `value` after the event's own fields, as a row's id on a button that
    /// all rows share; several with the same name send each, in order. The handler reads it with
    /// [`EventContext::param`](crate::EventContext::param), as the user's input: it comes back from the browser, which
    /// could send any value.
    ///
    /// Without the JavaScript client, no parameter is sent.
    ///
    /// # Panics
    ///
    /// When `name` is empty, longer than 64 bytes or [Bails' own](super::is_reserved_param), or `value` is longer than
    /// [`PARAM_VALUE_LIMIT`](super::PARAM_VALUE_LIMIT) bytes: a mistake of the code.
    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let (name, value) = (name.into(), value.into());
        check_param_name(&name);
        assert!(
            value.len() <= super::PARAM_VALUE_LIMIT,
            "the value of the parameter `{name}` has {} bytes, more than {}",
            value.len(),
            super::PARAM_VALUE_LIMIT
        );
        self.params.push((name, value));
        self
    }

    /// The calls send the parameters the function `name` of the page's script gives, which it registered with
    /// `Bails.parameters(name, fn)`: the client calls it with the call's `attrs` when the call is queued, after its
    /// throttle, and sends what it returns, an object of names and values, each a string or a list of strings, after
    /// the event's fields and [`params`](Self::param). As the scroll of a list, or what a widget holds that is no field.
    /// The page's script runs it, never code the attribute holds.
    ///
    /// The client leaves out, and logs, a value that is no string or is longer than
    /// [`PARAM_VALUE_LIMIT`](super::PARAM_VALUE_LIMIT) bytes, one under a name of [Bails' own](super::is_reserved_param),
    /// and those after the [`DYNAMIC_PARAMS_LIMIT`](super::DYNAMIC_PARAMS_LIMIT)th of the call. The handler reads them
    /// with [`EventContext::param`](crate::EventContext::param), as the user's input.
    ///
    /// Without the JavaScript client, no parameter is sent.
    ///
    /// # Panics
    ///
    /// When `name` is no function's name: 1 to 64 ASCII letters, digits, `-`, `_` and `.`.
    pub fn dynamic_params(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        assert!(
            !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')),
            "`{name}` is no function's name: 1 to 64 ASCII letters, digits, `-`, `_` and `.`"
        );
        if !self.dynamic_params.contains(&name) {
            self.dynamic_params.push(name);
        }
        self
    }

    /// The calls send the fields of the form the element is in, or is, with the event's own, as a submit of the form
    /// would but without its files, which a submit alone sends: as Wicket's form serialization. The handler reads them
    /// from the event's form body ([`Event::form`](crate::Event::form)), under the fields' names. A
    /// [validating](crate::Form::validating) form's calls send them so, to check every field as the user types.
    pub fn form_fields(mut self) -> Self {
        self.form_fields = true;
        self
    }

    /// The calls send the fields inside the element, or its own when it is a control, as a form around them would but
    /// without its files (#1595): a filter bar or a row of inputs needs no `<form>`. As a form's, a disabled control, a
    /// box that is not checked and a button send nothing, and a password goes as any other field. The handler reads
    /// them as those of [`form_fields`](Self::form_fields), or from
    /// [`EventContext::params`](crate::EventContext::params), under the controls' names, and they
    /// count against the same limit of the request's body.
    ///
    /// Where a form's fields go, in a submit or with `form_fields` inside a form, they go in place of these.
    ///
    /// ```
    /// use bails::ajax::AjaxAttributes;
    ///
    /// // On the element around the controls of a filter, with the handler of its `change`.
    /// let filter = AjaxAttributes::new().element_fields();
    /// ```
    pub fn element_fields(mut self) -> Self {
        self.element_fields = true;
        self
    }

    /// The element of the id `id`, rendered with `hidden`, shows the calls wait or are on their way, in place of the
    /// page's veil: the client takes its `hidden` away from the moment a call is queued until it is done, and puts it
    /// back, and marks the call's element `aria-busy="true"` meanwhile. As a spinner next to a button that saves, while
    /// the rest of the page stays usable. An element the calls' answers render again keeps its `hidden`: put the
    /// indicator outside what they update.
    ///
    /// Without the JavaScript client, the browser loads a page, and shows it is busy as it does.
    ///
    /// A [`Handle`] in place of the id, `.indicator(&saving)`, names the component whose element it is (#1377), found
    /// as the element of the calls renders: of several that carry it, the nearest. None, or several as near, is an
    /// error of kind [`Internal`](crate::ErrorKind::Internal).
    ///
    /// # Panics
    ///
    /// When `id` is empty or holds white space: a mistake of the code.
    pub fn indicator(mut self, id: impl Named) -> Self {
        match id.address() {
            Address::Path(id) => {
                assert!(
                    !id.is_empty() && !id.contains(char::is_whitespace),
                    "`{id}` is no element's id: not empty, without white space"
                );
                (self.indicator, self.by_handle.0) = (Some(id), None);
            }
            Address::Handle(handle) => (self.indicator, self.by_handle.0) = (None, Some(handle)),
        }
        self
    }

    /// The calls leave the page as it is while they wait or are on their way (#487): the client neither marks it busy
    /// nor shows the page's veil, or a region's, as the user goes on, as for a panel that tells the server it was
    /// expanded. As Wicket's `PageVeilBehavior.noVeil`.
    pub fn no_veil(mut self) -> Self {
        self.no_veil = true;
        self
    }

    /// A call aborts the Ajax submit whose files are on their way (#804), then goes first: the submit's `failure`,
    /// `complete` and `done` run with status 0, its progress bars hide, and no answer of it is applied. Without an
    /// upload on its way, the call goes as any other. For a form's cancel button, which the progress bars leave
    /// uncovered.
    pub fn cancels_upload(mut self) -> Self {
        self.cancels_upload = true;
        self
    }

    /// While an Ajax submit's files are on their way, a call goes at once beside it (#804), out of the page's queue and
    /// without a veil, and its answer is applied when it comes; without one it waits its turn as any other. When its
    /// answer takes away the form of the upload, or its element, the upload is aborted, as with
    /// [`cancels_upload`](Self::cancels_upload). The upload's answer, when it comes, is made from the page's state the
    /// submit went with, and its state follows.
    ///
    /// Such a call spends no render and makes no version of the page (#811): its handler must leave the page's state,
    /// its messages and its session as they were, changing only what lies outside, such as the application's data, and
    /// adding the components that show it. One that changes them is an error in
    /// [`Mode::Development`](crate::Mode::Development); in production the change is not kept.
    pub fn beside_upload(mut self) -> Self {
        self.beside_upload = true;
        self
    }

    /// The client does not listen for the browser's event of the name (#1605): a script of the page sends it, with
    /// `Bails.fire`, as one that adds fields to a `toggle` or leaves some out, so it is not sent twice. It means nothing
    /// for the events the client [always](crate::ComponentExt::on) hears.
    pub fn fired_by_script(mut self) -> Self {
        self.fired_by_script = true;
        self
    }

    /// The calls veil the element of `id` while they wait or are on their way (#784), in place of the page's veil, as
    /// Advanced Widgets' `LocalVeilBehavior`: a veil over that element alone, with a spinner, after the page's delay.
    /// Each call adds one; the client veils those the page has, and shows the page's veil for none. A component's
    /// element gets the id with [`ComponentExt::with_markup_id`](crate::ComponentExt::with_markup_id).
    ///
    /// ```
    /// use bails::ajax::AjaxAttributes;
    ///
    /// // A filter's calls veil the rows they fill and the button that deletes the selected ones.
    /// let filter = AjaxAttributes::new().veil("rows").veil("delete");
    /// ```
    ///
    /// A [`Handle`] in place of the id, `.veil(&rows)`, names the component whose element it is (#1377), as for
    /// [`indicator`](Self::indicator); of several as near, each is veiled.
    ///
    /// # Panics
    ///
    /// When `id` is empty, longer than 128 bytes or holds white space, or past [`VEILS_LIMIT`]: a mistake of the code.
    pub fn veil(mut self, id: impl Named) -> Self {
        assert!(
            self.veils.len() + self.by_handle.1.len() < VEILS_LIMIT,
            "an element's calls veil at most {VEILS_LIMIT} elements"
        );
        match id.address() {
            Address::Path(id) => {
                assert!(
                    !id.is_empty() && id.len() <= 128 && !id.contains(char::is_whitespace),
                    "`{id}` is no element's id: 1 to 128 bytes, without white space"
                );
                if !self.veils.contains(&id) {
                    self.veils.push(id);
                }
            }
            Address::Handle(handle) => {
                if !self.by_handle.1.contains(&handle) {
                    self.by_handle.1.push(handle);
                }
            }
        }
        self
    }

    /// Whether the calls veil elements of their own.
    pub(crate) fn veils_some(&self) -> bool {
        !self.veils.is_empty() || !self.by_handle.1.is_empty()
    }

    /// Puts the ids of the elements named by handles in their places, as the element of the calls renders in `cx`.
    pub(crate) fn find(&mut self, cx: &RenderContext<'_>) -> BailsResult<()> {
        let (indicator, veils) = std::mem::take(&mut self.by_handle);
        if let Some(handle) = indicator {
            self.indicator = Some(cx.id_of(&handle)?);
        }
        for handle in veils {
            for path in cx.paths_of(&handle, cx.path())? {
                let id = cx.element_id(&path).unwrap_or_else(|| path.markup_id());
                if !self.veils.contains(&id) && self.veils.len() < VEILS_LIMIT {
                    self.veils.push(id);
                }
            }
        }
        Ok(())
    }

    /// `other`'s attributes over these: each that `other` sets wins; its parameters and functions come after these.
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
        self.params.extend(other.params.iter().cloned());
        for name in &other.dynamic_params {
            if !self.dynamic_params.contains(name) {
                self.dynamic_params.push(name.clone());
            }
        }
        self.form_fields |= other.form_fields;
        self.element_fields |= other.element_fields;
        if other.submits.is_some() {
            self.submits.clone_from(&other.submits);
        }
        if other.indicator.is_some() || other.by_handle.0.is_some() {
            self.indicator.clone_from(&other.indicator);
            self.by_handle.0 = other.by_handle.0;
        }
        self.no_veil |= other.no_veil;
        for id in &other.veils {
            if !self.veils.contains(id) && self.veils.len() < VEILS_LIMIT {
                self.veils.push(id.clone());
            }
        }
        for handle in &other.by_handle.1 {
            if !self.by_handle.1.contains(handle) {
                self.by_handle.1.push(*handle);
            }
        }
        self.cancels_upload |= other.cancels_upload;
        self.beside_upload |= other.beside_upload;
        self.fired_by_script |= other.fired_by_script;
    }
}

impl Serialize for AjaxAttributes {
    /// The short names of the client's `attrs`, after Wicket's: `ch`, `tr`, `pd`, `sp`, `rt`, `sel`, `ep` (a list of
    /// pairs of a name and a value), `dep`, `f`, `sr`, `i`, `nv`, `v`, `cu` and `bu`; an attribute at the client's default is left out.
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
        if !self.params.is_empty() {
            map.serialize_entry("ep", &self.params)?;
        }
        if !self.dynamic_params.is_empty() {
            map.serialize_entry("dep", &self.dynamic_params)?;
        }
        if let Some(form) = &self.submits {
            map.serialize_entry("f", form)?;
        } else if self.form_fields {
            map.serialize_entry("f", &true)?;
        }
        if self.element_fields {
            map.serialize_entry("sr", &true)?;
        }
        if let Some(indicator) = &self.indicator {
            map.serialize_entry("i", indicator)?;
        }
        if self.no_veil {
            map.serialize_entry("nv", &true)?;
        }
        if !self.veils.is_empty() {
            map.serialize_entry("v", &self.veils)?;
        }
        if self.cancels_upload {
            map.serialize_entry("cu", &true)?;
        }
        if self.beside_upload {
            map.serialize_entry("bu", &true)?;
        }
        map.end()
    }
}

/// Panics when `name` is no name for a call's parameter: empty, longer than 64 bytes, or Bails' own.
fn check_param_name(name: &str) {
    assert!(
        !name.is_empty() && name.len() <= 64,
        "`{name}` is no parameter's name: 1 to 64 bytes"
    );
    assert!(
        !super::is_reserved_param(name),
        "`{name}` is Bails' own, no parameter's name: one that starts with `bails-`, is `e`, `s`, `k`, `r`, `t` or `c`, or holds `~`"
    );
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
    /// A [`Handle`] in place of the id is a name that cannot be mistyped (#1377), made for the throttle alone: no
    /// component has to carry it. Made in the rows of a list, it holds the events of all of them together.
    ///
    /// # Panics
    ///
    /// When `id` is empty or longer than 64 bytes: a mistake of the code.
    pub fn id(mut self, id: impl Named) -> Self {
        let id = match id.address() {
            Address::Path(id) => id,
            Address::Handle(handle) => format!("handle-{}", handle.name()),
        };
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
    fn writes_the_parameters_the_functions_and_the_indicator() {
        let attributes = AjaxAttributes::new()
            .param("row", "7")
            .param("row", "8")
            .dynamic_params("scroll")
            .dynamic_params("scroll")
            .indicator("saving");
        assert_eq!(
            json(&attributes),
            r#"{"ep":[["row","7"],["row","8"]],"dep":["scroll"],"i":"saving"}"#
        );
        let mut merged = AjaxAttributes::new()
            .param("a", "1")
            .dynamic_params("f")
            .indicator("one");
        merged.merge(
            &AjaxAttributes::new()
                .param("b", "2")
                .dynamic_params("f")
                .dynamic_params("g"),
        );
        assert_eq!(merged.params, [("a".into(), "1".into()), ("b".into(), "2".into())]);
        assert_eq!(merged.dynamic_params, ["f", "g"]);
        assert_eq!(merged.indicator.as_deref(), Some("one"));
    }

    #[test]
    fn writes_that_the_calls_send_their_form() {
        assert_eq!(json(&AjaxAttributes::new().form_fields()), r#"{"f":true}"#);
        let mut merged = AjaxAttributes::new().form_fields();
        merged.merge(&AjaxAttributes::new().timeout(Duration::from_secs(1)));
        assert!(merged.form_fields, "a merge does not take it away");
    }

    #[test]
    fn writes_that_the_calls_send_the_fields_of_their_element() {
        assert_eq!(json(&AjaxAttributes::new().element_fields()), r#"{"sr":true}"#);
        let mut merged = AjaxAttributes::new();
        merged.merge(&AjaxAttributes::new().element_fields());
        merged.merge(&AjaxAttributes::new());
        assert!(merged.element_fields, "a merge sets it and does not take it away");
    }

    #[test]
    fn bails_own_names_are_no_parameters() {
        for name in [
            "bails-state",
            "bails-token",
            "bails-child",
            "bails-x",
            "e",
            "s",
            "k",
            "r",
            "t",
            "c",
            "a~b",
        ] {
            assert!(super::super::is_reserved_param(name), "{name}");
            let refused = std::panic::catch_unwind(|| AjaxAttributes::new().param(name, "1"));
            assert!(refused.is_err(), "{name}");
        }
        for name in ["id", "row", "bails", "state", "topic", "ee"] {
            assert!(!super::super::is_reserved_param(name), "{name}");
        }
    }

    #[test]
    fn unslowed_calls_send_bails_own_exempt_parameter() {
        let attributes = AjaxAttributes::new().unslowed();
        assert_eq!(
            attributes.params,
            [(crate::slowdown::EXEMPT_PARAM.to_owned(), "true".to_owned())]
        );
    }

    #[test]
    #[should_panic(expected = "more than 4096")]
    fn a_parameter_has_at_most_4_kib() {
        let _ = AjaxAttributes::new().param("long", "x".repeat(4097));
    }

    #[test]
    #[should_panic(expected = "no function's name")]
    fn a_function_needs_a_name() {
        let _ = AjaxAttributes::new().dynamic_params("a b");
    }

    #[test]
    fn veils_are_written_and_merged_once_each() {
        let mut attributes = AjaxAttributes::new().veil("rows");
        attributes.merge(&AjaxAttributes::new().veil("rows").veil("delete"));
        assert_eq!(attributes.veils, ["rows", "delete"]);
        assert_eq!(
            serde_json::to_string(&attributes).unwrap(),
            r#"{"v":["rows","delete"]}"#
        );
    }

    #[test]
    #[should_panic(expected = "no element's id")]
    fn a_veil_s_id_has_no_white_space() {
        let _ = AjaxAttributes::new().veil("two words");
    }

    #[test]
    #[should_panic(expected = "at most 16")]
    fn the_veils_are_capped() {
        (0..=VEILS_LIMIT).fold(AjaxAttributes::new(), |attributes, index| {
            attributes.veil(format!("e{index}"))
        });
    }

    #[test]
    fn the_upload_attributes_are_written_and_merged() {
        let mut attributes = AjaxAttributes::new();
        attributes.merge(&AjaxAttributes::new().cancels_upload());
        attributes.merge(&AjaxAttributes::new().beside_upload());
        assert!(attributes.cancels_upload && attributes.beside_upload);
        assert_eq!(serde_json::to_string(&attributes).unwrap(), r#"{"cu":true,"bu":true}"#);
    }

    #[test]
    fn no_veil_is_written_and_merged() {
        let mut attributes = AjaxAttributes::new();
        attributes.merge(&AjaxAttributes::new().no_veil());
        assert!(attributes.no_veil);
        assert_eq!(serde_json::to_string(&attributes).unwrap(), r#"{"nv":true}"#);
        assert_eq!(serde_json::to_string(&AjaxAttributes::new()).unwrap(), "{}");
    }

    #[test]
    #[should_panic(expected = "no element's id")]
    fn an_indicator_needs_an_id() {
        let _ = AjaxAttributes::new().indicator("a b");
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
