//! `BookPage`, from the skeleton of `library/books/BookPage.java`.

use bails::{Component, DataPage, Loaded, PageContext, PageLink, Result, template};
use serde::{Deserialize, Serialize};

use super::recommend_panel::{Recommended, recommend_panel};
use super::store::Books;
use crate::service;

#[template("book.html")]
pub struct BookView;

/// The parameters of the page's URL, and all that the page keeps.
#[derive(Serialize, Deserialize)]
pub struct BookParams {
    /// The book's.
    pub id: i64,
}

/// One book, at `/books/{id}`.
pub struct BookPage;

impl DataPage for BookPage {
    type Params = BookParams;
    type State = BookParams;
    type Data = Recommended;

    async fn init(params: BookParams, _cx: &PageContext<'_>) -> Result<BookParams> {
        Ok(params)
    }

    async fn load(state: &BookParams, cx: &PageContext<'_>) -> Result<Recommended> {
        Recommended::load(&service::<Books>(cx.extension())?, state.id)
    }

    fn build(_page: &Loaded<BookParams, Recommended>) -> Box<dyn Component<Loaded<BookParams, Recommended>>> {
        Box::new(BookView {
            layout: super::super::base::base_page(),
            book: recommend_panel(|page: &Loaded<BookParams, Recommended>| page.data()),
            all: PageLink::to::<super::books_page::BooksPage>(|_: &Loaded<BookParams, Recommended>| ()),
        })
    }
}
