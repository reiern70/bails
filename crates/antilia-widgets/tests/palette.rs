//! The palettes the server draws (#403): around the `<select multiple>` the form sends, the list of the available
//! choices and that of the chosen ones, with their titles, their rows and ids, the buttons between them and a template;
//! the chosen ones first in their order while the order matters, numbered, and the buttons that move them; the labels
//! escaped everywhere they are written; a filter from eight choices and the first page of each list; a change by Ajax
//! in the order sent, each choice once however often sent, a value that is no choice and a disabled choice refused, a
//! disabled choice chosen before kept, and nothing chosen in a required palette refused; a disabled palette; the form
//! sent without the client; and the markup of each state the server writes is that of the contract of
//! `@antilia/rendered`.

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::{Palette, PaletteMatch, PaletteMatcher, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const CHANGES: Handle = Handle::new();
const COLORS_SHOWN: Handle = Handle::new();
const COLUMNS_SHOWN: Handle = Handle::new();
const FORM_COLUMNS: Handle = Handle::new();

/// The colours of the palettes, by their values and labels: black disabled.
const COLORS: [(&str, &str); 5] = [
    ("red", "Red"),
    ("green", "Green"),
    ("blue", "Blue <&>"),
    ("yellow", "Yellow"),
    ("black", "Black"),
];

/// Ten countries, from which on the available ones have a filter.
const COUNTRIES: [(&str, &str); 10] = [
    ("panama", "Panama"),
    ("peru", "Peru"),
    ("paraguay", "Paraguay"),
    ("portugal", "Portugal"),
    ("poland", "Poland"),
    ("south-africa", "South Africa"),
    ("south-georgia", "South Georgia"),
    ("spain", "Spain"),
    ("sweden", "Sweden"),
    ("switzerland", "Switzerland"),
];

/// The columns of a report, by their values and labels: its id disabled.
const COLUMNS: [(&str, &str); 5] = [
    ("id", "Id"),
    ("name", "Name"),
    ("email", "Email"),
    ("country", "Country"),
    ("phone", "Phone"),
];

fn values<S>(table: &'static [(&'static str, &'static str)]) -> impl Fn(&S) -> Vec<String> + Send + Sync {
    move |_: &S| table.iter().map(|(value, _)| (*value).to_owned()).collect()
}

/// The choices of `table` shown: their values and labels.
fn shown(
    table: &'static [(&'static str, &'static str)],
) -> (
    impl Fn(&String) -> String + Send + Sync,
    impl Fn(&String) -> String + Send + Sync,
) {
    (String::clone, move |choice: &String| label(table, choice))
}

fn label(table: &[(&str, &str)], choice: &str) -> String {
    table
        .iter()
        .find(|(value, _)| *value == choice)
        .map_or_else(String::new, |(_, label)| (*label).to_owned())
}

fn black(choice: &String) -> bool {
    choice == "black"
}

fn id(choice: &String) -> bool {
    choice == "id"
}

#[template("templates/palettes.html")]
struct ReportView;

#[derive(Default, Serialize, Deserialize)]
struct Report {
    colors: Vec<String>,
    columns: Vec<String>,
    locked: bool,
    changes: u32,
}

struct ReportPage;

impl Page for ReportPage {
    type Params = ();
    type State = Report;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Report> {
        Ok(Report {
            colors: vec!["black".into(), "green".into()],
            columns: vec!["country".into(), "name".into()],
            ..Report::default()
        })
    }

    fn build(_report: &Report) -> Box<dyn Component<Report>> {
        Box::new(ReportView {
            messages: FeedbackPanel::new(),
            colors_shown: Label::new(|report: &Report| report.colors.join(",")).handle(COLORS_SHOWN),
            columns_shown: Label::new(|report: &Report| report.columns.join(",")).handle(COLUMNS_SHOWN),
            changes: Label::new(|report: &Report| report.changes.to_string()).handle(CHANGES),
            lock: Link::new(|report: &mut Report, cx| {
                report.locked = true;
                cx.add(&FORM_COLUMNS);
            }),
            form: Form::new(report_view::Form {
                colors: Palette::new(lens!(Report => colors), values(&COLORS))
                    .renderer(shown(&COLORS))
                    .disabled_choices(black)
                    .on_update("change", |_: &mut Report, cx| cx.add(&COLORS_SHOWN)),
                columns: Palette::new(lens!(Report => columns), values(&COLUMNS))
                    .renderer(shown(&COLUMNS))
                    .disabled_choices(id)
                    .ordered()
                    .numbered()
                    .required()
                    .on_update("change", |report: &mut Report, cx| {
                        report.changes += 1;
                        cx.add(&COLUMNS_SHOWN);
                        cx.add(&CHANGES);
                    })
                    .enabled_when(|report: &Report| !report.locked)
                    .handle(FORM_COLUMNS),
                save: Button::new(|_: &mut Report, cx| cx.success("Saved.")),
            }),
        })
    }
}

#[template("templates/palette_contract.html")]
struct ContractView;

/// The palettes of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Palettes {
    any: Vec<String>,
    nothing: Vec<String>,
    ordered: Vec<String>,
    locked: Vec<String>,
    filtered: Vec<String>,
    paged: Vec<String>,
}

struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Palettes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Palettes> {
        Ok(Palettes {
            any: vec!["green".into()],
            ordered: vec!["yellow".into(), "red".into()],
            locked: vec!["green".into()],
            filtered: vec!["spain".into()],
            paged: vec!["spain".into()],
            ..Palettes::default()
        })
    }

    fn build(_palettes: &Palettes) -> Box<dyn Component<Palettes>> {
        Box::new(ContractView {
            any: Form::new(contract_view::Any {
                colors: Palette::new(lens!(Palettes => any), values(&COLORS))
                    .renderer(shown(&COLORS))
                    .disabled_choices(black),
            }),
            nothing: Form::new(contract_view::Nothing {
                colors: Palette::new(lens!(Palettes => nothing), values(&COLORS))
                    .renderer(shown(&COLORS))
                    .disabled_choices(black),
            }),
            ordered: Form::new(contract_view::Ordered {
                colors: Palette::new(lens!(Palettes => ordered), values(&COLORS))
                    .renderer(shown(&COLORS))
                    .disabled_choices(black)
                    .ordered()
                    .numbered()
                    .configure(|options| {
                        options.available_title = Some("Colours".into());
                        options.selected_title = Some("Your order".into());
                    }),
            }),
            locked: Form::new(contract_view::Locked {
                colors: Palette::new(lens!(Palettes => locked), values(&COLORS))
                    .renderer(shown(&COLORS))
                    .disabled_choices(black)
                    .enabled_when(|_: &Palettes| false),
            }),
            filtered: Form::new(contract_view::Filtered {
                countries: Palette::new(lens!(Palettes => filtered), values(&COUNTRIES))
                    .renderer(shown(&COUNTRIES))
                    .configure(|options| options.matches = PaletteMatch::Words),
            }),
            paged: Form::new(contract_view::Paged {
                countries: Palette::new(lens!(Palettes => paged), values(&COUNTRIES))
                    .renderer(shown(&COUNTRIES))
                    .configure(|options| options.page_size = Some(4)),
            }),
        })
    }
}

/// A matcher of the page's own: the initials of the label's words.
static INITIALS_JS: Asset = Asset::new(
    "tests/palette-initials.js",
    "text/javascript; charset=utf-8",
    b"window.antiliaPaletteMatchers ??= new Map();\n",
);

#[derive(Default, Serialize, Deserialize)]
struct Matched {
    countries: Vec<String>,
}

#[template("templates/palette_matcher.html")]
struct MatcherView;

/// A palette whose filter matches by the matcher `name` of the page's own.
fn matcher_view(name: &'static str) -> Box<dyn Component<Matched>> {
    Box::new(MatcherView {
        form: Form::new(matcher_view::Form {
            countries: Palette::new(lens!(Matched => countries), values(&COUNTRIES))
                .renderer(shown(&COUNTRIES))
                .configure(|options| options.matches = PaletteMatch::End)
                .matcher(PaletteMatcher::new(name, &INITIALS_JS)),
        }),
    })
}

