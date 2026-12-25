//! `BookPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/books/BookPage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, DataPage, Loaded, PageContext, PageLink, Result, template};
use serde::{Deserialize, Serialize};

#[template("book.html")]
pub struct BookView;

/// The parameters of the page's URL.
#[derive(Serialize, Deserialize)]
pub struct BookParams {
    pub id: i64,
}

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct BookData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<(), BookData>;

/// The page `BookPage`, mounted at `/books/${id}`:
/// `.mount::<BookPage>("/books/{id}")`.
pub struct BookPage;

impl DataPage for BookPage {
    type Params = BookParams;
    type State = ();
    type Data = BookData;

    async fn init(_params: BookParams, _cx: &PageContext<'_>) -> Result<()> {
        todo!("BookPage.java:14: what the constructor of `BookPage` does before the page is shown")
    }

    async fn load(_state: &(), _cx: &PageContext<'_>) -> Result<BookData> {
        todo!("what `BookPage` shows: RecommendPanel.java:15: the Label `title`; RecommendPanel.java:16: the Label `author`; RecommendPanel.java:17: the Label `year`; RecommendPanel.java:18: the Label `count`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(BookView {
            layout: super::super::base::base_page(),
            // TODO BookPage.java:18: the RecommendPanel `book` is given `id`: what of it does its function take?
            book: super::recommend_panel::recommend_panel(),
            all: PageLink::to::<super::books_page::BooksPage>(|_: &Shown| ()),
        })
    }
}
