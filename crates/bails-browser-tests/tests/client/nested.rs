//! A form inside a form (#142), which renders as a `<div>` in the outer `<form>`: in a real browser, a field after
//! the inner form is posted with the outer form, and a button of the inner form submits the inner form alone, with
//! the client and without it; Enter in the inner form's field submits the inner form with the client, and is the
//! browser's without it, which submits the outer `<form>` with its first button. A button of the outer form submits
//! the inner form with it (#163): an empty required field of the inner form refuses the outer form's submit, and once
//! filled, the outer form writes it with its own.

use axum::Router;
use bails::form::FeedbackPanel;
use bails::{App, Button, Component, Form, Label, Mode, Page, PageContext, TextField, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Exchange, Server, by_path};
use http::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use crate::no_client::{events, next_version, open, text_of, without_client};

#[template("nested.html")]
struct NestedView;

#[derive(Default, Serialize, Deserialize)]
struct Nested {
    name: String,
    note: String,
    after: String,
    saved: String,
}

struct NestedPage;

impl Page for NestedPage {
    type Params = ();
    type State = Nested;

    async fn init(_params: (), _cx: &PageContext<'_>) -> bails::Result<Nested> {
        Ok(Nested::default())
    }

    fn build(_state: &Nested) -> Box<dyn Component<Nested>> {
        Box::new(NestedView {
            saved: Label::new(|nested: &Nested| nested.saved.clone()),
            note: Label::new(|nested: &Nested| nested.note.clone()),
            messages: FeedbackPanel::new(),
            outer: Form::new(nested_view::Outer {
                name: TextField::new(lens!(Nested => name)).required(),
                save: Button::new(|nested: &mut Nested, _| {
                    nested.saved = format!("{}|{}", nested.name, nested.after);
                }),
                inner: Form::new(nested_view::outer::Inner {
                    name: TextField::new(lens!(Nested => note)).required(),
                    add: Button::new(|nested: &mut Nested, _| nested.saved = format!("note {}", nested.note)),
                }),
                after: TextField::new(lens!(Nested => after)),
            }),
        })
    }
}

fn app() -> App {
    App::builder().mount::<NestedPage>("/").mode(Mode::Development).build()
}

