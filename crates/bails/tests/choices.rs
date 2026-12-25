//! The groups of choices (#211): radio buttons and check boxes that share a field's name, as Wicket's `RadioChoice` and
//! `CheckBoxMultipleChoice`, read by a submit, with and without JavaScript, and by an Ajax behavior of the group, which
//! gets every box of the group that is checked.

use std::collections::BTreeSet;

use bails::form::{FeedbackPanel, LabelPosition};
use bails::{
    App, Button, CheckBoxMultipleChoice, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext,
    RadioChoice, Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const SUMMARY: Handle = Handle::new();

#[template("templates/choices.html")]
struct ChoicesView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Sauce {
    Pesto,
    Salt,
}

#[derive(Default, Serialize, Deserialize)]
struct Order {
    size: String,
    toppings: Vec<String>,
    sauces: BTreeSet<Sauce>,
    wrapping: Option<String>,
    saved: u32,
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

struct ChoicesPage;

impl Page for ChoicesPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            sauces: BTreeSet::from([Sauce::Salt]),
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(ChoicesView {
            messages: FeedbackPanel::new(),
            summary: Label::new(|order: &Order| {
                format!("{} {:?} {:?} {}", order.size, order.toppings, order.sauces, order.saved)
            })
            .handle(SUMMARY),
            order: Form::new(choices_view::Order {
                size: RadioChoice::new(lens!(Order => size), |_: &Order| strings(&["S", "M", "L"])).required(),
                toppings: CheckBoxMultipleChoice::new(lens!(Order => toppings), |_: &Order| {
                    strings(&["Cheese", "Olives", "Basil"])
                })
                .required()
                .label_position(LabelPosition::WrapBefore)
                .on_update("change", |_: &mut Order, cx| cx.add(&SUMMARY)),
                sauces: CheckBoxMultipleChoice::new(lens!(Order => sauces), |_: &Order| {
                    vec![Sauce::Pesto, Sauce::Salt]
                })
                .renderer((
                    |sauce: &Sauce| format!("{sauce:?}").to_lowercase(),
                    |sauce: &Sauce| match sauce {
                        Sauce::Pesto => "Pesto".to_owned(),
                        Sauce::Salt => "Salt & pepper".to_owned(),
                    },
                ))
                .label_position(LabelPosition::WrapAfter),
                wrapping: RadioChoice::new(lens!(Order => wrapping), |_: &Order| {
                    vec![None, Some("Paper".to_owned())]
                })
                .renderer((
                    |wrapping: &Option<String>| wrapping.clone().unwrap_or_default(),
                    |wrapping: &Option<String>| wrapping.clone().unwrap_or_else(|| "No wrapping".to_owned()),
                ))
                .label_position(LabelPosition::Before)
                .enabled_when(|_: &Order| false),
                save: Button::new(|order: &mut Order, _| order.saved += 1),
            }),
        })
    }
}

async fn started() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<ChoicesPage>("/order")
            .build(),
    );
    tester.start::<ChoicesPage>(()).await;
    tester
}

/// The `id` of the element of the component at `path`.
fn id(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .and_then(|element| element.attribute("id").map(str::to_owned))
        .expect("the element has an id")
}

