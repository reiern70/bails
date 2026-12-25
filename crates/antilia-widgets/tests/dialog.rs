//! The dialog of Advanced Widgets (#63), rendered on the server (#229): a dialog opened and closed by the server, its
//! state in the page's, written whole with its roles and what the browser does, closed by the browser with the event
//! `close`, a form in it refused by Ajax without closing it, two dialogs one over the other, its options and its looks;
//! and the notifications its handlers send, which follow the browser to the next page it shows. The notifications
//! themselves are tested in `notifications.rs`.

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::{
    ConfirmDiscard, Dialog, DialogClose, DialogSize, DialogState, Look, LookExt, Notifications, NotifyExt,
    WidgetTextsExt, WidgetsExt,
};
use bails::form::{FeedbackPanel, Level};
use bails::{
    App, Args, Button, Component, ComponentExt, Constant, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    Text, TextField, TrustedHtml, TrustedLabel, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const ASKED: Handle = Handle::new();
const CLOSED: Handle = Handle::new();
const COUNT: Handle = Handle::new();
const EDIT_FORM: Handle = Handle::new();
const HEARD: Handle = Handle::new();
const NOTIFICATIONS: Handle = Handle::new();
const OUTER_FORM: Handle = Handle::new();
const SAID: Handle = Handle::new();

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
            notifications: Notifications::new().feedback_within("greet").handle(NOTIFICATIONS),
            count: Label::new(|contacts: &Contacts| contacts.names.len()).handle(COUNT),
            add: Link::new(|contacts: &mut Contacts, cx| contacts.edit.open(cx, "edit")),
            greet: Link::new(|_: &mut Contacts, cx| {
                cx.info("Hello.");
                cx.add(&NOTIFICATIONS);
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
                            cx.add(&COUNT);
                        }),
                        ask: Button::new(|contacts: &mut Contacts, cx| contacts.confirm.open(cx, "edit:confirm")),
                    })
                    .on_error(|_: &mut Contacts, cx| cx.add(&EDIT_FORM))
                    .handle(EDIT_FORM),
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
                                cx.add(&COUNT);
                            }),
                        }),
                }),
        })
    }
}

#[template("templates/dialogs_options.html")]
struct OptionsView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    plain: DialogState,
    styled: DialogState,
}

/// Two dialogs, one with each option changed, the other of a size and a look.
struct OptionsPage;

impl Page for OptionsPage {
    type Params = ();
    type State = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    fn build(_shown: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(OptionsView {
            open: Link::new(|shown: &mut Shown, cx| {
                shown.plain.open(cx, "plain");
                shown.styled.open(cx, "styled");
            }),
            plain: Dialog::new(lens!(Shown => plain))
                .close_on_escape(false)
                .close_on_click(true)
                .trap_focus(false)
                .draggable(false)
                .foldable(false)
                .width("40em")
                .labelled_by("plain-title"),
            styled: Dialog::new(lens!(Shown => styled))
                .size(DialogSize::Large)
                .look(|_: &Shown| Look::BOOTSTRAP),
        })
    }
}

fn app() -> App {
    App::builder()
        .mode(Mode::Development)
        .mount::<ContactsPage>("/contacts")
        .mount::<OptionsPage>("/options")
        .widgets()
        .build()
}

async fn contacts() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ContactsPage>(()).await;
    tester
}

/// The attribute `name` of the element at `path`.
fn attribute(tester: &Tester, path: &str, name: &str) -> Option<String> {
    let element = tester.element(path).unwrap_or_else(|| panic!("no element at {path}"));
    element.attribute(name).map(str::to_owned)
}

/// Whether the dialog at `path` is open: its element says what the browser does only then.
fn is_open(tester: &Tester, path: &str) -> bool {
    attribute(tester, path, "data-close-label").is_some()
}

/// The start tag of the element at `path`, with its attributes in their order.
fn start_tag(tester: &Tester, path: &str) -> String {
    let html = tester
        .element(path)
        .unwrap_or_else(|| panic!("no element at {path}"))
        .html()
        .to_owned();
    html[..=html.find('>').expect("a start tag")].to_owned()
}

/// The notifications the server writes in the stack of the render (#278): those of the Ajax answer's update of the
/// notifications, or of the page; their kinds and texts.
fn shown(tester: &Tester) -> Vec<Value> {
    // The stack of the render, in the Ajax answer's update of it, or in the page.
    let incoming = "bails:path=\"notifications:dismiss:incoming\"";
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
            .element("notifications:dismiss:incoming")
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
            json!({
                "type": between(notification, "data-type=\"", "\""),
                "body": between(notification, "class=\"antilia-notification-body\">", "</div>"),
            })
        })
        .collect()
}

// The dialog.

