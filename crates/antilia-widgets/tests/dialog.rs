//! The dialog and the notifications of Advanced Widgets (#63): a dialog opened and closed by the server, its state in
//! the page's, closed by the browser with the event `close`, a form in it refused by Ajax without closing it, two
//! dialogs one over the other; and the notifications handlers send, which follow the browser to the next page it
//! shows, with the page's feedback messages shown as notifications.

use antilia_widgets::{Dialog, DialogSize, DialogState, Notifications, NotifyExt, Widget, WidgetTextsExt, WidgetsExt};
use bails::form::{FeedbackPanel, Level};
use bails::{
    App, Button, Component, Form, HeadItem, Label, Link, Mode, Page, PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[template("templates/contacts.html")]
struct ContactsView;

#[derive(Default, Serialize, Deserialize)]
struct Contacts {
    names: Vec<String>,
    name: String,
    edit: DialogState,
    confirm: DialogState,
    closed: u32,
}

struct ContactsPage;

impl Page for ContactsPage {
    type Params = ();
    type State = Contacts;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Contacts> {
        Ok(Contacts::default())
    }

    fn build(_contacts: &Contacts) -> Box<dyn Component<Contacts>> {
        Box::new(ContactsView {
            notifications: Notifications::new().feedback_within("greet"),
            count: Label::new(|contacts: &Contacts| contacts.names.len()),
            add: Link::new(|contacts: &mut Contacts, cx| contacts.edit.open(cx, "edit")),
            greet: Link::new(|_: &mut Contacts, cx| {
                cx.info("Hello.");
                cx.add("notifications");
            }),
            edit: Dialog::new(lens!(Contacts => edit))
                .size(DialogSize::Medium)
                .on_close(|contacts: &mut Contacts, cx| {
                    contacts.closed += 1;
                    cx.notify(Level::Info, "Nobody was added.");
                })
                .with_children(contacts_view::Edit {
                    form: Form::new(contacts_view::edit::Form {
                        messages: FeedbackPanel::within_parent(),
                        name: TextField::new(lens!(Contacts => name)).required(),
                        save: Button::new(|contacts: &mut Contacts, cx| {
                            let name = std::mem::take(&mut contacts.name);
                            cx.notify(Level::Success, format!("{name} was added."));
                            contacts.names.push(name);
                            contacts.edit.close(cx, "edit");
                            cx.add("count");
                        }),
                        ask: Button::new(|contacts: &mut Contacts, cx| contacts.confirm.open(cx, "edit:confirm")),
                    })
                    .on_error(|_: &mut Contacts, cx| cx.add("edit:form")),
                    confirm: Dialog::new(lens!(Contacts => confirm))
                        .close_on_click(true)
                        .with_children(contacts_view::edit::Confirm {
                            who: Label::new(|contacts: &Contacts| contacts.name.clone()),
                            yes: Link::new(|contacts: &mut Contacts, cx| {
                                let name = std::mem::take(&mut contacts.name);
                                cx.notify(Level::Success, format!("{name} was added."));
                                contacts.names.push(name);
                                contacts.confirm.close(cx, "edit:confirm");
                                contacts.edit.close(cx, "edit");
                                cx.add("count");
                            }),
                        }),
                }),
        })
    }
}

fn app() -> App {
    App::builder()
        .mode(Mode::Development)
        .mount::<ContactsPage>("/contacts")
        .widgets()
        .build()
}

async fn contacts() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ContactsPage>(()).await;
    tester
}

/// The options of the widget at `path`.
fn options(tester: &Tester, path: &str) -> Value {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    serde_json::from_str(element.attribute("data-antilia-options").unwrap()).unwrap()
}

/// The version of the widget at `path`.
fn version(tester: &Tester, path: &str) -> String {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute("data-bails-widget").unwrap().to_owned()
}

/// The notifications the calls of the answer or of the page show.
fn shown(tester: &Tester) -> Vec<Value> {
    tester
        .calls()
        .into_iter()
        .map(|call| {
            assert_eq!(call.name, "antilia.notifications.show");
            assert_eq!(call.args.len(), 1);
            call.args[0].clone()
        })
        .collect()
}

// The dialog.

