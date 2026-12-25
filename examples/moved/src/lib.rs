//! The library of a small town: its books in a table, a guestbook, a form to become a member and a page for the
//! librarian, in English and Spanish.
//!
//! It is the Wicket application of `wicket/`, moved to Bails as `docs/converting-an-application.md` says: `cargo
//! bails-convert` wrote the templates, the texts and a skeleton of each page, and the rest was written into the
//! skeletons by hand. The modules are those the command made. What it wrote that is not here any more as it was is in
//! `converted/`, so that a diff of the two folders shows the work that was done by hand.
//!
//! What stands for the database, [`Books`], [`Guestbook`] and [`Members`], is given to the application, and its pages
//! find it with `cx.extension`.

// The converter names the module of `BooksPage`, in the package `books`, `books::books`.
#![allow(clippy::module_inception)]

mod base;
mod books;
mod guests;
mod home;
mod members;
mod session;
mod sign_in;

use bails::form::FormTextsExt;
use bails::table::TableTextsExt;
use bails::{App, Error, ErrorKind, Mode, Result, Texts};

pub use books::book::{BookPage, BookParams};
pub use books::books::BooksPage;
pub use books::store::Books;
pub use guests::guestbook::GuestbookPage;
pub use guests::store::{Entry, Guestbook};
pub use home::HomePage;
pub use members::join::JoinPage;
pub use members::members::MembersPage;
pub use members::store::{Branch, Card, Member, Members};
pub use sign_in::SignInPage;

use session::{Rights, Visit};

/// The service of the application that a page asked for with `cx.extension`.
fn service<T: Clone>(found: Option<&T>) -> Result<T> {
    found.cloned().ok_or_else(|| {
        Error::new(
            ErrorKind::Internal,
            "the application was built without one of its services",
        )
    })
}

/// The application's texts, English being the default.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .form_texts(&["en", "es"])
        .table_texts(&["en", "es"])
        .dir(concat!(env!("CARGO_MANIFEST_DIR"), "/texts"))
        .default_language("en")
        .build()
        .expect("the library's texts read")
}

/// The application over what stands for its database, running in `mode`.
pub fn app(books: Books, guestbook: Guestbook, members: Members, mode: Mode) -> App {
    App::builder()
        .mount::<HomePage>("/")
        .mount::<BooksPage>("/books")
        .mount::<BookPage>("/books/{id}")
        .mount::<GuestbookPage>("/guestbook")
        .mount::<JoinPage>("/join")
        .mount::<MembersPage>("/members")
        .mount::<SignInPage>("/signin")
        .session::<Visit>()
        .access_rule(Rights)
        .sign_in_page::<SignInPage>(())
        .extension(books)
        .extension(guestbook)
        .extension(members)
        .texts(texts())
        .mode(mode)
        .build()
}