#[tokio::test]
async fn a_closed_dialog_is_its_element_alone_and_a_link_opens_it_by_ajax() {
    let mut tester = contacts().await;
    tester
        .assert_attribute("edit", "data-antilia-dialog", "0")
        .assert_attribute("edit", "class", "dialog-theme-default");
    for name in [
        "data-antilia",
        "data-antilia-options",
        "data-bails-widget",
        "data-close-label",
    ] {
        assert_eq!(attribute(&tester, "edit", name), None, "{name}");
    }
    assert!(!is_open(&tester, "edit"));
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

    tester.click("add").await;
    tester.assert_updated("edit").assert_value("edit:form:name", "");
    // Open, its element says what the browser does, and counts one opening more.
    assert_eq!(
        start_tag(&tester, "edit"),
        format!(
            "<div bails:id=\"edit\" class=\"dialog-theme-default\" data-antilia-dialog=\"1\" \
             data-bails-on-close=\"{url}\" data-close-on-escape=\"\" data-trap-focus=\"\" data-close-label=\"Close\" \
             id=\"bails-edit\" bails:path=\"edit\">"
        )
    );
    let dialog = tester.element("edit").unwrap();
    assert!(
        dialog.html().contains(
            "<div class=\"modal-dialog-overlay\" popover=\"manual\"><div class=\"modal-dialog modal-dialog-medium modal-dialog-draggable \
             modal-dialog-foldable modal-dialog-sized\" role=\"dialog\" aria-modal=\"true\" tabindex=\"0\" \
             aria-labelledby=\"bails-edit-title\"><div class=\"modal-dialog-content\">"
        ),
        "{}",
        dialog.html()
    );
    assert!(
        dialog
            .html()
            .contains("<h2 id=\"bails-edit-title\" class=\"modal-dialog-title\">New contact</h2>")
    );
    assert!(!is_open(&tester, "edit:confirm"), "the dialog over it stays closed");

    tester.reload().await;
    assert!(is_open(&tester, "edit"), "the page's state has it open");
    tester.assert_value("edit:form:name", "");

    // Opened anew, it counts one more, which the browser starts anew.
    tester.fire("edit", "close").await;
    tester.click("add").await;
    tester.assert_attribute("edit", "data-antilia-dialog", "2");
}

#[tokio::test]
async fn a_refused_submit_in_the_dialog_updates_its_form_by_ajax_and_leaves_it_open() {
    let mut tester = contacts().await;
    tester.click("add").await;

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
    tester.assert_attribute("edit", "data-antilia-dialog", "1");
    assert_eq!(shown(&tester), Vec::<Value>::new());

    tester.form("edit:form").fill("name", "Ada").submit_with("save").await;
    tester
        .assert_updated("edit")
        .assert_updated("count")
        .assert_text("count", "1");
    assert!(!is_open(&tester, "edit"), "saved, it closes");
    assert!(tester.element("edit:form").is_none());
    assert_eq!(shown(&tester), [json!({"type": "success", "body": "Ada was added."})]);
}

#[tokio::test]
async fn without_javascript_the_page_loads_with_the_dialog_open_and_the_notification_comes_with_the_page() {
    let mut tester = contacts().await;
    tester.set_javascript(false);

    tester.click("add").await;
    assert!(tester.ajax_answer().is_none());
    assert!(is_open(&tester, "edit"));

    tester.form("edit:form").fill("name", "").submit_with("save").await;
    assert!(is_open(&tester, "edit"), "refused, it stays open");
    tester.assert_feedback("edit:form:messages", &["name is required."]);
    assert_eq!(shown(&tester), Vec::<Value>::new());

    tester.form("edit:form").fill("name", "Ada").submit_with("save").await;
    assert!(!is_open(&tester, "edit"));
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
    assert!(!is_open(&tester, "edit"));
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
    assert!(!is_open(&tester, "edit"), "the page's state follows");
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
    assert!(is_open(&tester, "edit"));
    assert!(is_open(&tester, "edit:confirm"));
    assert_eq!(
        attribute(&tester, "edit:confirm", "data-close-on-click").as_deref(),
        Some("")
    );
    assert_eq!(attribute(&tester, "edit", "data-close-on-click"), None);
    let overlays = tester
        .element("edit")
        .unwrap()
        .html()
        .matches("modal-dialog-overlay")
        .count();
    assert_eq!(overlays, 2, "the one over it is in the first's content");

    tester.reload().await;
    assert!(is_open(&tester, "edit:confirm"), "both open after a reload");

    tester.fire("edit:confirm", "close").await;
    tester.assert_updated("edit:confirm").assert_not_updated("edit");
    assert!(!is_open(&tester, "edit:confirm"));
    assert!(is_open(&tester, "edit"), "the one below stays open");
    assert_eq!(
        shown(&tester),
        Vec::<Value>::new(),
        "the confirmation has no close handler"
    );

    tester.form("edit:form").submit_with("ask").await;
    tester.click("edit:confirm:yes").await;
    tester.assert_updated("edit").assert_text("count", "1");
    assert!(!is_open(&tester, "edit"));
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
    assert!(asks("/_bails/widgets/modules/dialog-", ".js"), "{head:?}");
    assert!(
        !asks("/_bails/widgets/dialog-", ".js"),
        "not Advanced Widgets' script: {head:?}"
    );
    assert!(asks("/_bails/widgets/dialog-", ".css"), "{head:?}");
    assert!(asks("/_bails/widgets/look-", ".css"), "{head:?}");
}

#[tokio::test]
async fn the_dialog_reads_its_texts_in_the_page_language() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ContactsPage>("/contacts")
        .widgets()
        .texts(bails::Texts::builder().widget_texts(&["es"]).build().unwrap())
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(http::header::ACCEPT_LANGUAGE, "es");
    tester.start::<ContactsPage>(()).await;

    tester.click("add").await;
    assert_eq!(
        attribute(&tester, "edit", "data-close-label").as_deref(),
        Some("Cerrar"),
        "the close button's"
    );
}