#[tokio::test]
async fn a_closed_dialog_is_its_element_alone_and_a_link_opens_it_by_ajax() {
    let mut tester = contacts().await;
    tester
        .assert_attribute("edit", "data-antilia", "dialog")
        .assert_attribute("edit", "class", "dialog-theme-default");
    assert_eq!(options(&tester, "edit")["open"], false);
    assert!(
        tester.element("edit:form").is_none(),
        "nothing of a closed dialog is written"
    );
    assert!(!tester.html().contains("modal-dialog-overlay"));
    let url = tester
        .element("edit")
        .unwrap()
        .attribute("data-bails-on-close")
        .unwrap()
        .to_owned();
    assert!(url.contains("edit"), "{url}");
    let closed = version(&tester, "edit");

    tester.click("add").await;
    tester.assert_updated("edit").assert_value("edit:form:name", "");
    assert_eq!(
        options(&tester, "edit"),
        json!({
            "open": true,
            "closeOnEscape": true,
            "closeOnClick": false,
            "trapFocus": true,
            "draggable": true,
            "foldable": true,
            "size": "medium",
            "closeLabel": "Close",
        })
    );
    assert_ne!(version(&tester, "edit"), closed, "open, the client replaces it whole");
    let dialog = tester.element("edit").unwrap();
    assert!(
        dialog.html().contains(
            "<div class=\"modal-dialog-overlay\"><div class=\"modal-dialog\" role=\"dialog\" aria-modal=\"true\">\
             <div class=\"modal-dialog-content\">"
        ),
        "{}",
        dialog.html()
    );
    assert!(
        dialog
            .html()
            .contains("<h2 class=\"modal-dialog-title\">New contact</h2>")
    );
    assert_eq!(
        options(&tester, "edit:confirm")["open"],
        false,
        "the dialog over it stays closed"
    );

    tester.reload().await;
    assert_eq!(options(&tester, "edit")["open"], true, "the page's state has it open");
    tester.assert_value("edit:form:name", "");
}

#[tokio::test]
async fn a_refused_submit_in_the_dialog_updates_its_form_by_ajax_and_leaves_it_open() {
    let mut tester = contacts().await;
    tester.click("add").await;
    let open = version(&tester, "edit");

    tester.form("edit:form").fill("name", "").submit_with("save").await;
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.redirect, None, "the page stays");
    assert!(!answer.reload);
    tester
        .assert_updated("edit:form")
        .assert_not_updated("edit")
        .assert_not_updated("count")
        .assert_feedback("edit:form:messages", &["name is required."])
        .assert_attribute("edit:form:name", "aria-invalid", "true");
    assert_eq!(version(&tester, "edit"), open, "the client leaves the dialog as it is");
    assert_eq!(shown(&tester), Vec::<Value>::new());

    tester.form("edit:form").fill("name", "Ada").submit_with("save").await;
    tester
        .assert_updated("edit")
        .assert_updated("count")
        .assert_text("count", "1");
    assert_eq!(options(&tester, "edit")["open"], false, "saved, it closes");
    assert!(tester.element("edit:form").is_none());
    assert_eq!(shown(&tester), [json!({"type": "success", "body": "Ada was added."})]);
}

#[tokio::test]
async fn without_javascript_the_page_loads_with_the_dialog_open_and_the_notification_comes_with_the_page() {
    let mut tester = contacts().await;
    tester.set_javascript(false);

    tester.click("add").await;
    assert!(tester.ajax_answer().is_none());
    assert_eq!(options(&tester, "edit")["open"], true);

    tester.form("edit:form").fill("name", "").submit_with("save").await;
    assert_eq!(options(&tester, "edit")["open"], true, "refused, it stays open");
    tester.assert_feedback("edit:form:messages", &["name is required."]);
    assert_eq!(shown(&tester), Vec::<Value>::new());

    tester.form("edit:form").fill("name", "Ada").submit_with("save").await;
    assert_eq!(options(&tester, "edit")["open"], false);
    tester.assert_text("count", "1");
    assert_eq!(
        shown(&tester),
        [json!({"type": "success", "body": "Ada was added."})],
        "kept across the post/redirect/get, the page shows it"
    );

    tester.reload().await;
    assert_eq!(shown(&tester), Vec::<Value>::new(), "once");
}

#[tokio::test]
async fn the_browser_closes_the_dialog_with_the_event_close_and_its_handler_runs() {
    let mut tester = contacts().await;
    tester.click("add").await;
    tester.form("edit:form").fill("name", "").submit_with("save").await;

    tester.fire("edit", "close").await;
    tester.assert_updated("edit");
    assert_eq!(options(&tester, "edit")["open"], false);
    assert!(tester.element("edit:form").is_none());
    assert_eq!(shown(&tester), [json!({"type": "info", "body": "Nobody was added."})]);

    tester.fire("edit", "close").await;
    let answer = tester.ajax_answer().unwrap();
    assert!(answer.updates.is_empty(), "closed already, nothing changes");
    assert_eq!(
        shown(&tester),
        Vec::<Value>::new(),
        "and its handler does not run again"
    );

    tester.reload().await;
    assert_eq!(options(&tester, "edit")["open"], false, "the page's state follows");
    tester.click("add").await;
    tester.assert_value("edit:form:name", "");
}

