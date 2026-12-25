//! `SectionPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/type/SectionPage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Container, Label, Lens, ListView, lens, template};
use serde::{Deserialize, Serialize};

#[template("section.html")]
pub struct SectionView;

/// What the layout's components keep in the state of each page.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SectionState {
    pub layout: super::super::base::BaseState,
}

/// The components of the layout `SectionPage`, whose state is at `state` in the page's.
pub fn section_page<S: Send + Sync + 'static>(
    state: impl Lens<S, Target = SectionState> + Clone + 'static,
) -> SectionView<super::super::base::BaseView<impl Component<S> + bails::WithChildren<Children = super::super::base::base_view::Menu<impl Component<S>>>, impl Component<S>, impl Component<S>>, impl Component<S> + bails::WithChildren<Children = section_view::Trail<impl Component<S> + bails::WithChildren<Children = section_view::trail::Steps<impl Component<S>>>>>> {
    SectionView {
        layout: super::super::base::base_page(state.clone().then(lens!(SectionState => layout))),
        trail: Container::new(section_view::Trail {
            steps: ListView::new(
                |_: &S| -> Vec<u64> {
                    todo!("SectionPage.java:9: the key of each row of the ListView `steps`, as the id of its item, made in SectionPage")
                },
                |_key: u64| section_view::trail::Steps {
                    step: Label::new(|_: &S| -> String {
                        todo!("SectionPage.java:12: the text of the Label `step`, made in populateItem")
                    }),
                },
            ),
        }),
    }
}
