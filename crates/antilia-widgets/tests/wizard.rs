//! The wizard of Advanced Widgets (#65): its form around the step shown, with its title, its messages and its buttons;
//! Next, which checks the step shown alone and goes on; Previous, which goes back without checking, keeping what the
//! user typed, shown again when they come back; a step shown only when an earlier step's input says so; Finish, which
//! checks every step and runs the handler; the step kept in the page state; and the markup of each step, against the
//! contract of Advanced Widgets' @antilia/rendered (#400). Driven with the tester (#8), with and without the client.

use antilia_widgets::font_awesome;
use antilia_widgets::wizard::{ButtonsPosition, OwnButton, TrailPosition, WizardButton, WizardState, title_id};
use antilia_widgets::{Dialog, DialogSize, DialogState, Look, WidgetTextsExt, WidgetsExt, Wizard};
use bails::configure::Configure;
use bails::form::{Awaiting, Depending, ValidationError};
use bails::lifecycle::{ComponentInfo, ConfigureListener, Configuring};
use bails::{
    App, Args, Button, CheckBox, Component, ComponentExt, Container, Form, Handle, Label, Link, Mode, Page,
    PageContext, PasswordField, Result, TextArea, TextField, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const DONE: Handle = Handle::new();
const LOG: Handle = Handle::new();
const PAGE_CODE: Handle = Handle::new();
const SAID: Handle = Handle::new();

mod markup_contract;

const TEXTS: &str = "
customer = Who you are
delivery = Where it goes
note = A note for the gift
confirm = Your order
not-a-place = { $label } is not a place we deliver to.
too-long-for-a-gift = The note is too long for a gift card.
no-gifts-there = We send no gifts to { $city }.
elsewhere = Somewhere else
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
                .plain()
                // A check of the first step on what a later step takes: it fails on Finish alone, where the field it
                // names is not on the page (#1580).
                .validator(
                    "customer",
                    Depending::new(|order: &Order| {
                        if order.gift && order.city == "Lima" {
                            Err(ValidationError::new("no-gifts-there").with("city", order.city.clone()))
                        } else {
                            Ok(())
                        }
                    })
                    .on("gift"),
                )
                .validator(
                    "delivery",
                    Depending::new(|order: &Order| {
                        if order.city == "Atlantis" {
                            Err(ValidationError::new("not-a-place").with("label", "City").at("city"))
                        } else {
                            Ok(())
                        }
                    })
                    .on("city"),
                )
                // One that awaits (#1151) names its field from the step too.
                .validator(
                    "delivery",
                    Awaiting::new(|order: &Order, _: &PageContext<'_>| {
                        let city = order.city.clone();
                        async move {
                            if city == "Avalon" {
                                Err(ValidationError::new("not-a-place").with("label", "City").at("city"))
                            } else {
                                Ok(())
                            }
                        }
                    }),
                )
                .validator("note", |order: &Order| {
                    if order.message.len() > 40 {
                        Err(ValidationError::new("too-long-for-a-gift"))
                    } else {
                        Ok(())
                    }
                })
                .on_finish(|order: &mut Order, cx| {
                    order.done = true;
                    cx.add(&DONE);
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
            done: Label::new(|order: &Order| if order.done { "Ordered." } else { "Not yet." }).handle(DONE),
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
async fn a_step_s_validator_runs_once_the_fields_it_names_passed() {
    let mut tester = order().await;
    let form = tester.form("wizard:form").fill("body:customer:name", "Ana");
    form.submit_with("next").await;

    let form = tester.form("wizard:form").fill("body:delivery:city", "Atlantis");
    form.submit_with("next").await;

    assert_eq!(step(&tester), "delivery");
    tester.assert_feedback(
        "wizard:form:feedback",
        &["street is required.", "City is not a place we deliver to."],
    );
}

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
    for city in ["Atlantis", "Avalon"] {
        tester
            .form("wizard:form")
            .fill("body:delivery:street", "1 Sea Road")
            .fill("body:delivery:city", city)
            .submit_with("next")
            .await;

        assert_eq!(step(&tester), "delivery");
        tester
            .assert_feedback("wizard:form:feedback", &["City is not a place we deliver to."])
            .assert_attribute("wizard:form:body:delivery:city", "aria-invalid", "true")
            .assert_value("wizard:form:body:delivery:city", city)
            .assert_value("wizard:form:body:delivery:street", "1 Sea Road");
    }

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
                code: TextField::new(lens!(Order => city)).handle(PAGE_CODE),
                wizard: Wizard::new(lens!(Order => wizard))
                    .plain()
                    .button(
                        "delivery",
                        OwnButton::new("elsewhere", |order: &mut Order, cx| {
                            order.city = cx.input("street").unwrap_or_default().to_owned();
                            "customer".clone_into(&mut order.wizard.step);
                            cx.add(&PAGE_CODE);
                        })
                        .keep_input(),
                    )
                    .with_children(order_in_form_view::page::Wizard {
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

        // So does a step's own button that keeps the input (#1527).
        tester
            .form("page:wizard:form")
            .fill("body:delivery:street", "2 Sea Road")
            .submit_with("own:elsewhere")
            .await;
        assert!(shows(&tester, "customer"));
        tester.assert_value("page:code", "2 Sea Road");
        tester.form("page:wizard:form").submit_with("next").await;
        tester.assert_value("page:wizard:form:body:delivery:street", "2 Sea Road");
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

/// The wizard of the contract's fixtures: as it is (0), with all its buttons and the trail above the title (1), with
/// its buttons on top (2), with the trail in place of the title (3) or below it (4).
struct SignupPage<const LOOK: u8>;

impl<const LOOK: u8> Page for SignupPage<LOOK> {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup::default())
    }

    fn build(_state: &Signup) -> Box<dyn Component<Signup>> {
        let wizard = Wizard::new(lens!(Signup => wizard));
        let wizard = match LOOK {
            // Advanced Widgets' defaults (#1207).
            1 => wizard,
            2 => wizard.plain().buttons_position(ButtonsPosition::Top),
            3 => wizard.plain().trail(TrailPosition::InTitle),
            4 => wizard.plain().trail(TrailPosition::BelowTitle),
            _ => wizard.plain(),
        };
        Box::new(SignupView {
            wizard: wizard.with_children(signup_view::Wizard {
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

#[template("templates/wizard_contract_nested.html")]
struct NestedSignupView;

/// The wizard of the contract's fixtures in another form, the contract's `nested`.
struct NestedSignupPage;

impl Page for NestedSignupPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup::default())
    }

    fn build(_state: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(NestedSignupView {
            outer: Form::new(nested_signup_view::Outer {
                wizard: Wizard::new(lens!(Signup => wizard))
                    .plain()
                    .with_children(nested_signup_view::outer::Wizard {
                        account: Container::new(nested_signup_view::outer::wizard::Account {
                            text: Label::new(|_: &Signup| "Who you are."),
                        }),
                        plan: Container::new(nested_signup_view::outer::wizard::Plan {
                            text: Label::new(|_: &Signup| "What you take."),
                        }),
                        review: Container::new(nested_signup_view::outer::wizard::Review {
                            text: Label::new(|_: &Signup| "All is ready."),
                        }),
                    }),
            }),
        })
    }
}

/// The wizard of the contract's fixtures, on its first step: Account, Plan and Review, each with a line of text.
async fn signup<const LOOK: u8>() -> Tester {
    signup_in::<SignupPage<LOOK>>().await
}

/// The page `P` of the wizard of the contract's fixtures, on its first step.
async fn signup_in<P: Page<Params = ()>>() -> Tester {
    let texts = Texts::builder()
        .add("en", "account = Account\nplan = Plan\nreview = Review\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<P>("/signup")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<P>(()).await;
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

/// The page `html` with the wizard in another form against the contract's `nested`.
fn nested_check(html: &str) -> Vec<String> {
    markup_contract::check(
        &markup_contract::contract("wizard"),
        "nested",
        "nested.html",
        html,
        "[id=\"bails-outer:wizard:form\"]",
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
    let mut tester = signup::<0>().await;
    let states = ["first", "middle", "last"];
    for (step, state) in states.iter().enumerate() {
        if step > 0 {
            tester.form("wizard:form").submit_with("next").await;
        }
        assert_eq!(contract_check(&form(&tester), state), Vec::<String>::new(), "{state}");
    }
    let mut checked = states.to_vec();
    let mut tester = signup::<1>().await;
    for (step, state) in ["full-first", "full-middle", "full-last"].into_iter().enumerate() {
        if step > 0 {
            tester.form("wizard:form").submit_with("next").await;
        }
        // LATER advanced-widgets#345: its fixtures draw Cancel plain, though its WizardButtons makes it a ghost one.
        let html = form(&tester).replacen(
            "ant-button ant-button--ghost antilia-wizard-cancel",
            "ant-button antilia-wizard-cancel",
            1,
        );
        assert_eq!(contract_check(&html, state), Vec::<String>::new(), "{state}");
        checked.push(state);
    }
    for (mut tester, state) in [
        (signup::<2>().await, "top"),
        (signup::<3>().await, "trail-in-title"),
        (signup::<4>().await, "trail-below"),
    ] {
        tester.form("wizard:form").submit_with("next").await;
        assert_eq!(contract_check(&form(&tester), state), Vec::<String>::new(), "{state}");
        checked.push(state);
    }
    // In another form, the wizard names its buttons from the outer form (#142), the server's choice.
    let mut tester = signup_in::<NestedSignupPage>().await;
    tester.form("outer:wizard:form").submit_with("next").await;
    let nested = tester.html();
    assert_eq!(nested_check(nested), Vec::<String>::new(), "{nested}");
    checked.push("nested");
    let contract = markup_contract::contract("wizard");
    let mut all: Vec<&str> = contract.states.keys().map(String::as_str).collect();
    all.sort_unstable();
    checked.sort_unstable();
    assert_eq!(checked, all, "the contract has a state no step checks");
}

#[tokio::test]
async fn markup_that_breaks_the_wizards_contract_fails_its_check() {
    let tester = signup::<0>().await;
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

#[tokio::test]
async fn the_check_compares_the_server_s_choices_and_sets_aside_only_the_path_of_a_form_inside_another() {
    let html = form(&signup::<0>().await);
    let next = "class=\"ant-button ant-button--primary antilia-wizard-next\" name=\"next\"";
    assert!(html.contains(next), "{html}");
    // Stricter than the contract, a button's name, which the server chooses, and a size it may have are the fixture's.
    for to in [
        "class=\"ant-button ant-button--primary antilia-wizard-next\" name=\"onward\"",
        "class=\"ant-button ant-button--primary ant-button--large antilia-wizard-next\" name=\"next\"",
        "class=\"ant-button ant-button--primary antilia-wizard-next\"",
    ] {
        assert!(!contract_check(&html.replacen(next, to, 1), "first").is_empty(), "{to}");
    }

    // In another form, the names start with the path of the wizard's form from the outer one, and its buttons post it
    // to its own URL; no other start and no other URL.
    let mut tester = signup_in::<NestedSignupPage>().await;
    tester.form("outer:wizard:form").submit_with("next").await;
    let page = tester.html();
    assert_eq!(nested_check(page), Vec::<String>::new());
    for (from, to) in [
        ("name=\"wizard:form:next\"", "name=\"other:form:next\""),
        (
            "formaction=\"/signup?e=outer:wizard:form.submit\"",
            "formaction=\"/signup?e=elsewhere.submit\"",
        ),
    ] {
        assert!(page.contains(from), "{from}");
        assert!(!nested_check(&page.replacen(from, to, 1)).is_empty(), "{from} -> {to}");
    }
}

// Cancel, First, Last, the trail and a step's own button (#408).

#[template("templates/wizard_trip.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    wizard: WizardState,
    name: String,
    city: String,
    date: String,
    said: String,
}

struct TripPage;

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip::default())
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            // All the buttons, Cancel a ghost one, and the trail above the title, as Advanced Widgets' (#1207).
            wizard: Wizard::new(lens!(Trip => wizard))
                .title_level(4)
                .title_args(|trip: &Trip| Args::new().with("name", trip.name.clone()))
                .last_when("where", |trip: &Trip| !trip.city.is_empty())
                .button(
                    "where",
                    OwnButton::new("suggest", |trip: &mut Trip, _| "Lima".clone_into(&mut trip.city))
                        .icon(font_awesome::WAND_MAGIC_SPARKLES),
                )
                .button(
                    "when",
                    OwnButton::new("again", |trip: &mut Trip, _| trip.wizard = WizardState::new()),
                )
                .on_step_changed(|trip: &mut Trip, cx, from, to| {
                    trip.said = format!("{from} to {to}");
                    cx.add(&SAID);
                })
                .on_cancel(|trip: &mut Trip, cx| {
                    trip.name.clear();
                    "Cancelled.".clone_into(&mut trip.said);
                    cx.add(&SAID);
                })
                .on_finish(|trip: &mut Trip, cx| {
                    trip.said = format!("{} goes to {}.", trip.name, trip.city);
                    cx.add(&SAID);
                })
                .with_children(trip_view::Wizard {
                    who: Container::new(trip_view::wizard::Who {
                        name: TextField::new(lens!(Trip => name)).required(),
                    }),
                    r#where: Container::new(trip_view::wizard::Where {
                        city: TextField::new(lens!(Trip => city)).required(),
                    }),
                    when: Container::new(trip_view::wizard::When {
                        date: TextField::new(lens!(Trip => date)),
                    }),
                    check: Container::new(trip_view::wizard::Check {
                        summary: Label::new(|trip: &Trip| format!("{}, {}", trip.name, trip.city)),
                    }),
                }),
            said: Label::new(|trip: &Trip| trip.said.clone()).handle(SAID),
        })
    }
}

async fn trip(javascript: bool) -> Tester {
    let texts = Texts::builder()
        .add(
            "en",
            "who = Who\nwhere = Where { $name } goes\nwhen = When\ncheck = Check\nsuggest = Suggest a city\nagain = Start again\n",
        )
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<TripPage>("/trip")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<TripPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The step the trip's wizard shows.
fn trip_step(tester: &Tester) -> &'static str {
    ["who", "where", "when", "check"]
        .into_iter()
        .find(|key| tester.element(&format!("wizard:form:body:{key}")).is_some())
        .expect("the wizard shows a step")
}

/// Whether the wizard's button `kind` is shown disabled.
fn disabled(tester: &Tester, kind: &str) -> bool {
    tester
        .element(&format!("wizard:form:{kind}"))
        .unwrap_or_else(|| panic!("the wizard shows {kind}"))
        .html()
        .split('>')
        .next()
        .is_some_and(|tag| tag.contains(" disabled"))
}

#[tokio::test]
async fn each_button_shows_disabled_where_it_has_nothing_to_do_and_finish_on_the_last_step() {
    let mut tester = trip(true).await;
    tester.assert_attribute("wizard:form:title", "aria-level", "4");
    assert!(!disabled(&tester, "cancel"));
    assert!(disabled(&tester, "first") && disabled(&tester, "previous"));
    assert!(!disabled(&tester, "next") && !disabled(&tester, "last"));
    assert!(!has_button(&tester, "finish"));
    assert!(
        tester.element("wizard:form:before").is_none(),
        "no trail on the first step"
    );
    assert!(tester.html().contains("ant-button__icon"));
    for (button, classes) in [
        ("cancel", "ant-button ant-button--ghost antilia-wizard-cancel"),
        ("first", "ant-button antilia-wizard-first"),
        ("next", "ant-button ant-button--primary antilia-wizard-next"),
    ] {
        tester.assert_attribute(&format!("wizard:form:{button}"), "class", classes);
    }
    tester
        .form("wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("last")
        .await;
    assert_eq!(trip_step(&tester), "check");
    assert!(!disabled(&tester, "first") && !disabled(&tester, "previous"));
    assert!(disabled(&tester, "next") && disabled(&tester, "last"));
    assert!(has_button(&tester, "finish"));
    tester.assert_text("wizard:form:before:crumb:who:link:label", "Who");
    tester.assert_text("wizard:form:before:crumb:where:link:label", "Where Ana goes");
    tester.assert_text("wizard:form:before:crumb:when:link:label", "When");
    tester.assert_text("wizard:form:before:current", "Check");
}

#[tokio::test]
async fn last_checks_the_step_shown_alone_and_goes_to_the_last_step() {
    let mut tester = trip(true).await;
    tester.form("wizard:form").submit_with("last").await;
    assert_eq!(trip_step(&tester), "who");
    tester.assert_feedback("wizard:form:feedback", &["name is required."]);
    tester
        .form("wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("last")
        .await;
    assert_eq!(trip_step(&tester), "check");
    tester.assert_focus("wizard:form:title");
    tester.form("wizard:form").submit_with("previous").await;
    assert_eq!(trip_step(&tester), "when");
}

#[tokio::test]
async fn last_waits_on_a_step_for_what_its_condition_asks() {
    let mut tester = trip(true).await;
    tester
        .form("wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("next")
        .await;
    assert!(!disabled(&tester, "next") && disabled(&tester, "last"));
    tester.form("wizard:form").submit_with("own:suggest").await;
    assert!(!disabled(&tester, "last"));
    tester.form("wizard:form").submit_with("last").await;
    assert_eq!(trip_step(&tester), "check");
}

#[tokio::test]
async fn first_goes_back_to_the_first_step_keeping_what_was_typed() {
    let mut tester = trip(true).await;
    tester
        .form("wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("next")
        .await;
    tester
        .form("wizard:form")
        .fill("body:where:city", "Quito")
        .submit_with("first")
        .await;
    assert_eq!(trip_step(&tester), "who");
    tester.assert_value("wizard:form:body:who:name", "Ana");
    tester.form("wizard:form").submit_with("next").await;
    tester.assert_value("wizard:form:body:where:city", "Quito");
}

#[tokio::test]
async fn cancel_starts_again_and_runs_its_handler() {
    let mut tester = trip(true).await;
    tester
        .form("wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("next")
        .await;
    tester.form("wizard:form").submit_with("cancel").await;
    assert_eq!(trip_step(&tester), "who");
    tester
        .assert_text("said", "Cancelled.")
        .assert_value("wizard:form:body:who:name", "");
}

#[tokio::test]
async fn a_crumb_goes_back_to_its_step_with_and_without_the_client() {
    for javascript in [true, false] {
        let mut tester = trip(javascript).await;
        tester
            .form("wizard:form")
            .fill("body:who:name", "Ana")
            .submit_with("next")
            .await;
        tester
            .form("wizard:form")
            .fill("body:where:city", "Quito")
            .submit_with("next")
            .await;
        assert_eq!(trip_step(&tester), "when");
        assert!(tester.element("wizard:form:after").is_none());
        tester.click("wizard:form:before:crumb:where:link").await;
        assert_eq!(trip_step(&tester), "where", "javascript: {javascript}");
        tester.assert_value("wizard:form:body:where:city", "Quito");
        assert!(tester.element("wizard:form:before:crumb:where").is_none());
    }
}

#[tokio::test]
async fn a_change_of_step_runs_its_handler_with_and_without_the_client() {
    for javascript in [true, false] {
        let mut tester = trip(javascript).await;
        // Refused: the step does not change.
        tester.form("wizard:form").submit_with("next").await;
        tester.assert_text("said", "");
        tester
            .form("wizard:form")
            .fill("body:who:name", "Ana")
            .submit_with("next")
            .await;
        tester.assert_text("said", "who to where");
        if javascript {
            tester.assert_updated("said").assert_updated("wizard");
        }
        tester.form("wizard:form").submit_with("previous").await;
        tester.assert_text("said", "where to who");
        tester.form("wizard:form").submit_with("next").await;
        tester
            .form("wizard:form")
            .fill("body:where:city", "Quito")
            .submit_with("next")
            .await;
        tester.assert_text("said", "where to when");
        tester.form("wizard:form").submit_with("last").await;
        tester.assert_text("said", "when to check");
        tester.click("wizard:form:before:crumb:when:link").await;
        tester.assert_text("said", "check to when");
        tester.form("wizard:form").submit_with("own:again").await;
        assert_eq!(trip_step(&tester), "who");
        tester.assert_text("said", "when to who");
        tester.form("wizard:form").submit_with("last").await;
        tester.assert_text("said", "who to check");
        tester.form("wizard:form").submit_with("first").await;
        tester.assert_text("said", "check to who");
    }
}

#[tokio::test]
async fn a_step_s_own_button_runs_its_handler_without_reading_the_step() {
    let mut tester = trip(true).await;
    assert!(tester.element("wizard:form:own:suggest").is_none());
    tester
        .form("wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("next")
        .await;
    tester.assert_text("wizard:form:own:suggest", "Suggest a city");
    tester
        .form("wizard:form")
        .fill("body:where:city", "Quito")
        .submit_with("own:suggest")
        .await;
    assert_eq!(trip_step(&tester), "where");
    tester.assert_value("wizard:form:body:where:city", "Lima");
    // Back from the next step, what was typed shows again; the button shows the step anew from the state.
    tester.form("wizard:form").submit_with("next").await;
    tester
        .form("wizard:form")
        .fill("body:when:date", "May")
        .submit_with("previous")
        .await;
    tester
        .form("wizard:form")
        .fill("body:where:city", "Cusco")
        .submit_with("previous")
        .await;
    tester.form("wizard:form").submit_with("next").await;
    tester.assert_value("wizard:form:body:where:city", "Cusco");
    tester.form("wizard:form").submit_with("own:suggest").await;
    tester.assert_value("wizard:form:body:where:city", "Lima");
}

// A step's own button that keeps its input (#1527).

#[template("templates/wizard_kept.html")]
struct KeptView;

#[derive(Serialize, Deserialize)]
struct Kept {
    wizard: WizardState,
    name: String,
    zip: String,
    city: String,
    floor: String,
    gift: bool,
    secret: String,
    lines: u32,
    log: String,
}

struct KeptPage;

impl Page for KeptPage {
    type Params = ();
    type State = Kept;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Kept> {
        Ok(Kept {
            wizard: WizardState {
                step: "where".into(),
                ..WizardState::new()
            },
            name: "Ana".into(),
            zip: String::new(),
            city: "Quito".into(),
            floor: "1".into(),
            gift: true,
            secret: String::new(),
            lines: 0,
            log: String::new(),
        })
    }

    fn build(_state: &Kept) -> Box<dyn Component<Kept>> {
        let go = |to: &'static str| {
            move |state: &mut Kept, cx: &mut bails::EventContext<'_>| {
                to.clone_into(&mut state.wizard.step);
                cx.clear_input("floor");
            }
        };
        Box::new(KeptView {
            wizard: Wizard::new(lens!(Kept => wizard))
                .button(
                    "where",
                    OwnButton::new("add", |state: &mut Kept, cx| {
                        state.lines += 1;
                        state.log = format!("{:?} {:?}", cx.input("zip"), cx.input("body:where:city"));
                        cx.add(&LOG);
                    })
                    .keep_input(),
                )
                .button(
                    "where",
                    OwnButton::new("look-up", |state: &mut Kept, cx| {
                        state.city = format!("City of {}", state.zip);
                        cx.clear_input("city");
                    })
                    .take_input("zip"),
                )
                .button("where", OwnButton::new("back", go("who")).keep_input())
                .button("where", OwnButton::new("skip", go("check")).take_input("zip"))
                .with_children(kept_view::Wizard {
                    who: Container::new(kept_view::wizard::Who {
                        name: TextField::new(lens!(Kept => name)).required(),
                    }),
                    r#where: Container::new(kept_view::wizard::Where {
                        zip: TextField::new(lens!(Kept => zip)).required().max_length(5),
                        city: TextField::new(lens!(Kept => city)).required().max_length(9),
                        floor: TextField::new(lens!(Kept => floor)),
                        gift: CheckBox::new(lens!(Kept => gift)),
                        secret: PasswordField::new(lens!(Kept => secret)),
                    }),
                    check: Container::new(kept_view::wizard::Check {
                        summary: Label::new(|state: &Kept| format!("{} {}", state.zip, state.city)),
                    }),
                }),
            log: Label::new(|state: &Kept| {
                let kept = serde_json::to_string(&state.wizard.kept).expect("JSON");
                format!("{}|{}|{}|{kept}", state.lines, state.log, state.zip)
            })
            .handle(LOG),
        })
    }
}

async fn kept(javascript: bool) -> Tester {
    let texts = Texts::builder()
        .add(
            "en",
            "who = Who\nwhere = Where\ncheck = Check\nadd = Add a line\nlook-up = Look up\nback = Back\nskip = Skip\n",
        )
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<KeptPage>("/kept")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<KeptPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn an_own_button_that_keeps_the_input_shows_the_step_again_as_it_was_typed() {
    for javascript in [true, false] {
        let mut tester = kept(javascript).await;
        tester
            .form("wizard:form")
            .fill("body:where:zip", "12")
            .fill("body:where:city", "")
            .check("body:where:gift", false)
            .fill("body:where:secret", "hush")
            .submit_with("own:add")
            .await;
        tester.assert_status(StatusCode::OK);
        for reloaded in [false, true] {
            if reloaded {
                tester.reload().await;
            }
            tester
                .assert_text("log", r#"1|Some("12") Some("")||{}"#)
                .assert_feedback("wizard:form:feedback", &[])
                .assert_value("wizard:form:body:where:zip", "12")
                .assert_value("wizard:form:body:where:city", "")
                .assert_no_attribute("wizard:form:body:where:gift", "checked")
                .assert_value("wizard:form:body:where:secret", "");
        }
    }
}

#[tokio::test]
async fn an_own_button_takes_a_field_of_its_step_and_shows_why_it_was_refused() {
    for javascript in [true, false] {
        let mut tester = kept(javascript).await;
        tester
            .form("wizard:form")
            .fill("body:where:city", "typed")
            .submit_with("own:look-up")
            .await;
        tester
            .assert_status(StatusCode::OK)
            .assert_attribute("wizard:form:body:where:zip", "aria-invalid", "true")
            .assert_value("wizard:form:body:where:city", "typed");
        if javascript {
            tester.assert_updated("wizard");
        }
        tester
            .form("wizard:form")
            .fill("body:where:zip", " 12 ")
            .fill("body:where:floor", "3")
            .submit_with("own:look-up")
            .await;
        tester
            .assert_feedback("wizard:form:feedback", &[])
            .assert_value("wizard:form:body:where:zip", "12")
            .assert_value("wizard:form:body:where:city", "City of 12")
            .assert_value("wizard:form:body:where:floor", "3");
    }
}

#[tokio::test]
async fn an_own_button_that_changes_the_step_keeps_the_input_of_the_one_left() {
    for javascript in [true, false] {
        let mut tester = kept(javascript).await;
        tester
            .form("wizard:form")
            .fill("body:where:zip", "12")
            .fill("body:where:city", "far too long for it")
            .fill("body:where:floor", "3")
            .check("body:where:gift", false)
            .fill("body:where:secret", "hush")
            .submit_with("own:back")
            .await;
        tester.assert_status(StatusCode::OK);
        assert!(tester.element("wizard:form:body:who").is_some());
        // Neither the password nor what is too long reaches the state, nor the field the handler cleared.
        tester.reload().await;
        tester.assert_text(
            "log",
            r#"0|||{"body:where:city":[],"body:where:gift":[],"body:where:secret":[],"body:where:zip":["12"]}"#,
        );
        tester.form("wizard:form").submit_with("next").await;
        tester
            .assert_value("wizard:form:body:where:zip", "12")
            .assert_value("wizard:form:body:where:city", "")
            .assert_value("wizard:form:body:where:floor", "1")
            .assert_no_attribute("wizard:form:body:where:gift", "checked");

        // The field it takes is in the state, not among the input kept.
        tester
            .form("wizard:form")
            .fill("body:where:city", "Cusco")
            .submit_with("own:skip")
            .await;
        assert!(tester.element("wizard:form:body:check").is_some());
        tester.reload().await;
        tester.assert_text(
            "log",
            r#"0||12|{"body:where:city":["Cusco"],"body:where:gift":[],"body:where:secret":[]}"#,
        );
    }
}

#[tokio::test]
async fn previous_and_first_keep_neither_a_password_nor_what_is_too_long() {
    for button in ["previous", "first"] {
        for javascript in [true, false] {
            let mut tester = kept(javascript).await;
            tester
                .form("wizard:form")
                .fill("body:where:zip", "12")
                .fill("body:where:city", "far too long for it")
                .fill("body:where:floor", "3")
                .check("body:where:gift", false)
                .fill("body:where:secret", "hush")
                .submit_with(button)
                .await;
            tester.assert_status(StatusCode::OK);
            assert!(tester.element("wizard:form:body:who").is_some());
            tester.assert_feedback("wizard:form:feedback", &[]);
            tester.reload().await;
            tester.assert_text(
                "log",
                r#"0|||{"body:where:city":[],"body:where:floor":["3"],"body:where:gift":[],"body:where:secret":[],"body:where:zip":["12"]}"#,
            );
            tester.form("wizard:form").submit_with("next").await;
            tester
                .assert_value("wizard:form:body:where:zip", "12")
                .assert_value("wizard:form:body:where:city", "")
                .assert_value("wizard:form:body:where:floor", "3")
                .assert_value("wizard:form:body:where:secret", "")
                .assert_no_attribute("wizard:form:body:where:gift", "checked");
        }
    }
}

// The buttons a step shows and enables (#1205).

#[derive(Default, Serialize, Deserialize)]
struct Ruled {
    wizard: WizardState,
    name: String,
    city: String,
    date: String,
    said: String,
}

/// A trip whose `where` may finish once a city is there, whose `when` lets no one go back, cancel or go on without a
/// date; with every button, or with those of a wizard without `buttons`.
struct RuledPage<const ALL: bool>;

impl<const ALL: bool> Page for RuledPage<ALL> {
    type Params = ();
    type State = Ruled;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Ruled> {
        Ok(Ruled::default())
    }

    fn build(_state: &Ruled) -> Box<dyn Component<Ruled>> {
        let wizard = Wizard::new(lens!(Ruled => wizard));
        let wizard = if ALL { wizard } else { wizard.plain() };
        Box::new(TripView {
            wizard: wizard
                .trail(TrailPosition::AboveTitle)
                .validator("who", |state: &Ruled| {
                    if state.name == "Ana" && state.city == "Lima" {
                        Err(ValidationError::new("not-there"))
                    } else {
                        Ok(())
                    }
                })
                .validator("when", |state: &Ruled| {
                    if state.date.is_empty() {
                        Err(ValidationError::new("no-date"))
                    } else {
                        Ok(())
                    }
                })
                .show_when("where", WizardButton::Finish, |_: &Ruled| true)
                .enable_when("where", WizardButton::Next, |state: &Ruled| state.name != "Eva")
                .show_when("when", WizardButton::Cancel, |_: &Ruled| false)
                .enable_when("when", WizardButton::First, |_: &Ruled| false)
                .enable_when("when", WizardButton::Previous, |_: &Ruled| false)
                .enable_when("when", WizardButton::Next, |state: &Ruled| !state.date.is_empty())
                .on_cancel(|state: &mut Ruled, _| "Cancelled.".clone_into(&mut state.said))
                .on_finish(|state: &mut Ruled, cx| {
                    state.said = format!("{} goes to {}.", state.name, state.city);
                    cx.add(&SAID);
                })
                .with_children(trip_view::Wizard {
                    who: Container::new(trip_view::wizard::Who {
                        name: TextField::new(lens!(Ruled => name)).required(),
                    }),
                    r#where: Container::new(trip_view::wizard::Where {
                        city: TextField::new(lens!(Ruled => city)).required(),
                    }),
                    when: Container::new(trip_view::wizard::When {
                        date: TextField::new(lens!(Ruled => date)),
                    }),
                    check: Container::new(trip_view::wizard::Check {
                        summary: Label::new(|state: &Ruled| state.name.clone()),
                    }),
                }),
            said: Label::new(|state: &Ruled| state.said.clone()).handle(SAID),
        })
    }
}

/// A ruled wizard on its step `where`, `name` going.
async fn ruled<const ALL: bool>(javascript: bool, name: &str) -> Tester {
    let texts = Texts::builder()
        .add(
            "en",
            "who = Who\nwhere = Where\nwhen = When\ncheck = Check\nnot-there = Not there.\nno-date = No date.\n",
        )
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RuledPage<ALL>>("/ruled")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<RuledPage<ALL>>(()).await;
    tester.assert_status(StatusCode::OK);
    assert!(!has_button(&tester, "finish"));
    tester
        .form("wizard:form")
        .fill("body:who:name", name)
        .submit_with("next")
        .await;
    assert_eq!(trip_step(&tester), "where");
    tester
}

#[tokio::test]
async fn a_step_shows_finish_before_the_last_one_which_checks_the_steps_up_to_it() {
    for javascript in [true, false] {
        for all in [true, false] {
            let mut tester = if all {
                ruled::<true>(javascript, "Ana").await
            } else {
                ruled::<false>(javascript, "Ana").await
            };
            assert!(has_button(&tester, "finish") && !disabled(&tester, "next"));
            tester.assert_attribute("wizard:form:default", "name", "next");
            // Refused by the step's field, then by the validator of the step before.
            tester.form("wizard:form").submit_with("finish").await;
            tester.assert_feedback("wizard:form:feedback", &["city is required."]);
            tester
                .form("wizard:form")
                .fill("body:where:city", "Lima")
                .submit_with("finish")
                .await;
            tester
                .assert_feedback("wizard:form:feedback", &["Not there."])
                .assert_text("said", "");
            // The validator of the step after, which is optional, is not asked.
            tester
                .form("wizard:form")
                .fill("body:where:city", "Quito")
                .submit_with("finish")
                .await;
            tester.assert_text("said", "Ana goes to Quito.");
        }
    }
}

#[tokio::test]
async fn next_beside_finish_checks_the_step_shown_alone() {
    let mut tester = ruled::<true>(true, "Ana").await;
    tester
        .form("wizard:form")
        .fill("body:where:city", "Lima")
        .submit_with("next")
        .await;
    assert_eq!(trip_step(&tester), "when");
}

#[tokio::test]
async fn enter_presses_finish_where_next_is_disabled() {
    let tester = ruled::<true>(true, "Eva").await;
    assert!(disabled(&tester, "next") && !disabled(&tester, "finish"));
    tester.assert_attribute("wizard:form:default", "name", "finish");
}

#[tokio::test]
async fn a_step_hides_cancel_and_disables_the_ways_back_and_on() {
    let mut tester = ruled::<true>(true, "Ana").await;
    assert!(has_button(&tester, "cancel") && !disabled(&tester, "previous"));
    let crumb = tester.element("wizard:form:before:crumb:who:link").unwrap();
    assert!(crumb.attribute("aria-disabled").is_none());
    tester
        .form("wizard:form")
        .fill("body:where:city", "Quito")
        .submit_with("next")
        .await;
    assert_eq!(trip_step(&tester), "when");
    assert!(!has_button(&tester, "cancel") && !has_button(&tester, "finish"));
    for kind in ["first", "previous", "next", "default"] {
        assert!(disabled(&tester, kind), "{kind} is disabled");
    }
    assert!(!disabled(&tester, "last"));
    for key in ["who", "where"] {
        tester.assert_attribute(&format!("wizard:form:before:crumb:{key}:link"), "aria-disabled", "true");
    }
}

// The wizard in a dialog (#408).

#[template("templates/wizard_in_dialog.html")]
struct InDialogView;

#[derive(Default, Serialize, Deserialize)]
struct InDialog {
    dialog: DialogState,
    wizard: WizardState,
    name: String,
    city: String,
    said: String,
}

impl InDialog {
    fn done(&mut self, said: &str, cx: &mut bails::EventContext<'_>) {
        said.clone_into(&mut self.said);
        self.wizard = WizardState::new();
        self.dialog.close(cx, "dialog");
        cx.add(&SAID);
    }
}

/// The trip, whose wizard has a look of its own when `OWN`, daisyUI's.
struct InDialogPage<const OWN: bool>;

impl<const OWN: bool> Page for InDialogPage<OWN> {
    type Params = ();
    type State = InDialog;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<InDialog> {
        Ok(InDialog::default())
    }

    fn build(_state: &InDialog) -> Box<dyn Component<InDialog>> {
        let mut wizard = Wizard::new(lens!(InDialog => wizard)).in_dialog();
        if OWN {
            wizard = wizard.look(|_: &InDialog| Look::DAISYUI);
        }
        Box::new(InDialogView {
            open: Link::new(|state: &mut InDialog, cx| state.dialog.open(cx, "dialog")),
            dialog: Dialog::new(lens!(InDialog => dialog))
                .size(DialogSize::Large)
                .labelled_by(title_id("dialog:wizard"))
                .on_close(|state: &mut InDialog, cx| {
                    "Closed.".clone_into(&mut state.said);
                    state.wizard = WizardState::new();
                    cx.add(&SAID);
                })
                .with_children(in_dialog_view::Dialog {
                    wizard: wizard
                        .on_cancel(|state: &mut InDialog, cx| state.done("Cancelled.", cx))
                        .on_finish(|state: &mut InDialog, cx| {
                            let said = format!("{} goes to {}.", state.name, state.city);
                            state.done(&said, cx);
                        })
                        .with_children(in_dialog_view::dialog::Wizard {
                            who: Container::new(in_dialog_view::dialog::wizard::Who {
                                name: TextField::new(lens!(InDialog => name)).required(),
                            }),
                            r#where: Container::new(in_dialog_view::dialog::wizard::Where {
                                city: TextField::new(lens!(InDialog => city)).required(),
                            }),
                        }),
                }),
            said: Label::new(|state: &InDialog| state.said.clone()).handle(SAID),
        })
    }
}

async fn in_dialog(javascript: bool) -> Tester {
    shown_in_dialog::<false>(javascript).await
}

async fn shown_in_dialog<const OWN: bool>(javascript: bool) -> Tester {
    let texts = Texts::builder()
        .add("en", "who = Who\nwhere = Where\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<InDialogPage<OWN>>("/trip")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<InDialogPage<OWN>>(()).await;
    tester.click("open").await;
    tester
}

#[tokio::test]
async fn a_wizard_in_a_dialog_is_laid_out_in_its_parts_as_advanced_widgets_dialog_contract_says() {
    let tester = in_dialog(true).await;
    let contract = markup_contract::contract("dialog");
    let html = tester.element("dialog").expect("the dialog").html().to_owned();
    let parts = [
        "root",
        "overlay",
        "overlay-popover",
        "dialog",
        "dialog-large",
        "dialog-draggable",
        "dialog-labelled",
        "content",
        "form",
        "form-header",
        "form-body",
        "form-footer",
        "title",
        "close",
        "close-titled",
        "closer",
        "overlay-shown",
    ];
    let host = "[data-antilia-dialog]";
    assert_eq!(
        markup_contract::parts(&contract, &parts, &html, host),
        Vec::<String>::new(),
        "{html}"
    );
    assert_eq!(
        markup_contract::parts(&contract, &["header", "body", "footer", "overlay-hidden"], &html, host),
        [
            "the page has no header",
            "the page has no body",
            "the page has no footer",
            "the page has no overlay-hidden"
        ],
        "{html}"
    );
}

#[tokio::test]
async fn a_wizard_in_a_dialog_writes_its_own_look_on_its_form_and_not_on_the_dialog() {
    let tester = shown_in_dialog::<true>(true).await;
    tester.assert_attribute("dialog:wizard:form", "data-antilia-look", "daisyui");
    let classes = |path: &str| {
        let element = tester.element(path).expect("it shows");
        element.attribute("class").unwrap_or_default().to_owned()
    };
    let form = classes("dialog:wizard:form");
    assert!(form.split(' ').any(|class| class == "antilia-look-daisyui"), "{form}");
    let dialog = classes("dialog");
    assert!(!dialog.contains("antilia-look-"), "{dialog}");
}

#[tokio::test]
async fn a_wizard_in_a_dialog_updates_its_form_and_closes_it_on_finish_and_on_cancel() {
    let mut tester = in_dialog(true).await;
    tester
        .assert_text("dialog:wizard:form:title", "Who")
        .assert_attribute("dialog:wizard:form:title", "aria-level", "1")
        .assert_attribute("dialog:wizard:form:title", "id", &title_id("dialog:wizard"))
        .assert_attribute("dialog:wizard:form:cancel", "data-modal-close", "");
    assert!(
        !tester
            .element("dialog:wizard:form")
            .unwrap()
            .html()
            .contains("data-modified")
    );
    tester
        .form("dialog:wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("next")
        .await;
    tester
        .assert_updated("dialog")
        .assert_text("dialog:wizard:form:title", "Where")
        .assert_attribute("dialog:wizard:form", "data-modified", "true");
    tester
        .form("dialog:wizard:form")
        .fill("body:where:city", "Lima")
        .submit_with("finish")
        .await;
    tester.assert_text("said", "Ana goes to Lima.");
    assert!(tester.element("dialog:wizard:form").is_none(), "the dialog is closed");

    tester.click("open").await;
    tester.assert_text("dialog:wizard:form:title", "Who");
    tester.fire("dialog", "close").await;
    tester.assert_text("said", "Closed.");
    assert!(tester.element("dialog:wizard:form").is_none(), "the dialog is closed");
}

#[tokio::test]
async fn cancel_closes_a_wizard_s_dialog_without_the_client() {
    let mut tester = in_dialog(false).await;
    tester
        .form("dialog:wizard:form")
        .fill("body:who:name", "Ana")
        .submit_with("next")
        .await;
    tester.form("dialog:wizard:form").submit_with("cancel").await;
    tester.assert_text("said", "Cancelled.");
    assert!(tester.element("dialog:wizard:form").is_none(), "the dialog is closed");
}

// The configure step (#1622).

/// The order again, its delivery or else its note hidden by their configure steps.
struct ConfiguredPage;

impl Page for ConfiguredPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            wizard: Wizard::new(lens!(Order => wizard))
                .validator("delivery", |order: &Order| {
                    if order.city.is_empty() {
                        Err(ValidationError::new("not-a-place").with("label", "City"))
                    } else {
                        Ok(())
                    }
                })
                .on_finish(|order: &mut Order, cx| {
                    order.done = true;
                    cx.add(&DONE);
                })
                .with_children(order_view::Wizard {
                    customer: Container::new(order_view::wizard::Customer {
                        name: TextField::new(lens!(Order => name)),
                        gift: CheckBox::new(lens!(Order => gift)),
                    }),
                    delivery: Container::new(order_view::wizard::Delivery {
                        street: TextField::new(lens!(Order => street)),
                        city: TextField::new(lens!(Order => city)),
                    })
                    .on_configure(|order: &Order, configure: &mut Configure| configure.set_visible(!order.gift)),
                    note: Container::new(order_view::wizard::Note {
                        message: TextArea::new(lens!(Order => message)),
                    })
                    .on_configure(|order: &Order, configure: &mut Configure| configure.set_visible(order.gift)),
                    confirm: Container::new(order_view::wizard::Confirm {
                        summary: Label::new(|order: &Order| order.message.clone()),
                    }),
                }),
            done: Label::new(|order: &Order| if order.done { "Ordered." } else { "Not yet." }).handle(DONE),
        })
    }
}

