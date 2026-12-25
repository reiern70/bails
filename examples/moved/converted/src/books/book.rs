//! `BookPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/books/BookPage.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Page, PageContext, PageLink, Result, template};
use serde::{Deserialize, Serialize};

#[template("book.html")]
pub struct BookView;

/// The parameters of the page's URL.
#[derive(Serialize, Deserialize)]
pub struct BookParams {
    pub id: i64,
}

/// The page `BookPage`, mounted at `/books/${id}`:
/// `.mount::<BookPage>("/books/{id}")`.
pub struct BookPage;

impl Page for BookPage {
    type Params = BookParams;
    type State = ();

    async fn init(_params: BookParams, _cx: &PageContext<'_>) -> Result<()> {
        todo!("BookPage.java:14: what the constructor of `BookPage` does before the page is shown")
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(BookView {
            layout: super::super::base::base_page(),
            book: super::recommend_panel::recommend_panel(),
            all: PageLink::to::<super::books::BooksPage>(|_: &()| ()),
        })
    }
}
