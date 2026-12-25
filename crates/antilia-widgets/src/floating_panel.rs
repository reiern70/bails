//! The floating panel (#414): a panel with a title and a close link shown over its container, over the page or where its
//! element is, which a handler opens and closes, as Advanced Widgets' `FloatingPanel`.
//!
//! Whether it is open is kept in the page state, in a [`DialogState`] the panel reads through a lens, as a
//! [`Dialog`](crate::Dialog)'s: a handler opens it with [`DialogState::open`] and closes it with [`DialogState::close`].
//! Closed, its element is written empty and hidden. Open, its element is the frame: a veil over its container, the
//! nearest positioned ancestor, or over the page ([`Placement`]), and a window holding the panel in Advanced Widgets'
//! markup, drawn by its `floating-panel.css`: the header with the title, the body with the template's body, and the
//! close link, which works without JavaScript, as does the panel's event `close`, and runs the panel's [`on_close`](FloatingPanel::on_close) handler.
//!
//! In the browser, dragging the header moves the panel, Escape closes it unless something in it was changed, with the
//! rules of the [tabs](crate::tabs#closing), and it takes the focus when it opens; a panel shown [`Inline`](Placement::Inline) has no veil and does none of the three.

use std::fmt;

use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::{
    Args, BoxFuture, Child, Children, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup, Model,
    RenderContext, Result, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::dialog::DialogState;
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The event of the close link.
pub const CLOSE_EVENT: &str = "close";

/// The attribute of the element of a panel the user moves by its header.
pub const DRAGGABLE: &str = "data-antilia-floating-draggable";

const CROSS: &str = r#"<svg aria-hidden="true" viewBox="0 0 16 16"><path d="M3.5 3.5l9 9M12.5 3.5l-9 9"/></svg>"#;

/// The frame's style sheet, `floating_panel.css`, this crate's own: the veil and the window.
pub(crate) static FRAME_CSS: Asset = Asset::new(
    "widgets/floating-frame.css",
    "text/css; charset=utf-8",
    include_bytes!("floating_panel.css"),
);

type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// The key of the text that titles a panel.
type TitleKey<S> = Box<dyn Fn(&S) -> (&'static str, Args) + Send + Sync>;

/// Where a [`FloatingPanel`] is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    /// Over its container, the nearest positioned ancestor, at its top.
    #[default]
    Container,
    /// Over the page, in the middle of the browser's window.
    Page,
    /// Where its element is, as wide as it, without a veil: no modal dialog, but a part of the page.
    Inline,
}

/// A panel over its container, over the page or in it, open as the [`DialogState`] its lens reaches says.
pub struct FloatingPanel<S, L, M, C = ()> {
    state: L,
    title: M,
    title_key: Option<TitleKey<S>>,
    placement: Box<dyn Fn(&S) -> Placement + Send + Sync>,
    closable: bool,
    draggable: bool,
    on_close: Option<Handler<S>>,
    children: C,
}

impl<S, L, M> FloatingPanel<S, L, M> {
    /// A panel open as the state `state` reaches says, its title as `title` reads it from the page state, written
    /// escaped; over its container, closable and draggable.
    pub fn new(state: L, title: M) -> Self {
        Self {
            state,
            title,
            title_key: None,
            placement: Box::new(|_| Placement::Container),
            closable: true,
            draggable: true,
            on_close: None,
            children: (),
        }
    }
}

impl<S, L, M, C> FloatingPanel<S, L, M, C> {
    /// The same panel with the components of its template's body.
    pub fn with_children<D>(self, children: D) -> FloatingPanel<S, L, M, D> {
        FloatingPanel {
            state: self.state,
            title: self.title,
            title_key: self.title_key,
            placement: self.placement,
            closable: self.closable,
            draggable: self.draggable,
            on_close: self.on_close,
            children,
        }
    }

    /// The same panel, titled by the text whose key and arguments `key` reads, found as its own component finds texts.
    pub(crate) fn title_key(mut self, key: impl Fn(&S) -> (&'static str, Args) + Send + Sync + 'static) -> Self {
        self.title_key = Some(Box::new(key));
        self
    }

    /// The same panel, shown where `placement` reads from the page state.
    pub fn placement(mut self, placement: impl Fn(&S) -> Placement + Send + Sync + 'static) -> Self {
        self.placement = Box::new(placement);
        self
    }

    /// The same panel, with a close link in its header or without.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// The same panel, moved by its header or not.
    pub fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    /// The same panel, running `handler` once its close link closed it.
    pub fn on_close(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_close = Some(Box::new(handler));
        self
    }
}

impl<S, L, M, C> WithChildren for FloatingPanel<S, L, M, C> {
    type Children = C;
}

impl<S, L, M, C> FloatingPanel<S, L, M, C>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
    M: Model<S, Value = String>,
    C: Children<S>,
{
    fn write_close(&self, cx: &mut RenderContext<'_>, look: &Look) {
        let url = cx.event_url(CLOSE_EVENT);
        let link = cx.link_url(CLOSE_EVENT);
        let label = cx
            .text("antilia-floating-panel-close")
            .unwrap_or_else(|_| "Close".to_owned());
        let out = cx.out();
        out.markup("<a");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_CLOSE]));
        out.attribute("href", &link);
        out.attribute("data-bails-on-click", if link == url { url.as_str() } else { "" });
        out.attribute("role", "button");
        out.attribute("aria-label", &label);
        out.attribute("title", &label);
        out.markup(">");
        out.markup(CROSS);
        out.markup("</a>");
    }
}

