//! The wizard of Advanced Widgets (#65): its form around the step shown, with its title, its messages and its buttons;
//! Next, which checks the step shown alone and goes on; Previous, which goes back without checking, keeping what the
//! user typed, shown again when they come back; a step shown only when an earlier step's input says so; Finish, which
//! checks every step and runs the handler; the step kept in the page state; and the markup of each step, against the
//! contract of Advanced Widgets' @antilia/rendered (#400). Driven with the tester (#8), with and without the client.

use antilia_widgets::wizard::WizardState;
use antilia_widgets::{WidgetTextsExt, WidgetsExt, Wizard};
use bails::form::ValidationError;
use bails::{
    App, Button, CheckBox, Component, ComponentExt, Container, Form, Label, Mode, Page, PageContext, Result, TextArea,
    TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

mod markup_contract;

const TEXTS: &str = "
customer = Who you are
delivery = Where it goes
note = A note for the gift
confirm = Your order
not-a-place = { $label } is not a place we deliver to.
too-long-for-a-gift = The note is too long for a gift card.
no-gifts-there = We send no gifts to { $city }.
";

#[template("templates/order.html")]
struct OrderView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    wizard: WizardState,
    name: String,
    gift: bool,
    street: String,
    city: String,
    message: String,
    done: bool,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            wizard: Wizard::new(lens!(Order => wizard))
                // A check of the first step on what a later step takes: it fails on Finish alone.
                .validator("customer", |order: &Order| {
                    if order.gift && order.city == "Lima" {
                        Err(ValidationError::new("no-gifts-there").with("city", order.city.clone()))
                    } else {
                        Ok(())
                    }
                })
                .validator("delivery", |order: &Order| {
                    if order.city == "Atlantis" {
                        Err(ValidationError::new("not-a-place").with("label", "City").at("city"))
                    } else {
                        Ok(())
                    }
                })
                .validator("note", |order: &Order| {
                    if order.message.len() > 40 {
                        Err(ValidationError::new("too-long-for-a-gift"))
                    } else {
                        Ok(())
                    }
                })
                .on_finish(|order: &mut Order, cx| {
                    order.done = true;
                    cx.add("done");
                })
                .with_children(order_view::Wizard {
                    customer: Container::new(order_view::wizard::Customer {
                        name: TextField::new(lens!(Order => name)).required(),
                        gift: CheckBox::new(lens!(Order => gift)),
                    }),
                    delivery: Container::new(order_view::wizard::Delivery {
                        street: TextField::new(lens!(Order => street)).required(),
                        city: TextField::new(lens!(Order => city)).required(),
                    }),
                    note: Container::new(order_view::wizard::Note {
                        message: TextArea::new(lens!(Order => message)),
                    })
                    .visible_when(|order: &Order| order.gift),
                    confirm: Container::new(order_view::wizard::Confirm {
                        summary: Label::new(|order: &Order| {
                            format!("{}, {}, {}", order.name, order.street, order.city)
                        }),
                    }),
                }),
            done: Label::new(|order: &Order| if order.done { "Ordered." } else { "Not yet." }).with_markup_id(),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<OrderPage>("/order")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn order() -> Tester {
    let mut tester = tester();
    tester.start::<OrderPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The step the wizard shows: its title, and which step's element the body holds.
fn step(tester: &Tester) -> String {
    for key in ["customer", "delivery", "note", "confirm"] {
        if tester.element(&format!("wizard:form:body:{key}")).is_some() {
            return key.to_owned();
        }
    }
    panic!("the wizard shows no step");
}

/// Whether the wizard shows its button `kind`.
fn has_button(tester: &Tester, kind: &str) -> bool {
    tester.element(&format!("wizard:form:{kind}")).is_some()
}

// The form.

#[tokio::test]
async fn the_wizard_shows_its_first_step_in_its_form() {
    let tester = order().await;

    assert_eq!(step(&tester), "customer");
    tester
        .assert_text("wizard:form:title", "Who you are")
        .assert_attribute("wizard:form:title", "role", "heading")
        .assert_attribute("wizard:form:title", "tabindex", "-1")
        .assert_attribute("wizard:form", "class", "antilia-wizard")
        .assert_attribute("wizard:form:body", "class", "antilia-wizard-body")
        .assert_attribute("wizard:form:next", "name", "next")
        .assert_text("wizard:form:next", "Next");
    let title = tester
        .element("wizard:form:title")
        .unwrap()
        .attribute("id")
        .unwrap()
        .to_owned();
    tester.assert_attribute("wizard:form:body", "aria-labelledby", &title);
    assert!(!has_button(&tester, "previous"), "the first step has no step before");
    assert!(!has_button(&tester, "finish"));
    assert!(
        tester.element("wizard:form:body:delivery:street").is_none(),
        "the other steps are not in the page"
    );
    tester.assert_attribute("wizard:form:default", "name", "next");
    let head: Vec<String> = tester.head().into_iter().map(|item| item.url.to_string()).collect();
    assert!(
        head.iter()
            .any(|url| url.starts_with("/_bails/widgets/wizard-") && url.ends_with(".css")),
        "the page loads the wizard's style sheet: {head:?}"
    );
}

// The steps.

#[tokio::test]
async fn next_checks_the_step_shown_alone_and_previous_keeps_what_was_typed() {
    let mut tester = order().await;

    // Step 1, with its name missing: refused, with the step's message alone.
    tester.form("wizard:form").submit_with("next").await;

    assert_eq!(step(&tester), "customer");
    tester
        .assert_updated("wizard")
        .assert_feedback("wizard:form:feedback", &["name is required."]);

    tester
        .form("wizard:form")
        .fill("body:customer:name", "Ana")
        .submit_with("next")
        .await;

    assert_eq!(step(&tester), "delivery");
    tester
        .assert_updated("wizard")
        .assert_focus("wizard:form:title")
        .assert_text("wizard:form:title", "Where it goes")
        .assert_feedback("wizard:form:feedback", &[]);
    assert!(has_button(&tester, "previous") && has_button(&tester, "next"));

    // Step 2, with an error of the step's validator: refused, the input kept.
    tester
        .form("wizard:form")
        .fill("body:delivery:street", "1 Sea Road")
        .fill("body:delivery:city", "Atlantis")
        .submit_with("next")
        .await;

    assert_eq!(step(&tester), "delivery");
    tester
        .assert_feedback("wizard:form:feedback", &["City is not a place we deliver to."])
        .assert_attribute("wizard:form:body:delivery:city", "aria-invalid", "true")
        .assert_value("wizard:form:body:delivery:city", "Atlantis")
        .assert_value("wizard:form:body:delivery:street", "1 Sea Road");

    // Back to step 1, without checks, keeping what step 2 holds.
    tester
        .form("wizard:form")
        .fill("body:delivery:city", "Atlantic City")
        .submit_with("previous")
        .await;

    assert_eq!(step(&tester), "customer");
    tester
        .assert_updated("wizard")
        .assert_focus("wizard:form:title")
        .assert_feedback("wizard:form:feedback", &[])
        .assert_value("wizard:form:body:customer:name", "Ana");

    // Forward again: step 2 shows what was typed in it.
    tester.form("wizard:form").submit_with("next").await;

    assert_eq!(step(&tester), "delivery");
    tester
        .assert_value("wizard:form:body:delivery:street", "1 Sea Road")
        .assert_value("wizard:form:body:delivery:city", "Atlantic City");

    tester.form("wizard:form").submit_with("next").await;

    assert_eq!(step(&tester), "confirm");
    tester.assert_text("wizard:form:body:confirm:summary", "Ana, 1 Sea Road, Atlantic City");
    assert!(has_button(&tester, "finish") && !has_button(&tester, "next"));
    tester.assert_attribute("wizard:form:default", "name", "finish");

    // Finish runs the handler.
    tester.form("wizard:form").submit_with("finish").await;

    tester.assert_updated("done").assert_text("done", "Ordered.");
}

#[tokio::test]
async fn a_step_shows_when_an_earlier_step_s_input_asks_for_it() {
    let mut tester = order().await;

    tester
        .form("wizard:form")
        .fill("body:customer:name", "Ana")
        .check("body:customer:gift", true)
        .submit_with("next")
        .await;
    tester
        .form("wizard:form")
        .fill("body:delivery:street", "1 Sea Road")
        .fill("body:delivery:city", "Lima")
        .submit_with("next")
        .await;

    assert_eq!(step(&tester), "note");
    tester.assert_text("wizard:form:title", "A note for the gift");

    tester
        .form("wizard:form")
        .fill("body:note:message", "Happy birthday!")
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "confirm");

    // Back to the first step, the gift taken back: the note's step is skipped.
    tester.form("wizard:form").submit_with("previous").await;
    tester.form("wizard:form").submit_with("previous").await;
    tester.form("wizard:form").submit_with("previous").await;
    assert_eq!(step(&tester), "customer");
    tester
        .form("wizard:form")
        .check("body:customer:gift", false)
        .submit_with("next")
        .await;
    tester.form("wizard:form").submit_with("next").await;

    assert_eq!(step(&tester), "confirm");
}

#[tokio::test]
async fn finish_checks_every_step() {
    let mut tester = order().await;
    tester
        .form("wizard:form")
        .fill("body:customer:name", "Ana")
        .check("body:customer:gift", true)
        .submit_with("next")
        .await;
    tester
        .form("wizard:form")
        .fill("body:delivery:street", "1 Sea Road")
        .fill("body:delivery:city", "Lima")
        .submit_with("next")
        .await;
    // A note too long, which the note's step refuses.
    let long = "A very happy birthday to you, from all of us!";
    tester
        .form("wizard:form")
        .fill("body:note:message", long)
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "note");
    tester.assert_feedback("wizard:form:feedback", &["The note is too long for a gift card."]);
    tester
        .form("wizard:form")
        .fill("body:note:message", "Happy birthday!")
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "confirm");

    // Finish checks the first step again, which refuses a gift to Lima.
    tester.form("wizard:form").submit_with("finish").await;

    assert_eq!(step(&tester), "confirm");
    tester
        .assert_updated("wizard")
        .assert_not_updated("done")
        .assert_feedback("wizard:form:feedback", &["We send no gifts to Lima."])
        .assert_text("done", "Not yet.");

    tester.form("wizard:form").submit_with("previous").await;
    tester.form("wizard:form").submit_with("previous").await;
    assert_eq!(step(&tester), "delivery");
    tester
        .form("wizard:form")
        .fill("body:delivery:city", "Cusco")
        .submit_with("next")
        .await;
    tester.assert_value("wizard:form:body:note:message", "Happy birthday!");
    tester.form("wizard:form").submit_with("next").await;
    tester.assert_text("wizard:form:body:confirm:summary", "Ana, 1 Sea Road, Cusco");

    tester.form("wizard:form").submit_with("finish").await;

    tester.assert_updated("done").assert_text("done", "Ordered.");
}

