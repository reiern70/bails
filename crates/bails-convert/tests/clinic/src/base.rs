//! `BasePage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/BasePage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, ComponentExt, Container, Handle, Label, Lens, PageLink, lens, template};
use serde::{Deserialize, Serialize};

#[template("base.html")]
pub struct BaseView;

// The components that a handler may render again, with `cx.add(&…)`.
pub const MENU: Handle = Handle::new();

/// What the layout's components keep in the state of each page.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct BaseState {
    pub search: super::search_panel::SearchPanelState,
}

/// The components of the layout `BasePage`, whose state is at `state` in the page's.
pub fn base_page<S: Send + Sync + 'static>(
    state: impl Lens<S, Target = BaseState> + Clone + 'static,
) -> BaseView<impl Component<S> + bails::WithChildren<Children = base_view::Menu<impl Component<S>>>, impl Component<S>, impl Component<S>> {
    BaseView {
        menu: Container::new(base_view::Menu {
            pets: PageLink::to::<super::pets::pets_page::PetsPage>(|_: &S| ()),
        })
        .handle(MENU)
        .with_placeholder(),
        search: super::search_panel::search_panel(state.clone().then(lens!(BaseState => search))),
        clinic: Label::new(|_: &S| -> String {
            todo!("BasePage.java:15: the text of the Label `clinic`, made in BasePage")
        }),
    }
}
