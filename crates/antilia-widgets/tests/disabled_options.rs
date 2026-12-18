//! The choices of a drop-down disabled on their own, from the state (#335): `disabled` on the `<option>` and
//! `aria-disabled` on the list's; refused when posted anyway; and kept, without an x on their chip, when the state held
//! them before.

use antilia_widgets::{Dropdown, MultiDropdown, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Button, Component, FeedbackPanel, Form, Label, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/disabled_options.html")]
struct PizzaView;

#[derive(Default, Serialize, Deserialize)]
struct Pizza {
    sauce: String,
    toppings: Vec<String>,
    /// The choices sold out, of both fields.
    sold_out: Vec<String>,
}

impl Pizza {
    fn is_sold_out(&self, choice: &String) -> bool {
        self.sold_out.contains(choice)
    }
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

struct PizzaPage;

/// What the page starts with, the toppings and the choices sold out separated by `,`.
#[derive(Serialize, Deserialize)]
struct Start {
    sauce: String,
    toppings: String,
    sold_out: String,
}

impl Page for PizzaPage {
    type Params = Start;
    type State = Pizza;

    async fn init(start: Start, _cx: &PageContext<'_>) -> Result<Pizza> {
        let split = |all: &str| {
            all.split(',')
                .filter(|one| !one.is_empty())
                .map(str::to_owned)
                .collect()
        };
        Ok(Pizza {
            toppings: split(&start.toppings),
            sold_out: split(&start.sold_out),
            sauce: start.sauce,
        })
    }

    fn build(_pizza: &Pizza) -> Box<dyn Component<Pizza>> {
        Box::new(PizzaView {
            messages: FeedbackPanel::new(),
            summary: Label::new(|pizza: &Pizza| format!("{:?} {:?}", pizza.sauce, pizza.toppings)),
            form: Form::new(pizza_view::Form {
                sauce: Dropdown::new(lens!(Pizza => sauce), |_: &Pizza| {
                    strings(&["Tomato", "Pesto", "Cream"])
                })
                .disabled_when(Pizza::is_sold_out)
                .required(),
                toppings: MultiDropdown::new(lens!(Pizza => toppings), |_: &Pizza| {
                    strings(&["Ham", "Olives", "Onion"])
                })
                .disabled_when(Pizza::is_sold_out)
                .required(),
                order: Button::new(|_: &mut Pizza, cx| cx.success("Ordered.")),
            }),
        })
    }
}

async fn pizza(sauce: &str, toppings: &str, sold_out: &str) -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PizzaPage>("/pizza")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester
        .start::<PizzaPage>(Start {
            sauce: sauce.to_owned(),
            toppings: toppings.to_owned(),
            sold_out: sold_out.to_owned(),
        })
        .await;
    tester
}

#[tokio::test]
async fn a_disabled_choice_is_so_in_the_select_and_in_the_list() {
    let tester = pizza("Pesto", "Ham,Olives", "Cream,Ham").await;

    tester
        .assert_contains(
            r#"<option value="Pesto" selected>Pesto</option><option value="Cream" disabled>Cream</option>"#,
        )
        .assert_contains(r#"data-index="2" aria-selected="false" aria-disabled="true">"#)
        .assert_contains(r#"<option value="Ham" selected disabled>Ham</option>"#)
        .assert_contains(r#"data-index="0" aria-selected="true" aria-disabled="true">"#)
        // The chip of the disabled one has no x, that of the other has.
        .assert_contains(r#"data-index="0"><span class="antilia-chip-text">Ham</span></span><span"#)
        .assert_contains(
            r#"data-index="1"><span class="antilia-chip-text">Olives</span><span class="antilia-chip-remove""#,
        );
    assert_eq!(tester.html().matches(r#"aria-disabled="true""#).count(), 2);
}

#[tokio::test]
async fn with_nothing_chosen_the_button_shows_the_first_choice_that_is_not_disabled() {
    let tester = pizza("", "Ham", "Tomato").await;
    tester
        .assert_contains(r#"<span class="antilia-dropdown-value">Pesto</span>"#)
        .assert_value("form:sauce", "Pesto");

    let tester = pizza("", "Ham", "Tomato,Pesto,Cream").await;
    tester.assert_not_contains(r#"<span class="antilia-dropdown-value">Pesto</span>"#);
}

#[tokio::test]
async fn a_disabled_choice_posted_anyway_is_refused() {
    let mut tester = pizza("Pesto", "Ham", "Cream,Olives").await;

    tester
        .fire_with(
            "form",
            "submit",
            &[
                ("sauce", "Cream"),
                ("toppings", "Ham"),
                ("toppings", "Olives"),
                ("order", ""),
            ],
        )
        .await;

    tester
        .assert_feedback(
            "messages",
            &[
                "sauce must be one of the choices.",
                "toppings must be one of the choices.",
            ],
        )
        .assert_text("summary", r#""Pesto" ["Ham"]"#)
        .assert_value("form:sauce", "Pesto")
        .assert_values("form:toppings", &["Ham"]);
}

#[tokio::test]
async fn a_choice_disabled_after_it_was_chosen_stays_chosen_until_another_is() {
    let mut tester = pizza("Cream", "Ham", "Cream,Ham").await;

    tester.form("form").submit_with("order").await;
    tester
        .assert_feedback("messages", &["Ordered."])
        .assert_text("summary", r#""Cream" ["Ham"]"#);

    tester
        .form("form")
        .select("sauce", "Tomato")
        .select("toppings", "Onion")
        .submit_with("order")
        .await;
    tester
        .assert_feedback("messages", &["Ordered."])
        .assert_text("summary", r#""Tomato" ["Ham", "Onion"]"#);
}
