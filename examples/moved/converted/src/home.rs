//! `HomePage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/HomePage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Label, Page, PageContext, Result, template};

#[template("home.html")]
pub struct HomeView;

/// The page `HomePage`, mounted at `/`:
/// `.mount::<HomePage>("/")`.
pub struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(HomeView {
            layout: super::base::base_page(),
            greeting: Label::new(|_: &()| -> String {
                todo!("HomePage.java:13: the text of the Label `greeting`, made in HomePage")
            }),
            month: super::books::recommend_panel::recommend_panel(),
        })
    }
}