#[tokio::test]
async fn the_step_is_kept_in_the_page_state() {
    let mut tester = order().await;
    tester
        .form("wizard:form")
        .fill("body:customer:name", "Ana")
        .submit_with("next")
        .await;
    tester
        .form("wizard:form")
        .fill("body:delivery:street", "1 Sea Road")
        .submit_with("previous")
        .await;
    tester.form("wizard:form").submit_with("next").await;

    tester.reload().await;

    assert_eq!(step(&tester), "delivery");
    tester.assert_value("wizard:form:body:delivery:street", "1 Sea Road");
}

#[tokio::test]
async fn the_wizard_works_without_the_client() {
    let mut tester = order().await;
    tester.set_javascript(false);

    tester.form("wizard:form").submit_with("next").await;

    tester.assert_status(StatusCode::OK);
    assert_eq!(step(&tester), "customer");
    tester.assert_feedback("wizard:form:feedback", &["name is required."]);

    tester
        .form("wizard:form")
        .fill("body:customer:name", "Ana")
        .submit_with("next")
        .await;

    tester.assert_status(StatusCode::OK);
    assert_eq!(step(&tester), "delivery");
}

#[template("templates/order_in_form.html")]
struct OrderInFormView;

struct OrderInFormPage;

impl Page for OrderInFormPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderInFormView {
            page: Form::new(order_in_form_view::Page {
                code: TextField::new(lens!(Order => city)),
                wizard: Wizard::new(lens!(Order => wizard)).with_children(order_in_form_view::page::Wizard {
                    customer: Container::new(order_in_form_view::page::wizard::Customer {
                        name: TextField::new(lens!(Order => name)).required(),
                    }),
                    delivery: Container::new(order_in_form_view::page::wizard::Delivery {
                        street: TextField::new(lens!(Order => street)).required(),
                    }),
                }),
                save: Button::new(|order: &mut Order, _| order.done = true),
            }),
            done: Label::new(|order: &Order| {
                if order.done {
                    format!("{} {}", order.name, order.city)
                } else {
                    "Not yet.".to_owned()
                }
            })
            .with_markup_id(),
        })
    }
}

