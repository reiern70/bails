//! `CardPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/staffCards/CardPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Label, template};

#[template("card_panel.html")]
pub struct CardPanelView;

/// The components of the layout `CardPanel`.
pub fn card_panel<S: Send + Sync + 'static>() -> CardPanelView<impl Component<S>> {
    CardPanelView {
        title: Label::new(|_: &S| "On duty"),
    }
}
