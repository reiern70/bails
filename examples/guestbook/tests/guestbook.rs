//! The guestbook, driven with the tester as a browser would drive it: its entries newest first, a page at a time,
//! signing it with the form and the form's checks, removing entries, by Ajax and without JavaScript, its texts in English
//! and Spanish, French and German, the language chosen, the name the session keeps, and the entries as JSON.

use bails::{ComponentPath, Mode};
use bails_test::{StatusCode, Tester};
use guestbook::{EntriesJson, Entry, Guestbook, GuestbookPage, MESSAGE_LENGTH, NAME_LENGTH, PER_PAGE, app, texts};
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
        .assert_text("book:count", "3 entries")
        .assert_text("book:entries:3:name", "Visitor 3")
        .assert_text("book:entries:3:message", "Message 3")
        .assert_text("book:entries:1:name", "Visitor 1")
        .assert_invisible("book:empty")
        .assert_invisible("book:pager");
    assert!(position(&tester, "Visitor 3") < position(&tester, "Visitor 2"));
    assert!(position(&tester, "Visitor 2") < position(&tester, "Visitor 1"));
}

#[tokio::test]
async fn an_empty_guestbook_says_so() {
    let book = Guestbook::new();
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_text("book:empty", "No one has written yet.")
        .assert_invisible("book:count")
        .assert_invisible("book:pager");
}

#[tokio::test]
async fn one_entry_is_counted_in_the_singular() {
    let book = book_of(1);
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;

    tester.assert_text("book:count", "One entry");
}

#[tokio::test]
async fn the_entries_come_a_page_at_a_time() {
    let book = book_of(PER_PAGE * 2 + 1);
    let mut tester = tester(&book);

    tester.start::<GuestbookPage>(()).await;
    tester
        .assert_text("book:pager:position", "Page 1 of 3")
        .assert_visible("book:entries:11:name")
        .assert_visible("book:entries:7:name")
        .assert_invisible("book:entries:6:name")
        .assert_attribute("book:pager:newer", "aria-disabled", "true");

    tester.click("book:pager:older").await.click("book:pager:older").await;
    tester
        .assert_text("book:pager:position", "Page 3 of 3")
        .assert_text("book:entries:1:name", "Visitor 1")
        .assert_invisible("book:entries:2:name")
        .assert_attribute("book:pager:older", "aria-disabled", "true");

    tester.click("book:pager:newer").await;
    tester
        .assert_text("book:pager:position", "Page 2 of 3")
        .assert_visible("book:entries:6:name")
        .assert_visible("book:entries:2:name");
}

#[tokio::test]
async fn removing_an_entry_takes_it_out_of_the_guestbook() {
    let book = book_of(3);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    tester.click("book:entries:2:remove").await;

    tester
        .assert_page::<GuestbookPage>()
        .assert_updated("book")
        .assert_text("book:count", "2 entries")
        .assert_visible("book:entries:3:name")
        .assert_invisible("book:entries:2:name")
        .assert_visible("book:entries:1:name");
    let names: Vec<String> = book.entries().into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["Visitor 3", "Visitor 1"]);
}

#[tokio::test]
async fn removing_and_paging_update_the_book_alone() {
    let book = book_of(PER_PAGE + 2);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    tester.click("book:pager:older").await;
    let answer = tester.ajax_answer().expect("the click went by Ajax");
    let updated: Vec<&str> = answer.updates.iter().map(|update| update.id.as_str()).collect();
    let book_id = ComponentPath::parse("book").unwrap().markup_id();
    assert_eq!(updated, [book_id]);
    assert_eq!(answer.redirect, None);
    tester.assert_text("book:pager:position", "Page 2 of 2");

    tester.click("book:entries:2:remove").await;
    tester
        .assert_updated("book")
        .assert_text("book:count", format!("{} entries", PER_PAGE + 1).as_str())
        .assert_invisible("book:entries:2:name");

    // The answers brought the page's new versions, so a reload shows the second page still.
    tester.reload().await;
    tester.assert_text("book:pager:position", "Page 2 of 2");
}

#[tokio::test]
async fn without_javascript_removing_and_paging_load_the_page_whole() {
    let book = book_of(PER_PAGE + 2);
    let mut tester = tester(&book);
    tester.set_javascript(false);
    tester.start::<GuestbookPage>(()).await;

    tester.click("book:pager:older").await;
    tester.click("book:entries:2:remove").await;

    assert!(tester.ajax_answer().is_none());
    tester
        .assert_page::<GuestbookPage>()
        .assert_text("book:pager:position", "Page 2 of 2")
        .assert_text("book:count", format!("{} entries", PER_PAGE + 1).as_str())
        .assert_visible("book:entries:1:name")
        .assert_invisible("book:entries:2:name");
}

