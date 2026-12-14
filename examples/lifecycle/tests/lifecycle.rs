//! The lifecycle, driven with the tester: what the listeners heard of each request, in order, with JavaScript and
//! without it; the sessions they counted; the event they refuse; the test ids they give in development; and the
//! application's start and stop; and the page a session that ended goes to, which signs in again (#793).

use bails::Mode;
use bails::lifecycle::{Outcome, Resolved};
use bails_test::{StatusCode, Tester};
use lifecycle::{Journal, LifecyclePage, LoggedOutPage, USER, app, builder};

/// A tester of the application in development, and its journal.
fn tester() -> (Tester, Journal) {
    let journal = Journal::default();
    (
        Tester::new(builder(Mode::Development, journal.clone()).build()),
        journal,
    )
}

/// What the page says was heard of the request that rendered it, in order.
fn heard(tester: &Tester) -> Vec<String> {
    (0..)
        .map_while(|index| tester.element(&format!("page:this_request:heard:{index}:said")))
        .map(|said| said.text().to_owned())
        .collect()
}

/// The text of the cell `cell` of the requests' row `row`.
fn cell(tester: &Tester, row: usize, cell: &str) -> String {
    tester
        .element(&format!("page:requests:rows:{row}:{cell}"))
        .unwrap_or_else(|| panic!("no {cell} in row {row}: {}", tester.html()))
        .text()
        .to_owned()
}

#[tokio::test]
async fn a_fresh_visit_shows_what_was_heard_of_it_in_order() {
    let (mut tester, journal) = tester();

    tester.start::<LifecyclePage>(()).await;

    tester.assert_status(StatusCode::OK);
    assert_eq!(
        heard(&tester),
        [
            "The request began, before Bails read it.",
            "Bails resolved it: the page LifecyclePage at /.",
            "A fresh visit is about to make the page LifecyclePage.",
            "The visit made version 0.",
            "The request's work succeeded, and is about to be kept.",
            "Version 0 was saved.",
            "The page starts to render, whole.",
        ]
    );
    tester
        .assert_text("page:pages:made", "1")
        .assert_text("page:pages:saved", "1")
        .assert_text("page:requests:answered", "No request answered yet.");
    let counts = journal.counts();
    assert_eq!((counts.answered, counts.pages.made, counts.pages.saved), (1, 1, 1));
}

#[tokio::test]
async fn a_click_is_answered_by_ajax_with_what_was_heard_of_it() {
    let (mut tester, _journal) = tester();
    tester.start::<LifecyclePage>(()).await;

    tester.click("page:this_request:click").await;

    let answer = tester.ajax_answer().expect("the click went by Ajax");
    assert!(!answer.updates.is_empty(), "the answer updates the sections");
    tester.assert_text("page:this_request:clicks", "1");
    assert_eq!(
        heard(&tester),
        [
            "The request began, before Bails read it.",
            "Bails resolved it: the event click of page:this_request:click on LifecyclePage.",
            "Version 0 was opened, and its data loaded.",
            "The event click of page:this_request:click is about to run.",
            "Its handler ran, and changed the page's state.",
            "The request's work succeeded, and is about to be kept.",
            "Version 1 was saved.",
            "The components the answer updates start to render.",
        ]
    );
    tester
        .assert_text("page:pages:events", "1")
        .assert_text("page:pages:changed", "1")
        .assert_text("page:pages:saved", "2")
        .assert_text(
            "page:requests:answered",
            "One request answered since the application started. The newest first:",
        );
    // The visit, which rendered the page whole.
    assert_eq!(cell(&tester, 0, "method"), "GET");
    assert_eq!(cell(&tester, 0, "what"), "the page LifecyclePage at /");
    assert_eq!(cell(&tester, 0, "status"), "200");
    assert_eq!(cell(&tester, 0, "outcome"), "kept");
    assert!(cell(&tester, 0, "time").ends_with(" µs"));
    let components: usize = cell(&tester, 0, "components").parse().unwrap();
    assert!(
        components > 40,
        "the component listener counted {components} components"
    );
}

#[tokio::test]
async fn without_javascript_the_next_version_shows_what_was_heard_of_the_redirect_to_it() {
    let (mut tester, _journal) = tester();
    tester.start::<LifecyclePage>(()).await;
    tester.set_javascript(false);

    tester.click("page:this_request:click").await;

    tester.assert_text("page:this_request:clicks", "1");
    assert_eq!(
        heard(&tester),
        [
            "The request began, before Bails read it.",
            "Bails resolved it: the page LifecyclePage at /.",
            "Version 1 is about to be shown again.",
            "Version 1 was opened, and its data loaded.",
            "The page starts to render, whole.",
        ]
    );
    tester.assert_text("page:pages:shown_again", "1");
    // The click, answered with the redirect to the version it made, before the visit that rendered the page.
    assert_eq!(cell(&tester, 0, "method"), "GET");
    assert_eq!(
        cell(&tester, 0, "what"),
        "the event click of page:this_request:click on LifecyclePage"
    );
    assert_eq!(cell(&tester, 0, "status"), "303");
    assert_eq!(cell(&tester, 0, "outcome"), "kept");
    assert_eq!(cell(&tester, 1, "what"), "the page LifecyclePage at /");
}