#[tokio::test]
async fn the_dialog_writes_its_options_its_size_and_its_look() {
    let mut tester = Tester::new(app());
    tester.start::<OptionsPage>(()).await;
    tester.click("open").await;

    // Each option changed: Escape and the focus left alone, the backdrop closing it, the header doing nothing, its
    // width, and its name by the template's title.
    let url = attribute(&tester, "plain", "data-bails-on-close").unwrap();
    assert_eq!(
        start_tag(&tester, "plain"),
        format!(
            "<div bails:id=\"plain\" class=\"dialog-theme-default\" data-antilia-dialog=\"1\" \
             data-bails-on-close=\"{url}\" data-close-on-click=\"\" data-width=\"40em\" data-close-label=\"Close\" \
             id=\"bails-plain\" bails:path=\"plain\">"
        )
    );
    tester.assert_contains(
        "<div class=\"modal-dialog-overlay\" popover=\"manual\"><div class=\"modal-dialog modal-dialog-sized\" role=\"dialog\" \
         aria-modal=\"true\" aria-labelledby=\"plain-title\"><div class=\"modal-dialog-content\">\
         <h2 id=\"plain-title\" class=\"modal-dialog-title\">Plain</h2>",
    );

    // Large, in Bootstrap's look: the look's classes on the dialog and its size, and on its content.
    let styled = tester.element("styled").unwrap().html().to_owned();
    assert!(
        styled.contains(
            "<div class=\"modal-dialog-overlay\" popover=\"manual\"><div class=\"modal-dialog modal-dialog-large modal-lg \
             modal-dialog-draggable modal-dialog-foldable modal-dialog-sized\" role=\"dialog\" aria-modal=\"true\" \
             tabindex=\"0\"><div class=\"modal-dialog-content modal-content\">"
        ),
        "{styled}"
    );
}

#[template("templates/dialog_looks.html")]
struct LooksView;

#[derive(Default, Serialize, Deserialize)]
struct Looks {
    look: Look,
    edit: DialogState,
    ask: DialogState,
}

/// A dialog and a confirm in the look of the state, which the dialog's form changes.
struct LooksPage;

impl Page for LooksPage {
    type Params = ();
    type State = Looks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Looks> {
        Ok(Looks::default())
    }

    fn build(_looks: &Looks) -> Box<dyn Component<Looks>> {
        Box::new(LooksView {
            open: Link::new(|looks: &mut Looks, cx| {
                looks.edit.open(cx, "edit");
                looks.ask.open(cx, "ask");
            }),
            edit: Dialog::new(lens!(Looks => edit))
                .look(|looks: &Looks| looks.look)
                .with_children(looks_view::Edit {
                    title: Label::new(Constant("Edit")),
                    form: Form::new(looks_view::edit::Form {
                        restyle: Link::new(|looks: &mut Looks, cx| {
                            looks.look = Look::BOOTSTRAP;
                            cx.add(&EDIT_FORM);
                        }),
                    })
                    .handle(EDIT_FORM),
                }),
            ask: ConfirmDiscard::new(lens!(Looks => ask)).look(|_: &Looks| Look::DAISYUI),
        })
    }
}

#[tokio::test]
async fn the_parts_a_template_writes_take_the_classes_of_the_look() {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<LooksPage>("/looks")
            .widgets()
            .texts(bails::Texts::builder().widget_texts(&["en"]).build().unwrap())
            .build(),
    );
    tester.start::<LooksPage>(()).await;
    tester.click("open").await;
    tester.assert_status(StatusCode::OK);

    // In Antilia's look, the template as it is.
    let html = tester.element("edit").unwrap().html().to_owned();
    for part in [
        "<div class=\"modal-dialog-header\">",
        "class=\"modal-dialog-title\"",
        "class=\"own modal-dialog-close\"",
        "class=\"modal-dialog-body\"",
        "<div class=\"modal-dialog-footer\">",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }

    // An update of the form alone follows the look chosen since.
    tester.click("edit:form:restyle").await;
    let form = tester.element("edit:form").unwrap().html().to_owned();
    for part in [
        "class=\"modal-dialog-body modal-body\"",
        "<div class=\"modal-dialog-footer modal-footer\">class=\"modal-dialog-footer\"",
    ] {
        assert!(form.contains(part), "{part}: {form}");
    }

    // Opened again, the whole dialog: its static elements and its components'.
    tester.click("open").await;
    let html = tester.element("edit").unwrap().html().to_owned();
    for part in [
        "<div class=\"modal-dialog-header modal-header\">",
        "class=\"modal-dialog-title modal-title fs-5\"",
        "class=\"own modal-dialog-close btn-close\"",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }

    // A confirm's own markup too, in daisyUI's, which dresses the cross and the footer only.
    let ask = tester.element("ask").unwrap().html().to_owned();
    for part in [
        "<div class=\"modal-dialog-header\">",
        "class=\"modal-dialog-close btn btn-sm btn-circle btn-ghost\"",
        "<div class=\"modal-dialog-footer modal-action\">",
    ] {
        assert!(ask.contains(part), "{part}: {ask}");
    }
}

// The contract of `@antilia/rendered`.

#[template("templates/dialog_contract.html")]
struct ContractView;

#[derive(Default, Serialize, Deserialize)]
struct Contract {
    edit: DialogState,
    plain: DialogState,
    content: DialogState,
    untitled: DialogState,
    terms: DialogState,
    ask: DialogState,
}

