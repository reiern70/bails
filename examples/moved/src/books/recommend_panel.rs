//! `RecommendPanel`, from the skeleton of `library/books/RecommendPanel.java`.

use bails::{Component, ComponentExt, Error, ErrorKind, EventContext, Handle, Label, Link, Result, template};

use super::store::{Book, Books};
use crate::service;

#[template("recommend_panel.html")]
pub struct RecommendPanelView;

/// What the panel shows: a book, and how many readers recommend it.
pub struct Recommended {
    book: Book,
    readers: u32,
}

impl Recommended {
    /// The book `id`, for the `load` of a page with the panel.
    pub fn load(books: &Books, id: i64) -> Result<Self> {
        let book = books.find(id);
        Ok(Self {
            book: book.ok_or_else(|| Error::new(ErrorKind::NotFound, "there is no such book"))?,
            readers: books.recommendations(id),
        })
    }
}

/// The components of the panel `RecommendPanel`, on what `shown` finds in the page's.
pub fn recommend_panel<S: Send + Sync + 'static>(shown: fn(&S) -> &Recommended) -> impl Component<S> {
    let count = Handle::new();
    RecommendPanelView {
        title: Label::new(move |page: &S| shown(page).book.title),
        author: Label::new(move |page: &S| shown(page).book.author),
        year: Label::new(move |page: &S| shown(page).book.year),
        count: Label::new(move |page: &S| shown(page).readers).handle(count),
        recommend: Link::new(
            move |page: &mut S, cx: &mut EventContext<'_>| match service::<Books>(cx.extension()) {
                Ok(books) => {
                    books.recommend(shown(page).book.id);
                    cx.add(&count);
                }
                Err(error) => cx.fail(error),
            },
        ),
    }
}