#[tokio::test]
async fn a_group_writes_a_box_and_a_label_for_each_choice() {
    let tester = started().await;
    let size = id(&tester, "order:size");

    tester
        .assert_attribute("order:size", "role", "radiogroup")
        .assert_attribute("order:size", "aria-required", "true")
        .assert_attribute("order:toppings", "role", "group")
        .assert_no_attribute("order:toppings", "aria-required")
        .assert_contains(&format!(
            "<fieldset><legend>Size</legend><div bails:id=\"size\" role=\"radiogroup\" aria-required=\"true\" \
             id=\"{size}\" bails:path=\"order:size\"><span class=\"bails-choice\"><input type=\"radio\" \
             id=\"{size}.0\" name=\"size\" value=\"S\"><label for=\"{size}.0\">S</label></span>"
        ))
        .assert_contains(&format!(
            "<input type=\"radio\" id=\"{size}.2\" name=\"size\" value=\"L\"><label for=\"{size}.2\">L</label>"
        ));

    // A renderer's values and labels, the label escaped and wrapping its box; the boxes of the collection checked.
    let sauces = id(&tester, "order:sauces");
    tester
        .assert_contains(&format!(
            "<label class=\"bails-choice\"><input type=\"checkbox\" id=\"{sauces}.0\" name=\"sauces\" \
             value=\"pesto\"> Pesto</label>"
        ))
        .assert_contains(&format!(
            "<label class=\"bails-choice\"><input type=\"checkbox\" id=\"{sauces}.1\" name=\"sauces\" \
             value=\"salt\" checked> Salt &amp; pepper</label>"
        ));
    let toppings = id(&tester, "order:toppings");
    tester.assert_contains(&format!(
        "<label class=\"bails-choice\">Cheese <input type=\"checkbox\" id=\"{toppings}.0\" name=\"toppings\" \
         value=\"Cheese\"></label>"
    ));

    // A disabled group disables each of its boxes; the empty choice is a box too; a label before its box.
    let wrapping = id(&tester, "order:wrapping");
    tester.assert_contains(&format!(
        "<span class=\"bails-choice\"><label for=\"{wrapping}.0\">No wrapping</label><input type=\"radio\" \
         id=\"{wrapping}.0\" name=\"wrapping\" value=\"\" checked disabled></span>"
    ));
}

#[tokio::test]
async fn a_submit_writes_the_chosen_ones_in_the_order_of_the_choices() {
    let mut tester = started().await;

    tester
        .form("order")
        .select("size", "M")
        .select_many("toppings", &["Basil", "Cheese"])
        .select_many("sauces", &["pesto"])
        .submit_with("save")
        .await;

    tester.assert_text("summary", "M [\"Cheese\", \"Basil\"] {Pesto} 1");
    let size = id(&tester, "order:size");
    tester.assert_contains(&format!("id=\"{size}.1\" name=\"size\" value=\"M\" checked>"));
}

#[tokio::test]
async fn without_javascript_the_browser_posts_the_checked_boxes() {
    let mut tester = started().await;
    tester.set_javascript(false);

    tester
        .form("order")
        .select("size", "L")
        .select_many("toppings", &["Olives"])
        .select_many("sauces", &[])
        .submit_with("save")
        .await;

    tester.assert_text("summary", "L [\"Olives\"] {} 1");
}

#[tokio::test]
async fn a_group_with_nothing_chosen_is_refused_when_required_and_keeps_what_was_sent() {
    let mut tester = started().await;

    tester
        .form("order")
        .select_many("toppings", &["Olives"])
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["size is required."])
        .assert_attribute("order:size", "aria-invalid", "true")
        .assert_attribute("order:size", "class", "bails-invalid")
        .assert_no_attribute("order:toppings", "aria-invalid")
        .assert_text("summary", "[] {Salt} 0");
    let toppings = id(&tester, "order:toppings");
    tester.assert_contains(&format!(
        "id=\"{toppings}.1\" name=\"toppings\" value=\"Olives\" checked>"
    ));

    tester
        .form("order")
        .select("size", "S")
        .select_many("toppings", &[])
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["toppings is required."]);
}

#[tokio::test]
async fn a_value_that_is_none_of_the_choices_is_refused() {
    let mut tester = started().await;

    // What no page sends: a size it does not offer, and a topping besides one it offers.
    tester
        .fire_with(
            "order",
            "submit",
            &[
                ("size", "XL"),
                ("toppings", "Cheese"),
                ("toppings", "Ham"),
                ("save", ""),
            ],
        )
        .await;

    tester.assert_feedback(
        "messages",
        &[
            "size must be one of the choices.",
            "toppings must be one of the choices.",
        ],
    );
}

#[tokio::test]
async fn an_ajax_behavior_of_a_group_takes_every_box_the_event_brings() {
    let mut tester = started().await;

    // The client sends every box of the group that is checked (#211), not only the one clicked.
    tester
        .fire_with(
            "order:toppings",
            "change",
            &[("toppings", "Olives"), ("toppings", "Basil")],
        )
        .await;
    tester
        .assert_updated("summary")
        .assert_text("summary", "[\"Olives\", \"Basil\"] {Salt} 0");

    // None checked: the required group refuses it, and keeps the state as it was.
    tester.fire_with("order:toppings", "change", &[]).await;
    tester.assert_text("summary", "[\"Olives\", \"Basil\"] {Salt} 0");
}
