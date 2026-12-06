//! The wizard of Advanced Widgets (#65) in a browser, in the team's tab of the account example: the tab chosen shows
//! the wizard; Next refuses the step's input with its messages, by Ajax, and Enter in a field presses it; Previous goes
//! back keeping what was typed; a step shows when the step before asks for it; and Finish adds the invitee to the team.

use axum::Router;
use bails::Mode;
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};

/// The markup id of the wizard's part `part`.
fn wizard(part: &str) -> String {
    format!("bails-tabs:team:invite:form:{part}")
}

/// Waits until the wizard shows step `key`, its title saying `title`.
async fn shows(tab: &Tab, key: &str, title: &str) {
    tab.wait_for(&format!(
        "document.getElementById('{}') !== null && document.getElementById('{}').textContent === '{title}'",
        wizard(&format!("body:{key}")),
        wizard("title")
    ))
    .await;
}

/// The JavaScript expression of the texts of the messages the wizard shows.
fn messages() -> String {
    format!(
        "Array.from(document.getElementById('{}').querySelectorAll('li'), (item) => item.textContent.trim())",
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
    assert!(!tab.has(&by_id(&wizard("previous"))).await);

    // Next with nothing typed: the step's fields refuse it, by Ajax.
    tab.click(&by_id(&wizard("next"))).await;
    tab.wait_for(&format!("{}.length === 2", messages())).await;
    assert_eq!(
        tab.eval::<Vec<String>>(&messages()).await,
        ["The name is required.", "The email is required."]
    );

    // Enter in a field presses Next: the step's own check refuses an email the browser lets through.
    tab.type_into(&by_id(&wizard("body:person:name")), "Grace Hopper").await;
    tab.type_into(&by_id(&wizard("body:person:email")), "grace@example")
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "{}[0] === 'grace@example is not an email address.'",
        messages()
    ))
    .await;
    assert_eq!(tab.value(&by_id(&wizard("body:person:name"))).await, "Grace Hopper");
    tab.run(&format!(
        "document.getElementById('{}').value = ''",
        wizard("body:person:email")
    ))
    .await;
    tab.type_into(&by_id(&wizard("body:person:email")), "grace@example.com")
        .await;
    tab.click(&by_id(&wizard("next"))).await;
    shows(&tab, "access", "What they may do").await;
    tab.wait_for(&format!("document.activeElement?.id === '{}'", wizard("title")))
        .await;
    assert_eq!(tab.eval::<Vec<String>>(&messages()).await, Vec::<String>::new());

    // A note asked for brings its step; Previous leaves it without checks, keeping what was typed.
    tab.click(&by_id(&wizard("body:access:noted"))).await;
    tab.click(&by_id(&wizard("next"))).await;
    shows(&tab, "note", "A note for them").await;
    tab.type_into(&by_id(&wizard("body:note:message")), "Welcome aboard")
        .await;
    tab.click(&by_id(&wizard("previous"))).await;
    shows(&tab, "access", "What they may do").await;
    tab.click(&by_id(&wizard("next"))).await;
    shows(&tab, "note", "A note for them").await;
    assert_eq!(tab.value(&by_id(&wizard("body:note:message"))).await, "Welcome aboard");
    tab.click(&by_id(&wizard("next"))).await;
    shows(&tab, "confirm", "Send the invitation?").await;
    assert_eq!(
        tab.text(&by_id(&wizard("body:confirm:summary"))).await,
        "Grace Hopper <grace@example.com>"
    );
    assert_eq!(tab.text(&by_id(&wizard("body:confirm:as-member"))).await, "as a member");

    // Finish adds the invitee to the team, and the wizard starts again.
    tab.click(&by_id(&wizard("finish"))).await;
    tab.wait_for("document.getElementById('bails-tabs:team:members:0:who')?.textContent === 'Grace Hopper'")
        .await;
    shows(&tab, "person", "Who to invite").await;
    assert_eq!(tab.eval::<String>("window.marker").await, "kept", "all by Ajax");
}
