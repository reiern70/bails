//! `BookLinkPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/books/BookLinkPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Label, PageLink, template};

#[template("book_link_panel.html")]
pub struct BookLinkPanelView;

/// The components of the panel `BookLinkPanel`.
pub fn book_link_panel<S: Send + Sync + 'static>() -> impl Component<S> {
    // TODO BookLinkPanel.java:11: the constructor of `BookLinkPanel` takes `IModel book`: what of it does the function take?
    BookLinkPanelView {
        link: PageLink::to::<super::book::BookPage>(|_: &S| -> super::book::BookParams {
            todo!("BookLinkPanel.java:14: the parameters of the BookmarkablePageLink `link`, made in BookLinkPanel")
        })
        .with_children(book_link_panel_view::Link {
            title: Label::new(|_: &S| -> String {
                todo!("BookLinkPanel.java:15: the text of the Label `title`, made in BookLinkPanel")
            }),
        }),
    }
}
