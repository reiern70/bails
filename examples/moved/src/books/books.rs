//! `BooksPage`, from the skeleton of `library/books/BooksPage.java`.

use bails::data::Sort;
use bails::table::{DataTable, PanelColumn, PropertyColumn, TableRows, TableState};
use bails::{Component, DataPage, InState, Loaded, PageContext, Result, lens, template};
use serde::{Deserialize, Serialize};

use super::book_link_panel::book_link_panel;
use super::store::{Book, Books};
use crate::service;

const ROWS: u64 = 10;

#[template("books.html")]
pub struct BooksView;

/// What the page keeps between requests: the page of the table, and its order.
#[derive(Default, Serialize, Deserialize)]
pub struct BooksState {
    table: TableState,
}

type Shown = Loaded<BooksState, TableRows<Book>>;

/// The books in a table that sorts and turns its pages, at `/books`.
pub struct BooksPage;

impl DataPage for BooksPage {
    type Params = ();
    type State = BooksState;
    type Data = TableRows<Book>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<BooksState> {
        let mut state = BooksState::default();
        state.table.set_sort(Some(Sort::ascending("title")));
        Ok(state)
    }

    async fn load(state: &BooksState, cx: &PageContext<'_>) -> Result<TableRows<Book>> {
        TableRows::load(&service::<Books>(cx.extension())?, &state.table, ROWS, cx).await
    }

    fn build(_page: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(BooksView {
            layout: super::super::base::base_page(),
            table: DataTable::new(InState(lens!(BooksState => table)), |page: &Shown| page.data())
                .column(
                    PanelColumn::new("title", |book: &Book| book_link_panel(book.clone()))
                        .header("book-title")
                        .sortable("title"),
                )
                .column(
                    PropertyColumn::new("author", |book: &Book| book.author)
                        .header("book-author")
                        .sortable("author"),
                )
                .column(
                    PropertyColumn::new("year", |book: &Book| book.year)
                        .header("book-year")
                        .sortable("year"),
                ),
        })
    }
}