async fn order_in_form(javascript: bool) -> Tester {
    let app = App::builder()
        .mount::<OrderInFormPage>("/order")
        .widgets()
        .texts(
            Texts::builder()
                .add("en", TEXTS)
                .widget_texts(&["en"])
                .build()
                .expect("the texts read"),
        )
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OrderInFormPage>(()).await;
    tester.set_javascript(javascript);
    tester
}

#[tokio::test]
async fn a_wizard_in_a_form_names_its_fields_and_buttons_from_the_outer_form() {
    let shows = |tester: &Tester, key: &str| tester.element(&format!("page:wizard:form:body:{key}")).is_some();
    for javascript in [true, false] {
        let mut tester = order_in_form(javascript).await;

        // The wizard's form is inside the page's (#142): its hidden default button too is named from the outer form,
        // and posts it to the wizard's form.
        assert_eq!(
            tester
                .element("page:wizard:form")
                .map(|form| form.name().to_owned())
                .as_deref(),
            Some("div"),
            "{}",
            tester.html()
        );
        tester
            .assert_attribute(
                "page:wizard:form:body:customer:name",
                "name",
                "wizard:form:body:customer:name",
            )
            .assert_contains("aria-hidden=\"true\" name=\"wizard:form:next\" formaction=\"");

        tester
            .form("page:wizard:form")
            .fill("body:customer:name", "Ana")
            .submit_with("next")
            .await;
        assert!(shows(&tester, "delivery"), "{}", tester.html());

        // Previous keeps what the step holds, and the step shows it again.
        tester
            .form("page:wizard:form")
            .fill("body:delivery:street", "1 Sea Road")
            .submit_with("previous")
            .await;
        assert!(shows(&tester, "customer"));
        tester.assert_value("page:wizard:form:body:customer:name", "Ana");
        tester.form("page:wizard:form").submit_with("next").await;
        assert!(shows(&tester, "delivery"));
        tester.assert_value("page:wizard:form:body:delivery:street", "1 Sea Road");
    }
}

