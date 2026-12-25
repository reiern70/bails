//! `AddressPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/pets/AddressPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Lens, TextField, lens, template};
use serde::{Deserialize, Serialize};

#[template("address_panel.html")]
pub struct AddressPanelView;

/// What the panel keeps in the state of its page.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AddressPanelState {
    pub street: String,
    pub city: String,
}

/// The components of the panel `AddressPanel`, whose state is at `state` in the page's.
pub fn address_panel<S: Send + Sync + 'static>(
    state: impl Lens<S, Target = AddressPanelState> + Clone + 'static,
) -> impl Component<S> {
    AddressPanelView {
        street: TextField::new(state.clone().then(lens!(AddressPanelState => street))),
        city: TextField::new(state.clone().then(lens!(AddressPanelState => city)))
            .required(),
    }
}
