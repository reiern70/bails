//! The drop-downs the server draws (#229): around the `<select>` the form sends, a button that shows what is chosen
//! and a listbox of the options, with their roles and ids; a filter from eight choices; chips for the choices of a
//! drop-down of several, three of them and one for the rest; the labels escaped everywhere they are written; a
//! disabled drop-down whose select and button are disabled; a change by Ajax, and a value that is not among the
//! choices refused; the parts in the looks of Bootstrap and daisyUI; the form sent without the client; and the markup
//! of each state the server writes is that of the contract of `@antilia/rendered` (#400).

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::{Dropdown, Look, LookExt, MultiDropdown, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const CHANGES: Handle = Handle::new();
const FORM_SIZE: Handle = Handle::new();
const FORM_TOPPINGS: Handle = Handle::new();
const SIZE_SHOWN: Handle = Handle::new();

#[template("templates/dropdowns.html")]
struct OrderView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    size: String,
    sauce: String,
    toppings: Vec<String>,
    bootstrap: String,
    daisy: Vec<String>,
    locked: bool,
    changes: u32,
}

/// No size, then seven: eight choices, from which on the list has a filter.
fn sizes(_: &Order) -> Vec<String> {
    ["", "XS", "S", "M", "L", "XL", "XXL", "XXXL"]
        .map(str::to_owned)
        .to_vec()
}

/// Three sauces, whose names need escaping.
fn sauces(_: &Order) -> Vec<String> {
    ["Tomato & <basil>", "Pesto", r#"Cream "fresca""#]
        .map(str::to_owned)
        .to_vec()
}

/// Six toppings.
fn toppings(_: &Order) -> Vec<String> {
    ["Ham", "Olives", "Pineapple", "Onion", "Basil", r#"Chili "hot""#]
        .map(str::to_owned)
        .to_vec()
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            sauce: "Pesto".into(),
            toppings: ["Ham", "Olives", "Pineapple", "Onion", r#"Chili "hot""#]
                .map(str::to_owned)
                .to_vec(),
            bootstrap: "Pesto".into(),
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            size_shown: Label::new(|order: &Order| order.size.clone()).handle(SIZE_SHOWN),
            changes: Label::new(|order: &Order| order.changes.to_string()).handle(CHANGES),
            messages: FeedbackPanel::new(),
            lock: Link::new(|order: &mut Order, cx| {
                order.locked = true;
                cx.add(&FORM_SIZE);
                cx.add(&FORM_TOPPINGS);
            }),
            form: Form::new(order_view::Form {
                size: Dropdown::new(lens!(Order => size), sizes)
                    .required()
                    .on_update("change", |order: &mut Order, cx| {
                        order.changes += 1;
                        cx.add(&SIZE_SHOWN);
                        cx.add(&CHANGES);
                    })
                    .enabled_when(|order: &Order| !order.locked)
                    .handle(FORM_SIZE),
                sauce: Dropdown::new(lens!(Order => sauce), sauces),
                toppings: MultiDropdown::new(lens!(Order => toppings), toppings)
                    .enabled_when(|order: &Order| !order.locked)
                    .handle(FORM_TOPPINGS),
                bootstrap: Dropdown::new(lens!(Order => bootstrap), sauces).look(|_: &Order| Look::BOOTSTRAP),
                daisy: MultiDropdown::new(lens!(Order => daisy), toppings).look(|_: &Order| Look::DAISYUI),
                order: Button::new(|_: &mut Order, cx| cx.success("Ordered.")),
            }),
        })
    }
}

#[template("templates/dropdown_contract.html")]
struct ContractView;

/// The choices of the drop-downs of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Pizza {
    sauce: String,
    size: String,
    toppings: Vec<String>,
    drink: String,
    locked: String,
}

fn pizza_sizes(_: &Pizza) -> Vec<String> {
    ["", "XS", "S", "M", "L", "XL", "XXL", "XXXL"]
        .map(str::to_owned)
        .to_vec()
}

