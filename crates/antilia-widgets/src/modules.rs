//! The widgets' own modules (#229): the browser side Bails writes itself for the widgets the server renders, built from
//! `widgets/src/` by `widgets/scripts/build.mjs` into `modules/`, and committed, so building this crate needs no Node.
//! Each is one ES module that stands alone; the page loads it as a head item of its widget's component.

use bails::asset::Asset;

/// `modules/autocomplete.js`: the auto-completes' search at their resource as the user types, their lists, opened,
/// placed and closed, their keys, and the choices written into their `<input>`s as chips.
pub(crate) static AUTOCOMPLETE_JS: Asset = Asset::new(
    "widgets/modules/autocomplete.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/autocomplete.js"),
);

/// `modules/breadcrumb.js`: the button of a collapsed trail, which shows the crumbs hidden.
pub(crate) static BREADCRUMB_JS: Asset = Asset::new(
    "widgets/modules/breadcrumb.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/breadcrumb.js"),
);

/// `modules/button.js`: busy buttons ignore clicks, and one of `data-antilia-busy="call"` is busy while it calls.
pub(crate) static BUTTON_JS: Asset = Asset::new(
    "widgets/modules/button.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/button.js"),
);

/// `modules/clipboard.js`: the copy buttons' copying, on a click or a double click, their check mark and their word
/// to screen readers: the module of `@antilia/rendered` with Bails' adapter.
pub(crate) static CLIPBOARD_JS: Asset = Asset::new(
    "widgets/modules/clipboard.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/clipboard.js"),
);

/// `modules/collapsible.js`: the toggles of the collapsible panels that remember them, sent to the server.
pub(crate) static COLLAPSIBLE_JS: Asset = Asset::new(
    "widgets/modules/collapsible.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/collapsible.js"),
);

/// `modules/data-table.js`: the data tables' actions, sent as their elements are clicked or their checkboxes change,
/// the indeterminate checkbox of the rows shown, the next rows of an infinite table loaded as its end comes into sight,
/// the focus given back after an update, and the call that scrolls a table back into sight.
pub(crate) static DATA_TABLE_JS: Asset = Asset::new(
    "widgets/modules/data-table.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/data-table.js"),
);

/// `modules/columns.js`: the columns of the data tables moved by their handles and resized by their edges, with a
/// pointer or the keys, the moves and the widths sent to the server (#410).
pub(crate) static COLUMNS_JS: Asset = Asset::new(
    "widgets/modules/columns.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/columns.js"),
);

/// `modules/date-picker.js`: the date pickers' calendars, drawn, opened, placed and closed, their keys, the dates
/// typed into their boxes, and the date chosen written into their `<input>`s: the module of `@antilia/rendered` with
/// Bails' adapter.
pub(crate) static DATE_PICKER_JS: Asset = Asset::new(
    "widgets/modules/date-picker.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/date-picker.js"),
);

/// `modules/desktop.js`: the windows of the desktops moved, resized, stacked, minimized, maximized, folded and closed,
/// their taskbars, menus and panes, and what the user changed sent to the server (#418).
pub(crate) static DESKTOP_JS: Asset = Asset::new(
    "widgets/modules/desktop.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/desktop.js"),
);

/// `modules/dialog.js`: the dialogs' focus, kept in the one on top and given back as it closes, their closing by
/// Escape, their cross and their backdrop, moved by their header and folded: the module of `@antilia/rendered` with
/// Bails' adapter.
pub(crate) static DIALOG_JS: Asset = Asset::new(
    "widgets/modules/dialog.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/dialog.js"),
);

/// `modules/drag.js`: what the user drags, and the places it is dropped on.
pub(crate) static DRAG_JS: Asset = Asset::new(
    "widgets/modules/drag.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/drag.js"),
);

/// `modules/dropdown.js`: the drop-downs' lists, opened, placed, filtered and closed, their keys, and the choice written
/// into their `<select>`s.
/// `modules/file-picker.js`: the file pickers' files chosen, dropped, listed, taken out and checked against their
/// limits, the bars of the uploads, and the fields that upload to their resource with their guard (#407).
pub(crate) static FILE_PICKER_JS: Asset = Asset::new(
    "widgets/modules/file-picker.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/file-picker.js"),
);
/// `modules/floating-panel.js`: the floating panels moved by their headers, closed by Escape, and focused when opened.
pub(crate) static FLOATING_PANEL_JS: Asset = Asset::new(
    "widgets/modules/floating-panel.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/floating-panel.js"),
);

pub(crate) static DROPDOWN_JS: Asset = Asset::new(
    "widgets/modules/dropdown.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/dropdown.js"),
);

/// `modules/infinite-list.js`: the infinite lists' next entries as their end comes into sight, their actions and keys.
pub(crate) static INFINITE_LIST_JS: Asset = Asset::new(
    "widgets/modules/infinite-list.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/infinite-list.js"),
);

/// `modules/menu.js`: the menu's drop-downs and submenus, opened, placed and closed, and its keys: the module of
/// `@antilia/rendered` with Bails' adapter.
pub(crate) static MENU_JS: Asset = Asset::new(
    "widgets/modules/menu.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/menu.js"),
);

/// `modules/notifications.js`: the notifications' countdowns, their closing and the calls that show one: the module of
/// `@antilia/rendered` with Bails' adapter.
pub(crate) static NOTIFICATIONS_JS: Asset = Asset::new(
    "widgets/modules/notifications.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/notifications.js"),
);

