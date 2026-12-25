//! `HomePage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/HomePage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, DataPage, Label, Loaded, PageContext, Result, template};

#[template("home.html")]
pub struct HomeView;

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct HomeData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<(), HomeData>;

/// The page `HomePage`, mounted at `/`:
/// `.mount::<HomePage>("/")`.
pub struct HomePage;

impl DataPage for HomePage {
    type Params = ();
    type State = ();
    type Data = HomeData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), _cx: &PageContext<'_>) -> Result<HomeData> {
        todo!("what `HomePage` shows: HomePage.java:13: the Label `greeting`; RecommendPanel.java:15: the Label `title`; RecommendPanel.java:16: the Label `author`; RecommendPanel.java:17: the Label `year`; RecommendPanel.java:18: the Label `count`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(HomeView {
            layout: super::base::base_page(),
            greeting: Label::new(|_: &Shown| -> String {
                todo!("HomePage.java:13: the text of the Label `greeting`, made in HomePage")
            }),
            // TODO HomePage.java:14: the RecommendPanel `month` is given `BOOK_OF_THE_MONTH`: what of it does its function take?
            month: super::books::recommend_panel::recommend_panel(),
        })
    }
}