fn pizza_sauces(_: &Pizza) -> Vec<String> {
    ["Tomato & <basil>", "Pesto", r#"Cream "fresca""#]
        .map(str::to_owned)
        .to_vec()
}

fn pizza_toppings(_: &Pizza) -> Vec<String> {
    ["Ham", "Olives", "Pineapple", "Onion", "Basil", r#"Chili "hot""#]
        .map(str::to_owned)
        .to_vec()
}

fn drinks(_: &Pizza) -> Vec<String> {
    ["Water", "Lemonade", "Cola", "Red wine", "White wine"]
        .map(str::to_owned)
        .to_vec()
}

/// Water alone, then the soft drinks and the wines in their groups.
fn drink_group(drink: &str) -> Option<String> {
    match drink {
        "Water" => None,
        "Lemonade" | "Cola" => Some("Soft".into()),
        _ => Some("Wine".into()),
    }
}

/// A page whose drop-downs have the values of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Pizza;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Pizza> {
        Ok(Pizza {
            sauce: "Pesto".into(),
            toppings: ["Ham", "Olives", "Pineapple", "Onion", r#"Chili "hot""#]
                .map(str::to_owned)
                .to_vec(),
            drink: "Cola".into(),
            locked: "Pesto".into(),
            ..Pizza::default()
        })
    }

    fn build(_pizza: &Pizza) -> Box<dyn Component<Pizza>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                sauce: Dropdown::new(lens!(Pizza => sauce), pizza_sauces),
                size: Dropdown::new(lens!(Pizza => size), pizza_sizes).required(),
                toppings: MultiDropdown::new(lens!(Pizza => toppings), pizza_toppings),
                extras: MultiDropdown::new(lens!(Pizza => toppings), pizza_toppings)
                    .disabled_when(|_: &Pizza, topping: &String| topping == "Olives" || topping == r#"Chili "hot""#),
                drink: Dropdown::new(lens!(Pizza => drink), drinks).groups(|drink: &String| drink_group(drink)),
                locked: Dropdown::new(lens!(Pizza => locked), pizza_sauces).enabled_when(|_: &Pizza| false),
            }),
        })
    }
}

#[template("templates/dropdown_contract_none.html")]
struct ContractNoneView;

/// A page whose drop-down has a text for no choice, as the contract's fixture.
struct ContractNonePage;

impl Page for ContractNonePage {
    type Params = ();
    type State = Pizza;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Pizza> {
        Ok(Pizza::default())
    }

    fn build(_pizza: &Pizza) -> Box<dyn Component<Pizza>> {
        Box::new(ContractNoneView {
            form: Form::new(contract_none_view::Form {
                size: Dropdown::new(lens!(Pizza => size), pizza_sizes)
                    .renderer((
                        |size: &String| size.clone(),
                        |size: &String| {
                            if size.is_empty() {
                                "Choose One".to_owned()
                            } else {
                                size.clone()
                            }
                        },
                    ))
                    .required(),
            }),
        })
    }
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<OrderPage>("/order")
        .mount::<ContractPage>("/contract")
        .mount::<ContractNonePage>("/contract-none")
        .mount::<TripPage>("/trip")
        .mount::<StayPage>("/stay")
        .mount::<AnyStayPage>("/any-stay")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn order() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<OrderPage>(()).await;
    tester
}

/// The outer HTML of the drop-down at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the drop-down is there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

// The markup.

#[tokio::test]
async fn a_drop_down_writes_its_select_then_a_button_and_a_listbox_with_the_labels_escaped() {
    let tester = order().await;

    assert_eq!(
        written(&tester, "form:sauce"),
        concat!(
            r#"<div class="antilia-dropdown" id="bails-form:sauce" data-antilia-dropdown="" "#,
            r#"data-active-class="antilia-dropdown-active">"#,
            // the form's control, which the client hides
            r#"<select bails:id="sauce" id="bails-form:sauce-control" name="sauce" class="antilia-dropdown-native">"#,
            r#"<option value="Tomato &amp; &lt;basil&gt;">Tomato &amp; &lt;basil&gt;</option>"#,
            r#"<option value="Pesto" selected="">Pesto</option>"#,
            r#"<option value="Cream &quot;fresca&quot;">Cream "fresca"</option></select>"#,
            // the button that shows the choice and opens the list
            r#"<button type="button" class="antilia-dropdown-toggle" id="bails-form:sauce-control-toggle" "#,
            r#"aria-haspopup="listbox" aria-expanded="false" aria-controls="bails-form:sauce-control-list" "#,
            r#"title="Pesto"><span class="antilia-dropdown-value">Pesto</span>"#,
            r#"<span class="antilia-dropdown-arrow"></span></button>"#,
            // the list, hidden until the client opens it
            r#"<div class="antilia-dropdown-menu" hidden="" popover="manual"><div class="antilia-scrollbar">"#,
            r#"<ul class="antilia-dropdown-list" id="bails-form:sauce-control-list" tabindex="-1" role="listbox">"#,
            r#"<li class="antilia-dropdown-option" id="bails-form:sauce-control-option-0" role="option" "#,
            r#"data-index="0" aria-selected="false"><span class="antilia-dropdown-text">"#,
            r#"Tomato &amp; &lt;basil&gt;</span></li>"#,
            r#"<li class="antilia-dropdown-option" id="bails-form:sauce-control-option-1" role="option" "#,
            r#"data-index="1" aria-selected="true"><span class="antilia-dropdown-text">Pesto</span></li>"#,
            r#"<li class="antilia-dropdown-option" id="bails-form:sauce-control-option-2" role="option" "#,
            r#"data-index="2" aria-selected="false"><span class="antilia-dropdown-text">Cream "fresca"</span></li>"#,
            r#"</ul></div><div class="antilia-dropdown-empty" hidden="">No matches</div></div>"#,
            // the parts the client draws the button with
            r#"<template><span class="antilia-dropdown-value"></span>"#,
            r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Choose…</span></template></div>"#,
        )
    );
    tester.assert_not_contains("<basil>");
}

