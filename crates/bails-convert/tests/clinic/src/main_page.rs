//! `MainPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/MainPage.java`: each `todo!()` names the Java it stands for.

use bails::access::{Access, AccessContext};
use bails::{
    Args, Component, ComponentExt, Container, Label, Page, PageContext, Result, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("main.html")]
pub struct MainView;

/// The parameters of the page's URL.
#[derive(Serialize, Deserialize)]
pub struct MainParams {
    pub shown: Option<i32>,
    pub day: Option<String>,
}

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct MainState {
    pub layout: super::base::BaseState,
    pub shown: i32,
}

/// The page `MainPage`, mounted at `/visits/#{day}`:
/// `.mount::<MainPage>("/visits/{day?}")`.
pub struct MainPage;

impl Page for MainPage {
    type Params = MainParams;
    type State = MainState;

    async fn init(_params: MainParams, _cx: &PageContext<'_>) -> Result<MainState> {
        todo!("MainPage.java:21: what the constructor of `MainPage` does before the page is shown")
    }

    fn build(_state: &MainState) -> Box<dyn Component<MainState>> {
        // TODO MainPage.java:13: the field `LocalDate day`: what of it does the state keep?
        // TODO MainPage.java:33: renderHead of `MainPage`
        Box::new(MainView {
            layout: super::base::base_page(lens!(MainState => layout)),
            title: Label::text("visits-title", |_: &MainState| Args::new()),
            notes: Label::new(|_: &MainState| -> String {
                todo!("MainPage.java:26: the text of the MultiLineLabel `notes`, made in MainPage")
            })
            .multi_line()
            .visible_when(|_: &MainState| -> bool {
                todo!("MainPage.java:26: `setVisible(false)`")
            }),
            table: Container::empty()
                .visible_when(|_: &MainState| -> bool {
                    todo!("MainPage.java:27: the DataTable `table` has no skeleton: write a `DataTable` of `bails::table`")
                }),
            staff: super::staff_panel::staff_panel()
                .visible_when(|_: &MainState| -> bool {
                    todo!("StaffPanel.java:3: `@AuthorizeAction` of the StaffPanel `staff`")
                }),
            clock: Container::empty()
                .visible_when(|_: &MainState| -> bool {
                    todo!("MainPage.java:29: the Clock `clock` has no skeleton: write what it is in Bails")
                }),
            weather: Container::empty()
                .visible_when(|_: &MainState| -> bool {
                    todo!("nothing creates `weather`, with its id written as a string, in `MainPage`")
                }),
        })
    }

    fn access(_params: Option<&MainParams>, _cx: &AccessContext<'_>) -> Access {
        todo!("MainPage.java:11: `@AuthorizeInstantiation` of `MainPage`")
    }
}
