//! `KindsPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/type/KindsPage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, ComponentExt, Container, Page, PageContext, Result, lens, template};
use serde::{Deserialize, Serialize};

#[template("kinds.html")]
pub struct KindsView;

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct KindsState {
    pub layout: super::section::SectionState,
}

/// The page `KindsPage`.
pub struct KindsPage;

impl Page for KindsPage {
    type Params = ();
    type State = KindsState;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<KindsState> {
        todo!("what the state of `KindsPage` is at first")
    }

    fn build(_state: &KindsState) -> Box<dyn Component<KindsState>> {
        Box::new(KindsView {
            layout: super::section::section_page(lens!(KindsState => layout)),
            kind: super::kind_panel::kind_panel(),
            either: Container::empty()
                .visible_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:6: `either` is created in line 6 too: write the one shown")
                }),
            more: Container::empty()
                .visible_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:7: the RepeatingView `more` has no skeleton: write a `RepeatingView`")
                }),
        })
    }
}