#[tokio::test]
async fn the_button_is_described_by_what_describes_the_select() {
    let tester = order().await;
    for (path, ids) in [
        ("form:bootstrap", "sauce-hint sauce-error"),
        ("form:daisy", "daisy-hint"),
    ] {
        let html = written(&tester, path);
        let button = &html[html.find("<button").expect("the button")..];
        let button = &button[..button.find('>').expect("the button's tag ends")];
        assert!(button.contains(&format!(r#" aria-describedby="{ids}""#)), "{button}");
    }
    assert!(!written(&tester, "form:sauce").contains("aria-describedby"));
}

#[tokio::test]
async fn nothing_chosen_shows_the_placeholder_and_the_none_option_and_eight_choices_bring_a_filter() {
    let tester = order().await;

    let size = written(&tester, "form:size");
    assert!(
        size.contains(concat!(
            r#"aria-controls="bails-form:size-control-list" aria-required="true">"#,
            r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Choose…</span>"#
        )),
        "{size}"
    );
    assert!(
        size.contains(concat!(
            r#"<li class="antilia-dropdown-option antilia-dropdown-option-none" "#,
            r#"id="bails-form:size-control-option-0" role="option" data-index="0" aria-selected="true">"#
        )),
        "{size}"
    );
    assert!(
        size.contains(concat!(
            r#"<div class="antilia-dropdown-menu" hidden="" popover="manual">"#,
            r#"<input class="antilia-dropdown-filter" type="search" autocomplete="off" role="combobox" "#,
            r#"aria-autocomplete="list" aria-expanded="true" aria-controls="bails-form:size-control-list" "#,
            r#"placeholder="Filter…">"#
        )),
        "the filter has no name, so the form never sends it: {size}"
    );
    assert!(!size.contains("title="), "nothing chosen, no title: {size}");
    assert!(
        !written(&tester, "form:sauce").contains("antilia-dropdown-filter"),
        "three choices need no filter"
    );
}

#[tokio::test]
async fn a_drop_down_of_several_shows_three_chips_then_one_of_the_rest() {
    let tester = order().await;

    let toppings =
        written(&tester, "form:toppings").replace(&format!(r#" bails:handle="{}""#, FORM_TOPPINGS.name()), "");
    assert!(
        toppings.starts_with(concat!(
            r#"<div class="antilia-dropdown antilia-dropdown-multiple" id="bails-form:toppings" "#,
            r#"data-antilia-dropdown="" data-active-class="antilia-dropdown-active" data-more="+{0} more" "#,
            r#"data-remove="Remove {0}"><select bails:id="toppings" multiple="" "#
        )),
        "{toppings}"
    );
    assert!(
        toppings.contains(concat!(
            r#"title="Ham, Olives, Pineapple, Onion, Chili &quot;hot&quot;"><span class="antilia-dropdown-value">"#,
            r#"<span class="antilia-chip" data-index="0"><span class="antilia-chip-text">Ham</span>"#,
            r#"<span class="antilia-chip-remove" role="button" aria-label="Remove Ham" title="Remove Ham"></span>"#,
            r#"</span><span class="antilia-chip" data-index="1">"#
        )),
        "{toppings}"
    );
    assert!(
        toppings.contains(concat!(
            r#"title="Remove Pineapple"></span></span><span class="antilia-chip antilia-chip-more">"#,
            r#"<span class="antilia-chip-text">+2 more</span></span></span>"#,
        )),
        "{toppings}"
    );
    assert!(
        toppings.contains(r#"tabindex="-1" role="listbox" aria-multiselectable="true">"#),
        "{toppings}"
    );
    assert!(
        toppings.contains(concat!(
            r#"data-index="4" aria-selected="false"><span class="antilia-dropdown-check"></span>"#,
            r#"<span class="antilia-dropdown-text">Basil</span>"#
        )),
        "{toppings}"
    );
    assert!(
        toppings.contains(concat!(
            r#"<template><span class="antilia-dropdown-value"></span>"#,
            r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Choose…</span>"#,
            r#"<span class="antilia-chip" data-index=""><span class="antilia-chip-text"></span>"#,
            r#"<span class="antilia-chip-remove" role="button"></span></span>"#,
            r#"<span class="antilia-chip antilia-chip-more"><span class="antilia-chip-text"></span></span>"#,
            r#"</template>"#,
        )),
        "{toppings}"
    );
}

#[tokio::test]
async fn a_chip_whose_label_needs_escaping_is_escaped_in_its_x() {
    let mut tester = order().await;

    tester
        .form("form")
        .select("size", "M")
        .select_many("toppings", &[r#"Chili "hot""#])
        .submit_with("order")
        .await;

    let toppings = written(&tester, "form:toppings");
    assert!(
        toppings.contains(concat!(
            r#"<span class="antilia-chip-text">Chili "hot"</span><span class="antilia-chip-remove" "#,
            r#"role="button" aria-label="Remove Chili &quot;hot&quot;" title="Remove Chili &quot;hot&quot;">"#
        )),
        "{toppings}"
    );
    assert!(
        !toppings.contains(r#"<span class="antilia-chip-text">+"#),
        "one chip has room: {toppings}"
    );
}

#[tokio::test]
async fn in_bootstraps_and_daisyuis_look_the_parts_take_their_classes() {
    let tester = order().await;

    let bootstrap = written(&tester, "form:bootstrap");
    for part in [
        r#"<button type="button" class="antilia-dropdown-toggle form-select""#,
        r#"<div class="antilia-dropdown-menu dropdown-menu" hidden="""#,
        r#"<li class="antilia-dropdown-option dropdown-item""#,
        r#"<div class="antilia-dropdown-empty dropdown-item-text" hidden="""#,
        r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder text-body-secondary">"#,
    ] {
        assert!(bootstrap.contains(part), "{part} in {bootstrap}");
    }
    let daisy = written(&tester, "form:daisy");
    for part in [
        r#"<button type="button" class="antilia-dropdown-toggle select""#,
        r#"<div class="antilia-dropdown-menu bg-base-100 rounded-box" hidden="""#,
        r#"<span class="antilia-chip badge badge-soft badge-primary" data-index="">"#,
        r#"<span class="antilia-chip badge badge-soft badge-primary antilia-chip-more">"#,
    ] {
        assert!(daisy.contains(part), "{part} in {daisy}");
    }
}

#[tokio::test]
async fn the_page_loads_the_module_and_the_style_sheets_but_no_widget_script() {
    let tester = order().await;

    let head = tester.head();
    let urls: Vec<&str> = head.iter().map(|item| item.url.as_str()).collect();
    assert!(
        urls.iter().any(|url| url.contains("/widgets/modules/dropdown-")),
        "{urls:?}"
    );
    assert!(
        urls.iter()
            .any(|url| url.contains("/widgets/dropdown-") && url.ends_with(".css")),
        "{urls:?}"
    );
    assert!(
        urls.iter().any(|url| url.contains("/widgets/server/dropdown-")),
        "{urls:?}"
    );
    assert!(
        !urls
            .iter()
            .any(|url| url.contains("/widgets/dropdown-") && url.ends_with(".js")),
        "the browser draws no drop-down: {urls:?}"
    );
    tester.assert_not_contains("data-antilia-options");
}

// What the server takes.

#[tokio::test]
async fn a_change_by_ajax_chooses_and_a_value_among_no_choices_is_refused() {
    let mut tester = order().await;

    tester.fire_with("form:size", "change", &[("size", "XL")]).await;
    tester
        .assert_updated("size-shown")
        .assert_text("size-shown", "XL")
        .assert_text("changes", "1");

    // A value the select never had, as a forged request or an edited page sends it: the state keeps its choice.
    tester.fire_with("form:size", "change", &[("size", "XXXXL")]).await;
    tester.assert_text("changes", "1");
    tester.fire_with("form:size", "change", &[("size", "S")]).await;
    tester.assert_text("size-shown", "S").assert_text("changes", "2");
}

#[tokio::test]
async fn a_drop_down_of_several_takes_a_value_sent_many_times_once() {
    let mut tester = order().await;

    let mut values = vec![("size", "S"), ("sauce", "Pesto"), ("order", "")];
    values.extend([("toppings", "Olives"), ("toppings", "Basil")].repeat(100));
    tester.fire_with("form", "submit", &values).await;
    tester
        .assert_feedback("messages", &["Ordered."])
        .assert_values("form:toppings", &["Olives", "Basil"]);

    // One among no choices is refused, whatever comes with it.
    values.push(("toppings", "Gravel"));
    tester.fire_with("form", "submit", &values).await;
    tester.assert_feedback("messages", &["toppings must be one of the choices."]);
}

#[tokio::test]
async fn a_disabled_drop_down_disables_its_select_and_its_button_and_takes_no_event() {
    let mut tester = order().await;

    tester.click("lock").await;
    tester.assert_updated("form:size");
    let size = written(&tester, "form:size");
    assert!(
        size.contains(r#"name="size" disabled="" aria-required="true" class="antilia-dropdown-native">"#),
        "{size}"
    );
    assert!(
        size.contains(r#"aria-controls="bails-form:size-control-list" aria-required="true" disabled="">"#),
        "{size}"
    );
    assert!(!size.contains("data-bails-on-change"), "it takes no change: {size}");

    // The form leaves it out, as the browser does a disabled field.
    tester.form("form").select("sauce", "Pesto").submit_with("order").await;
    tester.assert_text("size-shown", "").assert_text("changes", "0");
}

#[tokio::test]
async fn the_chips_of_a_disabled_drop_down_have_no_x() {
    let mut tester = order().await;
    let toppings = written(&tester, "form:toppings");
    assert_eq!(toppings.matches("antilia-chip-text").count(), 6, "{toppings}");
    assert_eq!(toppings.matches("antilia-chip-remove").count(), 4, "{toppings}");

    tester.click("lock").await;
    tester.assert_updated("form:toppings");
    let toppings = written(&tester, "form:toppings");
    assert_eq!(toppings.matches("antilia-chip-text").count(), 6, "{toppings}");
    assert!(!toppings.contains("antilia-chip-remove"), "{toppings}");
}

#[tokio::test]
async fn the_form_works_without_the_client() {
    let mut tester = order().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .select("size", "S")
        .select("sauce", r#"Cream "fresca""#)
        .select_many("toppings", &["Basil"])
        .submit_with("order")
        .await;

    tester
        .assert_feedback("messages", &["Ordered."])
        .assert_text("size-shown", "S")
        .assert_value("form:sauce", r#"Cream "fresca""#)
        .assert_values("form:toppings", &["Basil"]);
}

/// The states the server writes, each with a fixture of the contract and the drop-down of the page that is it; the
/// others, `open`, `filtered` and `no-match`, are the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str); 8] = [
    ("closed", "closed.html", "#sauce"),
    ("closed", "closed-groups.html", "#drink"),
    ("placeholder", "placeholder.html", "#size"),
    ("placeholder", NONE_TEXT, "#size"),
    ("several", "several.html", "#toppings"),
    ("several", "several-disabled-option.html", "#extras"),
    ("disabled", "disabled.html", "#locked"),
    ("no-script", "no-script.html", "#sauce"),
];

/// The states the module leaves the drop-downs in.
const SHOWN: [&str; 3] = ["open", "filtered", "no-match"];
/// The fixture of [`ContractNonePage`]; the others are of [`ContractPage`].
const NONE_TEXT: &str = "placeholder-none-text.html";

async fn contract_page<P: Page<Params = ()>>() -> String {
    let mut tester = Tester::new(app());
    tester.start::<P>(()).await;
    tester.html().to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("dropdown");
    let html = contract_page::<ContractPage>().await;

    let none_text = contract_page::<ContractNonePage>().await;

    for (state, fixture, element) in WRITTEN {
        let page = if fixture == NONE_TEXT { &none_text } else { &html };
        assert_eq!(
            markup_contract::check(&contract, state, fixture, page, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {page}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, _)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                SHOWN.contains(&state.as_str()) || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn a_drop_down_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("dropdown");
    let html = contract_page::<ContractPage>().await;
    let check = |page: &str| markup_contract::check(&contract, "closed", "closed.html", page, "#sauce");

    assert_eq!(
        check(&html.replacen(
            r#"data-active-class="antilia-dropdown-active""#,
            r#"data-antilia-options="{}""#,
            1
        ))[..2],
        [
            "root has no data-active-class",
            "root has data-antilia-options, which the contract does not name",
        ]
    );
    assert!(
        check(&html.replacen(r#"<option value="Pesto" selected>"#, r#"<option value="Pesto">"#, 1))
            .iter()
            .any(|problem| problem.contains(r#""selected": """#)),
        "a choice the fixture has not"
    );
    assert!(
        check(&html.replacen("Pesto</span>", "Pesto!</span>", 1))
            .iter()
            .any(|problem| problem.contains("Pesto!")),
        "a text the fixture has not"
    );
}

#[template("templates/dropdown_none.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    country: String,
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
            form: Form::new(trip_view::Form {
                country: Dropdown::new(lens!(Trip => country), |_: &Trip| {
                    ["", "Norway", "Spain"].map(str::to_owned).to_vec()
                })
                .renderer((
                    |country: &String| country.clone(),
                    |country: &String| {
                        if country.is_empty() {
                            "Choose <one>".to_owned()
                        } else {
                            country.clone()
                        }
                    },
                )),
            }),
        })
    }
}

#[tokio::test]
async fn the_label_of_the_choice_of_none_is_the_placeholder() {
    let mut tester = Tester::new(app());
    tester.start::<TripPage>(()).await;
    let country = written(&tester, "form:country");
    assert_eq!(
        country
            .matches(r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Choose &lt;one&gt;</span>"#)
            .count(),
        2,
        "in the button and among the parts the module copies: {country}"
    );
    assert!(!country.contains("title="), "nothing chosen, no title: {country}");
    assert!(
        country.contains(r#"<span class="antilia-dropdown-text">Choose &lt;one&gt;</span>"#),
        "{country}"
    );
}

/// A page whose required drop-down has no choice of none.
struct StayPage;

impl Page for StayPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip::default())
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            form: Form::new(trip_view::Form {
                country: Dropdown::new(lens!(Trip => country), |_: &Trip| {
                    ["Norway", "Spain"].map(str::to_owned).to_vec()
                })
                .required(),
            }),
        })
    }
}

#[tokio::test]
async fn a_required_drop_down_without_a_choice_of_none_sends_none_until_one_is_chosen() {
    let mut tester = Tester::new(app());
    tester.start::<StayPage>(()).await;
    let empty = r#"<option value="" selected=""></option><option value="Norway">Norway</option>"#;
    let country = written(&tester, "form:country");
    assert!(country.contains(empty), "{country}");
    assert!(
        country.contains(r#"<span class="antilia-dropdown-value antilia-dropdown-placeholder">Choose…</span>"#),
        "{country}"
    );

    // As a browser sends it when nobody chose: it is refused, and still not chosen.
    tester.form("form").submit().await;
    let country = written(&tester, "form:country");
    assert!(country.contains(r#"aria-invalid="true""#), "{country}");
    assert!(country.contains(empty), "{country}");

    tester.form("form").select("country", "Spain").submit().await;
    let country = written(&tester, "form:country");
    assert!(country.contains(r#"<option value="Spain" selected="">"#), "{country}");
    assert!(
        !country.contains(r#"<option value="""#),
        "one chosen, no empty option: {country}"
    );
}

/// A page whose drop-down is not required and has no choice of none; its first choice is disabled.
struct AnyStayPage;

impl Page for AnyStayPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip::default())
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            form: Form::new(trip_view::Form {
                country: Dropdown::new(lens!(Trip => country), |_: &Trip| {
                    ["Norway", "Spain"].map(str::to_owned).to_vec()
                })
                .disabled_when(|_: &Trip, country: &String| country == "Norway"),
            }),
        })
    }
}

#[tokio::test]
async fn a_drop_down_not_required_shows_the_choice_the_browser_takes() {
    let mut tester = Tester::new(app());
    tester.start::<AnyStayPage>(()).await;
    let country = written(&tester, "form:country");
    assert!(
        country.contains(r#"<span class="antilia-dropdown-value">Spain</span>"#),
        "{country}"
    );
    tester.assert_value("form:country", "Spain");
}