#[tokio::test]
async fn a_wizard_in_a_form_is_processed_with_the_outer_form_by_its_button() {
    let shows = |tester: &Tester, key: &str| tester.element(&format!("page:wizard:form:body:{key}")).is_some();
    for javascript in [true, false] {
        let mut tester = order_in_form(javascript).await;

        // The outer form's button: the wizard's form is processed with it (#163), and the step shown refuses its
        // empty field, which the wizard shows; the wizard updates itself.
        tester
            .form("page")
            .fill("code", "Lima")
            .fill("wizard:form:body:customer:name", "")
            .submit_with("save")
            .await;
        tester
            .assert_text("done", "Not yet.")
            .assert_feedback("page:wizard:form:feedback", &["name is required."])
            .assert_attribute("page:wizard:form:body:customer:name", "aria-invalid", "true");
        if javascript {
            tester.assert_updated("page:wizard");
        }
        assert!(shows(&tester, "customer"));

        // Filled, the step's field is written with the outer form's, and the wizard stays on its step.
        tester
            .form("page")
            .fill("code", "Lima")
            .fill("wizard:form:body:customer:name", "Ana")
            .submit_with("save")
            .await;
        tester
            .assert_text("done", "Ana Lima")
            .assert_feedback("page:wizard:form:feedback", &[]);
        assert!(shows(&tester, "customer"));
    }
}

