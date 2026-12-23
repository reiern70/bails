//! The contacts, driven with the tester: the dialog opened by a link, its form refused in it by Ajax and saved, the
//! second dialog over the first, closed by the browser's event, and the notifications, those the handlers send and
//! the page's feedback messages; the same without the client. The dialogs and the notifications in a browser are the
//! tests of `widgets/` and of `crates/bails-browser-tests`.

use bails::Mode;
use bails_test::Tester;
use contacts::{ContactsPage, app, texts};
use http::header::ACCEPT_LANGUAGE;
use serde_json::{Value, json};

async fn contacts() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<ContactsPage>(()).await;
    tester
}

/// Whether the dialog at `path` is open: the server writes its backdrop, and the text of its cross, only then.
#[track_caller]
fn open(tester: &Tester, path: &str) -> bool {
    let element = tester.element(path).unwrap_or_else(|| panic!("no {path}"));
    let open = element.attribute("data-close-label").is_some();
    assert_eq!(
        element
            .html()
            .contains("<div class=\"modal-dialog-overlay\" popover=\"manual\">"),
        open,
        "{}",
        element.html()
    );
    open
}

/// The notifications the server writes in the stack of the render (#278): those of the Ajax answer's update of the
/// notifications, or of the page.
fn notified(tester: &Tester) -> Vec<Value> {
    // The stack of the render, in the Ajax answer's update of it, or in the page.
    let incoming = "bails:path=\"page:notifications:dismiss:incoming\"";
    let html = match tester
        .ajax_answer()
        .filter(|answer| answer.redirect.is_none() && !answer.reload)
    {
        Some(answer) => answer
            .updates
            .iter()
            .find_map(|update| update.html.split_once(incoming).map(|(_, rest)| rest.to_owned()))
            .unwrap_or_default(),
        None => tester
            .element("page:notifications:dismiss:incoming")
            .map(|element| element.html().to_owned())
            .unwrap_or_default(),
    };
    let html = html.split("<template").next().unwrap_or_default();
    let between = |text: &str, start: &str, end: &str| {
        text.split_once(start)
            .and_then(|(_, rest)| rest.split_once(end))
            .map_or(String::new(), |(inside, _)| inside.to_owned())
    };
    html.split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            let kind = between(notification, "data-type=\"", "\"");
            let body = between(notification, "class=\"antilia-notification-body\">", "</div>");
            json!({"type": kind, "body": body})
        })
        .collect()
}

/// The feedback messages the notifications of the render show, written by the server: their levels and their texts.
#[track_caller]
fn feedback(tester: &Tester) -> Value {
    let element = tester
        .element("page:notifications:dismiss:incoming")
        .or_else(|| tester.element("page:notifications:incoming"))
        .unwrap();
    let between = |text: &'_ str, start: &str, end: &str| {
        text.split_once(start)
            .and_then(|(_, rest)| rest.split_once(end))
            .map_or(String::new(), |(inside, _)| inside.to_owned())
    };
    element
        .html()
        .split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            json!({
                "type": between(notification, "data-type=\"", "\""),
                "body": between(notification, "class=\"antilia-notification-body\">", "</div>"),
            })
        })
        .collect()
}

#[tokio::test]
async fn a_contact_is_added_in_the_dialog_which_shows_what_it_refuses_and_closes_once_saved() {
    let mut tester = contacts().await;
    tester.assert_text("page:people:rows:0:name", "Ada Lovelace");
    assert!(!open(&tester, "page:edit"));

    tester.click("page:add").await;
    tester.assert_updated("page:edit");
    assert!(open(&tester, "page:edit"));

    tester
        .form("page:edit:form")
        .fill("name", "")
        .fill("email", "grace")
        .submit_with("save")
        .await;
    tester
        .assert_updated("page:edit:form")
        .assert_not_updated("page:edit")
        .assert_feedback(
            "page:edit:form:messages",
            &["Please write a name.", "That is not an email address."],
        );
    assert!(open(&tester, "page:edit"), "refused, it stays open");

    tester
        .form("page:edit:form")
        .fill("name", "Grace Hopper")
        .fill("email", "grace@example.com")
        .submit_with("save")
        .await;
    tester
        .assert_updated("page:edit")
        .assert_updated("page:people")
        .assert_text("page:people:rows:1:name", "Grace Hopper")
        .assert_text("page:people:rows:1:email", "grace@example.com");
    assert!(!open(&tester, "page:edit"));
    assert_eq!(
        notified(&tester),
        [json!({"type": "success", "body": "Grace Hopper was added."})]
    );
}

