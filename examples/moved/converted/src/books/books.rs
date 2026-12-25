//! `BooksPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/books/BooksPage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, ComponentExt, Container, Page, PageContext, Result, template};

#[template("books.html")]
pub struct BooksView;

/// The page `BooksPage`, mounted at `/books`:
/// `.mount::<BooksPage>("/books")`.
pub struct BooksPage;

impl Page for BooksPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        todo!("BooksPage.java:21: what the constructor of `BooksPage` does before the page is shown")
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(BooksView {
            layout: super::super::base::base_page(),
            table: Container::empty()
                .visible_when(|_: &()| -> bool {
                    todo!("BooksPage.java:30: the AjaxFallbackDefaultDataTable `table` has no skeleton: write a `DataTable` of `bails::table`")
                }),
        })
    }
}
