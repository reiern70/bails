//! Advanced Widgets' infinite list (#116), rendered on the server from a table's `DataProvider` and `TableState`.

use std::borrow::Cow;
use std::fmt::{self, Display};
use std::marker::PhantomData;
use std::time::Duration;

use bails::ajax::{EVENT_ATTRIBUTE_PREFIX, TIMER_ATTRIBUTE, TIMER_EVENT};
use bails::markup::Node;
use bails::path::find_each;
use bails::push::{PUSH_ATTRIBUTE, PUSH_EVENT, Topic, TopicOf};
use bails::{
    Args, BoxFuture, Child, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Keyed,
    Lens, Markup, Model, NamedRef, RenderContext, Result, TrustedHtml,
};
use serde::Serialize;
use serde_json::json;

use crate::look::{Look, Part, WidgetLook};
use crate::table::template::{RowActionsOf, Template, fill, lookup};
use crate::table::{
    AsTableState, BodyHeight, MORE_ACTION, RowsPush, TableData, Via, add_after, link_event, poll_millis, requested,
};
use crate::{assets, modules};

pub use crate::table::ACTION_EVENT;

/// The call that scrolls a list back to its first entry ([`reload`]).
pub const TOP_CALL: &str = "antilia-infinite-list-top";

/// The call that moves the entries an answer adds to a list (#1010) to their place.
const ADDED_CALL: &str = "antilia-infinite-list-added";

/// The call that puts a list right after an answer took entries out of it or added some at its end (#1523).
const FIT_CALL: &str = "antilia-infinite-list-fit";

/// The most bytes of an entry's key an event names.
pub const MOST_KEY: usize = 1024;

/// The attribute of a list's element, which its module finds it by.
const LIST_ATTRIBUTE: &str = "data-antilia-infinite-list";

/// The attribute of the text the module shows while the next entries load.
const LOADING_ATTRIBUTE: &str = "data-antilia-loading";

/// The class of a list that scrolls itself.
const SCROLLING_CLASS: &str = "json-infinite-list--scrolling";

/// The attribute of a list's height, `480px`, `100%` or `70vh`, which its module sets.
const HEIGHT_ATTRIBUTE: &str = "data-antilia-height";

/// The attribute of a list that grows upwards (#1888).
const UPWARDS_ATTRIBUTE: &str = "data-antilia-upwards";

/// The class of the link to the next entries.
const MORE_CLASS: &str = "json-infinite-list-more";

/// The segment of the paths of the entries, `<list>:entries:<key>`, which [`repaint_entry`] renders alone.
pub const ENTRIES_SEGMENT: &str = "entries";

/// The segment of the path of a list's status, `<list>:end`, which renders alone after an entry left (#1523).
const END_SEGMENT: &str = "end";

/// The attribute of how many rows the filter keeps, of a status rendered alone.
const COUNT_ATTRIBUTE: &str = "data-antilia-count";

/// The attribute of how many entries the server has the list show, of a status rendered alone.
const ROWS_ATTRIBUTE: &str = "data-antilia-rows";

/// The attribute of the first entry's number, of a status rendered alone.
const FIRST_ATTRIBUTE: &str = "data-antilia-first";

/// The attribute of a status rendered alone when the list has more to show.
const HAS_MORE_ATTRIBUTE: &str = "data-antilia-more";

#[bails::template("infinite_list.html")]
struct EntryView;

/// The element an entry renders in.
fn entry_markup() -> &'static Markup {
    markup_of("entry")
}

/// The element a list's status renders in.
fn end_markup() -> &'static Markup {
    markup_of("end")
}

fn markup_of(id: &str) -> &'static Markup {
    <EntryView<()> as bails::Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("infinite_list.html has no `{id}`"))
}