/// A dialog of a form, one with each of its options the other way, one in the top layer with a footer, one without a
/// title, one without a cross that asks before it closes, and one that asks over changes.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Contract;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Contract> {
        Ok(Contract::default())
    }

    fn build(_contract: &Contract) -> Box<dyn Component<Contract>> {
        Box::new(ContractView {
            open: Link::new(|contract: &mut Contract, cx| contract.edit.open(cx, "edit")),
            other: Link::new(|contract: &mut Contract, cx| contract.plain.open(cx, "plain")),
            edit: Dialog::new(lens!(Contract => edit))
                .size(DialogSize::Medium)
                .top_layer(false),
            plain: Dialog::new(lens!(Contract => plain))
                .top_layer(false)
                .close_on_escape(false)
                .close_on_click(true)
                .trap_focus(false)
                .draggable(false)
                .foldable(false)
                .width("40em")
                .labelled_by("plain-title"),
            content_open: Link::new(|contract: &mut Contract, cx| contract.content.open(cx, "content")),
            content: Dialog::new(lens!(Contract => content)).size(DialogSize::Medium),
            untitled_open: Link::new(|contract: &mut Contract, cx| contract.untitled.open(cx, "untitled")),
            untitled: Dialog::new(lens!(Contract => untitled))
                .size(DialogSize::Small)
                .draggable(false)
                .foldable(false)
                .named(Constant("Delete the contact?")),
            terms_open: Link::new(|contract: &mut Contract, cx| contract.terms.open(cx, "terms")),
            terms: Dialog::new(lens!(Contract => terms))
                .size(DialogSize::Large)
                .close_on_escape(false)
                .draggable(false)
                .foldable(false)
                .confirm_discard(),
            ask_open: Link::new(|contract: &mut Contract, cx| contract.ask.open(cx, "ask")),
            ask: Dialog::new(lens!(Contract => ask))
                .size(DialogSize::Medium)
                .discard_message(Constant("The name is not saved."))
                .confirm_discard(),
        })
    }
}

/// The states the server writes, each with a fixture of the contract, its dialog, the link that opens it first, if
/// any, and whether the user then asks to close it over changes; the others are the module's, which the browser test
/// checks.
const WRITTEN: [(&str, &str, &str, Option<&str>, bool); 7] = [
    ("closed", "closed.html", "edit", None, false),
    ("open", "open.html", "edit", Some("open"), false),
    ("open", "open-options.html", "plain", Some("other"), false),
    ("open", "open-content.html", "content", Some("content_open"), false),
    ("untitled", "untitled.html", "untitled", Some("untitled_open"), false),
    ("uncrossed", "uncrossed.html", "terms", Some("terms_open"), false),
    ("confirming", "confirming.html", "ask", Some("ask_open"), true),
];

/// The fixtures of a wizard in a dialog, whose form the wizard writes as it lays out its steps: `wizard.rs` checks its
/// parts.
const IN_WIZARD: [&str; 1] = ["wizard.html"];

/// The states of the contract the module makes in the browser.
const MODULE_STATES: [&str; 4] = ["shown", "folded", "dragging", "closing"];

/// The element of the dialog.
const HOST: &str = "[data-antilia-dialog]";

