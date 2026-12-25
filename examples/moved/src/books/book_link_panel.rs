//! `BookLinkPanel`, from the skeleton of `library/books/BookLinkPanel.java`.

use bails::{Component, Constant, Label, PageLink, template};

use super::book::BookParams;
use super::store::Book;

#[template("book_link_panel.html")]
pub struct BookLinkPanelView;

/// The components of the panel `BookLinkPanel`, for the row of `book`.
pub fn book_link_panel<S: Send + Sync + 'static>(book: Book) -> impl Component<S> {
    let id = book.id;
    BookLinkPanelView {
        link: PageLink::to::<super::book::BookPage>(move |_: &S| BookParams { id }).with_children(
            book_link_panel_view::Link {
                title: Label::new(Constant(book.title)),
            },
        ),
    }
}