/// Whether `key` can be a segment of a path, ASCII letters, digits, `_` and `-`: an entry of its own.
fn is_segment(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MOST_KEY
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// What runs an entry's action, with its row.
type ActionHandler<S, R> = dyn Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync;

/// The actions of the entries, with their names.
type Actions<S, R> = Vec<(Cow<'static, str>, Box<ActionHandler<S, R>>)>;

/// What runs when an action names an entry the list no longer shows, with the action and the key.
type NotFoundHandler<S> = dyn Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync;

/// What reads the rows the page loaded from the tree's state.
type RowsFn<S, R> = dyn for<'s> Fn(&'s S) -> &'s TableData<R> + Send + Sync;

/// Entries of a template in the list's HTML, the next page loaded as its end comes into sight.
pub struct InfiniteList<S, R, L> {
    state: L,
    rows: Box<RowsFn<S, R>>,
    actions: Actions<S, R>,
    entry_action: Option<Cow<'static, str>>,
    not_found: Option<Box<NotFoundHandler<S>>>,
    label: Option<Cow<'static, str>>,
    scrolling: bool,
    upwards: bool,
    height: Option<BodyHeight>,
    pushed: Option<Topic>,
    poll: Option<u128>,
    look: WidgetLook<S>,
    kind: PhantomData<fn() -> R>,
}

impl<S, R, L> InfiniteList<S, R, L>
where
    L: Lens<S>,
    L::Target: AsTableState,
{
    /// A list whose page, sort and filter `state` keeps, showing the rows an infinite `Reading` loaded, as `rows` reads.
    pub fn new<G>(state: L, rows: G) -> Self
    where
        G: for<'s> Fn(&'s S) -> &'s TableData<R> + Send + Sync + 'static,
    {
        Self {
            state,
            rows: Box::new(rows),
            actions: Vec::new(),
            entry_action: None,
            not_found: None,
            label: None,
            scrolling: false,
            upwards: false,
            height: None,
            pushed: None,
            poll: None,
            look: WidgetLook::default(),
            kind: PhantomData,
        }
    }
}

impl<S, R, L> InfiniteList<S, R, L> {
    /// Runs `handler` with the row of the entry whose `data-dt-action="<action>"` element was clicked.
    pub fn action<H>(mut self, action: impl Into<Cow<'static, str>>, handler: H) -> Self
    where
        H: Fn(&mut S, &R, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        let action = action.into();
        assert!(
            !action.is_empty() && !action.starts_with(crate::table::RESERVED_ACTION_PREFIX),
            "an action of an infinite list has a name, which does not start with `_`: `{action}`"
        );
        self.actions.retain(|(own, _)| *own != action);
        self.actions.push((action, Box::new(handler)));
        self
    }

    /// The action a click anywhere on an entry, or Enter on it, sends.
    pub fn entry_action(mut self, action: impl Into<Cow<'static, str>>) -> Self {
        self.entry_action = Some(action.into());
        self
    }

    /// Runs `handler` with the action and the key when an action names an entry the list no longer shows.
    pub fn on_not_found<H>(mut self, handler: H) -> Self
    where
        H: Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.not_found = Some(Box::new(handler));
        self
    }

    /// The list's accessible name: the text of `key`.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The list scrolls itself, with Advanced Widgets' scroll bar, at the height the page's style sheet gives it.
    pub fn scrolling(mut self) -> Self {
        self.scrolling = true;
        self
    }

    /// The list scrolls itself, with Advanced Widgets' scroll bar, `height` high: in pixels or hundredths of its
    /// parent's or the window's height.
    pub fn height(mut self, height: BodyHeight) -> Self {
        self.scrolling = true;
        self.height = Some(height);
        self
    }

    /// The list grows upwards, as a chat, a log or a history (#1888): its rows come the newest first, as its sort has
    /// them, and it shows them the newest last. It [scrolls itself](Self::scrolling), from its end, where it stays as it
    /// renders again with newer rows, and loads the earlier ones as its top comes into sight. A user who scrolled up
    /// stays where they are, and [`reload`] brings them back to the end.
    pub fn upwards(mut self) -> Self {
        self.scrolling = true;
        self.upwards = true;
        self
    }

    /// The number of the row at `index` among those `data` holds, from 1 at the first row of all, as shown.
    fn number(&self, data: &TableData<R>, index: usize) -> u64 {
        let place = data.first().saturating_add(u64::try_from(index).unwrap_or(u64::MAX));
        if self.upwards {
            data.count().saturating_sub(place).max(1)
        } else {
            place.saturating_add(1)
        }
    }

