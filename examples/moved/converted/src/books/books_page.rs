//! `BooksPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/books/BooksPage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, ComponentExt, Container, DataPage, Loaded, PageContext, Result, template};

#[template("books.html")]
pub struct BooksView;

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct BooksData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<(), BooksData>;

/// The page `BooksPage`, mounted at `/books`:
/// `.mount::<BooksPage>("/books")`.
pub struct BooksPage;

impl DataPage for BooksPage {
    type Params = ();
    type State = ();
    type Data = BooksData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        todo!("BooksPage.java:21: what the constructor of `BooksPage` does before the page is shown")
    }

    async fn load(_state: &(), _cx: &PageContext<'_>) -> Result<BooksData> {
        todo!("what `BooksPage` shows: BooksPage.java:30: the AjaxFallbackDefaultDataTable `table`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(BooksView {
            layout: super::super::base::base_page(),
            table: Container::empty()
                .visible_when(|_: &Shown| -> bool {
                    todo!("BooksPage.java:30: the AjaxFallbackDefaultDataTable `table` has no skeleton: write a `DataTable` of `bails::table`")
                }),
        })
    }
}
