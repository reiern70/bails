//! Bails' lazy panels (#771) in the widgets' theme: the placeholder's veil, spinner, failure and button to try again in
//! the colours of the theme around them.

use bails::LazyPanel;
use bails::asset::Asset;

use crate::assets;

pub(crate) static LAZY_PANEL_CSS: Asset = Asset::new(
    "widgets/lazy-panel.css",
    "text/css; charset=utf-8",
    include_bytes!("lazy_panel.css"),
);

/// `panel`, whose placeholder takes the colours of the [theme](crate::Theme) around it.
///
/// ```
/// use bails::{Container, LazyPanel};
///
/// let report: LazyPanel<Container<()>> = antilia_widgets::lazy_panel::themed(LazyPanel::new(Container::empty()));
/// ```
pub fn themed<C, R>(panel: LazyPanel<C, R>) -> LazyPanel<C, R> {
    panel.style(&assets::THEMES_CSS).style(&LAZY_PANEL_CSS)
}