/// The markup of the dialog at `path`, once `open` is clicked, if any, and the user asked to close it over changes, if
/// `asked`.
async fn contract_markup(path: &str, open: Option<&str>, asked: bool) -> String {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ContractPage>("/dialogs")
        .texts(bails::Texts::builder().widget_texts(&["en"]).build().unwrap())
        .widgets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ContractPage>(()).await;
    if let Some(link) = open {
        tester.click(link).await;
    }
    if asked {
        tester.fire_with(path, "closing", &[("modified", "true")]).await;
    }
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`: {}", tester.html()))
        .html()
        .to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("dialog");

    for (state, fixture, path, open, asked) in WRITTEN {
        let html = contract_markup(path, open, asked).await;
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, HOST),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, ..)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                MODULE_STATES.contains(&state.as_str())
                    || written.contains(&(state.as_str(), fixture.as_str()))
                    || IN_WIZARD.contains(&fixture.as_str()),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn markup_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("dialog");
    let html = contract_markup("edit", Some("open"), false).await;
    let check = |page: &str| markup_contract::check(&contract, "open", "open.html", page, HOST);

    assert_eq!(check(&html), Vec::<String>::new());
    assert_eq!(
        check(&html.replacen(r#" aria-modal="true""#, "", 1)),
        [
            r#"<div> 1:<div> 1:<div> has the attributes {"aria-labelledby": "edit-title", "class": "modal-dialog modal-dialog-draggable modal-dialog-foldable modal-dialog-medium modal-dialog-sized", "role": "dialog", "tabindex": "0"}, not {"aria-labelledby": "edit-title", "aria-modal": "true", "class": "modal-dialog modal-dialog-draggable modal-dialog-foldable modal-dialog-medium modal-dialog-sized", "role": "dialog", "tabindex": "0"}"#
        ]
    );
    // What the browser does is the server's to say: a dialog that Escape does not close is another dialog.
    assert_eq!(
        check(&html.replacen(r#" data-close-on-escape="""#, "", 1)),
        [
            r#"<div> has the attributes {"class": "dialog-theme-default", "data-antilia-dialog": "1", "data-close-label": "Close", "data-trap-focus": "", "id": "edit"}, not {"class": "dialog-theme-default", "data-antilia-dialog": "1", "data-close-label": "Close", "data-close-on-escape": "", "data-trap-focus": "", "id": "edit"}"#
        ]
    );
    assert_eq!(
        check(&html.replacen("modal-dialog-overlay", "modal-dialog-backdrop", 1)),
        [
            r#"<div> 1:<div> has the attributes {"class": "modal-dialog-backdrop"}, not {"class": "modal-dialog-overlay"}"#
        ]
    );
    // The server names the dialog by its title's id (#437).
    assert_eq!(
        check(&html.replacen(r#" id="bails-edit-title""#, "", 1)),
        [
            r#"<div> 1:<div> 1:<div> 1:<div> 1:<div> 1:<h2> has the attributes {"class": "modal-dialog-title"}, not {"class": "modal-dialog-title", "id": "edit-title"}"#
        ]
    );
    assert_eq!(
        check(&html.replacen(r#" data-modal-close="""#, "", 1)),
        [
            r#"<div> 1:<div> 1:<div> 1:<div> 3:<div> 1:<button> has the attributes {"type": "button"}, not {"data-modal-close": "", "type": "button"}"#
        ]
    );
}

// The title that names a dialog (#437).

#[template("templates/dialog_titles.html")]
struct TitlesView;

#[derive(Serialize, Deserialize)]
struct Titles {
    own: DialogState,
    spoken: DialogState,
    late: DialogState,
    twice: DialogState,
    raw: DialogState,
    field: String,
}

/// HTML a component writes that looks like a dialog's title.
const RAW_TITLE: &str = r#"<h2 class="modal-dialog-title">Raw</h2>"#;

/// Dialogs open from the start, whose templates wrote their titles each in a way.
struct TitlesPage;

impl Page for TitlesPage {
    type Params = ();
    type State = Titles;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Titles> {
        let open: DialogState = serde_json::from_value(json!({"open": true, "opened": 1})).unwrap();
        Ok(Titles {
            own: open.clone(),
            spoken: open.clone(),
            late: open.clone(),
            twice: open.clone(),
            raw: open,
            field: r#"<h2 class="modal-dialog-title">"#.to_owned(),
        })
    }

    fn build(_titles: &Titles) -> Box<dyn Component<Titles>> {
        Box::new(TitlesView {
            own: Dialog::new(lens!(Titles => own)),
            spoken: Dialog::new(lens!(Titles => spoken)).with_children(titles_view::Spoken {
                note: TrustedLabel::new(Constant(TrustedHtml::trust(RAW_TITLE))),
            }),
            late: Dialog::new(lens!(Titles => late)).with_children(titles_view::Late {
                first: Label::new(|_: &Titles| "First"),
            }),
            twice: Dialog::new(lens!(Titles => twice)),
            raw: Dialog::new(lens!(Titles => raw)).with_children(titles_view::Raw {
                html: TrustedLabel::new(Constant(TrustedHtml::trust(RAW_TITLE))),
                field: TextField::new(lens!(Titles => field)),
            }),
        })
    }
}

/// The `aria-labelledby` of the dialog in `html`, if any.
fn labelled_by(html: &str) -> Option<&str> {
    let rest = html.split_once(r#" aria-labelledby=""#)?.1;
    rest.split_once('"').map(|(id, _)| id)
}

#[tokio::test]
async fn a_dialog_is_named_by_the_title_its_template_wrote_before_its_components() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<TitlesPage>("/titles")
        .widgets()
        .texts(bails::Texts::builder().widget_texts(&["es"]).build().unwrap())
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TitlesPage>(()).await;
    let html = |path: &str| tester.element(path).unwrap().html().to_owned();

    // A title with an id of its own names the dialog by it.
    let own = html("own");
    assert_eq!(labelled_by(&own), Some("own-heading"), "{own}");
    assert!(
        own.contains(r#"<h2 id="own-heading" class="modal-dialog-title">Own</h2>"#),
        "{own}"
    );
    // A title without one gets the dialog's id and `-title`, its texts kept; nothing else does: not a comment, a
    // field's value or a text area's text the template wrote, nor the HTML a component writes.
    let spoken = html("spoken");
    assert_eq!(labelled_by(&spoken), Some("bails-spoken-title"), "{spoken}");
    assert!(
        spoken.contains(r#"<h2 id="bails-spoken-title" class="big modal-dialog-title" title="Cerrar">Cerrar</h2>"#),
        "{spoken}"
    );
    assert_eq!(spoken.matches("bails-spoken-title").count(), 2, "{spoken}");
    assert!(
        spoken.contains(r#"<input type="text" value="&lt;h2 class=&quot;modal-dialog-title&quot;&gt;">"#),
        "{spoken}"
    );
    assert!(
        spoken.contains(r#"<textarea>&lt;h2 class="modal-dialog-title"&gt;</textarea>"#),
        "{spoken}"
    );
    assert!(spoken.contains(RAW_TITLE), "{spoken}");
    // A title after a component, two titles, or only a component's: the server names the dialog by nothing, and the
    // module names it by its title's text.
    for path in ["late", "twice", "raw"] {
        let dialog = html(path);
        assert_eq!(labelled_by(&dialog), None, "{dialog}");
        assert!(!dialog.contains(&format!("bails-{path}-title")), "{dialog}");
    }
    let raw = html("raw");
    assert!(raw.contains(RAW_TITLE), "{raw}");
    assert!(
        raw.contains(r#"value="&lt;h2 class=&quot;modal-dialog-title&quot;&gt;""#),
        "{raw}"
    );
}

// The crosses that close their dialogs without JavaScript (#327).

#[template("templates/dialog_closers.html")]
struct ClosersView;

#[derive(Serialize, Deserialize)]
struct Closers {
    outer: DialogState,
    inner: DialogState,
    name: String,
    closed: u32,
    guarded: bool,
    asked: u32,
    misplaced: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Misplaced {
    misplaced: Option<String>,
}

/// A dialog with crosses in its header and its form, a dialog in it with its own, and crosses out of place.
struct ClosersPage;

impl Page for ClosersPage {
    type Params = Misplaced;
    type State = Closers;

    async fn init(params: Misplaced, _cx: &PageContext<'_>) -> Result<Closers> {
        Ok(Closers {
            outer: DialogState::shown(),
            inner: DialogState::shown(),
            name: String::new(),
            closed: 0,
            guarded: false,
            asked: 0,
            misplaced: params.misplaced.unwrap_or_default(),
        })
    }

    fn build(_closers: &Closers) -> Box<dyn Component<Closers>> {
        Box::new(ClosersView {
            outer: Dialog::new(lens!(Closers => outer))
                .can_close(|closers: &mut Closers, cx| {
                    if closers.guarded {
                        closers.asked += 1;
                        cx.add(&ASKED);
                    }
                    !closers.guarded
                })
                .on_close(|closers: &mut Closers, cx| {
                    closers.closed += 1;
                    cx.add(&CLOSED);
                })
                .with_children(closers_view::Outer {
                    title: Label::new(|_: &Closers| "Outer"),
                    close: DialogClose::new(),
                    form: Form::new(closers_view::outer::Form {
                        name: TextField::new(lens!(Closers => name)),
                        leave: DialogClose::new(),
                    })
                    .handle(OUTER_FORM),
                    refresh: Link::new(|_: &mut Closers, cx| cx.add(&OUTER_FORM)),
                    inner: Dialog::new(lens!(Closers => inner)).with_children(closers_view::outer::Inner {
                        close: DialogClose::new(),
                        span: DialogClose::new().visible_when(|closers: &Closers| closers.misplaced == "span"),
                    }),
                }),
            closed: Label::new(|closers: &Closers| closers.closed).handle(CLOSED),
            asked: Label::new(|closers: &Closers| closers.asked).handle(ASKED),
            guard: Link::new(|closers: &mut Closers, cx| {
                closers.guarded = true;
                cx.keep_page();
            }),
            stray: DialogClose::new().visible_when(|closers: &Closers| closers.misplaced == "stray"),
        })
    }
}

async fn closers() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ClosersPage>("/closers")
        .widgets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ClosersPage>(Misplaced::default()).await;
    tester
}

/// The URL of the event the link at `path` sends, from its `href`.
#[track_caller]
fn link_event(tester: &Tester, path: &str) -> String {
    let href = attribute(tester, path, "href").unwrap_or_else(|| panic!("{path} has no href"));
    bails::ajax::link_event_url(&href).unwrap_or_else(|| panic!("{href} is no link of an event"))
}

#[tokio::test]
async fn a_cross_links_to_the_close_of_the_dialog_around_it_titled_and_classed_unless_its_template_did() {
    let mut tester = closers().await;
    let outer = tester.event_url("outer", "close");
    let inner = tester.event_url("outer:inner", "close");

    assert_eq!(link_event(&tester, "outer:close"), outer);
    assert_eq!(
        link_event(&tester, "outer:form:leave"),
        outer,
        "from inside a form in the dialog"
    );
    assert_eq!(link_event(&tester, "outer:inner:close"), inner, "the nearest dialog's");
    assert_eq!(
        start_tag(&tester, "outer:inner:close"),
        format!(
            "<a bails:id=\"close\" class=\"modal-dialog-close\" href=\"{}\" title=\"Close\" aria-label=\"Close\" \
             bails:path=\"outer:inner:close\">",
            attribute(&tester, "outer:inner:close", "href")
                .unwrap()
                .replace('&', "&amp;")
        )
    );
    tester
        .assert_attribute("outer:form:leave", "class", "leave modal-dialog-close")
        .assert_attribute("outer:form:leave", "title", "Leave")
        .assert_attribute("outer:form:leave", "aria-label", "Close");

    // Written again by Ajax, a cross inside a form of the dialog still finds it.
    tester.click("outer:refresh").await;
    tester.assert_updated("outer:form");
    assert_eq!(link_event(&tester, "outer:form:leave"), outer);
}

#[tokio::test]
async fn without_javascript_a_cross_closes_its_dialog_whose_handler_runs() {
    let mut tester = closers().await;
    tester.set_javascript(false);

    tester.click("outer:inner:close").await;
    assert!(tester.ajax_answer().is_none());
    assert!(!is_open(&tester, "outer:inner"));
    assert!(is_open(&tester, "outer"));
    tester.assert_text("closed", "0");

    tester.click("outer:form:leave").await;
    assert!(!is_open(&tester, "outer"));
    tester.assert_text("closed", "1");
    tester.reload().await;
    assert!(!is_open(&tester, "outer"), "the page's state follows");
}

#[tokio::test]
async fn a_cross_that_is_no_link_or_outside_a_dialog_is_refused() {
    for misplaced in ["span", "stray"] {
        let mut tester = Tester::new(
            App::builder()
                .mode(Mode::Development)
                .mount::<ClosersPage>("/closers")
                .widgets()
                .build(),
        );
        tester
            .start::<ClosersPage>(Misplaced {
                misplaced: Some(misplaced.to_owned()),
            })
            .await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        assert!(
            tester
                .html()
                .contains("a DialogClose needs an &lt;a&gt; inside a Dialog"),
            "{misplaced}: {}",
            tester.html()
        );
    }
}

// A close the dialog's check refuses (#328).

#[tokio::test]
async fn a_close_its_check_refuses_leaves_the_dialog_open_its_handler_not_run_and_writes_what_the_check_added() {
    let mut tester = closers().await;
    tester.fire("outer", "close").await;
    assert!(!is_open(&tester, "outer"), "unguarded, it closes");
    tester.assert_text("closed", "1");

    let mut tester = closers().await;
    tester.click("guard").await;
    tester.fire("outer", "close").await;
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(
        answer
            .updates
            .iter()
            .map(|update| update.id.as_str())
            .collect::<Vec<_>>(),
        ["bails-asked"],
        "the dialog is not written again: the module shows it as it was"
    );
    tester.assert_text("asked", "1").assert_text("closed", "0");
    assert!(is_open(&tester, "outer"));
    tester.reload().await;
    assert!(is_open(&tester, "outer"), "the page's state has it open");

    // Without JavaScript the cross loads the page again, the dialog still open.
    tester.set_javascript(false);
    tester.click("outer:close").await;
    assert!(is_open(&tester, "outer"));
    tester.assert_text("asked", "2").assert_text("closed", "0");
}

// Asking before closing over changes (#513).

#[template("templates/dialog_confirms.html")]
struct ConfirmsView;

#[derive(Default, Serialize, Deserialize)]
struct Confirms {
    edit: DialogState,
    confirm: DialogState,
    note: DialogState,
    guarded: bool,
    notes: u32,
    said: Vec<String>,
    heard: Vec<bool>,
}

impl Confirms {
    fn say(&mut self, said: &str, cx: &mut bails::EventContext<'_>) {
        self.said.push(said.to_owned());
        cx.add(&SAID);
    }
}

/// A dialog that asks in a confirm of its own, a confirm of the page, and a dialog without a title whose handler hears
/// the closes asked for.
struct ConfirmsPage;

impl Page for ConfirmsPage {
    type Params = ();
    type State = Confirms;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Confirms> {
        Ok(Confirms {
            notes: 2,
            ..Confirms::default()
        })
    }

    fn build(_confirms: &Confirms) -> Box<dyn Component<Confirms>> {
        Box::new(ConfirmsView {
            open: Link::new(|confirms: &mut Confirms, cx| confirms.edit.open(cx, "edit")),
            guard: Link::new(|confirms: &mut Confirms, _cx| confirms.guarded = true),
            ask: Link::new(|confirms: &mut Confirms, cx| confirms.confirm.open(cx, "confirm")),
            note_open: Link::new(|confirms: &mut Confirms, cx| confirms.note.open(cx, "note")),
            edit: Dialog::new(lens!(Confirms => edit))
                .discard_message(|confirms: &Confirms| format!("{} said", confirms.said.len()))
                .confirm_discard()
                .discard_title(Constant("Drop the contact?"))
                .can_close(|confirms: &mut Confirms, _cx| !confirms.guarded)
                .on_close(|confirms: &mut Confirms, cx| confirms.say("closed", cx)),
            confirm: ConfirmDiscard::new(lens!(Confirms => confirm))
                .title(|confirms: &Confirms| Text::new("notes").with_args(Args::new().with("count", confirms.notes)))
                .on_discard(|confirms: &mut Confirms, cx| confirms.say("discarded", cx))
                .on_keep(|confirms: &mut Confirms, cx| confirms.say("kept", cx)),
            note: Dialog::new(lens!(Confirms => note))
                .named(Constant(Text::new("note")))
                .closing(|confirms: &mut Confirms, cx, closing| {
                    confirms.heard.push(closing.modified);
                    cx.add(&HEARD);
                    if !closing.modified {
                        confirms.note.close(cx, "note");
                    }
                }),
            said: Label::new(|confirms: &Confirms| confirms.said.join(", ")).handle(SAID),
            heard: Label::new(|confirms: &Confirms| format!("{:?}", confirms.heard)).handle(HEARD),
        })
    }
}

async fn confirms() -> Tester {
    let texts = bails::Texts::builder()
        .add("en", "notes = Discard { $count } notes?\nnote = A note\n")
        .widget_texts(&["en"])
        .build()
        .unwrap();
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ConfirmsPage>("/confirms")
        .texts(texts)
        .widgets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ConfirmsPage>(()).await;
    tester
}

/// The ids of the elements the last Ajax answer wrote again.
fn updated(tester: &Tester) -> Vec<String> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.updates.iter().map(|update| update.id.clone()).collect()
}

#[tokio::test]
async fn a_dialog_that_confirms_closes_at_once_without_changes_and_asks_in_its_confirm_over_them() {
    let mut tester = confirms().await;
    tester.click("open").await;
    assert_eq!(attribute(&tester, "edit", "data-close-on-request").as_deref(), Some(""));
    assert_eq!(
        attribute(&tester, "edit", "data-bails-on-closing").as_deref(),
        Some("/confirms?e=edit.closing")
    );
    assert_eq!(
        attribute(&tester, "edit:confirm-discard", "data-antilia-dialog").as_deref(),
        Some("0"),
        "its confirm waits after its backdrop, closed"
    );
    assert_eq!(
        tester.html().matches("popover=\"manual\"").count(),
        1,
        "a dialog is in the top layer unless it says otherwise"
    );

    tester.fire_with("edit", "closing", &[("modified", "true")]).await;
    assert_eq!(
        updated(&tester),
        ["bails-edit:confirm-discard"],
        "the confirm alone is written"
    );
    assert!(is_open(&tester, "edit"));
    assert!(is_open(&tester, "edit:confirm-discard"));
    let confirm = tester.element("edit:confirm-discard").unwrap().html().to_owned();
    for part in [
        "<div class=\"modal-dialog-overlay\" popover=\"manual\">",
        "modal-dialog modal-dialog-small modal-dialog-draggable modal-dialog-sized",
        ">Drop the contact?</h2>",
        ">0 said</div>",
        "data-modal-close=\"\" data-confirm=\"keep\"><span class=\"ant-button__label\">Keep editing</span>",
        "data-bails-on-click=\"/confirms?e=edit.discard\"",
    ] {
        assert!(confirm.contains(part), "{part} in {confirm}");
    }

    // Keep: the confirm closes alone.
    tester.fire("edit:confirm-discard", "close").await;
    assert!(!is_open(&tester, "edit:confirm-discard"));
    assert!(is_open(&tester, "edit"));
    tester.assert_text("said", "");

    // Discard: both close, and the dialog's handler runs.
    tester.fire_with("edit", "closing", &[("modified", "true")]).await;
    assert_eq!(
        attribute(&tester, "edit:confirm-discard", "data-antilia-dialog").as_deref(),
        Some("2"),
        "asked anew, it starts anew"
    );
    tester.click("edit:confirm-discard:discard").await;
    assert!(!is_open(&tester, "edit"));
    assert!(
        tester.element("edit:confirm-discard").is_none(),
        "the confirm goes with it"
    );
    tester.assert_text("said", "closed");

    // Without changes, it closes at once.
    tester.click("open").await;
    assert!(
        !is_open(&tester, "edit:confirm-discard"),
        "it opens without its confirm"
    );
    tester.fire_with("edit", "closing", &[("modified", "false")]).await;
    assert!(!is_open(&tester, "edit"));
    tester.assert_text("said", "closed, closed");

    // Closed, it asks nothing.
    tester.fire_with("edit", "closing", &[("modified", "true")]).await;
    assert!(tester.element("edit:confirm-discard").is_none());
}

#[tokio::test]
async fn discard_that_the_check_refuses_closes_the_confirm_and_leaves_the_dialog_open() {
    let mut tester = confirms().await;
    tester.click("open").await;
    tester.click("guard").await;
    tester.fire_with("edit", "closing", &[("modified", "true")]).await;
    tester.click("edit:confirm-discard:discard").await;
    assert_eq!(updated(&tester), ["bails-edit:confirm-discard"]);
    assert!(is_open(&tester, "edit"));
    assert!(!is_open(&tester, "edit:confirm-discard"));
    tester.assert_text("said", "");
}

#[tokio::test]
async fn a_confirm_of_the_page_runs_its_handlers_for_discard_and_keep() {
    let mut tester = confirms().await;
    assert_eq!(
        attribute(&tester, "confirm", "data-antilia-dialog").as_deref(),
        Some("0")
    );
    tester.click("ask").await;
    let confirm = tester.element("confirm").unwrap().html().to_owned();
    for part in [
        ">Discard 2 notes?</h2>",
        ">The changes are not saved.</div>",
        "data-bails-on-click=\"/confirms?e=confirm.discard\"",
    ] {
        assert!(confirm.contains(part), "{part} in {confirm}");
    }
    assert_eq!(attribute(&tester, "confirm", "data-close-on-request"), None);

    tester.click("confirm:discard").await;
    assert!(!is_open(&tester, "confirm"));
    tester.assert_text("said", "discarded");

    tester.click("ask").await;
    tester.fire("confirm", "close").await;
    assert!(!is_open(&tester, "confirm"));
    tester.assert_text("said", "discarded, kept");
}

#[tokio::test]
async fn a_dialog_that_asks_the_server_first_hears_whether_it_changed_and_its_handler_decides() {
    let mut tester = confirms().await;
    tester.click("note_open").await;
    let note = tester.element("note").unwrap().html().to_owned();
    assert!(
        note.contains("<div class=\"modal-dialog-overlay\" popover=\"manual\">"),
        "{note}"
    );
    assert!(note.contains("aria-label=\"A note\""), "{note}");
    assert!(!note.contains("aria-labelledby"), "{note}");
    assert!(
        !note.contains("confirm-discard"),
        "it has no confirm of its own: {note}"
    );

    tester.fire_with("note", "closing", &[("modified", "true")]).await;
    assert_eq!(updated(&tester), ["bails-heard"], "left open, it is not written again");
    assert!(is_open(&tester, "note"));
    tester.fire_with("note", "closing", &[]).await;
    assert!(!is_open(&tester, "note"));
    tester.assert_text("heard", "[true, false]");
}
