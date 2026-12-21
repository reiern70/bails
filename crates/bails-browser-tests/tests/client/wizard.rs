//! The wizard of Advanced Widgets (#65) in a browser, in the team's tab of the account example: the tab chosen shows
//! the wizard; Next refuses the step's input with its messages, by Ajax, and Enter in a field presses it; Previous goes
//! back keeping what was typed; a step shows when the step before asks for it; and Finish adds the invitee to the team.
//! Without scripts, Enter in a field presses Next though the buttons are above the body (#476).

use antilia_widgets::wizard::{ButtonsPosition, WizardButton, WizardState};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, Wizard};
use axum::Router;
use bails::{App, Component, Container, Label, Mode, Page, PageContext, Result, TextField, Texts, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use serde::{Deserialize, Serialize};

/// The path of the wizard's part `part`.
fn wizard(part: &str) -> String {
    format!("tabs:team:invite:form:{part}")
}

/// Waits until the wizard shows step `key`, its title saying `title`.
async fn shows(tab: &Tab, key: &str, title: &str) {
    tab.wait_for(&format!(
        "byPath('{}') !== null && byPath('{}').textContent === '{title}'",
        wizard(&format!("body:{key}")),
        wizard("title")
    ))
    .await;
}

/// The JavaScript expression of the texts of the messages the wizard shows.
fn messages() -> String {
    format!(
        "Array.from(byPath('{}').querySelectorAll('li'), (item) => item.textContent.trim())",
        wizard("feedback")
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_wizard_in_a_tab_checks_each_step_goes_back_and_finishes() {
    let server = Server::start(Router::new().bails(account::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.wait_for("document.querySelector('#bails-tabs .antilia-tabs-overflow-button') !== null")
        .await;
    tab.run("window.marker = 'kept'").await;

    // The team's tab brings the wizard, at its first step.
    tab.click(&by_id("bails-tabs-tab-team")).await;
    shows(&tab, "person", "Who to invite").await;
    assert!(
        tab.eval::<bool>(&format!("byPath('{}').disabled", wizard("previous")))
            .await
    );

    // Next with nothing typed: the step's fields refuse it, by Ajax.
    tab.click(&by_path(&wizard("next"))).await;
    tab.wait_for(&format!("{}.length === 2", messages())).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&messages()).await,
        ["The name is required.", "The email is required."]
    );

    // Enter in a field presses Next: the step's own check refuses an email the browser lets through.
    tab.type_into(&by_path(&wizard("body:person:name")), "Grace Hopper")
        .await;
    tab.type_into(&by_path(&wizard("body:person:email")), "grace@example")
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{}[0] === 'grace@example is not an email address.'",
        messages()
    ))
    .await;
    assert_eq!(tab.value(&by_path(&wizard("body:person:name"))).await, "Grace Hopper");
    tab.run(&format!("byPath('{}').value = ''", wizard("body:person:email")))
        .await;
    tab.type_into(&by_path(&wizard("body:person:email")), "grace@example.com")
        .await;
    tab.click(&by_path(&wizard("next"))).await;
    shows(&tab, "access", "What they may do").await;
    tab.wait_for(&format!("document.activeElement === byPath('{}')", wizard("title")))
        .await;
    assert_eq!(tab.eval::<Vec<String>>(&messages()).await, Vec::<String>::new());

    // A note asked for brings its step; Previous leaves it without checks, keeping what was typed.
    tab.click(&by_path(&wizard("body:access:noted"))).await;
    tab.click(&by_path(&wizard("next"))).await;
    shows(&tab, "note", "A note for them").await;
    tab.type_into(&by_path(&wizard("body:note:message")), "Welcome aboard")
        .await;
    tab.click(&by_path(&wizard("previous"))).await;
    shows(&tab, "access", "What they may do").await;
    tab.click(&by_path(&wizard("next"))).await;
    shows(&tab, "note", "A note for them").await;
    assert_eq!(
        tab.value(&by_path(&wizard("body:note:message"))).await,
        "Welcome aboard"
    );
    tab.click(&by_path(&wizard("next"))).await;
    shows(&tab, "confirm", "Send the invitation?").await;
    assert_eq!(
        tab.text(&by_path(&wizard("body:confirm:summary"))).await,
        "Grace Hopper <grace@example.com>"
    );
    assert_eq!(
        tab.text(&by_path(&wizard("body:confirm:as-member"))).await,
        "as a member"
    );

    // Finish adds the invitee to the team, and the wizard starts again.
    tab.click(&by_path(&wizard("finish"))).await;
    tab.wait_for("byPath('tabs:team:members:0:who')?.textContent === 'Grace Hopper'")
        .await;
    shows(&tab, "person", "Who to invite").await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept", "all by Ajax");
}

#[template("wizard_top.html")]
struct GuestView;

#[derive(Default, Serialize, Deserialize)]
struct Guest {
    wizard: WizardState,
    name: String,
    city: String,
}

/// A wizard with all its buttons above its body: Cancel, First and Previous come before Next.
struct GuestPage;

impl Page for GuestPage {
    type Params = ();
    type State = Guest;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Guest> {
        Ok(Guest::default())
    }

    fn build(_guest: &Guest) -> Box<dyn Component<Guest>> {
        Box::new(GuestView {
            wizard: Wizard::new(lens!(Guest => wizard))
                .buttons(&WizardButton::ALL)
                .buttons_position(ButtonsPosition::Top)
                .with_children(guest_view::Wizard {
                    who: Container::new(guest_view::wizard::Who {
                        name: TextField::new(lens!(Guest => name)).required(),
                    }),
                    from: Container::new(guest_view::wizard::From {
                        city: TextField::new(lens!(Guest => city)).required(),
                    }),
                    hello: Container::new(guest_view::wizard::Hello {
                        greeting: Label::new(|guest: &Guest| format!("Hello, {} from {}.", guest.name, guest.city)),
                    }),
                }),
        })
    }
}

/// Types `text` into the field at `path`, in a tab without scripts, and presses Enter in it.
async fn enter(tab: &Tab, path: &str, text: &str) {
    tab.run(&format!("document.querySelector({:?}).focus()", by_path(path)))
        .await;
    tab.type_text(text).await;
    tab.press("Enter").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_enter_in_a_field_presses_next_with_the_buttons_above_the_body() {
    let texts = Texts::builder()
        .add("en", "who = Who you are\nfrom = Where from\nhello = Hello\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<GuestPage>("/guest")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/guest")).await;
    let title = |text: &str| {
        format!(
            "document.querySelector({:?})?.textContent === {text:?}",
            by_path("wizard:form:title")
        )
    };
    tab.wait_for(&title("Who you are")).await;
    assert!(
        tab.eval::<bool>(&format!(
            "document.querySelector({:?}).compareDocumentPosition(document.querySelector({:?})) \
             === Node.DOCUMENT_POSITION_FOLLOWING",
            by_path("wizard:form:cancel"),
            by_path("wizard:form:body")
        ))
        .await,
        "the buttons are above the body"
    );

    // On each step, Enter goes on, not to Cancel, First or Previous before Next.
    enter(&tab, "wizard:form:body:who:name", "Ada").await;
    tab.wait_for(&title("Where from")).await;
    enter(&tab, "wizard:form:body:from:city", "Lima").await;
    tab.wait_for(&title("Hello")).await;
    assert_eq!(
        tab.text(&by_path("wizard:form:body:hello:greeting")).await,
        "Hello, Ada from Lima."
    );
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}
