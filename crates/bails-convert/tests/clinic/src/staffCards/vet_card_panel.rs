//! `VetCardPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/staffCards/VetCardPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Label, Lens, template};
use serde::{Deserialize, Serialize};

#[template("vet_card_panel.html")]
pub struct VetCardPanelView;

/// What the panel keeps in the state of its page.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct VetCardPanelState {
    pub cases: i32,
}

/// The components of the panel `VetCardPanel`, whose state is at `state` in the page's.
pub fn vet_card_panel<S: Send + Sync + 'static>(
    _state: impl Lens<S, Target = VetCardPanelState> + Clone + 'static,
) -> impl Component<S> {
    VetCardPanelView {
        layout: super::card_panel::card_panel(),
        vet: Label::new(|_: &S| "Ana"),
    }
}