/// Hides the component at its path.
struct Hides(&'static str);

impl ConfigureListener for Hides {
    fn configuring(&self, component: &ComponentInfo<'_>, step: &mut Configuring<'_>) {
        if component.path().as_str() == self.0 {
            step.hide();
        }
    }
}

async fn configured<P: Page<Params = ()>>(hidden: &'static str) -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<P>("/order")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .configure_listener(Hides(hidden))
        .build();
    let mut tester = Tester::new(app);
    tester.start::<P>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn a_step_its_configure_step_hides_is_skipped_as_the_input_just_sent_says() {
    let mut tester = configured::<ConfiguredPage>("nowhere").await;

    tester
        .form("wizard:form")
        .check("body:customer:gift", true)
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "note");

    tester.form("wizard:form").submit_with("previous").await;
    assert_eq!(step(&tester), "customer");

    tester
        .form("wizard:form")
        .check("body:customer:gift", false)
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "delivery");

    tester.form("wizard:form").submit_with("previous").await;
    tester
        .form("wizard:form")
        .check("body:customer:gift", true)
        .submit_with("next")
        .await;
    tester.form("wizard:form").submit_with("next").await;
    assert_eq!(step(&tester), "confirm");

    // The validator of the delivery, which is hidden, is not asked.
    tester.form("wizard:form").submit_with("finish").await;
    tester.assert_text("done", "Ordered.");
}

#[tokio::test]
async fn a_step_the_application_s_configure_listener_hides_is_skipped() {
    let mut tester = configured::<OrderPage>("wizard:form:body:customer").await;
    assert_eq!(step(&tester), "delivery");
    assert!(!has_button(&tester, "previous"), "the hidden step is not before it");

    tester
        .form("wizard:form")
        .fill("body:delivery:street", "1 Sea Road")
        .fill("body:delivery:city", "Lima")
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "confirm");
}