#[tokio::test]
async fn a_name_the_book_has_opens_a_dialog_over_the_first_which_closes_by_itself() {
    let mut tester = contacts().await;
    tester.click("page:add").await;
    tester
        .form("page:edit:form")
        .fill("name", "Ada Lovelace")
        .submit_with("save")
        .await;
    tester
        .assert_updated("page:edit:twice")
        .assert_text("page:edit:twice:name", "Ada Lovelace");
    assert!(open(&tester, "page:edit") && open(&tester, "page:edit:twice"));

    tester.fire("page:edit:twice", "close").await;
    assert!(!open(&tester, "page:edit:twice"));
    assert!(open(&tester, "page:edit"), "back to the first");
    assert_eq!(notified(&tester), Vec::<Value>::new());

    tester
        .form("page:edit:form")
        .fill("name", "Ada Lovelace")
        .submit_with("save")
        .await;
    tester.click("page:edit:twice:yes").await;
    assert!(!open(&tester, "page:edit"));
    tester.assert_text("page:people:rows:1:name", "Ada Lovelace");
    assert_eq!(
        notified(&tester),
        [json!({"type": "success", "body": "Ada Lovelace was added."})]
    );
}

#[tokio::test]
async fn closed_in_the_browser_without_saving_the_dialog_tells_nobody_was_added() {
    let mut tester = contacts().await;
    tester.click("page:add").await;
    tester
        .form("page:edit:form")
        .fill("name", "Grace")
        .submit_with("save")
        .await;
    tester.click("page:add").await;

    tester.fire("page:edit", "close").await;
    assert!(!open(&tester, "page:edit"));
    assert_eq!(
        notified(&tester),
        [json!({"type": "info", "body": "Nobody was added."})]
    );

    tester.click("page:add").await;
    tester.assert_value("page:edit:form:name", "");
}

#[tokio::test]
async fn a_contact_removed_is_a_feedback_message_the_notifications_show() {
    let mut tester = contacts().await;
    assert_eq!(feedback(&tester), json!([]));

    tester.click("page:people:rows:0:remove").await;
    tester
        .assert_updated("page:people")
        .assert_updated("page:notifications")
        .assert_visible("page:people:empty");
    assert_eq!(
        feedback(&tester),
        json!([{"type": "success", "body": "Ada Lovelace was removed."}])
    );
}

#[tokio::test]
async fn without_javascript_the_pages_show_the_dialog_and_the_notification() {
    let mut tester = contacts().await;
    tester.set_javascript(false);

    tester.click("page:add").await;
    assert!(open(&tester, "page:edit"));

    tester.form("page:edit:form").fill("name", "").submit_with("save").await;
    assert!(open(&tester, "page:edit"));
    tester.assert_feedback("page:edit:form:messages", &["Please write a name."]);

    tester
        .form("page:edit:form")
        .fill("name", "Grace Hopper")
        .submit_with("save")
        .await;
    assert!(!open(&tester, "page:edit"));
    tester.assert_text("page:people:rows:1:name", "Grace Hopper");
    assert_eq!(
        notified(&tester),
        [json!({"type": "success", "body": "Grace Hopper was added."})]
    );

    // The crosses are links to their dialogs' event `close` (#327).
    tester.click("page:add").await;
    tester
        .form("page:edit:form")
        .fill("name", "Grace Hopper")
        .submit_with("save")
        .await;
    assert!(open(&tester, "page:edit:twice"));
    tester.click("page:edit:twice:close").await;
    assert!(!open(&tester, "page:edit:twice"));
    assert!(open(&tester, "page:edit"));
    assert_eq!(notified(&tester), Vec::<Value>::new());

    tester.click("page:edit:close").await;
    assert!(!open(&tester, "page:edit"));
    assert_eq!(
        notified(&tester),
        [json!({"type": "info", "body": "Nobody was added."})]
    );
}