    /// Repaints the entries a [`RowsPush`] to `topic` names (#413), each alone, from the rows the page loads anew, and
    /// takes out those whose rows the page no longer loads (#1523); a refresh renders the whole list again, and an order is left to tables.
    /// The topic is a [`TopicOf`], declared once, or a [`Topic`] whose name is known only at run time.
    pub fn rows_topic(mut self, topic: impl Into<TopicOf<RowsPush>>) -> Self {
        self.pushed = Some(topic.into().into());
        self
    }

    /// [`rows_topic`](Self::rows_topic) for a topic given as text.
    ///
    /// # Panics
    ///
    /// As [`Topic::new`], when `topic` is no topic's name: a mistake of the code.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const ORDERS: TopicOf<RowsPush> = TopicOf::new(\"orders\")`, and write `.rows_topic(ORDERS)`; \
                for a name known only at run time, `.rows_topic(Topic::parse(name)?)`"
    )]
    pub fn pushed(self, topic: impl Into<Cow<'static, str>>) -> Self {
        self.rows_topic(Topic::new(topic))
    }

    /// The browser asks for the entries shown again every `every`, from a second up to 9,999,999 milliseconds.
    pub fn poll(mut self, every: Duration) -> Self {
        self.poll = Some(poll_millis(every));
        self
    }

    /// The look of the list's parts, as `look` gives it.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }
}

/// Renders `list`, named by its [`Handle`](bails::Handle) (#1377) or its path, again and scrolls it back to its first
/// entry, or the newest one of a list that grows [upwards](InfiniteList::upwards), after its filter or sort changed.
pub fn reload(cx: &mut EventContext<'_>, list: &(impl NamedRef + ?Sized)) {
    let list = list.to_address();
    cx.add_named(list.clone());
    cx.call_on_named(list, TOP_CALL, |id| vec![json!({ "id": id })]);
}

/// Renders the entry of `key` of `list`, named by its [`Handle`](bails::Handle) (#1377) or its path, again, alone, from
/// the row the page loads anew: after the row changed. The whole list renders again when the key is no segment of a
/// path.
pub fn repaint_entry(cx: &mut EventContext<'_>, list: &(impl NamedRef + ?Sized), key: &impl Display) {
    let key = key.to_string();
    if is_segment(&key) {
        cx.add_named_inside(
            list.to_address(),
            format!("{ENTRIES_SEGMENT}{}{key}", ComponentPath::SEPARATOR),
        );
    } else {
        cx.add_named(list.to_address());
    }
}

/// Takes the entry of `key` out of `list`, named by its [`Handle`](bails::Handle) or its path, after the state lost its
/// row (#1523): the others stay as they are, with their places and count put right. The whole list renders again when
/// the key is no segment of a path.
pub fn remove_entry(cx: &mut EventContext<'_>, list: &(impl NamedRef + ?Sized), key: &impl Display) {
    if take_out(cx, list, &key.to_string()) {
        fit(cx, list);
    }
}

/// Takes the entry of `key` out of `list`, and says so; adds the whole list when the key is no segment of a path.
fn take_out(cx: &mut EventContext<'_>, list: &(impl NamedRef + ?Sized), key: &str) -> bool {
    let alone = is_segment(key);
    if alone {
        cx.remove_named_inside(
            list.to_address(),
            format!("{ENTRIES_SEGMENT}{}{key}", ComponentPath::SEPARATOR),
        );
    } else {
        cx.add_named(list.to_address());
    }
    alone
}

/// Renders the status of `list` alone, and has the module put the entries left right by it.
fn fit(cx: &mut EventContext<'_>, list: &(impl NamedRef + ?Sized)) {
    cx.add_named_inside(list.to_address(), END_SEGMENT);
    cx.call_on_named(list.to_address(), FIT_CALL, |id| {
        vec![json!({ "id": id, "fill": true })]
    });
}

