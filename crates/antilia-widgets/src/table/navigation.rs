//! What a table shows around its rows as Advanced Widgets' grids do (#411): its navigation at the top, the bottom or
//! both, with the rows a page shows, the links of its pages, its actions and how many rows are selected; the bar
//! that offers to select every row once a page's are; and its body of a height, under its header.

use std::borrow::Cow;

use bails::{BoxFuture, EventContext};
use serde::{Deserialize, Serialize};

use crate::icon::Icon;

/// Where a table shows a bar of its own: its navigation, or the bar of its selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Above the headers.
    #[default]
    Top,
    /// Below the rows.
    Bottom,
    /// Above the headers and below the rows.
    Both,
}

impl Place {
    /// Whether the bar is above the headers.
    pub fn top(self) -> bool {
        self != Self::Bottom
    }

    /// Whether the bar is below the rows.
    pub fn bottom(self) -> bool {
        self != Self::Top
    }
}

/// The height of a table's body, the rows between its header and its footer, which scroll under the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyHeight {
    /// So many pixels.
    Pixels(u16),
    /// So many hundredths of the height of the table's parent.
    Parent(u16),
    /// So many hundredths of the height of the window.
    Window(u16),
}

impl BodyHeight {
    /// The highest number of each unit.
    const MOST: u16 = 9999;

    /// The height as the table's module reads it, `data-dt-body-height`: `320px`, `100%` or `80vh`.
    pub fn value(self) -> String {
        let (number, unit) = match self {
            Self::Pixels(number) => (number, "px"),
            Self::Parent(number) => (number, "%"),
            Self::Window(number) => (number, "vh"),
        };
        format!("{}{unit}", number.clamp(1, Self::MOST))
    }
}

/// An action of the whole table, an icon in its navigation with its label as its tooltip: «New user», say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolbarAction {
    name: Cow<'static, str>,
    label: Cow<'static, str>,
    icon: Icon,
    last: bool,
}

impl ToolbarAction {
    /// The action `name`, whose label is the page's text `label`, drawn as `icon`.
    pub fn new(name: impl Into<Cow<'static, str>>, label: impl Into<Cow<'static, str>>, icon: Icon) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            icon,
            last: false,
        }
    }

    /// The same action, after the table's column chooser and exports rather than before them.
    pub fn last(mut self) -> Self {
        self.last = true;
        self
    }

    /// Whether it is after the table's column chooser and exports.
    pub fn is_last(&self) -> bool {
        self.last
    }

    /// The action's name, which its link sends.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The key of the action's label among the page's texts.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The action's icon.
    pub fn icon(&self) -> Icon {
        self.icon
    }
}

/// A plus, the icon of an action that adds a row.
pub const PLUS: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M12 5v14 \
     M5 12h14\"></path></svg>",
);

/// A pencil, the icon of a row's action that edits it.
pub const PENCIL: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M4.5 19.5h4l11-11-4-4-11 \
     11z M14 6l4 4\"></path></svg>",
);

/// An arrow down onto a line, the icon of a row's action that downloads a file.
pub const DOWNLOAD: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M12 3v12 M7 10l5 \
     5 5-5 M5 20h14\"></path></svg>",
);

/// A grid of columns, the icon of the column chooser.
pub(super) const COLUMNS: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\"><path \
     fill=\"currentColor\" d=\"M3 4h18v16H3zm2 2v12h4V6zm6 0v12h2V6zm4 0v12h4V6z\"></path></svg>",
);

/// A bin, the icon of a row's action that deletes it.
pub const BIN: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M4 7h16 \
     M9 7V4h6v3 M6 7l1 13h10l1-13 M10 11v6 M14 11v6\"></path></svg>",
);

/// The handler of a change the user made to a table.
pub(super) type TableHandler<S> = dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync;

/// The handler of an action of the whole table, which may wait for what it does.
pub(super) type ToolbarHandler<S> =
    dyn for<'a, 'c> Fn(&'a mut S, &'a mut EventContext<'c>) -> BoxFuture<'a, ()> + Send + Sync;

/// How a table navigates and selects beyond its first page and its rows: see the [module](self).
pub(super) struct Navigating<S> {
    /// The rows a page may show, which the user chooses among; none for no choice.
    pub(super) choices: Vec<u64>,
    pub(super) place: Place,
    pub(super) toolbar: Vec<(ToolbarAction, Box<ToolbarHandler<S>>)>,
    /// Whether the navigation says how many rows are selected.
    pub(super) count: bool,
    /// The icon of the button that clears the selection.
    pub(super) clear_icon: Icon,
    /// Whether the selection is cleared when the table shows another page.
    pub(super) clear_on_turn: bool,
    /// Where the bar of the selection is, if the table has one.
    pub(super) bar: Option<Place>,
    /// How many links of the pages around the one shown the navigator has.
    pub(super) page_links: u64,
    /// Whether the navigator is shown also for one page or none.
    pub(super) navigator_always: bool,
    pub(super) on_selection: Option<Box<TableHandler<S>>>,
    pub(super) on_navigation: Option<Box<TableHandler<S>>>,
    pub(super) on_columns: Option<Box<TableHandler<S>>>,
    pub(super) on_columns_resized: Option<Box<TableHandler<S>>>,
    pub(super) height: Option<BodyHeight>,
    /// Whether the table is veiled while its calls run, and its rows alone while theirs do.
    pub(super) veil: bool,
    pub(super) rows_veil: bool,
}

impl<S> Default for Navigating<S> {
    fn default() -> Self {
        Self {
            choices: Vec::new(),
            place: Place::Top,
            toolbar: Vec::new(),
            count: false,
            clear_icon: BIN,
            clear_on_turn: false,
            bar: None,
            page_links: PAGE_LINKS,
            navigator_always: false,
            on_selection: None,
            on_navigation: None,
            on_columns: None,
            on_columns_resized: None,
            height: None,
            veil: true,
            rows_veil: true,
        }
    }
}

/// The links of pages a navigator has unless the page sets another number.
const PAGE_LINKS: u64 = 10;

/// The most links of pages a navigator may have.
pub(super) const MAX_PAGE_LINKS: u64 = 100;

/// The pages whose links the navigation shows, of `pages` with `page` shown: `links` at most, around it.
pub(super) fn pages_around(page: u64, pages: u64, links: u64) -> std::ops::Range<u64> {
    let first = page.saturating_sub(links / 2).min(pages.saturating_sub(links));
    first..pages.min(first.saturating_add(links))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_links_of_pages_are_around_the_one_shown() {
        assert_eq!(pages_around(0, 3, 10), 0..3);
        assert_eq!(pages_around(0, 36, 10), 0..10);
        assert_eq!(pages_around(7, 36, 10), 2..12);
        assert_eq!(pages_around(35, 36, 10), 26..36);
        assert_eq!(pages_around(0, 0, 10), 0..0);
        assert_eq!(pages_around(7, 36, 3), 6..9);
        assert_eq!(pages_around(7, 36, 0), 7..7);
    }

    #[test]
    fn a_height_is_written_in_its_unit_within_four_digits() {
        assert_eq!(BodyHeight::Pixels(320).value(), "320px");
        assert_eq!(BodyHeight::Parent(100).value(), "100%");
        assert_eq!(BodyHeight::Window(80).value(), "80vh");
        assert_eq!(BodyHeight::Pixels(0).value(), "1px");
        assert_eq!(BodyHeight::Pixels(u16::MAX).value(), "9999px");
    }
}
