//! Drag and drop (#1859): a component the user drags, and one that takes what is dropped on it, or beside it, as the
//! cards of a board or the widgets of a dashboard.
//!
//! ```
//! use antilia_widgets::DragExt;
//! use antilia_widgets::drag::Side;
//! use bails::{Component, Container};
//!
//! struct Board {
//!     cards: Vec<u32>,
//! }
//!
//! impl Board {
//!     /// Moves the card `moved` before or after the card `to`.
//!     fn place(&mut self, moved: u32, side: Side, to: u32) {
//!         if moved == to || !self.cards.contains(&moved) || !self.cards.contains(&to) {
//!             return;
//!         }
//!         self.cards.retain(|card| *card != moved);
//!         let at = self.cards.iter().position(|card| *card == to).unwrap_or(0);
//!         self.cards.insert(at + usize::from(side == Side::After), moved);
//!     }
//! }
//!
//! /// A card, a row of a `ListView`: dragged by its own id, it takes others before and after it.
//! fn card(id: u32) -> impl Component<Board> {
//!     Container::empty().draggable(id).on_drop_beside(move |board: &mut Board, moved, side, cx| {
//!         if let Ok(moved) = moved.parse() {
//!             board.place(moved, side, id);
//!             cx.add_path("cards");
//!         }
//!     })
//! }
//!
//! /// Where a card is dropped to leave the board.
//! fn bin() -> impl Component<Board> {
//!     Container::empty().on_drop(|board: &mut Board, moved, cx| {
//!         board.cards.retain(|card| card.to_string() != moved);
//!         cx.add_path("cards");
//!     })
//! }
//! # let _ = (card(1), bin());
//! ```
//!
//! Its module `drag.js` uses the browser's own drag and drop, and shows with the classes of `drag.css` what is dragged
//! and where it would go; `--antilia-drop-color` is their color. Nothing moves in the page until the handler renders
//! it. Of places inside one another, the innermost takes what is dropped, so a list takes with
//! [`on_drop`](DragExt::on_drop) what is dropped on none of its elements, or when it is empty.
//!
//! **The id comes from the browser**, which could send any, of another list too: a handler looks for it among what the
//! user may move, as for any other input.
//!
//! It needs JavaScript and a mouse: the browsers of most phones drag nothing, and nor does a keyboard. Give another
//! way, such as links that move an element up and down.

use std::borrow::Cow;
use std::fmt;

use bails::asset::Asset;
use bails::behavior::{Behavior, Tag};
use bails::{Component, ComponentExt, Decorated, Error, ErrorKind, Event, EventContext, Head, Result};

use crate::modules;

/// The event of an element left on a place, with [`ID_FIELD`] and, of one that goes beside it, [`SIDE_FIELD`].
pub const DROP_EVENT: &str = "antilia-drop";

/// The field of the id of what was dropped.
pub const ID_FIELD: &str = "id";

/// The field of the [`Side`] it was dropped on, `before` or `after`.
pub const SIDE_FIELD: &str = "side";

/// The most bytes an id has.
pub const MOST_ID: usize = 200;

/// The attribute of an element the user drags: its id.
pub(crate) const DRAG_ATTRIBUTE: &str = "data-antilia-drag";

/// The attribute of an element others are dropped on: [`ON`] or `beside`.
pub(crate) const DROP_ATTRIBUTE: &str = "data-antilia-drop";

/// The [`DROP_ATTRIBUTE`] of an element that takes others on it.
pub(crate) const ON: &str = "on";

/// The style sheet of what is dragged.
pub(crate) static DRAG_CSS: Asset = Asset::new(
    "widgets/drag.css",
    "text/css; charset=utf-8",
    include_bytes!("drag.css"),
);

/// Asks for the module and the style sheet.
pub(crate) fn head(head: &mut Head<'_>) {
    head.script(modules::DRAG_JS.url());
    head.style(DRAG_CSS.url());
}

/// The side of an element another was dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Before it in the page's order: above it, or to its left where elements stand in a line, its right in a
    /// language written from the right.
    Before,
    /// After it.
    After,
}

/// What makes a component one the user drags: [`DragExt::draggable`].
struct Draggable(String);

impl<S> Behavior<S> for Draggable {
    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        self::head(head);
        Ok(())
    }

    fn tag(&self, _state: &S, tag: &mut Tag<'_, '_>) -> Result<()> {
        if self.0.is_empty() || self.0.len() > MOST_ID {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the id of what is dragged has 1 to {MOST_ID} bytes, not {}",
                    self.0.len()
                ),
            ));
        }
        if tag.context().is_enabled() {
            tag.set(DRAG_ATTRIBUTE, &self.0).set("draggable", "true");
        }
        Ok(())
    }
}

/// What makes a component take what is dropped: [`DragExt::on_drop`] and [`DragExt::on_drop_beside`].
struct Place<H> {
    beside: bool,
    handler: H,
}

impl<S, H> Behavior<S> for Place<H>
where
    H: Fn(&mut S, &str, Side, &mut EventContext<'_>) + Send + Sync,
{
    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        self::head(head);
        Ok(())
    }

    fn tag(&self, _state: &S, tag: &mut Tag<'_, '_>) -> Result<()> {
        if tag.context().is_enabled() {
            tag.set(DROP_ATTRIBUTE, if self.beside { "beside" } else { ON });
        }
        Ok(())
    }

    fn events(&self) -> Cow<'static, str> {
        Cow::Borrowed(DROP_EVENT)
    }

    fn on_event(&self, _event: &Event, state: &mut S, cx: &mut EventContext<'_>) {
        let field = |name| cx.param::<String>(name).ok().flatten();
        let side = match field(SIDE_FIELD).as_deref() {
            Some("after") => Side::After,
            Some("before") => Side::Before,
            None if !self.beside => Side::After,
            _ => return,
        };
        // An id longer than one may be, or none, is no element's.
        if let Some(id) = field(ID_FIELD).filter(|id| !id.is_empty() && id.len() <= MOST_ID) {
            (self.handler)(state, &id, side, cx);
        }
    }
}

/// Has any component be dragged, or take what is dropped (#1859): see the [module](self).
pub trait DragExt<S>: Component<S> + Sized {
    /// The same component, whose element the user drags; the handler of the place it is dropped on gets `id`, of 1 to
    /// [`MOST_ID`] bytes. Disabled, it is not dragged.
    fn draggable(self, id: impl ToString) -> Decorated<S, Self, true>
    where
        S: 'static,
    {
        self.with_behavior(Draggable(id.to_string()))
    }

    /// The same component, which runs `handler` with the id of the [`draggable`](Self::draggable) element dropped on
    /// it. The id comes from the browser: check it.
    fn on_drop<H>(self, handler: H) -> Decorated<S, Self, true>
    where
        S: 'static,
        H: Fn(&mut S, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.with_behavior(Place {
            beside: false,
            handler: move |state: &mut S, id: &str, _: Side, cx: &mut EventContext<'_>| handler(state, id, cx),
        })
    }

    /// The same component, an element of a list, which runs `handler` with the id of the
    /// [`draggable`](Self::draggable) element dropped before it or after it, from its list or another. The id comes
    /// from the browser: check it.
    fn on_drop_beside<H>(self, handler: H) -> Decorated<S, Self, true>
    where
        S: 'static,
        H: Fn(&mut S, &str, Side, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        self.with_behavior(Place { beside: true, handler })
    }
}

impl<S, C: Component<S>> DragExt<S> for C {}

impl fmt::Debug for Draggable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Draggable").field(&self.0).finish()
    }
}
