//! `MainPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/MainPage.java`: each `todo!()` names the Java it stands for.

use bails::access::{Access, AccessContext};
use bails::{
    Args, Component, ComponentExt, Container, DataPage, InState, Label, Loaded, PageContext, Result,
    lens, template,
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

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct MainData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<MainState, MainData>;

/// The page `MainPage`, mounted at `/visits/#{day}`:
/// `.mount::<MainPage>("/visits/{day?}")`.
pub struct MainPage;

impl DataPage for MainPage {
    type Params = MainParams;
    type State = MainState;
    type Data = MainData;

    async fn init(_params: MainParams, _cx: &PageContext<'_>) -> Result<MainState> {
        todo!("MainPage.java:21: what the constructor of `MainPage` does before the page is shown")
    }

    async fn load(_state: &MainState, _cx: &PageContext<'_>) -> Result<MainData> {
        todo!("what `MainPage` shows: MainPage.java:26: the MultiLineLabel `notes`; MainPage.java:27: the DataTable `table`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        // TODO MainPage.java:13: the field `LocalDate day`: what of it does the state keep?
        // TODO MainPage.java:33: renderHead of `MainPage`
        Box::new(MainView {
            layout: super::base::base_page(InState(lens!(MainState => layout))),
            title: Label::text("visits-title", |_: &Shown| Args::new()),
            notes: Label::new(|_: &Shown| -> String {
                todo!("MainPage.java:26: the text of the MultiLineLabel `notes`, made in MainPage")
            })
            .multi_line()
            .visible_when(|_: &Shown| -> bool {
                todo!("MainPage.java:26: `setVisible(false)`")
            }),
            table: Container::empty()
                .visible_when(|_: &Shown| -> bool {
                    todo!("MainPage.java:27: the DataTable `table` has no skeleton: write a `DataTable` of `bails::table`")
                }),
            // TODO MainPage.java:28: the StaffPanel `staff` is given `MOST`: what of it does its function take?
            staff: super::staff_panel::staff_panel()
                .visible_when(|_: &Shown| -> bool {
                    todo!("StaffPanel.java:3: `@AuthorizeAction` of the StaffPanel `staff`; it asks who the user is, which no state knows: write `.needs(…)` in the place of `visible_when`")
                }),
            clock: Container::empty()
                .visible_when(|_: &Shown| -> bool {
                    todo!("MainPage.java:29: the Clock `clock` has no skeleton: write what it is in Bails")
                }),
            weather: Container::empty()
                .visible_when(|_: &Shown| -> bool {
                    todo!("nothing creates `weather`, with its id written as a string, in `MainPage`")
                }),
        })
    }

    fn access(_params: Option<&MainParams>, _cx: &AccessContext<'_>) -> Access {
        todo!("MainPage.java:11: `@AuthorizeInstantiation` of `MainPage`")
    }
}
