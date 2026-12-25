//! `SearchPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/SearchPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, EventContext, Form, Lens, TextField, lens, template};
use serde::{Deserialize, Serialize};

#[template("search_panel.html")]
pub struct SearchPanelView;

/// What the panel keeps in the state of its page.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SearchPanelState {
    pub words: String,
}

/// The components of the panel `SearchPanel`, whose state is at `state` in the page's.
pub fn search_panel<S: Send + Sync + 'static>(
    state: impl Lens<S, Target = SearchPanelState> + Clone + 'static,
) -> impl Component<S> {
    SearchPanelView {
        form: Form::new(search_panel_view::Form {
            words: TextField::new(state.clone().then(lens!(SearchPanelState => words))),
        })
        .on_submit(|_: &mut S, _: &mut EventContext<'_>| {
            todo!("SearchPanel.java:15: onSubmit of the Form `form`")
        }),
    }
}