#[tokio::test]
async fn a_dialog_opens_over_another_and_each_closes_by_itself() {
    let mut tester = contacts().await;
    tester.click("add").await;
    tester.form("edit:form").fill("name", "Grace").submit_with("ask").await;
    tester
        .assert_updated("edit:confirm")
        .assert_not_updated("edit")
        .assert_text("edit:confirm:who", "Grace");
    assert_eq!(options(&tester, "edit")["open"], true);
    assert_eq!(options(&tester, "edit:confirm")["open"], true);
    assert_eq!(options(&tester, "edit:confirm")["closeOnClick"], true);
    let overlays = tester
        .element("edit")
        .unwrap()
        .html()
        .matches("modal-dialog-overlay")
        .count();
    assert_eq!(overlays, 2, "the one over it is in the first's content");

    tester.reload().await;
    assert_eq!(
        options(&tester, "edit:confirm")["open"],
        true,
        "both open after a reload"
    );

    tester.fire("edit:confirm", "close").await;
    tester.assert_updated("edit:confirm").assert_not_updated("edit");
    assert_eq!(options(&tester, "edit:confirm")["open"], false);
    assert_eq!(options(&tester, "edit")["open"], true, "the one below stays open");
    assert_eq!(
        shown(&tester),
        Vec::<Value>::new(),
        "the confirmation has no close handler"
    );

    tester.form("edit:form").submit_with("ask").await;
    tester.click("edit:confirm:yes").await;
    tester.assert_updated("edit").assert_text("count", "1");
    assert_eq!(options(&tester, "edit")["open"], false);
    assert_eq!(shown(&tester), [json!({"type": "success", "body": "Grace was added."})]);
}

#[tokio::test]
async fn the_dialog_asks_for_its_script_and_style_sheets() {
    let tester = contacts().await;
    let head = tester.head();
    let asks = |start: &str, end: &str| {
        head.iter()
            .any(|item| item.url.starts_with(start) && item.url.ends_with(end))
    };
    assert!(asks("/_bails/widgets/dialog-", ".js"), "{head:?}");
    assert!(asks("/_bails/widgets/dialog-", ".css"), "{head:?}");
    assert!(asks("/_bails/widgets/look-", ".css"), "{head:?}");
}

// The notifications.

#[tokio::test]
async fn the_notifications_are_an_empty_element_with_the_texts_of_their_buttons_and_levels() {
    let tester = contacts().await;
    tester.assert_attribute("notifications", "data-antilia", "notifications");
    let element = tester.element("notifications").unwrap();
    assert_eq!(element.name(), "div");
    assert!(element.html().ends_with("></div>"), "{}", element.html());
    assert_eq!(
        options(&tester, "notifications"),
        json!({
            "position": "top-right",
            "timeout": 5000,
            "errorTimeout": 0,
            "max": 5,
            "pauseOnHover": true,
            "closeLabel": "Close",
            "label": "Notifications",
            "titles": {"success": "Success", "error": "Error", "warning": "Warning", "info": "Information"},
        })
    );
    let head = tester.head();
    assert!(
        head.contains(&HeadItem::script(<Notifications as Widget>::script().url())),
        "{head:?}"
    );
}

#[tokio::test]
async fn the_feedback_messages_the_notifications_show_start_them_anew_once() {
    let mut tester = contacts().await;
    let quiet = version(&tester, "notifications");

    tester.click("greet").await;
    tester.assert_updated("notifications");
    assert_eq!(
        options(&tester, "notifications")["show"],
        json!([{"type": "info", "body": "Hello."}])
    );
    let greeted = version(&tester, "notifications");
    assert_ne!(
        greeted, quiet,
        "a new version, so the client starts them anew and they show it"
    );

    tester.click("greet").await;
    assert_ne!(
        version(&tester, "notifications"),
        greeted,
        "the same message of another event is shown again"
    );

    tester.click("add").await;
    tester.assert_not_updated("notifications");
    tester.reload().await;
    assert_eq!(
        options(&tester, "notifications").get("show"),
        None,
        "the messages are those of the event before"
    );
}

#[tokio::test]
async fn the_notifications_and_the_dialog_read_their_texts_in_the_page_language() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ContactsPage>("/contacts")
        .widgets()
        .texts(bails::Texts::builder().widget_texts(&["es"]).build().unwrap())
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(http::header::ACCEPT_LANGUAGE, "es");
    tester.start::<ContactsPage>(()).await;

    let notifications = options(&tester, "notifications");
    assert_eq!(notifications["closeLabel"], "Cerrar");
    assert_eq!(notifications["label"], "Notificaciones");
    assert_eq!(notifications["titles"]["success"], "Éxito");
    assert_eq!(notifications["titles"]["info"], "Información");

    tester.click("add").await;
    assert_eq!(
        options(&tester, "edit")["closeLabel"],
        "Cerrar",
        "and the dialog's close button"
    );
}
