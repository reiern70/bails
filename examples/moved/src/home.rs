//! `HomePage`, from the skeleton of `library/HomePage.java`.

use bails::{Args, Component, DataPage, Label, Loaded, PageContext, Result, template};

use crate::books::recommend_panel::{Recommended, recommend_panel};
use crate::books::store::Books;
use crate::service;

const BOOK_OF_THE_MONTH: i64 = 7;

#[template("home.html")]
pub struct HomeView;

/// What the page shows and does not keep, read for each request.
pub struct HomeData {
    count: usize,
    month: Recommended,
}

type Shown = Loaded<(), HomeData>;

/// Greets the visitor, and shows the book of the month, at `/`.
pub struct HomePage;

impl DataPage for HomePage {
    type Params = ();
    type State = ();
    type Data = HomeData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<HomeData> {
        let books = service::<Books>(cx.extension())?;
        Ok(HomeData {
            count: books.all().len(),
            month: Recommended::load(&books, BOOK_OF_THE_MONTH)?,
        })
    }

    fn build(_page: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(HomeView {
            layout: super::base::base_page(),
            greeting: Label::text("greeting", |page: &Shown| Args::new().with("count", page.data().count)),
            month: recommend_panel(|page: &Shown| &page.data().month),
        })
    }
}
