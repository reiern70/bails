//! The collapsible panel (#415): a title that folds and unfolds its body, with actions in its header.

use std::fmt;

use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::components::LabelValue;
use bails::{
    BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Model,
    RenderContext, Result, WithChildren,
};

use crate::look::{Look, Part};
use crate::{assets, modules};

/// The event a remembering panel's element sends when the user expanded or collapsed it, with [`OPEN_FIELD`].
pub const TOGGLE_EVENT: &str = "toggle";

/// The field of a toggle: whether the panel is expanded.
pub const OPEN_FIELD: &str = "open";

/// The `bails:id` of the element in the panel's body holding its header's actions, a [`CollapsibleActions`].
pub const ACTIONS: &str = "actions";

const EXPANDED: &str = "data-antilia-expanded";

type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A `<details>` whose title folds and unfolds its body, expanded as the `bool` its lens reaches says.
pub struct CollapsiblePanel<S, L, M, C = ()> {
    expanded: L,
    title: M,
    remember: bool,
    on_toggle: Option<Handler<S>>,
    children: C,
}

impl<S, L, M> CollapsiblePanel<S, L, M> {
    /// A panel expanded as the `bool` `expanded` reaches says, its title as `title` reads it from the page state: what a
    /// [`Label`](bails::Label) shows, as a string or a [`Text`](bails::Text) in the page's language (#1854).
    pub fn new(expanded: L, title: M) -> Self {
        Self {
            expanded,
            title,
            remember: false,
            on_toggle: None,
            children: (),
        }
    }
}

impl<S, L, M, C> CollapsiblePanel<S, L, M, C> {
    /// The same panel with the components of its template's body.
    pub fn with_children<D>(self, children: D) -> CollapsiblePanel<S, L, M, D> {
        CollapsiblePanel {
            expanded: self.expanded,
            title: self.title,
            remember: self.remember,
            on_toggle: self.on_toggle,
            children,
        }
    }

    /// The same panel, whose browser reports each toggle into the page state, so it keeps the user's choice.
    pub fn remember(mut self) -> Self {
        self.remember = true;
        self
    }

    /// The same panel, running `handler` once a toggle the browser reported is in the state.
    pub fn on_toggle(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl<S, L, M, C> WithChildren for CollapsiblePanel<S, L, M, C> {
    type Children = C;
}

struct Body<'a, S>(&'a dyn Children<S>);

impl<S> Children<S> for Body<'_, S> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        if id == ACTIONS { Some(&Absent) } else { self.0.get(id) }
    }
}

struct Absent;

impl<S> Component<S> for Absent {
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

    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn is_visible(&self, _state: &S) -> bool {
        false
    }
}

impl<S, L, M, C> Component<S> for CollapsiblePanel<S, L, M, C>
where
    S: Send + Sync,
    L: Lens<S, Target = bool>,
    M: Model<S>,
    M::Value: LabelValue,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(id) = cx.markup_id(markup).filter(|_| markup.element().is_some()) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a CollapsiblePanel needs an element of its own, at {}",
                    markup.location()
                ),
            ));
        };
        let expanded = self.expanded.get(state).copied().unwrap_or_default();
        let title = self.title.get(state).into_label(cx)?;
        let look = Look::around(cx);
        cx.append_attribute("class", &look.classes(&[Part::COLLAPSIBLE_FRAME]), " ");
        let remembered = self.remember && cx.is_enabled();
        if remembered {
            let url = cx.event_url(TOGGLE_EVENT);
            // The user goes on while the server hears of a toggle: the page is neither busy nor veiled (#487).
            cx.set_ajax_attributes(TOGGLE_EVENT, bails::ajax::AjaxAttributes::new().no_veil());
            cx.set_attribute(format!("{}{TOGGLE_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<details");
        out.attribute("class", &look.classes(&[Part::COLLAPSIBLE]));
        if expanded {
            out.markup(" open=\"\"");
        }
        if remembered {
            out.attribute(EXPANDED, if expanded { "true" } else { "false" });
        }
        out.markup("><summary");
        out.attribute("id", &format!("{id}-title"));
        out.attribute("class", &look.classes(&[Part::COLLAPSIBLE_TITLE]));
        out.markup(">");
        out.text(&title);
        out.markup("</summary><div");
        out.attribute("class", &look.classes(&[Part::COLLAPSIBLE_BODY]));
        out.markup(">");
        cx.render_body(markup, &Body(&self.children), state)?;
        cx.out().markup("</div></details>");
        if let (Some(actions), Some(component)) = (markup.find(ACTIONS), self.children.get(ACTIONS)) {
            cx.render_child(ACTIONS, component, actions, state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = if event.name() != TOGGLE_EVENT || !self.remember {
            Err(Error::new(
                ErrorKind::NotFound,
                format!("this CollapsiblePanel takes no `{}` events", event.name()),
            ))
        } else {
            cx.param::<bool>(OPEN_FIELD).and_then(|open| {
                let open =
                    open.ok_or_else(|| Error::new(ErrorKind::BadRequest, format!("a toggle has no `{OPEN_FIELD}`")))?;
                cx.keep_page();
                let changed = self.expanded.get_mut(state).filter(|expanded| **expanded != open);
                if let Some(expanded) = changed {
                    *expanded = open;
                    if let Some(handler) = &self.on_toggle {
                        handler(state, cx);
                    }
                }
                Ok(())
            })
        };
        Box::pin(std::future::ready(result))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        if self.remember {
            head.script(modules::COLLAPSIBLE_JS.url());
        }
        for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &assets::COLLAPSIBLE_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, L, M, C> fmt::Debug for CollapsiblePanel<S, L, M, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollapsiblePanel").finish_non_exhaustive()
    }
}

/// The header's actions of a [`CollapsiblePanel`], outside its `<summary>`: the element of the `bails:id` [`ACTIONS`].
pub struct CollapsibleActions<C> {
    children: C,
}

impl<C> CollapsibleActions<C> {
    /// The actions, the components of the element's body.
    pub fn new(children: C) -> Self {
        Self { children }
    }
}

impl<C> WithChildren for CollapsibleActions<C> {
    type Children = C;
}

impl<S: Send + Sync, C: Children<S>> Component<S> for CollapsibleActions<C> {
    fn deaf() -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as bails::Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as bails::Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as bails::Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let look = Look::around(cx);
        cx.append_attribute("class", &look.classes(&[Part::COLLAPSIBLE_ACTIONS]), " ");
        cx.render_element(markup, &self.children, state)
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }
}

impl<C> fmt::Debug for CollapsibleActions<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollapsibleActions").finish_non_exhaustive()
    }
}