#[tokio::test]
async fn removing_the_last_entry_of_the_last_page_shows_the_page_before() {
    let book = book_of(PER_PAGE + 1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    tester.click("book:pager:older").await;
    tester.assert_text("book:pager:position", "Page 2 of 2");

    tester.click("book:entries:1:remove").await;

    tester
        .assert_invisible("book:pager")
        .assert_text("book:count", format!("{PER_PAGE} entries").as_str())
        .assert_visible(&format!("book:entries:{}:name", PER_PAGE + 1));
}

#[tokio::test]
async fn each_request_shows_what_the_guestbook_holds_now() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    let id = book.add("Someone else", "Written meanwhile");
    tester.reload().await;

    tester
        .assert_text("book:count", "2 entries")
        .assert_text(&format!("book:entries:{id}:name"), "Someone else");
}

#[tokio::test]
async fn the_page_speaks_spanish_to_who_asks_for_it() {
    let book = book_of(PER_PAGE + 1);
    let mut tester = tester(&book);
    tester.set_header(ACCEPT_LANGUAGE, "es-PA,es;q=0.9,en;q=0.5");

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_contains("<html lang=\"es\" ")
        .assert_contains("<title>Libro de visitas</title>")
        .assert_text("book:count", "6 entradas")
        .assert_text("book:entries:6:remove", "Quitar")
        .assert_text("book:pager:newer", "Más recientes")
        .assert_text("book:pager:position", "Página 1 de 2")
        .assert_text("book:pager:older", "Más antiguas")
        .assert_contains("Un ejemplo de Bails");
}

#[tokio::test]
async fn a_language_it_does_not_speak_gets_english() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.set_header(ACCEPT_LANGUAGE, "pt-BR,pt;q=0.9");

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_contains("<html lang=\"en\" ")
        .assert_contains("<title>Guestbook</title>")
        .assert_text("book:count", "One entry")
        .assert_text("book:entries:1:remove", "Remove")
        .assert_contains("An example of Bails");
}

#[tokio::test]
async fn signing_adds_the_entry_on_top_and_thanks_the_visitor() {
    let book = book_of(PER_PAGE + 1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    tester.click("book:pager:older").await;

    tester
        .form("form")
        .fill("name", "  Ana  ")
        .fill("message", "Hello from Panama!")
        .submit_with("sign")
        .await;

    tester
        .assert_updated("feedback")
        .assert_updated("form")
        .assert_updated("book")
        .assert_feedback("feedback", &["Thank you for writing, Ana!"])
        .assert_text("book:count", "7 entries")
        .assert_text("book:pager:position", "Page 1 of 2")
        .assert_value("form:name", "Ana")
        .assert_value("form:message", "");
    let newest = &book.entries()[0];
    assert_eq!(
        (newest.name.as_str(), newest.message.as_str()),
        ("Ana", "Hello from Panama!")
    );
    tester.assert_text(&format!("book:entries:{}:message", newest.id), "Hello from Panama!");
}

#[tokio::test]
async fn the_form_refuses_an_entry_without_a_name_or_a_message() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    tester
        .form("form")
        .fill("message", "Who am I?")
        .submit_with("sign")
        .await;

    tester
        .assert_feedback("feedback", &["Please write your name."])
        .assert_attribute("form:name", "aria-invalid", "true")
        .assert_no_attribute("form:message", "aria-invalid")
        .assert_value("form:message", "Who am I?")
        .assert_text("book:count", "One entry");
    assert_eq!(book.entries().len(), 1);

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("message", "")
        .submit_with("sign")
        .await;

    tester.assert_feedback("feedback", &["Please write a message."]);
    assert_eq!(book.entries().len(), 1);
}

#[tokio::test]
async fn the_form_refuses_a_name_or_a_message_too_long() {
    let book = Guestbook::new();
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    let name = "N".repeat(NAME_LENGTH + 1);
    let message = "M".repeat(MESSAGE_LENGTH + 1);

    tester
        .form("form")
        .fill("name", &name)
        .fill("message", &message)
        .submit_with("sign")
        .await;

    tester
        .assert_feedback(
            "feedback",
            &[
                &format!("Name can be at most {NAME_LENGTH} characters long."),
                &format!("Message can be at most {MESSAGE_LENGTH} characters long."),
            ],
        )
        .assert_value("form:name", &name)
        .assert_value("form:message", &message)
        .assert_visible("book:empty");
    assert!(book.entries().is_empty());
}