/// The list's content in the page's HTML, its messages written in the page's language.
fn entry_template(markup: &Markup, cx: &RenderContext<'_>) -> Result<Template> {
    let mut out = HtmlWriter::new();
    for node in markup.body() {
        match node {
            Node::Text(text) => out.markup(text),
            Node::Message(message) => out.text(&cx.text(message.key())?),
            Node::MessageAttribute(attribute) => out.attribute(attribute.name(), &cx.text(attribute.message().key())?),
            Node::PathAttribute(attribute) => out.attribute(attribute.name(), &cx.url_of_path(attribute.path())?),
            Node::PageAttribute(link) => cx.write_page_attribute(link, &mut out)?,
            _ => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the infinite list at {} holds components, which the template of its entries cannot",
                        markup.location()
                    ),
                ));
            }
        }
    }
    Ok(Template::read(&out.into_string()))
}

/// An entry as its template's actions see it.
struct Entry<'a, 'r> {
    key: &'a str,
    values: &'a serde_json::Value,
    cx: Option<&'a RenderContext<'r>>,
    /// The path its links send their events to.
    path: &'a ComponentPath,
}

impl RowActionsOf for Entry<'_, '_> {
    fn hidden(&self, _action: &str) -> bool {
        false
    }

    fn disabled(&self, _action: &str) -> Option<&str> {
        None
    }

    fn link(&self, action: &str) -> Option<String> {
        self.cx
            .map(|cx| cx.link_url_at(self.path, &link_event(action, Some(self.key))))
    }

    fn checked(&self, path: &str) -> bool {
        lookup(self.values, path) == Some(&serde_json::Value::Bool(true))
    }
}

/// What the entries of a list share as it renders them.
struct Shared {
    template: Template,
    classes: String,
    count: String,
}

/// An entry of a list, at `<list>:entries:<key>`: rendered with the list, or alone after its row changed.
struct EntryOf<'a, S, R, L> {
    list: &'a InfiniteList<S, R, L>,
    /// The list's own markup, whose content is the entry's template.
    markup: &'a Markup,
    key: Cow<'a, str>,
    /// What the entries share, the row and its number, as the list renders them.
    rendered: Option<(&'a Shared, &'a R, u64)>,
    sought: Sought,
}

/// The index of an entry's row, found in one pass with the other entries an answer renders (#1113).
#[derive(Clone, Copy)]
enum Sought {
    No,
    At(usize),
    Gone,
}

impl<S, R, L> Component<S> for EntryOf<'_, S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some((shared, row, number)) = self.rendered {
            return self
                .list
                .write_entry(Some(markup), &cx.path().clone(), shared, row, number, cx);
        }
        let data = (self.list.rows)(state);
        let search = || {
            data.rows()
                .iter()
                .enumerate()
                .find(|(_, row)| row.key().to_string() == self.key)
        };
        let found = match self.sought {
            Sought::No => search(),
            Sought::At(index) => data
                .rows()
                .get(index)
                .filter(|row| row.key().to_string() == self.key)
                .map(|row| (index, row))
                .or_else(search),
            Sought::Gone => None,
        };
        let Some((index, row)) = found else {
            // The list no longer shows the row: the entry leaves the page.
            cx.set_attribute("hidden", "");
            cx.open_tag(markup);
            cx.close_tag(markup);
            return Ok(());
        };
        let shared = self.list.shared(self.markup, data, state, cx)?;
        self.list.write_entry(
            Some(markup),
            &cx.path().clone(),
            &shared,
            row,
            self.list.number(data, index),
            cx,
        )
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    /// Hidden once its row is known to be gone, so that an answer can take it out of the page (#1393).
    fn is_visible(&self, _state: &S) -> bool {
        !matches!(self.sought, Sought::Gone)
    }

    /// An action sent by an entry's link without JavaScript goes to the list.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let mut path = cx.path().clone();
        path.pop();
        path.pop();
        Box::pin(std::future::ready(self.list.handle(event, &path, state, cx)))
    }
}

/// The entries of a list, each at its key.
struct Entries<'a, S, R, L> {
    list: &'a InfiniteList<S, R, L>,
    markup: &'a Markup,
}