/// The names of the fields `exchange` posted, in order.
fn names(exchange: &Exchange) -> Vec<&str> {
    exchange.fields.iter().map(|(name, _)| name.as_str()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn with_the_client_a_form_inside_a_form_submits_its_own_fields() {
    let server = Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;
    assert_eq!(
        tab.eval::<usize>("document.querySelectorAll('form form').length").await,
        0,
        "no form inside a form"
    );

    // The inner form's button: the inner form takes its field, though the outer one's required field is empty.
    tab.type_into(&by_path("outer:inner:name"), "Hi").await;
    tab.click(&by_path("outer:inner:add")).await;
    tab.wait_for(&format!("{} === 'note Hi'", text_of("saved"))).await;

    // The outer form's button: the field after the inner form goes with it.
    tab.wait_for("window.Bails !== undefined").await;
    tab.type_into(&by_path("outer:name"), "Ana").await;
    tab.type_into(&by_path("outer:after"), "Lee").await;
    tab.click(&by_path("outer:save")).await;
    tab.wait_for(&format!("{} === 'Ana|Lee'", text_of("saved"))).await;

    // Enter in the inner form's field submits the inner form, with its button, not the outer form's first one.
    tab.wait_for("window.Bails !== undefined").await;
    tab.click(&by_path("outer:inner:name")).await;
    tab.press("End").await;
    tab.type_text("!").await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{} === 'note Hi!'", text_of("saved"))).await;

    let ajax = server.ajax();
    let sent: Vec<_> = ajax.iter().filter_map(Exchange::event).collect();
    assert_eq!(
        sent,
        ["outer:inner.submit", "outer.submit", "outer:inner.submit"],
        "{ajax:?}"
    );
    let tokens = ["bails-state", "bails-token"];
    let fields = ["name", "inner:name", "after"];
    // The buttons have no id to tell the focus by; the field has.
    assert_eq!(names(&ajax[0]), [&tokens[..], &fields, &["inner:add"]].concat());
    assert_eq!(names(&ajax[1]), [&tokens[..], &fields, &["save"]].concat());
    assert_eq!(
        names(&ajax[2]),
        [&tokens[..], &["bails-focus"], &fields, &["inner:add"]].concat()
    );
    assert_eq!(ajax[1].field("after"), Some("Lee"));
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_a_form_inside_a_form_submits_its_own_fields() {
    let server = Server::start(without_client(Router::new().bails(app()))).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    // The inner form's button posts the outer <form> to the inner form, which takes its field alone.
    tab.type_into(&by_path("outer:inner:name"), "Hi").await;
    tab.click(&by_path("outer:inner:add")).await;
    let once = next_version(&tab, &first).await;
    tab.wait_for(&format!("{} === 'note Hi'", text_of("saved"))).await;

    // The outer form's button: the field after the inner form goes with it.
    tab.type_into(&by_path("outer:name"), "Ana").await;
    tab.type_into(&by_path("outer:after"), "Lee").await;
    tab.click(&by_path("outer:save")).await;
    let twice = next_version(&tab, &once).await;
    tab.wait_for(&format!("{} === 'Ana|Lee'", text_of("saved"))).await;

    // Enter in the inner form's field is the browser's: it submits the outer <form> with its first button, Save.
    tab.click(&by_path("outer:inner:name")).await;
    tab.press("End").await;
    tab.type_text("!").await;
    tab.press("Enter").await;
    next_version(&tab, &twice).await;
    tab.wait_for(&format!("{} === 'Ana|Lee'", text_of("saved"))).await;

    let posts = events(&server);
    assert!(
        posts
            .iter()
            .all(|post| post.method == Method::POST && !post.is_ajax() && post.status == Some(StatusCode::SEE_OTHER)),
        "{posts:?}"
    );
    let sent: Vec<_> = posts.iter().filter_map(Exchange::event).collect();
    assert_eq!(
        sent,
        ["outer:inner.submit", "outer.submit", "outer.submit"],
        "{posts:?}"
    );
    let fields = [
        "bails-state",
        "bails-token",
        "name",
        "save",
        "inner:name",
        "inner:add",
        "after",
    ];
    let pressed = |button: &str| -> Vec<&str> {
        fields
            .iter()
            .copied()
            .filter(|name| !name.ends_with("save") && !name.ends_with("add") || *name == button)
            .collect()
    };
    assert_eq!(names(&posts[0]), pressed("inner:add"));
    assert_eq!(names(&posts[1]), pressed("save"));
    assert_eq!(names(&posts[2]), pressed("save"));
    assert_eq!(posts[2].field("inner:name"), Some("Hi!"));
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_outer_form_s_button_submits_the_inner_form_with_it_with_the_client_and_without() {
    let message = "document.querySelector('#bails-messages li')?.textContent.trim()";
    for javascript in [true, false] {
        let router = Router::new().bails(app());
        let server = Server::start(if javascript { router } else { without_client(router) }).await;
        let browser = Browser::launch().await;
        let tab = browser.open(&server.url("/")).await;
        if javascript {
            tab.wait_for("window.Bails !== undefined").await;
        }

        // The inner form's required field is empty: the whole submit is refused, and the page says why.
        tab.type_into(&by_path("outer:name"), "Ana").await;
        tab.click(&by_path("outer:save")).await;
        tab.wait_for(&format!("{message} === 'name is required.'")).await;
        assert_eq!(tab.eval::<String>(&text_of("saved")).await, "");

        // Filled, the inner form's field is written with the outer form's, by the outer form's button.
        if javascript {
            tab.wait_for("window.Bails !== undefined").await;
        }
        tab.type_into(&by_path("outer:inner:name"), "Hi").await;
        tab.click(&by_path("outer:save")).await;
        tab.wait_for(&format!(
            "{} === 'Ana|' && {} === 'Hi'",
            text_of("saved"),
            text_of("note")
        ))
        .await;

        let sent: Vec<Exchange> = if javascript { server.ajax() } else { events(&server) };
        let submits: Vec<_> = sent.iter().filter_map(Exchange::event).collect();
        assert_eq!(submits, ["outer.submit", "outer.submit"], "{sent:?}");
        assert_eq!(sent[1].field("inner:name"), Some("Hi"));
        browser.close().await;
    }
}
