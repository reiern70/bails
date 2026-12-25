//! The lists of choices (#945): a list box of one choice and a `<select multiple>`, as Wicket's `ListChoice` and
//! `ListMultipleChoice`, read by a submit, with and without JavaScript, and by an Ajax behavior.

use std::collections::BTreeSet;

use bails::form::FeedbackPanel;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, ListChoice, ListMultipleChoice, Mode, Page, PageContext,
    Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const SUMMARY: Handle = Handle::new();

#[template("templates/lists.html")]
struct ListsView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Sauce {
    Pesto,
    Salt,
}

#[derive(Default, Serialize, Deserialize)]
struct Order {
    size: String,
    wrapping: String,
    toppings: Vec<String>,
    sauces: BTreeSet<Sauce>,
    /// The toppings gone.
    gone: Vec<String>,
    saved: u32,
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

struct ListsPage;

impl Page for ListsPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            wrapping: "Paper".into(),
            toppings: strings(&["Ham"]),
            sauces: BTreeSet::from([Sauce::Salt]),
            gone: strings(&["Ham", "Tuna"]),
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(ListsView {
            messages: FeedbackPanel::new(),
            summary: Label::new(|order: &Order| {
                format!(
                    "{:?} {} {:?} {:?} {}",
                    order.size, order.wrapping, order.toppings, order.sauces, order.saved
                )
            })
            .handle(SUMMARY),
            order: Form::new(lists_view::Order {
                size: ListChoice::new(lens!(Order => size), |_: &Order| strings(&["S", "M", "L"]))
                    .rows(3)
                    .required(),
                wrapping: ListChoice::new(lens!(Order => wrapping), |_: &Order| strings(&["None", "Paper"])),
                toppings: ListMultipleChoice::new(lens!(Order => toppings), |_: &Order| {
                    strings(&["Cheese", "Ham", "Olives", "Tuna"])
                })
                .disabled_when(|order: &Order, topping: &String| order.gone.contains(topping))
                .rows(4)
                .on_update("change", |_: &mut Order, cx| cx.add(&SUMMARY)),
                sauces: ListMultipleChoice::new(lens!(Order => sauces), |_: &Order| vec![Sauce::Pesto, Sauce::Salt])
                    .renderer((
                        |sauce: &Sauce| format!("{sauce:?}").to_lowercase(),
                        |sauce: &Sauce| match sauce {
                            Sauce::Pesto => "Pesto".to_owned(),
                            Sauce::Salt => "Salt & pepper".to_owned(),
                        },
                    ))
                    .required(),
                save: Button::new(|order: &mut Order, _| order.saved += 1),
            }),
        })
    }
}

async fn started() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<ListsPage>("/order")
            .build(),
    );
    tester.start::<ListsPage>(()).await;
    tester
}

#[tokio::test]
async fn a_list_writes_its_rows_and_its_options_in_place_of_the_samples() {
    let tester = started().await;

    tester
        .assert_attribute("order:size", "size", "3")
        .assert_attribute("order:size", "name", "size")
        .assert_attribute("order:size", "aria-required", "true")
        .assert_no_attribute("order:size", "multiple")
        // The template's one row would make it a drop-down choice, and its `multiple` a list of several.
        .assert_attribute("order:wrapping", "size", "2")
        .assert_no_attribute("order:wrapping", "multiple")
        .assert_attribute("order:toppings", "multiple", "")
        .assert_attribute("order:toppings", "size", "4")
        .assert_attribute("order:sauces", "multiple", "")
        .assert_attribute("order:sauces", "size", "5")
        .assert_not_contains("Sample")
        .assert_contains("<option value=\"S\">S</option><option value=\"M\">M</option><option value=\"L\">L</option>")
        .assert_contains("<option value=\"None\">None</option><option value=\"Paper\" selected>Paper</option>")
        .assert_contains(
            "<option value=\"Cheese\">Cheese</option><option value=\"Ham\" selected disabled>Ham</option>\
             <option value=\"Olives\">Olives</option><option value=\"Tuna\" disabled>Tuna</option>",
        )
        .assert_contains(
            "<option value=\"pesto\">Pesto</option><option value=\"salt\" selected>Salt &amp; pepper</option>",
        );
}

#[tokio::test]
async fn a_submit_writes_the_chosen_ones_with_and_without_javascript() {
    for javascript in [true, false] {
        let mut tester = started().await;
        tester.set_javascript(javascript);

        tester
            .form("order")
            .select("size", "M")
            .select_many("toppings", &["Olives", "Cheese"])
            .select_many("sauces", &["salt", "pesto"])
            .submit_with("save")
            .await;

        // In the order of the choices, with the disabled one the state held.
        tester.assert_text(
            "summary",
            "\"M\" Paper [\"Cheese\", \"Ham\", \"Olives\"] {Pesto, Salt} 1",
        );
    }
}

#[tokio::test]
async fn a_required_list_with_nothing_chosen_is_refused_and_the_others_keep_what_was_sent() {
    let mut tester = started().await;

    // A browser chooses no option of a list box by itself, so none is sent.
    tester
        .form("order")
        .select_many("toppings", &["Olives"])
        .select_many("sauces", &[])
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["size is required.", "sauces is required."])
        .assert_attribute("order:size", "aria-invalid", "true")
        .assert_attribute("order:sauces", "class", "bails-invalid")
        .assert_no_attribute("order:toppings", "aria-invalid")
        .assert_contains("<option value=\"Olives\" selected>")
        .assert_contains("<option value=\"salt\">")
        .assert_text("summary", "\"\" Paper [\"Ham\"] {Salt} 0");
}

#[tokio::test]
async fn a_value_that_is_none_of_the_choices_is_refused() {
    let mut tester = started().await;

    // What no page sends: values it does not offer, and a disabled one.
    tester
        .fire_with(
            "order",
            "submit",
            &[
                ("size", "XL"),
                ("toppings", "Cheese"),
                ("toppings", "Tuna"),
                ("sauces", "salt"),
                ("sauces", "<b>"),
                ("save", ""),
            ],
        )
        .await;

    tester.assert_feedback(
        "messages",
        &[
            "size must be one of the choices.",
            "toppings must be one of the choices.",
            "sauces must be one of the choices.",
        ],
    );
}

#[tokio::test]
async fn a_value_sent_many_times_is_chosen_once() {
    let mut tester = started().await;

    let mut values = vec![("size", "M"), ("sauces", "salt"), ("save", "")];
    values.extend([("toppings", "Olives"), ("toppings", "Ham"), ("toppings", "Cheese")].repeat(100));
    tester.fire_with("order", "submit", &values).await;

    tester.assert_text("summary", "\"M\" Paper [\"Cheese\", \"Ham\", \"Olives\"] {Salt} 1");
}

#[tokio::test]
async fn an_ajax_behavior_takes_every_value_the_event_brings() {
    let mut tester = started().await;

    tester
        .fire_with(
            "order:toppings",
            "change",
            &[("toppings", "Olives"), ("toppings", "Cheese")],
        )
        .await;
    tester
        .assert_updated("summary")
        .assert_text("summary", "\"\" Paper [\"Cheese\", \"Ham\", \"Olives\"] {Salt} 0");

    tester.fire_with("order:toppings", "change", &[]).await;
    tester.assert_text("summary", "\"\" Paper [\"Ham\"] {Salt} 0");
}
