//! The check box that checks every one of a group in a browser (#1004): it follows the group, also after an update,
//! one change of them all is one event, and without the client it is disabled.

use axum::Router;
use bails::{
    App, Button, Check, CheckGroup, CheckGroupSelector, Component, ComponentExt, Form, Handle, Label, ListView, Mode,
    Page, PageContext, Result, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();
const FORM: Handle = Handle::new();

#[template("check_group.html")]
struct MailsView;

#[derive(Serialize, Deserialize)]
struct Mails {
    shown: u32,
    chosen: Vec<u32>,
    changes: u32,
}

struct MailsPage;

impl Page for MailsPage {
    type Params = ();
    type State = Mails;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Mails> {
        Ok(Mails {
            shown: 3,
            chosen: vec![1],
            changes: 0,
        })
    }

    fn build(_mails: &Mails) -> Box<dyn Component<Mails>> {
        Box::new(MailsView {
            form: Form::new(mails_view::Form {
                all: CheckGroupSelector::of("mails").with_markup_id(),
                mails: CheckGroup::new(
                    lens!(Mails => chosen),
                    mails_view::form::Mails {
                        every: CheckGroupSelector::new().with_markup_id(),
                        rows: ListView::new(
                            |mails: &Mails| (1..=mails.shown).collect::<Vec<u32>>(),
                            |number: u32| mails_view::form::mails::Rows {
                                // The third cannot be chosen.
                                pick: Check::new(number)
                                    .enabled_when(move |_: &Mails| number != 3)
                                    .with_markup_id(),
                            },
                        ),
                    },
                )
                .on_update("change", |mails: &mut Mails, cx| {
                    mails.changes += 1;
                    cx.add(&CHOSEN);
                }),
                more: Button::new(|mails: &mut Mails, cx| {
                    mails.shown += 1;
                    cx.add(&FORM);
                })
                .with_markup_id(),
            })
            .handle(FORM),
            chosen: Label::new(|mails: &Mails| format!("{:?} {}", mails.chosen, mails.changes)).handle(CHOSEN),
        })
    }
}

async fn open() -> (Server, Browser) {
    let app = App::builder()
        .mount::<MailsPage>("/mails")
        .mode(Mode::Production)
        .build();
    (Server::start(Router::new().bails(app)).await, Browser::launch().await)
}

/// What both selectors show: `all`, `some`, `none` or `disabled`.
async fn looks(tab: &Tab) -> [String; 2] {
    tab.eval(
        "['all', 'mails:every'].map((id) => document.getElementById('bails-form:' + id)).map((box) => \
         box.disabled ? 'disabled' : box.indeterminate ? 'some' : box.checked ? 'all' : 'none')",
    )
    .await
}

async fn chosen(tab: &Tab, text: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-chosen').textContent === {text:?}"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_selector_checks_its_group_with_one_event_and_follows_it_after_an_update() {
    let (server, browser) = open().await;
    let tab = browser.open(&server.url("/mails")).await;
    tab.wait_for("!document.getElementById('bails-form:all').disabled")
        .await;
    assert_eq!(looks(&tab).await, ["some", "some"]);

    tab.click(&by_id("bails-form:all")).await;
    chosen(&tab, "[1, 2] 1").await;
    assert_eq!(looks(&tab).await, ["all", "all"]);

    tab.click(&by_id("bails-form:mails:every")).await;
    chosen(&tab, "[] 2").await;
    assert_eq!(looks(&tab).await, ["none", "none"]);

    tab.click(&by_id("bails-form:all")).await;
    chosen(&tab, "[1, 2] 3").await;

    // An update brings a fourth, unchecked.
    tab.click(&by_id("bails-form:more")).await;
    tab.wait_for("document.getElementById('bails-form:mails:rows:4:pick') !== null && document.getElementById('bails-form:all').indeterminate")
        .await;
    assert_eq!(looks(&tab).await, ["some", "some"]);
    tab.click(&by_id("bails-form:mails:rows:4:pick")).await;
    chosen(&tab, "[1, 2, 4] 4").await;
    assert_eq!(looks(&tab).await, ["all", "all"]);

    let plain = browser.open_without_scripts(&server.url("/mails")).await;
    let disabled: bool = plain
        .eval("['all', 'mails:every'].every((id) => document.getElementById('bails-form:' + id).disabled)")
        .await;
    assert!(disabled, "without the client a selector does nothing");
    browser.close().await;
}