impl<S, R, L> Component<S> for Entries<'_, S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    L: Lens<S>,
    L::Target: AsTableState,
{
    /// The entries of the list's last page and its end, for the browser to add after those it shows (#1010); the list
    /// renders the others.
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let data = (self.list.rows)(state);
        let look = self.list.look.get(state, cx);
        let path = cx.path().parent().unwrap_or_default();
        cx.open_tag(markup);
        self.list
            .write_entries(self.markup, data, data.last_added(), &path, state, cx)?;
        let status = self.list.status(data, cx)?;
        let out = cx.out();
        out.markup("<div");
        out.attribute("class", &look.classes(&[Part::LIST_STATUS]));
        out.markup(" role=\"status\"");
        match &status {
            Some(text) => {
                out.markup(">");
                out.text(text);
            }
            None => out.markup(" hidden>"),
        }
        out.markup("</div>");
        self.list.write_more(data, &path, cx)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'b>(&'b self, _markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        Some(self.entry(id, Sought::No))
    }

    fn find_children<'b>(&'b self, _markup: &'b Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'b, S>>> {
        let rows = (self.list.rows)(state).rows().iter().enumerate();
        let found = find_each(ids, rows, |(_, row)| row.key().to_string());
        ids.iter()
            .zip(found)
            .map(|(id, found)| Some(self.entry(id, found.map_or(Sought::Gone, |(index, _)| Sought::At(index)))))
            .collect()
    }
}

impl<'a, S, R, L> Entries<'a, S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn entry(&self, id: &str, sought: Sought) -> Child<'a, S> {
        let entry = EntryOf {
            list: self.list,
            markup: self.markup,
            key: Cow::Owned(id.to_owned()),
            rendered: None,
            sought,
        };
        Child::owned(Box::new(entry), entry_markup())
    }
}

/// The status of a list, at `<list>:end`: rendered with the list, or alone after an entry left (#1523).
struct End<'a, S, R, L> {
    list: &'a InfiniteList<S, R, L>,
    alone: bool,
}

impl<S, R, L> Component<S> for End<'_, S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let data = (self.list.rows)(state);
        let status = self.list.status(data, cx)?;
        let classes = self.list.look.get(state, cx).classes(&[Part::LIST_STATUS]);
        cx.set_attribute("class", &classes);
        cx.set_attribute("role", "status");
        if status.is_none() {
            cx.set_attribute("hidden", "");
        }
        if self.alone {
            cx.set_attribute(COUNT_ATTRIBUTE, &data.count().to_string());
            cx.set_attribute(ROWS_ATTRIBUTE, &data.rows().len().to_string());
            cx.set_attribute(FIRST_ATTRIBUTE, &self.list.number(data, 0).to_string());
            if data.has_more() {
                cx.set_attribute(HAS_MORE_ATTRIBUTE, "");
            }
        }
        cx.open_tag(markup);
        if let Some(text) = &status {
            cx.out().text(text);
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }
}

