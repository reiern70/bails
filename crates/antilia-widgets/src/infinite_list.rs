//! Advanced Widgets' infinite list (#116), rendered on the server from a table's `DataProvider` and `TableState`.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use bails::markup::Node;
use bails::{
    Args, BoxFuture, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Keyed, Lens,
    Markup, Model, RenderContext, Result, TrustedHtml,
};
use serde::Serialize;
use serde_json::json;

use crate::look::{Look, Part, WidgetLook};
use crate::table::template::{RowActionsOf, Template, fill, lookup};
use crate::table::{AsTableState, MORE_ACTION, TableData, link_event, requested};
use crate::{assets, modules};

pub use crate::table::ACTION_EVENT;

/// The call that scrolls a list back to its first entry ([`reload`]).
pub const TOP_CALL: &str = "antilia-infinite-list-top";

/// The most bytes of an entry's key an event names.
pub const MOST_KEY: usize = 1024;

/// The attribute of a list's element, which its module finds it by.
const LIST_ATTRIBUTE: &str = "data-antilia-infinite-list";

/// The attribute of the text the module shows while the next entries load.
const LOADING_ATTRIBUTE: &str = "data-antilia-loading";

/// The class of a list that scrolls itself.
const SCROLLING_CLASS: &str = "json-infinite-list--scrolling";

/// The class of the link to the next entries.
const MORE_CLASS: &str = "json-infinite-list-more";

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

    /// The look of the list's parts, as `look` gives it.
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }
}

/// Renders the list at `path` again and scrolls it back to its first entry, after its filter or sort changed.
pub fn reload(cx: &mut EventContext<'_>, path: &str) {
    cx.add(path);
    let id = format!("{}{path}", ComponentPath::MARKUP_ID_PREFIX);
    cx.call(TOP_CALL, vec![json!({ "id": id })]);
}