impl<S, L, M, C> Component<S> for FloatingPanel<S, L, M, C>
where
    S: Send + Sync,
    L: Lens<S, Target = DialogState>,
    M: Model<S, Value = String>,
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
        let Some(id) = cx.markup_id(markup).filter(|_| markup.has_body()) else {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a FloatingPanel needs an element with a body, at {}", markup.location()),
            ));
        };
        let closable = self.closable && cx.is_enabled();
        if closable {
            let url = cx.event_url(CLOSE_EVENT);
            cx.set_attribute(format!("{}{CLOSE_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        let open = self.state.get(state).is_some_and(DialogState::is_open);
        if !open {
            cx.set_flag("hidden");
            cx.open_tag(markup);
            cx.close_tag(markup);
            return Ok(());
        }
        let look = Look::around(cx);
        let placement = (self.placement)(state);
        let frame = match placement {
            Placement::Container => "antilia-floating-overlay",
            Placement::Page => "antilia-floating-overlay antilia-floating-overlay-page",
            Placement::Inline => "antilia-floating-inline",
        };
        let overlay = placement != Placement::Inline;
        cx.append_attribute("class", frame, " ");
        if self.draggable && overlay {
            cx.set_attribute(DRAGGABLE, "true");
        }
        cx.open_tag(markup);
        let text = match &self.title_key {
            Some(key) => {
                let (key, args) = key(state);
                cx.text_with(key, &args)?
            }
            None => self.title.get(state),
        };
        let title = format!("{id}-title");
        let out = cx.out();
        if overlay {
            out.markup(r#"<div class="antilia-floating-overlay-veil"></div>"#);
            out.markup(r#"<div class="antilia-floating-overlay-window" role="dialog" aria-modal="true""#);
        } else {
            out.markup(r#"<div role="group""#);
        }
        out.attribute("aria-labelledby", &title);
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL]));
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_HEADER]));
        out.markup("><span");
        out.attribute("id", &title);
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_TITLE]));
        out.markup(">");
        out.text(&text);
        out.markup("</span></div><div");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_BODY]));
        out.markup(">");
        cx.render_body(markup, &self.children, state)?;
        cx.out().markup("</div>");
        if closable {
            self.write_close(cx, &look);
        }
        cx.out().markup("</div></div>");
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let open = self.state.get(state).is_some_and(DialogState::is_open);
        open.then(|| child_of(markup, &self.children, id)).flatten()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        if self.state.get(state).is_some_and(DialogState::is_open) {
            for_each_child_of(markup, &self.children, visit)?;
        }
        Ok(())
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
        let result = if event.name() != CLOSE_EVENT || !self.closable {
            Err(Error::new(
                ErrorKind::NotFound,
                format!("this FloatingPanel takes no `{}` events", event.name()),
            ))
        } else {
            match self.state.get_mut(state).filter(|panel| panel.is_open()) {
                Some(panel) => {
                    let path = cx.path().to_string();
                    panel.close(cx, path);
                    if let Some(handler) = &self.on_close {
                        handler(state, cx);
                    }
                }
                None => cx.keep_page(),
            }
            Ok(())
        };
        Box::pin(std::future::ready(result))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::FLOATING_PANEL_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::FLOATING_PANEL_CSS,
            &FRAME_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, L, M, C> fmt::Debug for FloatingPanel<S, L, M, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FloatingPanel")
            .field("closable", &self.closable)
            .field("draggable", &self.draggable)
            .finish_non_exhaustive()
    }
}