struct MatcherPage;

impl Page for MatcherPage {
    type Params = ();
    type State = Matched;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Matched> {
        Ok(Matched::default())
    }

    fn build(_matched: &Matched) -> Box<dyn Component<Matched>> {
        matcher_view("initials")
    }
}

struct NamelessMatcherPage;

impl Page for NamelessMatcherPage {
    type Params = ();
    type State = Matched;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Matched> {
        Ok(Matched::default())
    }

    fn build(_matched: &Matched) -> Box<dyn Component<Matched>> {
        matcher_view("<initials>")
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
        .mount::<ReportPage>("/report")
        .mount::<ContractPage>("/contract")
        .mount::<MatcherPage>("/matcher")
        .mount::<NamelessMatcherPage>("/nameless-matcher")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn report() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ReportPage>(()).await;
    tester
}

/// The outer HTML of the palette at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the palette is there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

// The markup.

#[tokio::test]
async fn a_palette_writes_its_select_then_its_lists_its_buttons_and_a_template_with_the_labels_escaped() {
    let tester = report().await;

    assert_eq!(
        written(&tester, "form:colors"),
        concat!(
            r#"<div class="antilia-palette" id="bails-form:colors" data-antilia-palette="" data-match="anywhere" "#,
            r#"data-page-size="30" data-active-class="antilia-palette-active" "#,
            r#"data-bails-on-change="/report?e=form:colors.change">"#,
            // the form's control, which the client hides; the disabled one chosen before stays so
            r#"<select bails:id="colors" id="bails-form:colors-control" name="colors" multiple="" "#,
            r#"class="antilia-palette-native"><option value="red">Red</option>"#,
            r#"<option value="green" selected="">Green</option><option value="blue">Blue &lt;&amp;&gt;</option>"#,
            r#"<option value="yellow">Yellow</option><option value="black" selected="" disabled="">Black</option>"#,
            r#"</select>"#,
            // the available ones
            r#"<div class="antilia-palette-side antilia-palette-available"><div class="antilia-palette-title" "#,
            r#"id="bails-form:colors-control-available-title">Available</div><div class="antilia-scrollbar">"#,
            r#"<ul class="antilia-palette-list" id="bails-form:colors-control-available" tabindex="0" "#,
            r#"role="listbox" aria-multiselectable="true" "#,
            r#"aria-labelledby="bails-form:colors-control-available-title">"#,
            r#"<li class="antilia-palette-item" id="bails-form:colors-control-available-0" role="option" "#,
            r#"data-value="red" aria-selected="false"><span class="antilia-palette-text">Red</span></li>"#,
            r#"<li class="antilia-palette-item" id="bails-form:colors-control-available-1" role="option" "#,
            r#"data-value="blue" aria-selected="false"><span class="antilia-palette-text">Blue &lt;&amp;&gt;</span>"#,
            r#"</li><li class="antilia-palette-item" id="bails-form:colors-control-available-2" role="option" "#,
            r#"data-value="yellow" aria-selected="false"><span class="antilia-palette-text">Yellow</span></li>"#,
            r#"</ul><div class="antilia-palette-empty" hidden="">Nothing here</div></div></div>"#,
            // the buttons: nothing highlighted yet, so none that moves the highlighted ones
            r#"<div class="antilia-palette-buttons" role="group"><button type="button" "#,
            r#"class="antilia-palette-button antilia-palette-add" title="Add" aria-label="Add" disabled="">"#,
            r#"<span class="antilia-palette-arrow" aria-hidden="true">›</span></button><button type="button" "#,
            r#"class="antilia-palette-button antilia-palette-add-all" title="Add all" aria-label="Add all">"#,
            r#"<span class="antilia-palette-arrow" aria-hidden="true">»</span></button><button type="button" "#,
            r#"class="antilia-palette-button antilia-palette-remove" title="Remove" aria-label="Remove" "#,
            r#"disabled=""><span class="antilia-palette-arrow" aria-hidden="true">‹</span></button>"#,
            r#"<button type="button" class="antilia-palette-button antilia-palette-remove-all" "#,
            r#"title="Remove all" aria-label="Remove all"><span class="antilia-palette-arrow" aria-hidden="true">"#,
            r#"«</span></button></div>"#,
            // the chosen ones
            r#"<div class="antilia-palette-side antilia-palette-selected"><div class="antilia-palette-title" "#,
            r#"id="bails-form:colors-control-selected-title">Selected</div><div class="antilia-scrollbar">"#,
            r#"<ul class="antilia-palette-list" id="bails-form:colors-control-selected" tabindex="0" "#,
            r#"role="listbox" aria-multiselectable="true" "#,
            r#"aria-labelledby="bails-form:colors-control-selected-title">"#,
            r#"<li class="antilia-palette-item" id="bails-form:colors-control-selected-0" role="option" "#,
            r#"data-value="green" aria-selected="false"><span class="antilia-palette-text">Green</span></li>"#,
            r#"<li class="antilia-palette-item" id="bails-form:colors-control-selected-1" role="option" "#,
            r#"data-value="black" aria-selected="false" aria-disabled="true">"#,
            r#"<span class="antilia-palette-text">Black</span></li>"#,
            r#"</ul><div class="antilia-palette-empty" hidden="">Nothing here</div></div></div>"#,
            // the parts the client copies
            r#"<template><li class="antilia-palette-item" role="option" aria-selected="false">"#,
            r#"<span class="antilia-palette-text"></span></li><span class="antilia-palette-match"></span>"#,
            r#"<div class="antilia-palette-marker" aria-hidden="true"></div>"#,
            r#"<div class="antilia-palette-ghost" aria-hidden="true"></div></template></div>"#,
        )
    );
    tester.assert_not_contains("Blue <&>");
}

#[tokio::test]
async fn an_ordered_palette_writes_the_chosen_first_in_their_order_numbered_and_the_buttons_that_move_them() {
    let tester = report().await;

    let columns = written(&tester, "form:columns");
    assert!(
        columns.starts_with(r#"<div class="antilia-palette antilia-palette-ordered antilia-palette-numbered" "#),
        "{columns}"
    );
    assert!(
        columns.contains(concat!(
            r#"name="columns" multiple="" aria-required="true" class="antilia-palette-native">"#,
            r#"<option value="country" selected="">Country</option><option value="name" selected="">Name</option>"#,
            r#"<option value="id" disabled="">Id</option><option value="email">Email</option>"#,
        )),
        "the form sends the chosen ones in their order: {columns}"
    );
    assert!(
        columns.contains(concat!(
            r#"id="bails-form:columns-control-selected-1" role="option" data-value="name" aria-selected="false">"#,
            r#"<span class="antilia-palette-number" aria-hidden="true">2.</span>"#,
            r#"<span class="antilia-palette-text">Name</span></li>"#,
        )),
        "{columns}"
    );
    assert!(
        columns.contains(concat!(
            r#"<div class="antilia-palette-buttons antilia-palette-order" role="group"><button type="button" "#,
            r#"class="antilia-palette-button antilia-palette-up" title="Move up" aria-label="Move up" disabled="">"#,
            r#"<span class="antilia-palette-arrow" aria-hidden="true">↑</span></button>"#,
        )),
        "{columns}"
    );
    assert!(
        columns.contains(concat!(
            r#"<template><li class="antilia-palette-item" role="option" aria-selected="false">"#,
            r#"<span class="antilia-palette-number" aria-hidden="true"></span>"#,
        )),
        "{columns}"
    );
    assert!(
        !written(&tester, "form:colors").contains("antilia-palette-order"),
        "the order of an unordered one does not matter"
    );
}

#[tokio::test]
async fn the_page_loads_the_module_and_the_style_sheets_but_no_widget_script() {
    let tester = report().await;

    let head = tester.head();
    let urls: Vec<&str> = head.iter().map(|item| item.url.as_str()).collect();
    assert!(
        urls.iter().any(|url| url.contains("/widgets/modules/palette-")),
        "{urls:?}"
    );
    assert!(
        urls.iter()
            .any(|url| url.contains("/widgets/palette-") && url.ends_with(".css")),
        "{urls:?}"
    );
    assert!(
        urls.iter().any(|url| url.contains("/widgets/server/palette-")),
        "{urls:?}"
    );
    assert!(
        !urls
            .iter()
            .any(|url| url.contains("/widgets/palette-") && url.ends_with(".js")),
        "the browser draws no palette: {urls:?}"
    );
}

#[tokio::test]
async fn a_matcher_of_ones_own_names_the_filter_and_loads_its_module() {
    let mut tester = Tester::new(app());
    tester.start::<MatcherPage>(()).await;

    let countries = written(&tester, "form:countries");
    assert!(countries.contains(r#" data-match="initials" "#), "{countries}");
    let urls: Vec<String> = tester.head().iter().map(|item| item.url.clone()).collect();
    let palette = urls.iter().position(|url| url.contains("/widgets/modules/palette-"));
    let matcher = urls.iter().position(|url| url == INITIALS_JS.url());
    assert!(palette.is_some() && matcher.is_some(), "{urls:?}");
}

#[tokio::test]
async fn a_matcher_of_a_name_the_contract_refuses_is_an_error() {
    let mut tester = Tester::new(app());
    tester.start::<NamelessMatcherPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

// What the server takes.

#[tokio::test]
async fn a_change_by_ajax_keeps_the_order_sent_and_refuses_what_is_no_choice() {
    let mut tester = report().await;

    tester
        .fire_with("form:columns", "change", &[("columns", "phone"), ("columns", "name")])
        .await;
    tester
        .assert_updated("columns-shown")
        .assert_text("columns-shown", "phone,name")
        .assert_text("changes", "1");

    // Empty values and the same one twice, as an edited page sends them.
    tester
        .fire_with(
            "form:columns",
            "change",
            &[
                ("columns", "email"),
                ("columns", ""),
                ("columns", "email"),
                ("columns", "name"),
            ],
        )
        .await;
    tester
        .assert_text("columns-shown", "email,name")
        .assert_text("changes", "2");

    // A value the select never had, as a forged request sends it: the state keeps its choice.
    tester
        .fire_with("form:columns", "change", &[("columns", "email"), ("columns", "salary")])
        .await;
    tester
        .assert_text("columns-shown", "email,name")
        .assert_text("changes", "2");
}

#[tokio::test]
async fn a_body_of_many_values_ends_at_the_first_that_is_no_choice_and_takes_each_choice_once() {
    let mut tester = report().await;

    // Ten thousand values that are no choice after one that is, as a forged request sends them: refused.
    let forged: Vec<String> = (0..10_000).map(|n| format!("column-{n}")).collect();
    let mut fields = vec![("columns", "phone")];
    fields.extend(forged.iter().map(|value| ("columns", value.as_str())));
    tester.fire_with("form:columns", "change", &fields).await;
    tester
        .assert_text("columns-shown", "country,name")
        .assert_text("changes", "0");

    // The same choices sent again and again: each taken once, in the order first sent.
    let fields: Vec<(&str, &str)> = (0..5_000)
        .flat_map(|_| [("columns", "email"), ("columns", "phone")])
        .collect();
    tester.fire_with("form:columns", "change", &fields).await;
    tester
        .assert_text("columns-shown", "email,phone")
        .assert_text("changes", "1");
}

#[tokio::test]
async fn a_disabled_choice_chosen_before_stays_chosen_and_one_not_chosen_before_is_refused() {
    let mut tester = report().await;

    // The browser sends no disabled option: black stays.
    tester
        .fire_with("form:colors", "change", &[("colors", "yellow"), ("colors", "red")])
        .await;
    tester.assert_text("colors-shown", "red,yellow,black");
    tester.fire_with("form:colors", "change", &[]).await;
    tester.assert_text("colors-shown", "black");

    // The id is disabled and was not chosen: sent, it is refused.
    tester
        .fire_with("form:columns", "change", &[("columns", "id"), ("columns", "name")])
        .await;
    tester
        .assert_text("columns-shown", "country,name")
        .assert_text("changes", "0");
}

#[tokio::test]
async fn a_required_palette_refuses_nothing_chosen() {
    let mut tester = report().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .select_many("columns", &[])
        .submit_with("save")
        .await;

    tester.assert_text("columns-shown", "country,name");
    tester.assert_not_contains("Saved.");
}

#[tokio::test]
async fn a_disabled_palette_disables_its_select_its_lists_and_its_buttons_and_takes_no_event() {
    let mut tester = report().await;

    tester.click("lock").await;
    tester.assert_updated("form:columns");
    let columns = written(&tester, "form:columns");
    assert!(
        columns.starts_with(
            r#"<div class="antilia-palette antilia-palette-ordered antilia-palette-numbered antilia-palette-disabled" "#
        ),
        "{columns}"
    );
    assert!(
        columns
            .contains(r#"name="columns" multiple="" disabled="" aria-required="true" class="antilia-palette-native">"#),
        "{columns}"
    );
    assert!(
        columns.contains(concat!(
            r#"id="bails-form:columns-control-selected" tabindex="-1" role="listbox" aria-multiselectable="true" "#,
            r#"aria-labelledby="bails-form:columns-control-selected-title" aria-disabled="true">"#,
        )),
        "{columns}"
    );
    assert!(
        columns.contains(r#"title="Add all" aria-label="Add all" disabled="">"#),
        "{columns}"
    );
    assert!(
        !columns.contains("data-bails-on-change"),
        "it takes no change: {columns}"
    );

    // The form leaves it out, as the browser does a disabled field.
    tester
        .form("form")
        .select_many("colors", &["red"])
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("columns-shown", "country,name")
        .assert_text("colors-shown", "red,black");
}

#[tokio::test]
async fn the_form_works_without_the_client() {
    let mut tester = report().await;
    tester.set_javascript(false);

    // The colours in the order of the choices, the columns in the order sent.
    tester
        .form("form")
        .select_many("colors", &["yellow", "blue"])
        .select_many("columns", &["email", "country"])
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("colors-shown", "blue,yellow,black")
        .assert_text("columns-shown", "email,country");
}

/// The states the server writes, each with a fixture of the contract and the palette of the page that is it.
const WRITTEN: [(&str, &str, &str); 7] = [
    ("any-order", "any-order.html", "[id='bails-any:colors']"),
    ("empty", "empty.html", "[id='bails-nothing:colors']"),
    ("ordered", "ordered.html", "[id='bails-ordered:colors']"),
    ("disabled", "disabled.html", "[id='bails-locked:colors']"),
    ("filtered", "filtered.html", "[id='bails-filtered:countries']"),
    ("paged", "paged.html", "[id='bails-paged:countries']"),
    ("no-script", "no-script.html", "[id='bails-any:colors']"),
];

async fn contract_page() -> String {
    let mut tester = Tester::new(app());
    tester.start::<ContractPage>(()).await;
    tester.html().to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("palette");
    let html = contract_page().await;

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, _)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn a_palette_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("palette");
    let html = contract_page().await;
    let check = |page: &str| {
        markup_contract::check(
            &contract,
            "any-order",
            "any-order.html",
            page,
            "[id='bails-any:colors']",
        )
    };

    assert_eq!(check(&html), Vec::<String>::new());
    assert!(
        check(&html.replacen(r#"data-match="anywhere""#, r#"data-match="any where""#, 1))
            .iter()
            .any(|problem| problem.contains("data-match")),
        "a matcher's name the contract refuses"
    );
    assert!(
        check(&html.replacen(r#"<option value="green" selected>"#, r#"<option value="green">"#, 1))
            .iter()
            .any(|problem| problem.contains(r#""selected": """#)),
        "a choice the fixture has not"
    );
    assert!(
        check(&html.replacen("Nothing here</div>", "Nothing here!</div>", 1))
            .iter()
            .any(|problem| problem.contains("Nothing here!")),
        "a text the fixture has not"
    );
}