impl<S, R, L> InfiniteList<S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn state_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut L::Target> {
        self.state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the infinite list's lens points at no state"))
    }

    /// What the entries share: the template of `markup`, the list's own, their classes and their count.
    fn shared(&self, markup: &Markup, data: &TableData<R>, state: &S, cx: &RenderContext<'_>) -> Result<Shared> {
        Ok(Shared {
            template: entry_template(markup, cx)?,
            classes: self.look.get(state, cx).classes(&[Part::LIST_ITEM]),
            count: data.count().to_string(),
        })
    }

    /// Writes the entry of `row`, numbered `number`, whose links send their events to `path`: into `markup` when it is
    /// a component, else in place.
    fn write_entry(
        &self,
        markup: Option<&Markup>,
        path: &ComponentPath,
        shared: &Shared,
        row: &R,
        number: u64,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let key = row.key().to_string();
        let values = serde_json::to_value(row).map_err(|error| {
            Error::new(
                ErrorKind::Internal,
                format!("the row `{key}` of the infinite list does not serialize: {error}"),
            )
        })?;
        let entry = Entry {
            key: &key,
            values: &values,
            cx: cx.is_enabled().then_some(&*cx),
            path,
        };
        let written = shared.template.write(&entry);
        let meta = json!({ "key": key, "number": number });
        let filled = TrustedHtml::trust(fill(&written, &values, &meta));
        let number = number.to_string();
        let attributes = [
            ("class", shared.classes.as_str()),
            ("data-key", key.as_str()),
            ("tabindex", "0"),
            ("aria-posinset", number.as_str()),
            ("aria-setsize", shared.count.as_str()),
        ];
        let action = self.entry_action.as_deref().map(|action| ("data-dt-action", action));
        match markup {
            Some(markup) => {
                for (name, value) in attributes.into_iter().chain(action) {
                    cx.set_attribute(name, value);
                }
                cx.open_tag(markup);
                cx.out().trusted(&filled);
                cx.close_tag(markup);
            }
            None => {
                let out = cx.out();
                out.markup("<article");
                for (name, value) in attributes.into_iter().chain(action) {
                    out.attribute(name, value);
                }
                out.markup(">");
                out.trusted(&filled);
                out.markup("</article>");
            }
        }
        Ok(())
    }

    /// Writes the entries of the list at `path` from the index `from`: each a component of its own at its key, which
    /// renders alone after its row changed, unless its key is no segment of a path.
    fn write_entries(
        &self,
        markup: &Markup,
        data: &TableData<R>,
        from: usize,
        path: &ComponentPath,
        state: &S,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let within = cx.path() != path;
        let shared = self.shared(markup, data, state, cx)?;
        let mut rows: Vec<(usize, &R)> = data.rows().iter().enumerate().skip(from).collect();
        if self.upwards {
            rows.reverse();
        }
        for (index, row) in rows {
            let key = row.key().to_string();
            let number = self.number(data, index);
            if is_segment(&key) {
                let entry = EntryOf {
                    list: self,
                    markup,
                    key: Cow::Borrowed(&key),
                    rendered: Some((&shared, row, number)),
                    sought: Sought::No,
                };
                if within {
                    cx.render_child(&key, &entry, entry_markup(), state)?;
                    continue;
                }
                let via = Via {
                    id: &key,
                    inner: &entry,
                };
                cx.render_child(ENTRIES_SEGMENT, &via, entry_markup(), state)?;
            } else {
                self.write_entry(None, path, &shared, row, number, cx)?;
            }
        }
        Ok(())
    }

    /// What the list says below its entries; `None` while it has more to show.
    fn status(&self, data: &TableData<R>, cx: &RenderContext<'_>) -> Result<Option<String>> {
        let shown = u64::try_from(data.rows().len()).unwrap_or(u64::MAX);
        Ok(if data.count() == 0 {
            Some(cx.text("antilia-infinite-list-empty")?)
        } else if data.has_more() {
            None
        } else if shown < data.count() {
            let args = Args::new().with("shown", shown).with("count", data.count());
            Some(cx.text_with("antilia-infinite-list-most", &args)?)
        } else {
            Some(cx.text_with("antilia-infinite-list-end", &Args::new().with("count", data.count()))?)
        })
    }

    /// Writes the link to the next entries of the list at `path`, if it has more.
    fn write_more(&self, data: &TableData<R>, path: &ComponentPath, cx: &mut RenderContext<'_>) -> Result<()> {
        if !data.has_more() {
            return Ok(());
        }
        let more = cx.text(if self.upwards {
            "antilia-infinite-list-earlier"
        } else {
            "antilia-infinite-list-more"
        })?;
        let link = cx
            .is_enabled()
            .then(|| cx.link_url_at(path, &link_event(MORE_ACTION, None)));
        let out = cx.out();
        out.markup("<a");
        out.attribute("class", MORE_CLASS);
        if let Some(link) = &link {
            out.attribute("href", link);
        }
        out.attribute("data-dt-action", MORE_ACTION);
        out.markup(">");
        out.text(&more);
        out.markup("</a>");
        Ok(())
    }

    fn handle(&self, event: &Event, path: &ComponentPath, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let (action, key) = requested(event)?.ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                format!("the infinite list takes no `{}` events", event.name()),
            )
        })?;
        cx.keep_page();
        if action == MORE_ACTION {
            let data = (self.rows)(state);
            // Those of a list that grows upwards go before the ones shown: it renders again, and stays where it is.
            if let Some(missing) = self.missing(data, event).filter(|_| !self.upwards) {
                for key in missing {
                    let separator = ComponentPath::SEPARATOR;
                    cx.insert_path(
                        format!("{path}{separator}{ENTRIES_SEGMENT}{separator}{key}"),
                        path,
                        None,
                    );
                }
                cx.add_path_inside(path, END_SEGMENT);
                cx.call_on_path(path, FIT_CALL, |id| vec![json!({ "id": id })]);
                return Ok(());
            }
            let more = data.has_more();
            let adds = more && data.are_shown(event);
            if more {
                let page = data.page().saturating_add(1);
                self.state_mut(state)?.table_mut().set_page(page);
            }
            if adds {
                add_after(cx, path.as_str(), ENTRIES_SEGMENT, ADDED_CALL);
            } else {
                cx.add_path(path);
            }
            return Ok(());
        }
        let Some(handler) = self
            .actions
            .iter()
            .find(|(own, _)| *own == action)
            .map(|(_, handler)| handler)
        else {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "the infinite list has no such action",
            ));
        };
        let key = key.ok_or_else(|| {
            Error::new(
                ErrorKind::BadRequest,
                format!("the action `{action}` of the infinite list names no entry"),
            )
        })?;
        if key.len() > MOST_KEY {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "the key of the infinite list's entry is longer than any it shows",
            ));
        }
        match (self.rows)(state).find(&key).cloned() {
            Some(row) => handler(state, &row, cx),
            None => {
                if let Some(not_found) = &self.not_found {
                    not_found(state, &action, &key, cx);
                }
                cx.add_path(path);
            }
        }
        Ok(())
    }

    /// The keys of the entries the browser lacks after those it shows, as `event` says, which took the places of
    /// entries that left (#1523): at most a page of them, each of which renders alone.
    fn missing(&self, data: &TableData<R>, event: &Event) -> Option<Vec<String>> {
        let rows = data.rows().get(data.first_shown(event)?..)?;
        if rows.is_empty() || u64::try_from(rows.len()).unwrap_or(u64::MAX) > data.per_page() {
            return None;
        }
        let keys: Vec<String> = rows.iter().map(|row| row.key().to_string()).collect();
        keys.iter().all(|key| is_segment(key)).then_some(keys)
    }

    /// Repaints the entries a push names that the list shows, each alone, and takes out those whose rows are gone; the
    /// browser skips the ones it never showed.
    fn on_push(&self, event: &Event, topic: &Topic, state: &S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        let Some(push) = RowsPush::of(event, topic)? else {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("the infinite list at `{}` takes no pushes to another topic", cx.path()),
            ));
        };
        let path = cx.path().clone();
        match push {
            RowsPush::Changed(keys) => {
                let data = (self.rows)(state);
                let mut left = false;
                for key in &keys {
                    if data.find(key).is_some() {
                        repaint_entry(cx, &path, key);
                    } else {
                        left |= take_out(cx, &path, key);
                    }
                }
                if left {
                    fit(cx, &path);
                }
            }
            RowsPush::Refresh => cx.add_self(),
            RowsPush::Order(_) => {}
        }
        Ok(())
    }
}

