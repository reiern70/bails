//! The guestbook, driven with the tester as a browser would drive it: its entries newest first, a page at a time,
//! removing them, and its texts in English and Spanish.

use bails::Mode;
use bails_test::{StatusCode, Tester};
use guestbook::{Guestbook, GuestbookPage, PER_PAGE, app, texts};
use http::header::ACCEPT_LANGUAGE;

/// A tester whose requests carry `book` in their extensions, as the layer in front of the application puts it there.
fn tester(book: &Guestbook) -> Tester {
    Tester::new(app(Mode::Development)).with_extension(book.clone())
}

/// A guestbook with `count` entries, by `Visitor 1` to `Visitor <count>`, whose ids are their numbers.
fn book_of(count: usize) -> Guestbook {
    let book = Guestbook::new();
    for n in 1..=count {
        book.add(format!("Visitor {n}"), format!("Message {n}"));
    }
    book
}

/// Where `text` is on the current page.
#[track_caller]
fn position(tester: &Tester, text: &str) -> usize {
    tester
        .html()
        .find(text)
        .unwrap_or_else(|| panic!("the page does not show {text:?}"))
}

#[tokio::test]
async fn the_newest_entries_come_first() {
    let book = book_of(3);
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_page::<GuestbookPage>()
        .assert_text("count", "3 entries")
        .assert_text("entries:3:name", "Visitor 3")
        .assert_text("entries:3:message", "Message 3")
        .assert_text("entries:1:name", "Visitor 1")
        .assert_invisible("empty")
        .assert_invisible("pager");
    assert!(position(&tester, "Visitor 3") < position(&tester, "Visitor 2"));
    assert!(position(&tester, "Visitor 2") < position(&tester, "Visitor 1"));
}

#[tokio::test]
async fn an_empty_guestbook_says_so() {
    let book = Guestbook::new();
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_text("empty", "No one has written yet.")
        .assert_invisible("count")
        .assert_invisible("pager");
}

#[tokio::test]
async fn one_entry_is_counted_in_the_singular() {
    let book = book_of(1);
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;

    tester.assert_text("count", "One entry");
}

#[tokio::test]
async fn the_entries_come_a_page_at_a_time() {
    let book = book_of(PER_PAGE * 2 + 1);
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;
    tester
        .assert_text("pager:position", "Page 1 of 3")
        .assert_visible("entries:11:name")
        .assert_visible("entries:7:name")
        .assert_invisible("entries:6:name")
        .assert_attribute("pager:newer", "aria-disabled", "true");

    tester.click("pager:older").await.click("pager:older").await;
    tester
        .assert_text("pager:position", "Page 3 of 3")
        .assert_text("entries:1:name", "Visitor 1")
        .assert_invisible("entries:2:name")
        .assert_attribute("pager:older", "aria-disabled", "true");

    tester.click("pager:newer").await;
    tester
        .assert_text("pager:position", "Page 2 of 3")
        .assert_visible("entries:6:name")
        .assert_visible("entries:2:name");
}

#[tokio::test]
async fn removing_an_entry_takes_it_out_of_the_guestbook() {
    let book = book_of(3);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    tester.click("entries:2:remove").await;

    tester
        .assert_page::<GuestbookPage>()
        .assert_text("count", "2 entries")
        .assert_visible("entries:3:name")
        .assert_invisible("entries:2:name")
        .assert_visible("entries:1:name");
    let names: Vec<String> = book.entries().into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["Visitor 3", "Visitor 1"]);
}

#[tokio::test]
async fn removing_the_last_entry_of_the_last_page_shows_the_page_before() {
    let book = book_of(PER_PAGE + 1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    tester.click("pager:older").await;
    tester.assert_text("pager:position", "Page 2 of 2");

    tester.click("entries:1:remove").await;

    tester
        .assert_invisible("pager")
        .assert_text("count", format!("{PER_PAGE} entries").as_str())
        .assert_visible(&format!("entries:{}:name", PER_PAGE + 1));
}

#[tokio::test]
async fn each_request_shows_what_the_guestbook_holds_now() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    let id = book.add("Someone else", "Written meanwhile");
    tester.reload().await;

    tester
        .assert_text("count", "2 entries")
        .assert_text(&format!("entries:{id}:name"), "Someone else");
}

#[tokio::test]
async fn the_page_speaks_spanish_to_who_asks_for_it() {
    let book = book_of(PER_PAGE + 1);
    let mut tester = tester(&book);
    tester.set_header(ACCEPT_LANGUAGE, "es-PA,es;q=0.9,en;q=0.5");

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_contains("<title>Libro de visitas</title>")
        .assert_text("count", "6 entradas")
        .assert_text("entries:6:remove", "Quitar")
        .assert_text("pager:newer", "Más recientes")
        .assert_text("pager:position", "Página 1 de 2")
        .assert_text("pager:older", "Más antiguas")
        .assert_contains("Un ejemplo de Bails");
}

#[tokio::test]
async fn a_language_it_does_not_speak_gets_english() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.set_header(ACCEPT_LANGUAGE, "de-DE,de;q=0.9");

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_contains("<title>Guestbook</title>")
        .assert_text("count", "One entry")
        .assert_text("entries:1:remove", "Remove")
        .assert_contains("An example of Bails");
}

#[test]
fn both_languages_have_every_text() {
    texts().check().unwrap();
}