#[tokio::test]
async fn the_forms_messages_speak_spanish_too() {
    let book = Guestbook::new();
    let mut tester = tester(&book);
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<GuestbookPage>(()).await;
    tester
        .assert_text("form:sign", "Firmar el libro de visitas")
        .assert_contains(r#"<label for="name">Nombre</label>"#);

    tester
        .form("form")
        .fill("name", &"N".repeat(NAME_LENGTH + 1))
        .submit_with("sign")
        .await;
    tester.assert_feedback(
        "feedback",
        &[
            &format!("Nombre admite como mucho {NAME_LENGTH} caracteres."),
            "Escriba un mensaje.",
        ],
    );

    tester
        .form("form")
        .fill("name", "Bruno")
        .fill("message", "¡Hola!")
        .submit_with("sign")
        .await;
    tester.assert_feedback("feedback", &["¡Gracias por escribir, Bruno!"]);
}

#[tokio::test]
async fn the_session_keeps_the_name_for_the_next_visits() {
    let book = Guestbook::new();
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    tester.assert_value("form:name", "");
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("message", "First")
        .submit_with("sign")
        .await;

    tester.start::<GuestbookPage>(()).await;

    tester
        .assert_value("form:name", "Ana")
        .assert_value("form:message", "")
        .assert_feedback("feedback", &[]);
}

#[tokio::test]
async fn without_javascript_the_form_works_too() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.set_javascript(false);
    tester.start::<GuestbookPage>(()).await;

    tester.form("form").fill("name", "Ana").submit_with("sign").await;
    tester.assert_feedback("feedback", &["Please write a message."]);

    tester
        .form("form")
        .fill("message", "No script here")
        .submit_with("sign")
        .await;
    assert!(tester.ajax_answer().is_none());
    tester
        .assert_feedback("feedback", &["Thank you for writing, Ana!"])
        .assert_text("book:count", "2 entries")
        .assert_value("form:message", "");
}

#[tokio::test]
async fn the_language_chosen_is_kept_for_the_next_visits() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    tester.assert_text("book:count", "One entry");

    tester.click("languages:es").await;
    tester
        .assert_contains("<html lang=\"es\" ")
        .assert_contains("<title>Libro de visitas</title>")
        .assert_text("book:count", "Una entrada");

    // The session keeps the choice: a fresh visit gets it too.
    tester.start::<GuestbookPage>(()).await;
    tester.assert_text("book:count", "Una entrada");
}

#[tokio::test]
async fn the_language_chosen_wins_over_the_browsers() {
    let book = book_of(1);
    let mut tester = tester(&book);
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<GuestbookPage>(()).await;
    tester.assert_text("book:entries:1:remove", "Quitar");

    tester.click("languages:en").await;

    tester
        .assert_contains("<title>Guestbook</title>")
        .assert_text("book:entries:1:remove", "Remove");
    tester.reload().await;
    tester.assert_text("book:entries:1:remove", "Remove");
}

#[tokio::test]
async fn the_entries_download_as_json() {
    let book = book_of(2);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;
    tester.assert_contains(r#"<a href="/entries.json">Download the entries as JSON</a>"#);

    let fetched = tester.fetch_url("/entries.json").await;

    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.content_type(), Some("application/json"));
    assert_eq!(fetched.file_name().as_deref(), Some("guestbook.json"));
    assert_eq!(fetched.json::<Vec<Entry>>(), book.entries());
    assert_eq!(
        tester.fetch::<EntriesJson>(()).await.json::<Vec<Entry>>(),
        book.entries()
    );
    // The download leaves the page as it was.
    tester.assert_page::<GuestbookPage>();
}

#[tokio::test]
async fn the_guestbook_speaks_french_and_german_too() {
    let book = book_of(2);
    let mut tester = tester(&book);
    tester.start::<GuestbookPage>(()).await;

    tester.click("languages:fr").await;
    tester
        .assert_contains("<title>Livre d’or</title>")
        .assert_text("book:count", "2 messages")
        .assert_text("book:entries:1:remove", "Supprimer");

    tester.click("languages:de").await;
    tester
        .assert_contains("<title>Gästebuch</title>")
        .assert_text("book:count", "2 Einträge")
        .assert_text("book:entries:1:remove", "Entfernen");
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
