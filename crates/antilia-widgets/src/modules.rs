//! The widgets' own modules (#229): the browser side Bails writes itself for the widgets the server renders, built from
//! `widgets/src/` by `widgets/scripts/build.mjs` into `modules/`, and committed, so building this crate needs no Node.
//! Each is one ES module that stands alone; the page loads it as a head item of its widget's component. Next to them,
//! [`NO_SCRIPT_CSS`], Bails' own style sheet of the widgets in a browser without script.

use bails::asset::Asset;

/// `modules/autocomplete.js`: the auto-completes' search at their resource as the user types, their lists, opened,
/// placed and closed, their keys, and the choices written into their `<input>`s as chips.
pub(crate) static AUTOCOMPLETE_JS: Asset = Asset::new(
    "widgets/modules/autocomplete.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/autocomplete.js"),
);

/// `modules/clipboard.js`: the copy buttons' copying, on a click or a double click, their check mark and their word
/// to screen readers.
pub(crate) static CLIPBOARD_JS: Asset = Asset::new(
    "widgets/modules/clipboard.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/clipboard.js"),
);

/// `modules/data-table.js`: the data tables' actions, sent as their elements are clicked or their checkboxes change,
/// the indeterminate checkbox of the rows shown, the next rows of an infinite table loaded as its end comes into sight,
/// the focus given back after an update, and the call that scrolls a table back into sight.
pub(crate) static DATA_TABLE_JS: Asset = Asset::new(
    "widgets/modules/data-table.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/data-table.js"),
);

/// `modules/date-picker.js`: the date pickers' calendars, drawn, opened, placed and closed, their keys, the dates
/// typed into their boxes, and the date chosen written into their `<input>`s.
pub(crate) static DATE_PICKER_JS: Asset = Asset::new(
    "widgets/modules/date-picker.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/date-picker.js"),
);

/// `modules/dialog.js`: the dialogs' focus, kept in the one on top and given back as it closes, their closing by
/// Escape, their cross and their backdrop, moved by their header and folded.
pub(crate) static DIALOG_JS: Asset = Asset::new(
    "widgets/modules/dialog.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/dialog.js"),
);

/// `modules/dropdown.js`: the drop-downs' lists, opened, placed, filtered and closed, their keys, and the choice written
/// into their `<select>`s.
pub(crate) static DROPDOWN_JS: Asset = Asset::new(
    "widgets/modules/dropdown.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/dropdown.js"),
);

/// `modules/menu.js`: the menu's drop-downs and submenus, opened, placed and closed, and its keys.
pub(crate) static MENU_JS: Asset = Asset::new(
    "widgets/modules/menu.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/menu.js"),
);

/// `modules/notifications.js`: the notifications' countdowns, their closing and the calls that show one.
pub(crate) static NOTIFICATIONS_JS: Asset = Asset::new(
    "widgets/modules/notifications.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/notifications.js"),
);

/// `modules/tabs.js`: the tabs' choice in place, their keys, and the menu of all tabs.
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

/// `styles/autocomplete.css`: Bails' own style sheet of the auto-complete, written by hand, not built: it keeps its
/// `<input>` out of sight, as Advanced Widgets' style sheet of the drop-down keeps its `<select>`, and in a browser that
/// runs no script shows the `<input>` and hides the field and the list.
pub(crate) static AUTOCOMPLETE_CSS: Asset = Asset::new(
    "widgets/styles/autocomplete.css",
    "text/css; charset=utf-8",
    include_bytes!("../styles/autocomplete.css"),
);

/// `styles/clipboard.css`: Bails' own style sheet of the copy button, written by hand, not built: while the button
/// shows its check mark, its label is hidden, keeping its width, and the mark takes its place; in a browser that runs no
/// script, which cannot copy, the button is hidden.
pub(crate) static CLIPBOARD_CSS: Asset = Asset::new(
    "widgets/styles/clipboard.css",
    "text/css; charset=utf-8",
    include_bytes!("../styles/clipboard.css"),
);

/// `styles/data-table.css`: Bails' own style sheet of the data table, written by hand, not built: the last row of an
/// infinite table, which holds the link to its next rows, keeps its place unseen, and is the link in a browser that runs
/// no script, where the buttons and the checkboxes of the rows, which need the script, are hidden.
pub(crate) static DATA_TABLE_CSS: Asset = Asset::new(
    "widgets/styles/data-table.css",
    "text/css; charset=utf-8",
    include_bytes!("../styles/data-table.css"),
);

/// `styles/date-picker.css`: Bails' own style sheet of the date picker, written by hand, not built: it keeps its
/// `<input>` out of sight, dims Today while the range does not take it, and in a browser that runs no script shows the
/// `<input>`, the browser's own date picker, and hides the field and the calendar.
pub(crate) static DATE_PICKER_CSS: Asset = Asset::new(
    "widgets/styles/date-picker.css",
    "text/css; charset=utf-8",
    include_bytes!("../styles/date-picker.css"),
);

/// `styles/no-script.css`: Bails' own style sheet of the widgets in a browser that runs no script, written by hand,
/// not built: a drop-down shows its `<select>` there, and hides its button and its list.
pub(crate) static NO_SCRIPT_CSS: Asset = Asset::new(
    "widgets/styles/no-script.css",
    "text/css; charset=utf-8",
    include_bytes!("../styles/no-script.css"),
);

/// `styles/uploader.css`: Bails' own style sheet of the upload field, written by hand, not built: in a browser that
/// runs no script it shows the file input, which sends the files whole with the form, and the uploads the field holds,
/// and hides the picker, the toolbar, the question and the buttons of the uploads; and it writes the question's text in
/// the theme's color, which a look's warning would hide.
pub(crate) static UPLOADER_CSS: Asset = Asset::new(
    "widgets/styles/uploader.css",
    "text/css; charset=utf-8",
    include_bytes!("../styles/uploader.css"),
);

/// All of them.
pub(crate) static ALL: &[&Asset] = &[
    &AUTOCOMPLETE_JS,
    &CLIPBOARD_JS,
    &DATA_TABLE_JS,
    &DATE_PICKER_JS,
    &DIALOG_JS,
    &DROPDOWN_JS,
    &MENU_JS,
    &NOTIFICATIONS_JS,
    &TABS_JS,
    &UPLOADER_JS,
    &AUTOCOMPLETE_CSS,
    &CLIPBOARD_CSS,
    &DATA_TABLE_CSS,
    &DATE_PICKER_CSS,
    &NO_SCRIPT_CSS,
    &UPLOADER_CSS,
];
