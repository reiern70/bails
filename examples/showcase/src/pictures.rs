//! The screenshots of the demos, which the home page's preview shows, as Advanced Widgets' demo has them.

use bails::asset::Asset;

use crate::catalog::Demo;

/// The screenshot of each demo shown, by its id, 640 pixels wide and 400 high.
pub static ALL: [(&str, Asset); 43] = [
    ("address-book", bails::asset!("images/demos/address-book.png")),
    ("shop", bails::asset!("images/demos/shop.png")),
    ("json-grid", bails::asset!("images/demos/json-grid.png")),
    ("bean-grid", bails::asset!("images/demos/bean-grid.png")),
    ("crud", bails::asset!("images/demos/crud.png")),
    (
        "json-infinite-list",
        bails::asset!("images/demos/json-infinite-list.png"),
    ),
    ("tree", bails::asset!("images/demos/tree.png")),
    ("tree-grid", bails::asset!("images/demos/tree-grid.png")),
    ("master-detail", bails::asset!("images/demos/master-detail.png")),
    ("progress-bar", bails::asset!("images/demos/progress-bar.png")),
    ("notifications", bails::asset!("images/demos/notifications.png")),
    ("popovers", bails::asset!("images/demos/popovers.png")),
    ("dropdown", bails::asset!("images/demos/dropdown.png")),
    ("autocomplete", bails::asset!("images/demos/autocomplete.png")),
    ("palette", bails::asset!("images/demos/palette.png")),
    ("date-picker", bails::asset!("images/demos/date-picker.png")),
    ("buttons", bails::asset!("images/demos/buttons.png")),
    ("downloads", bails::asset!("images/demos/downloads.png")),
    ("upload", bails::asset!("images/demos/upload.png")),
    ("resumable-upload", bails::asset!("images/demos/resumable-upload.png")),
    ("code-editor", bails::asset!("images/demos/code-editor.png")),
    ("rich-text-editor", bails::asset!("images/demos/rich-text-editor.png")),
    ("wizard", bails::asset!("images/demos/wizard.png")),
    ("double-submit", bails::asset!("images/demos/double-submit.png")),
    ("scrollbar", bails::asset!("images/demos/scrollbar.png")),
    ("split-panel", bails::asset!("images/demos/split-panel.png")),
    ("resizable", bails::asset!("images/demos/resizable.png")),
    ("tabs", bails::asset!("images/demos/tabs.png")),
    ("lazy-panel", bails::asset!("images/demos/lazy-panel.png")),
    ("menus", bails::asset!("images/demos/menus.png")),
    ("breadcrumbs", bails::asset!("images/demos/breadcrumbs.png")),
    ("modal-dialog", bails::asset!("images/demos/modal-dialog.png")),
    ("desktop", bails::asset!("images/demos/desktop.png")),
    ("theme-editor", bails::asset!("images/demos/theme-editor.png")),
    ("looks", bails::asset!("images/demos/looks.png")),
    ("labels", bails::asset!("images/demos/labels.png")),
    ("links", bails::asset!("images/demos/links.png")),
    ("forms", bails::asset!("images/demos/forms.png")),
    ("fields", bails::asset!("images/demos/fields.png")),
    ("validation", bails::asset!("images/demos/validation.png")),
    ("lists", bails::asset!("images/demos/lists.png")),
    ("panels", bails::asset!("images/demos/panels.png")),
    ("partial-updates", bails::asset!("images/demos/partial-updates.png")),
];

/// The screenshot of `demo`, when it is shown.
pub fn of(demo: &Demo) -> Option<&'static Asset> {
    ALL.iter().find(|(id, _)| *id == demo.id).map(|(_, picture)| picture)
}
