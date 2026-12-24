//! `KindsPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/type/KindsPage.java`: each `todo!()` names the Java it stands for.

use bails::access::{Access, AccessContext};
use bails::{Component, ComponentExt, Container, Label, Page, PageContext, Result, lens, template};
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
        todo!("KindsPage.java:8: what the constructor of `KindsPage` does before the page is shown")
    }

    fn build(_state: &KindsState) -> Box<dyn Component<KindsState>> {
        Box::new(KindsView {
            layout: super::section::section_page(lens!(KindsState => layout)),
            kind: super::kind_panel::kind_panel(),
            either: Container::empty()
                .visible_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:7: `either` is created in line 7 too: write the one shown")
                }),
            more: Container::empty()
                .visible_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:9: the RepeatingView `more` has no skeleton: write a `RepeatingView`")
                })
                .visible_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:8: `more` is added under this `if`")
                }),
            seen: Label::new(|_: &KindsState| "yes")
                .visible_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:13: `setVisibilityAllowed(isDay())`; KindsPage.java:13: `seen` is added under this `?`")
                })
                .enabled_when(|_: &KindsState| -> bool {
                    todo!("KindsPage.java:12: `setEnabled(isOpen())`")
                }),
        })
    }

    fn access(_params: Option<&()>, _cx: &AccessContext<'_>) -> Access {
        todo!("KindsPage.java:3: `@RolesAllowed` of `KindsPage`; package-info.java:1: `@AuthorizeInstantiation` of the package of `KindsPage`; package-info.java:1: `@AuthorizeInstantiation` of the package of `SectionPage`")
    }
}