/// The list's content in the page's HTML, its messages written in the page's language.
fn entry_template(markup: &Markup, cx: &RenderContext<'_>) -> Result<Template> {
    let mut out = HtmlWriter::new();
    for node in markup.body() {
        match node {
            Node::Text(text) => out.markup(text),
            Node::Message(message) => out.text(&cx.text(message.key())?),
            Node::MessageAttribute(attribute) => out.attribute(attribute.name(), &cx.text(attribute.message().key())?),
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
}

impl RowActionsOf for Entry<'_, '_> {
    fn hidden(&self, _action: &str) -> bool {
        false
    }

    fn disabled(&self, _action: &str) -> Option<&str> {
        None
    }

    fn link(&self, action: &str) -> Option<String> {
        self.cx.map(|cx| cx.link_url(&link_event(action, Some(self.key))))
    }

    fn checked(&self, path: &str) -> bool {
        lookup(self.values, path) == Some(&serde_json::Value::Bool(true))
    }
}

impl<S, R, L> InfiniteList<S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn state_mut<'s>(&self, state: &'s mut S) -> Result<&'s mut L::Target> {
        self.state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the infinite list's lens points at no state"))
    }

    fn write_entries(
        &self,
        data: &TableData<R>,
        template: &Template,
        look: &Look,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let enabled = cx.is_enabled();
        let classes = look.classes(&[Part::LIST_ITEM]);
        let count = data.count().to_string();
        let mut out = HtmlWriter::new();
        for (index, row) in data.rows().iter().enumerate() {
            let key = row.key().to_string();
            let number = data
                .first()
                .saturating_add(u64::try_from(index).unwrap_or(u64::MAX))
                .saturating_add(1);
            let values = serde_json::to_value(row).map_err(|error| {
                Error::new(
                    ErrorKind::Internal,
                    format!("the row `{key}` of the infinite list does not serialize: {error}"),
                )
            })?;
            let entry = Entry {
                key: &key,
                values: &values,
                cx: enabled.then_some(&*cx),
            };
            let written = template.write(&entry);
            let meta = json!({ "key": key, "number": number });
            out.markup("<article");
            out.attribute("class", &classes);
            out.attribute("data-key", &key);
            out.markup(" tabindex=\"0\"");
            out.attribute("aria-posinset", &number.to_string());
            out.attribute("aria-setsize", &count);
            if let Some(action) = &self.entry_action {
                out.attribute("data-dt-action", action);
            }
            out.markup(">");
            out.trusted(&TrustedHtml::trust(fill(&written, &values, &meta)));
            out.markup("</article>");
        }
        cx.out().trusted(&TrustedHtml::trust(out.into_string()));
        Ok(())
    }

    fn write_end(&self, data: &TableData<R>, look: &Look, cx: &mut RenderContext<'_>) -> Result<()> {
        let shown = u64::try_from(data.rows().len()).unwrap_or(u64::MAX);
        let status = if data.count() == 0 {
            Some(cx.text("antilia-infinite-list-empty")?)
        } else if data.has_more() {
            None
        } else if shown < data.count() {
            let args = Args::new().with("shown", shown).with("count", data.count());
            Some(cx.text_with("antilia-infinite-list-most", &args)?)
        } else {
            Some(cx.text_with("antilia-infinite-list-end", &Args::new().with("count", data.count()))?)
        };
        let more = data
            .has_more()
            .then(|| cx.text("antilia-infinite-list-more"))
            .transpose()?;
        let link = (more.is_some() && cx.is_enabled()).then(|| cx.link_url(&link_event(MORE_ACTION, None)));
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
        if let Some(more) = more {
            out.markup("<a");
            out.attribute("class", MORE_CLASS);
            if let Some(link) = &link {
                out.attribute("href", link);
            }
            out.attribute("data-dt-action", MORE_ACTION);
            out.markup(">");
            out.text(&more);
            out.markup("</a>");
        }
        Ok(())
    }

    fn handle(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let (action, key) = requested(event)?.ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                format!("the infinite list takes no `{}` events", event.name()),
            )
        })?;
        cx.keep_page();
        let path = cx.path().as_str().to_owned();
        if action == MORE_ACTION {
            let data = (self.rows)(state);
            if data.has_more() {
                let page = data.page().saturating_add(1);
                self.state_mut(state)?.table_mut().set_page(page);
            }
            cx.add(path);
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
                cx.add(path);
            }
        }
        Ok(())
    }
}

impl<S, R, L> Component<S> for InfiniteList<S, R, L>
where
    S: Send + Sync,
    R: Keyed + Serialize + Clone,
    L: Lens<S>,
    L::Target: AsTableState,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.markup_id(markup).is_none() || markup.element().is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("an InfiniteList needs an element of its own, at {}", markup.location()),
            ));
        }
        let template = entry_template(markup, cx)?;
        let data = (self.rows)(state);
        let look = self.look.get(state, cx);
        let label = self.label.as_deref().map(|key| cx.text(key)).transpose()?;
        let loading = cx.text("antilia-infinite-list-loading")?;
        for class in look.classes(&[Part::LIST]).split_whitespace() {
            cx.append_attribute("class", class, " ");
        }
        if self.scrolling {
            cx.append_attribute("class", SCROLLING_CLASS, " ");
            cx.set_attribute(crate::scrollbar::SCROLLBAR_ATTRIBUTE, "");
        }
        cx.set_attribute("role", "feed");
        cx.set_attribute("aria-busy", "false");
        if let Some(label) = &label {
            cx.set_attribute("aria-label", label);
        }
        cx.set_attribute(LIST_ATTRIBUTE, "");
        cx.set_attribute(LOADING_ATTRIBUTE, &loading);
        if cx.is_enabled() {
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{}{ACTION_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        cx.open_tag(markup);
        self.write_entries(data, &template, &look, cx)?;
        self.write_end(data, &look, cx)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(std::future::ready(self.handle(event, state, cx)))
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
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
            .finish_non_exhaustive()
    }
}