/// `modules/page-loading-veil.js`: lifts the page's veil once its modules have started (#420).
pub(crate) static PAGE_LOADING_VEIL_JS: Asset = Asset::new(
    "widgets/modules/page-loading-veil.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/page-loading-veil.js"),
);

/// `modules/palette.js`: the palettes' choices moved by their buttons, keys and drags, their filter, their pages and the
/// choice written into their `<select>`s: the module of `@antilia/rendered` with Bails' adapter.
pub(crate) static PALETTE_JS: Asset = Asset::new(
    "widgets/modules/palette.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/palette.js"),
);

/// `modules/scrollbar.js`: the scroll bars of the elements of `data-antilia-scrollbar`, of the first element of a
/// `div.antilia-scrollbar` and of the data tables' bodies of a height, drawn, dragged and paged, and the call that
/// scrolls one: the module of `@antilia/rendered` with Bails' adapter (#329).
pub(crate) static SCROLLBAR_JS: Asset = Asset::new(
    "widgets/modules/scrollbar.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/scrollbar.js"),
);

/// `modules/split-panel.js`: the split panels' sizes, their dividers' drags, keys and buttons, and what they send.
pub(crate) static SPLIT_PANEL_JS: Asset = Asset::new(
    "widgets/modules/split-panel.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/split-panel.js"),
);

/// `modules/tabs.js`: the tabs' choice in place, their keys, and the menu of all tabs: the module of
/// `@antilia/rendered` with Bails' adapter.
pub(crate) static TABS_JS: Asset = Asset::new(
    "widgets/modules/tabs.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/tabs.js"),
);

/// `modules/uploader.js`: the upload fields' files sent in pieces over tus, which pause, resume, try again and go on
/// after a reload; their picker, the file dialog and the files dropped; and their list, its progress and its question.
pub(crate) static UPLOADER_JS: Asset = Asset::new(
    "widgets/modules/uploader.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/uploader.js"),
);

/// `modules/code-editor.js`: the code editors drawn by CodeMirror 6, and the text and the view they send.
pub(crate) static CODE_EDITOR_JS: Asset = Asset::new(
    "widgets/modules/code-editor.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/code-editor.js"),
);

/// `modules/rich-text-editor.js`: the rich text editors drawn by Tiptap 3 on ProseMirror, their toolbars, and the
/// text and the state they send.
pub(crate) static RICH_TEXT_EDITOR_JS: Asset = Asset::new(
    "widgets/modules/rich-text-editor.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/rich-text-editor.js"),
);

/// `modules/popover.js`: the popovers shown in the top layer at their trigger, placed, and closed by their cross,
/// Escape, a press outside or their trigger.
pub(crate) static POPOVER_JS: Asset = Asset::new(
    "widgets/modules/popover.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/popover.js"),
);

/// `modules/question.js`: the clicks held until the user confirmed them in a dialog.
pub(crate) static QUESTION_JS: Asset = Asset::new(
    "widgets/modules/question.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/question.js"),
);

/// `modules/resizable.js`: the handles of the resizable elements, their drags and keys, and the sizes they send.
pub(crate) static RESIZABLE_JS: Asset = Asset::new(
    "widgets/modules/resizable.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/resizable.js"),
);

/// `modules/theme-editor.js`: the values the browser computes for the theme a theme editor starts from, when the
/// server does not read them, sent to the editor (#479).
pub(crate) static THEME_EDITOR_JS: Asset = Asset::new(
    "widgets/modules/theme-editor.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/theme-editor.js"),
);

/// `modules/time-field.js`: the time of the time fields' clocks written into their `<input>`s (#370).
pub(crate) static TIME_FIELD_JS: Asset = Asset::new(
    "widgets/modules/time-field.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/time-field.js"),
);

/// `modules/tree.js`: the trees' toggles, selection and actions, their keys, the indent of their nodes, and the
/// children of a JSON tree's branch built from its template.
pub(crate) static TREE_JS: Asset = Asset::new(
    "widgets/modules/tree.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/tree.js"),
);

/// `modules/tree-grid.js`: the tree grids' toggles and selection by Ajax, their keys, and the indent of their rows.
pub(crate) static TREE_GRID_JS: Asset = Asset::new(
    "widgets/modules/tree-grid.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/tree-grid.js"),
);

/// All of them.
pub(crate) static ALL: &[&Asset] = &[
    &AUTOCOMPLETE_JS,
    &BREADCRUMB_JS,
    &BUTTON_JS,
    &CLIPBOARD_JS,
    &CODE_EDITOR_JS,
    &COLLAPSIBLE_JS,
    &FLOATING_PANEL_JS,
    &COLUMNS_JS,
    &DATA_TABLE_JS,
    &DATE_PICKER_JS,
    &DESKTOP_JS,
    &DIALOG_JS,
    &DRAG_JS,
    &DROPDOWN_JS,
    &FILE_PICKER_JS,
    &INFINITE_LIST_JS,
    &MENU_JS,
    &NOTIFICATIONS_JS,
    &PAGE_LOADING_VEIL_JS,
    &PALETTE_JS,
    &POPOVER_JS,
    &QUESTION_JS,
    &RESIZABLE_JS,
    &RICH_TEXT_EDITOR_JS,
    &SCROLLBAR_JS,
    &SPLIT_PANEL_JS,
    &TABS_JS,
    &THEME_EDITOR_JS,
    &TIME_FIELD_JS,
    &TREE_JS,
    &TREE_GRID_JS,
    &UPLOADER_JS,
];
