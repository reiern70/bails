//! The widgets' own modules (#229): the browser side Bails writes itself for the widgets the server renders, built from
//! `widgets/src/` by `widgets/scripts/build.mjs` into `modules/`, and committed, so building this crate needs no Node.
//! Each is one ES module that stands alone; the page loads it as a head item of its widget's component.

use bails::asset::Asset;

/// `modules/dialog.js`: the dialogs' focus, kept in the one on top and given back as it closes, their closing by
/// Escape, their cross and their backdrop, moved by their header and folded.
pub(crate) static DIALOG_JS: Asset = Asset::new(
    "widgets/modules/dialog.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../modules/dialog.js"),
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

/// All of them.
pub(crate) static ALL: &[&Asset] = &[&DIALOG_JS, &MENU_JS, &NOTIFICATIONS_JS, &TABS_JS];