// The contract of Advanced Widgets.

#[template("templates/wizard_contract.html")]
struct SignupView;

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    wizard: WizardState,
}

struct SignupPage;

impl Page for SignupPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup::default())
    }

    fn build(_state: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(SignupView {
            wizard: Wizard::new(lens!(Signup => wizard)).with_children(signup_view::Wizard {
                account: Container::new(signup_view::wizard::Account {
                    text: Label::new(|_: &Signup| "Who you are."),
                }),
                plan: Container::new(signup_view::wizard::Plan {
                    text: Label::new(|_: &Signup| "What you take."),
                }),
                review: Container::new(signup_view::wizard::Review {
                    text: Label::new(|_: &Signup| "All is ready."),
                }),
            }),
        })
    }
}

/// The wizard of the contract's fixtures, on its first step: Account, Plan and Review, each with a line of text.
async fn signup() -> Tester {
    let texts = Texts::builder()
        .add("en", "account = Account\nplan = Plan\nreview = Review\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<SignupPage>("/signup")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SignupPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The wizard's form against the contract's `state`, whose one fixture it should be.
fn contract_check(form: &str, state: &str) -> Vec<String> {
    let contract = markup_contract::contract("wizard");
    markup_contract::check(
        &contract,
        state,
        &format!("{state}.html"),
        form,
        "[id=\"bails-wizard:form\"]",
    )
}

/// The markup of the wizard's form.
fn form(tester: &Tester) -> String {
    tester
        .element("wizard:form")
        .expect("the wizard's form")
        .html()
        .to_owned()
}

#[tokio::test]
async fn the_markup_of_each_step_keeps_the_contract_of_advanced_widgets() {
    let mut tester = signup().await;
    let states = ["first", "middle", "last"];
    for (step, state) in states.iter().enumerate() {
        if step > 0 {
            tester.form("wizard:form").submit_with("next").await;
        }
        assert_eq!(contract_check(&form(&tester), state), Vec::<String>::new(), "{state}");
    }
    // Bails lacks the optional states' Cancel, First and Last, buttons above and trail of steps (#408), and the
    // nested one names its buttons from the outer form (#142, #483).
    let contract = markup_contract::contract("wizard");
    let required: Vec<&String> = contract
        .states
        .iter()
        .filter(|(_, state)| state.required)
        .map(|(name, _)| name)
        .collect();
    let mut all = states;
    all.sort_unstable();
    assert!(required.into_iter().eq(all), "the contract has a state no step checks");
}

#[tokio::test]
async fn markup_that_breaks_the_wizards_contract_fails_its_check() {
    let tester = signup().await;
    let html = form(&tester);
    assert_eq!(contract_check(&html, "first"), Vec::<String>::new());
    // A title no heading, a default button that finishes on the first step, and a body labelled by no title.
    for (from, to) in [
        ("role=\"heading\"", "role=\"banner\""),
        (
            "aria-hidden=\"true\" name=\"next\"",
            "aria-hidden=\"true\" name=\"finish\"",
        ),
        (
            "aria-labelledby=\"bails-wizard:form:title\"",
            "aria-labelledby=\"bails-wizard:form:feedback\"",
        ),
    ] {
        assert!(html.contains(from), "{from}");
        assert!(
            !contract_check(&html.replacen(from, to, 1), "first").is_empty(),
            "{from} -> {to}"
        );
    }
    // The first step is no other state.
    assert!(!contract_check(&html, "middle").is_empty());
    assert_eq!(
        contract_check(&html.replace("id=\"bails-wizard:form\"", ""), "first"),
        ["the page has no [id=\"bails-wizard:form\"]"]
    );
}