#[tokio::test]
async fn the_listeners_refuse_the_refused_link_before_its_handler() {
    let (mut tester, journal) = tester();
    tester.start::<LifecyclePage>(()).await;
    tester.set_javascript(false);
    let page = tester.url().to_owned();

    tester.click("page:this_request:refused").await;

    tester.assert_status(StatusCode::FORBIDDEN);
    assert!(tester.html().contains("<h1>Not allowed</h1>"), "{}", tester.html());
    let counts = journal.counts();
    assert_eq!(
        (counts.pages.refused, counts.pages.events, counts.pages.saved),
        (1, 0, 1)
    );
    let refused = &journal.requests()[0];
    assert_eq!((refused.status, refused.outcome), (403, Outcome::Refused));
    assert!(
        matches!(&refused.resolved, Resolved::Event { component, .. } if component.to_string() == "page:this_request:refused"),
        "{refused:?}"
    );

    // The page as it was: its handler never ran.
    tester.get(&page).await;
    tester
        .assert_text("page:this_request:clicks", "0")
        .assert_text("page:pages:refused_events", "1");
    assert_eq!(cell(&tester, 0, "status"), "403");
    assert_eq!(cell(&tester, 0, "outcome"), "refused");
}

#[tokio::test]
async fn the_sessions_are_counted_as_they_are_created_given_a_new_id_and_ended() {
    let (mut tester, journal) = tester();
    tester.start::<LifecyclePage>(()).await;
    tester
        .assert_text("page:sessions:live", "No session is kept now.")
        .assert_text("page:sessions:you", "You are not signed in.");

    // A language chosen in the bar is the first thing the session keeps.
    tester
        .fire_with("page:site_bar:bar:language", "change", &[("lang", "es")])
        .await;
    tester
        .assert_text("page:sessions:live", "Ahora se guarda una sesión.")
        .assert_text("page:sessions:created", "1")
        .assert_text("page:sessions:you", "No ha entrado.");

    // A sign-in gives the kept session a new id.
    tester.click("page:sessions:sign_in").await;
    tester
        .assert_text("page:sessions:you", "Ha entrado como Ana.")
        .assert_text("page:sessions:renewed", "1")
        .assert_text("page:sessions:live", "Ahora se guarda una sesión.");

    // A sign-out ends it, and its language with it.
    tester.click("page:sessions:sign_out").await;
    tester
        .assert_text("page:sessions:you", "You are not signed in.")
        .assert_text("page:sessions:logouts", "1")
        .assert_text("page:sessions:live", "No session is kept now.");
    let sessions = journal.counts().sessions;
    assert_eq!(
        (
            sessions.created,
            sessions.renewed,
            sessions.logouts,
            sessions.otherwise,
            sessions.live()
        ),
        (1, 1, 1, 0, 0)
    );
}

#[tokio::test]
async fn in_development_each_component_s_element_carries_its_test_id() {
    let (mut tester, _journal) = tester();

    tester.start::<LifecyclePage>(()).await;

    let click = tester.element("page:this_request:click").unwrap();
    assert_eq!(click.attribute("data-testid"), Some("bails-page:this_request:click"));
    assert_eq!(click.attribute("id"), None, "the link needs no id of its own");

    let mut production = Tester::new(app(Mode::Production));
    production.start::<LifecyclePage>(()).await;
    production.assert_status(StatusCode::OK);
    let html = production.html();
    assert!(
        html.contains("<h1>Lifecycle</h1>") && !html.contains("data-testid"),
        "{html}"
    );
}

#[tokio::test]
async fn each_request_is_logged_in_a_line() {
    let (mut tester, journal) = tester();

    tester.start::<LifecyclePage>(()).await;

    let line = journal.requests()[0].line();
    assert!(
        line.starts_with("GET the page LifecyclePage at /: 200, kept, in ") && line.ends_with(" components rendered"),
        "{line}"
    );
}

#[tokio::test]
async fn the_application_listener_hears_the_start_and_the_stop() {
    let journal = Journal::default();

    let app = builder(Mode::Development, journal.clone()).build();
    assert!(journal.counts().started && !journal.counts().stopped);

    app.stop().await;
    assert!(journal.counts().stopped);
}

#[tokio::test]
async fn the_pages_are_guarded_but_the_logged_out_page_which_signs_in_again() {
    let (mut tester, _journal) = tester();
    tester.start::<LifecyclePage>(()).await;
    assert!(tester.html().contains("bails-session-warning"));

    tester.start::<LoggedOutPage>(()).await;
    assert!(!tester.html().contains("bails-session-expiry"));
    assert!(!tester.html().contains("bails-session-warning"));
    tester.click("page:sign_in").await;
    assert_eq!(tester.url(), "/");
    assert!(tester.html().contains(USER));
}
