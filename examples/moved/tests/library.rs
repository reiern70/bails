//! What the library does. The tests of the Wicket application, in `wicket/src/test`, say the same, by the same names;
//! the last two are of the texts.

use bails::Mode;
use bails::form::Level;
use bails_test::Tester;
use chrono::{Local, NaiveDate};
use http::StatusCode;
use moved::{
    BookPage, BookParams, Books, BooksPage, Branch, Card, Entry, Guestbook, GuestbookPage, HomePage, JoinPage, Members,
    MembersPage, SignInPage,
};

/// The application's tester, with what it writes to.
struct Library {
    tester: Tester,
    guestbook: Guestbook,
    members: Members,
}

impl Library {
    fn open() -> Self {
        let (guestbook, members) = (Guestbook::default(), Members::default());
        let app = moved::app(Books::default(), guestbook.clone(), members.clone(), Mode::Development);
        Self {
            tester: Tester::new(app),
            guestbook,
            members,
        }
    }

    async fn join(&mut self) {
        self.tester.start::<JoinPage>(()).await;
        self.tester
            .form("form")
            .fill("name", "Ana")
            .fill("email", "ana@example.com")
            .fill("age", "34")
            .fill("start", "2027-01-02")
            .select("branch", "HARBOUR")
            .select("card", "LARGE")
            .check("newsletter", true)
            .fill("about", "Poems")
            .submit_with("join")
            .await;
    }

    async fn sign_in(&mut self, password: &str) {
        self.tester
            .form("form")
            .fill("username", "librarian")
            .fill("password", password)
            .submit()
            .await;
    }
}

#[tokio::test]
async fn the_home_page_greets() {
    let mut tester = Library::open().tester;
    tester.start::<HomePage>(()).await;
    tester
        .assert_page::<HomePage>()
        .assert_text("greeting", "Welcome! We have 14 books to lend.")
        .assert_text("month:title", "Jane Eyre")
        .assert_contains("<h1>Welcome to the library</h1>")
        .assert_contains("Open from Monday to Friday, 9 to 17.");
}

#[tokio::test]
async fn the_pages_are_in_the_language_chosen() {
    let mut tester = Library::open().tester;
    tester.start::<HomePage>(()).await;
    tester.click("spanish").await;
    tester.assert_text("greeting", "¡Bienvenidos! Tenemos 14 libros para prestar.");
    tester.start::<BooksPage>(()).await;
    tester.assert_contains("Los libros");
    tester.click("english").await;
    tester.assert_contains("The books");
}

#[tokio::test]
async fn the_menu_leads_to_the_pages() {
    let mut tester = Library::open().tester;
    tester.start::<HomePage>(()).await;
    tester.click("books").await;
    tester.assert_page::<BooksPage>();
    tester.click("guestbook").await;
    tester.assert_page::<GuestbookPage>();
    tester.click("join").await;
    tester.assert_page::<JoinPage>();
    tester.click("home").await;
    tester.assert_page::<HomePage>();
}

#[tokio::test]
async fn a_book_is_recommended_on_both_pages() {
    let mut tester = Library::open().tester;
    tester.start::<HomePage>(()).await;
    tester.assert_text("month:count", "0");
    tester.click("month:recommend").await;
    tester.assert_updated("month:count").assert_text("month:count", "1");

    tester.start::<BookPage>(BookParams { id: 7 }).await;
    tester
        .assert_text("book:title", "Jane Eyre")
        .assert_text("book:author", "Charlotte Brontë")
        .assert_text("book:year", "1847")
        .assert_text("book:count", "1");
    tester.click("book:recommend").await;
    tester.assert_text("book:count", "2");
}

