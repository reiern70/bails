//! A handler's message for a component it names by its handle (#1844), wherever the component is.

use bails::form::Level;
use bails::{
    App, Button, Component, ComponentExt, Container, FeedbackPanel, Form, Handle, Link, ListView, Mode, Page,
    PageContext, Result, TextField, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const PASSWORD: Handle = Handle::new();
const ROW: Handle = Handle::new();
const NOWHERE: Handle = Handle::new();

#[template("templates/messages_by_handle.html")]
struct AccountView;

#[derive(Default, Serialize, Deserialize)]
struct Account {
    name: String,
    password: String,
}

struct AccountPage;

impl Page for AccountPage {
    type Params = ();
    type State = Account;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Account> {
        Ok(Account::default())
    }

    fn build(_account: &Account) -> Box<dyn Component<Account>> {
        use account_view::{Form as FormView, Rows, form::Part};

        Box::new(AccountView {
            all: FeedbackPanel::new(),
            form: Form::new(FormView {
                name: TextField::new(lens!(Account => name)),
                part: Container::new(Part {
                    password: TextField::new(lens!(Account => password)).handle(PASSWORD),
                    messages: FeedbackPanel::of("password"),
                }),
                save: Button::new(|_: &mut Account, cx| {
                    cx.info("First.");
                    cx.message_for(&PASSWORD, Level::Error, "Wrong password.");
                    cx.message_for("form:name", Level::Info, "Last.");
                }),
            }),
            rows: ListView::new(
                |_: &Account| vec![1, 2],
                |_: u32| Rows {
                    messages: FeedbackPanel::of("tell").handle(ROW),
                    own: FeedbackPanel::of("messages"),
                    tell: Link::new(|_: &mut Account, cx| cx.message_for(&ROW, Level::Info, "This row.")),
                },
            ),
            nobody: Link::new(|_: &mut Account, cx| cx.message_for(&NOWHERE, Level::Info, "Nobody.")),
            either: Link::new(|_: &mut Account, cx| cx.message_for(&ROW, Level::Info, "Which?")),
            badly: Link::new(|_: &mut Account, cx| cx.message_for("a::b", Level::Info, "No path.")),
        })
    }
}

async fn started(javascript: bool) -> Tester {
    let app = App::builder().mode(Mode::Development).mount::<AccountPage>("/").build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<AccountPage>(()).await;
    tester
}

#[tokio::test]
async fn a_message_for_a_handle_goes_to_the_field_that_carries_it_in_its_order() {
    for javascript in [true, false] {
        let mut tester = started(javascript).await;
        tester
            .form("form")
            .fill("part:password", "guess")
            .submit_with("save")
            .await;
        tester
            .assert_feedback("all", &["First.", "Wrong password.", "Last."])
            .assert_feedback("form:part:messages", &["Wrong password."]);
        let field = tester.element("form:part:password").expect("the field is there");
        assert_eq!(field.attribute("aria-invalid"), Some("true"), "{}", field.html());
    }
}

#[tokio::test]
async fn of_several_rows_the_message_goes_to_the_link_s_own() {
    let mut tester = started(true).await;
    tester.click("rows:2:tell").await;
    tester
        .assert_feedback("rows:2:own", &["This row."])
        .assert_feedback("rows:1:own", &[]);
}

#[tokio::test]
async fn a_handle_nothing_carries_or_two_as_near_and_a_text_that_is_no_path_fail_the_event() {
    for link in ["nobody", "either", "badly"] {
        let mut tester = started(true).await;
        tester.click(link).await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR, "{link}");
    }
}