#[tokio::test]
async fn a_contact_s_email_shows_under_the_list_with_its_caption_which_comes_and_goes_with_it() {
    let mut tester = contacts().await;
    tester
        .assert_invisible("page:chosen")
        .assert_invisible("page:hide")
        .assert_not_contains("The email of");

    tester.click("page:people:rows:0:show").await;
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(
        answer.updates[0].id, "bails-page:chosen~enclosure",
        "the enclosure, in the place of the email's link"
    );
    tester
        .assert_text("page:whose", "Ada Lovelace")
        .assert_text("page:chosen", "ada@example.com")
        .assert_attribute("page:chosen", "href", "mailto:ada@example.com")
        .assert_contains("The email of");

    tester.click("page:hide").await;
    assert_eq!(
        tester.ajax_answer().unwrap().updates[0].id,
        "bails-page:chosen~enclosure"
    );
    tester
        .assert_invisible("page:chosen")
        .assert_invisible("page:whose")
        .assert_not_contains("The email of");
}

#[tokio::test]
async fn removing_the_chosen_contact_hides_its_email() {
    let mut tester = contacts().await;
    tester.click("page:people:rows:0:show").await;
    tester.assert_visible("page:chosen");

    tester.click("page:people:rows:0:remove").await;

    tester
        .assert_invisible("page:chosen")
        .assert_not_contains("The email of");
}

#[tokio::test]
async fn the_contacts_speak_english_spanish_french_and_german() {
    for (language, title, required, not_email, added, nobody) in [
        (
            "en",
            "Contacts",
            "Please write a name.",
            "That is not an email address.",
            "Grace Hopper was added.",
            "Nobody was added.",
        ),
        (
            "es",
            "Contactos",
            "Escriba un nombre.",
            "Esa no es una dirección de correo electrónico.",
            "Se ha añadido a Grace Hopper.",
            "No se ha añadido a nadie.",
        ),
        (
            "fr",
            "Contacts",
            "Indiquez un nom.",
            "Ce n’est pas une adresse e-mail.",
            "Contact ajouté\u{a0}: Grace Hopper.",
            "Aucun contact n’a été ajouté.",
        ),
        (
            "de",
            "Kontakte",
            "Bitte geben Sie einen Namen ein.",
            "Das ist keine E-Mail-Adresse.",
            "Grace Hopper wurde hinzugefügt.",
            "Es wurde niemand hinzugefügt.",
        ),
    ] {
        let mut tester = Tester::new(app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<ContactsPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\""))
            .assert_contains(&format!("<title>{title}</title>"));

        tester.click("page:add").await;
        tester
            .form("page:edit:form")
            .fill("name", "")
            .fill("email", "grace")
            .submit_with("save")
            .await;
        tester.assert_feedback("page:edit:form:messages", &[required, not_email]);

        tester
            .form("page:edit:form")
            .fill("name", "Grace Hopper")
            .fill("email", "grace@example.com")
            .submit_with("save")
            .await;
        assert_eq!(notified(&tester), [json!({"type": "success", "body": added})]);

        tester.click("page:add").await;
        tester.fire("page:edit", "close").await;
        assert_eq!(notified(&tester), [json!({"type": "info", "body": nobody})]);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