impl<S, R, L> Component<S> for InfiniteList<S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone + Send + Sync,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.markup_id(markup).is_none() || markup.element().is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("an InfiniteList needs an element of its own, at {}", markup.location()),
            ));
        }
        let data = (self.rows)(state);
        let look = self.look.get(state, cx);
        let label = self.label.as_deref().map(|key| cx.text(key)).transpose()?;
        let loading = cx.text("antilia-infinite-list-loading")?;
        self.look.mark(state, cx);
        for class in look.classes(&[Part::LIST]).split_whitespace() {
            cx.append_attribute("class", class, " ");
        }
        if self.scrolling {
            cx.append_attribute("class", SCROLLING_CLASS, " ");
            cx.set_attribute(crate::scrollbar::SCROLLBAR_ATTRIBUTE, "");
        }
        if let Some(height) = self.height {
            cx.set_attribute(HEIGHT_ATTRIBUTE, &height.value());
        }
        cx.set_attribute("role", "feed");
        cx.set_attribute("aria-busy", "false");
        if let Some(label) = &label {
            cx.set_attribute("aria-label", label);
        }
        cx.set_attribute(LIST_ATTRIBUTE, "");
        cx.set_attribute(LOADING_ATTRIBUTE, &loading);
        if self.upwards {
            cx.set_attribute(UPWARDS_ATTRIBUTE, "");
        }
        if cx.is_enabled() {
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{ACTION_EVENT}"), &url);
            if let Some(every) = self.poll {
                let url = cx.event_url(TIMER_EVENT);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{TIMER_EVENT}"), &url);
                cx.set_attribute(TIMER_ATTRIBUTE, &every.to_string());
            }
        }
        if let Some(token) = self.pushed.as_ref().and_then(|topic| cx.push_token(topic)) {
            cx.append_attribute(PUSH_ATTRIBUTE, &token, " ");
            if cx.is_enabled() {
                let url = cx.event_url(PUSH_EVENT);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{PUSH_EVENT}"), &url);
            }
        }
        cx.open_tag(markup);
        let path = cx.path().clone();
        let end = End {
            list: self,
            alone: false,
        };
        if self.upwards {
            self.write_more(data, &path, cx)?;
            cx.render_child(END_SEGMENT, &end, end_markup(), state)?;
        }
        self.write_entries(markup, data, 0, &path, state, cx)?;
        if !self.upwards {
            cx.render_child(END_SEGMENT, &end, end_markup(), state)?;
            self.write_more(data, &path, cx)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn timers(&self) -> usize {
        usize::from(self.poll.is_some())
    }

    /// The entries, at `entries:<key>`, and the status, at `end`.
    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        match id {
            ENTRIES_SEGMENT => Some(Child::owned(Box::new(Entries { list: self, markup }), entry_markup())),
            END_SEGMENT => Some(Child::owned(
                Box::new(End {
                    list: self,
                    alone: true,
                }),
                end_markup(),
            )),
            _ => None,
        }
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let path = cx.path().clone();
        let handled = match &self.pushed {
            Some(topic) if event.name() == PUSH_EVENT => self.on_push(event, topic, state, cx),
            _ if event.name() == TIMER_EVENT && self.poll.is_some() => {
                cx.keep_page();
                cx.add_path(path);
                Ok(())
            }
            _ => self.handle(event, &path, state, cx),
        };
        Box::pin(std::future::ready(handled))
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.script(modules::INFINITE_LIST_JS.url());
        if self.scrolling {
            crate::scrollbar::styles(head);
        }
        for style in [&assets::THEMES_CSS, &assets::INFINITE_LIST_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, R, L> fmt::Debug for InfiniteList<S, R, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InfiniteList")
            .field(
                "actions",
                &self.actions.iter().map(|(action, _)| action).collect::<Vec<_>>(),
            )
            .field("entry_action", &self.entry_action)
            .field("label", &self.label)
            .field("scrolling", &self.scrolling)
            .field("upwards", &self.upwards)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::TableState;

    #[derive(Clone, serde::Serialize)]
    struct Order {
        id: u32,
    }

    impl bails::Keyed for Order {
        type Key = u32;

        fn key(&self) -> u32 {
            self.id
        }
    }

    struct Shown {
        orders: TableState,
    }

    struct Rows {
        orders: TableData<Order>,
    }

    type View = bails::Loaded<Shown, Rows>;

    #[test]
    #[allow(deprecated)]
    fn a_topic_given_as_text_is_the_typed_one() {
        const ORDERS: TopicOf<RowsPush> = TopicOf::new("orders");

        let list = || {
            InfiniteList::new(bails::InState(bails::lens!(Shown => orders)), |page: &View| {
                &page.data().orders
            })
        };
        let topic = Some(Topic::new("orders"));
        assert_eq!(list().pushed("orders").pushed, topic);
        assert_eq!(list().rows_topic(ORDERS).pushed, topic);
        assert_eq!(list().rows_topic(Topic::parse("orders").unwrap()).pushed, topic);
    }
}