#[tokio::test]
async fn a_book_has_its_address() {
    let mut tester = Library::open().tester;
    tester.get("/books/4").await;
    tester
        .assert_page::<BookPage>()
        .assert_text("book:title", "Pride and Prejudice");
    tester.get("/books/99").await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_books_are_sorted_and_turned() {
    let mut tester = Library::open().tester;
    tester.start::<BooksPage>(()).await;
    // The rows are named by their books, so the first one is told by what comes before the second.
    let html = tester.html();
    assert!(
        html.find("Don Quixote").unwrap() < html.find("Dracula").unwrap(),
        "{html}"
    );
    tester.assert_contains("Showing 1 to 10 of 14");
    tester.click("table:top:navigation:next").await;
    tester
        .assert_updated("table")
        .assert_contains("Showing 11 to 14 of 14")
        .assert_contains("The Three Musketeers")
        .assert_not_contains("Don Quixote");

    tester.click("table:top:headers:year").await;
    tester.assert_updated("table").assert_contains("Showing 1 to 10 of 14");
    tester.click("table:top:headers:year").await;
    tester.assert_contains("Dracula").assert_not_contains("Don Quixote");
}

#[tokio::test]
async fn a_row_of_the_table_leads_to_its_book() {
    let mut tester = Library::open().tester;
    tester.start::<BooksPage>(()).await;
    tester.click("table:rows:1:title:link").await;
    tester
        .assert_page::<BookPage>()
        .assert_text("book:title", "Don Quixote");
    tester.click("all").await;
    tester.assert_page::<BooksPage>();
}

#[tokio::test]
async fn the_guestbook_is_signed() {
    let Library {
        mut tester, guestbook, ..
    } = Library::open();
    tester.start::<GuestbookPage>(()).await;
    tester.assert_text("book:empty", "Nobody wrote yet.");
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("message", "I found <b>it</b>.")
        .submit_with("sign")
        .await;

    tester
        .assert_updated("book")
        .assert_updated("feedback")
        .assert_feedback("feedback", &["Thank you for writing, Ana!"])
        .assert_invisible("book:empty")
        .assert_text("book:entries:0:name", "Ana")
        .assert_contains("I found &lt;b&gt;it&lt;/b&gt;.")
        .assert_value("form:name", "");
    assert_eq!(guestbook.entries()[0].1.day, Local::now().date_naive());
}

#[tokio::test]
async fn the_newest_entry_is_first() {
    let Library {
        mut tester, guestbook, ..
    } = Library::open();
    for name in ["Ana", "Luis"] {
        guestbook.add(Entry {
            name: name.to_owned(),
            message: "Hello".to_owned(),
            day: NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(),
        });
    }
    tester.start::<GuestbookPage>(()).await;
    // A row is named by its key, here its place from the first one written, and not by its index.
    tester
        .assert_text("book:entries:1:name", "Luis")
        .assert_text("book:entries:1:day", "12/24/26")
        .assert_text("book:entries:0:name", "Ana");
    let html = tester.html();
    assert!(html.find("Luis").unwrap() < html.find("Ana").unwrap(), "{html}");
}

#[tokio::test]
async fn the_guestbook_refuses_what_is_missing_or_too_long() {
    let Library {
        mut tester, guestbook, ..
    } = Library::open();
    tester.start::<GuestbookPage>(()).await;
    tester
        .form("form")
        .fill("name", &"A".repeat(41))
        .submit_with("sign")
        .await;
    tester.assert_updated("feedback").assert_messages(
        "feedback",
        Level::Error,
        &["Your name takes at most 40 characters.", "Please write a message."],
    );
    assert!(guestbook.entries().is_empty());
}

#[tokio::test]
async fn a_member_joins() {
    let mut library = Library::open();
    library.join().await;
    library
        .tester
        .assert_page::<HomePage>()
        .assert_feedback("feedback", &["Welcome, Ana! Fetch your card at the desk."]);
    let members = library.members.all();
    let member = &members[0];
    assert_eq!(member.email, "ana@example.com");
    assert_eq!(member.age, Some(34));
    assert_eq!(member.start, NaiveDate::from_ymd_opt(2027, 1, 2));
    assert_eq!(member.branch, Some(Branch::Harbour));
    assert_eq!(member.card, Card::Large);
    assert!(member.newsletter);
    assert_eq!(member.about, "Poems");
}

#[tokio::test]
async fn the_form_says_what_is_missing() {
    let Library {
        mut tester, members, ..
    } = Library::open();
    tester.start::<JoinPage>(()).await;
    tester
        .assert_contains("Three books at a time")
        .assert_contains("The harbour");
    tester.form("form").submit_with("join").await;
    tester.assert_page::<JoinPage>().assert_messages(
        "feedback",
        Level::Error,
        &[
            "Please fill in Your name.",
            "Please fill in Your e-mail address.",
            "Please fill in Your age.",
            "Please fill in Member from.",
            "Please fill in Your branch.",
        ],
    );
    assert!(members.all().is_empty());
}

#[tokio::test]
async fn the_form_says_what_is_wrong() {
    let Library {
        mut tester, members, ..
    } = Library::open();
    tester.start::<JoinPage>(()).await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("email", "ana")
        .fill("age", "5")
        .fill("start", "tomorrow")
        .select("branch", "CENTRE")
        .submit_with("join")
        .await;
    tester.assert_messages(
        "feedback",
        Level::Error,
        &[
            "ana is not an e-mail address.",
            "Your age must be between 6 and 120.",
            "Member from must be a date.",
        ],
    );
    assert!(members.all().is_empty());
}

#[tokio::test]
async fn the_members_are_for_the_librarian_alone() {
    let mut library = Library::open();
    library.tester.start::<HomePage>(()).await;
    library.tester.assert_invisible("members").assert_invisible("signOut");
    library.tester.start::<MembersPage>(()).await;
    library.tester.assert_page::<SignInPage>();

    library.sign_in("guess").await;
    library.tester.assert_page::<SignInPage>().assert_messages(
        "feedback",
        Level::Error,
        &["There is no such user, or the password is another."],
    );
    library.tester.start::<MembersPage>(()).await;
    library.tester.assert_page::<SignInPage>();
}

#[tokio::test]
async fn the_librarian_sees_the_members() {
    let mut library = Library::open();
    library.join().await;
    library.tester.start::<MembersPage>(()).await;
    library.sign_in("quiet please").await;

    // Where they were going.
    library
        .tester
        .assert_page::<MembersPage>()
        .assert_text("rows:0:name", "Ana")
        .assert_text("rows:0:email", "ana@example.com")
        .assert_text("rows:0:branch", "The harbour")
        .assert_visible("members")
        .assert_invisible("signIn");

    library.tester.click("signOut").await;
    library.tester.assert_page::<HomePage>();
    library.tester.start::<MembersPage>(()).await;
    library.tester.assert_page::<SignInPage>();
}

#[test]
fn every_text_is_there_in_both_languages() {
    moved::texts().check().unwrap();
}

/// The texts whose keys the code names, which `Texts::check` cannot know.
#[tokio::test]
async fn every_page_shows_in_spanish_without_javascript() {
    let mut library = Library::open();
    library.tester.set_javascript(false);
    library.tester.start::<HomePage>(()).await;
    library.tester.click("spanish").await;
    library.join().await;
    library
        .tester
        .assert_feedback("feedback", &["¡Bienvenido, Ana! Recoja su carné en el mostrador."]);
    for url in ["/", "/books", "/books/1", "/guestbook", "/join", "/signin"] {
        library.tester.get(url).await;
        library
            .tester
            .assert_status(StatusCode::OK)
            .assert_contains("<html lang=\"es\"");
    }
    library.tester.start::<MembersPage>(()).await;
    library.sign_in("quiet please").await;
    library.tester.assert_text("rows:0:branch", "El puerto");
}
