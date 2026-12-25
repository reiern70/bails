//! The auto-completes the server draws (#229) as form fields (#64): around the `<input>` the form sends, a field with
//! a chip for each choice and a box to type in, which has no name, and an empty listbox, with their roles and ids; the
//! labels escaped everywhere they are written; the parts in the look of Bootstrap; the module and the style sheets in
//! the head, and no script of Advanced Widgets. The resource `choices` answers what was typed, without its control
//! characters and trimmed, with at most the choices the field shows, as JSON no cache keeps; refuses more than 200
//! characters, or the box's most; finds nothing, without asking the provider, under the minimum, and asks it for the
//! empty box under a minimum of 0. The box takes the text-field attributes of its template, and a choice may send the
//! form. A find bar hands the choice picked to its handler and keeps none, and refuses a key of no choice. A search box
//! keeps the text typed, checked as a text field's, and refused past the box's most. The keys a form or a change sends
//! become the provider's choices in the state, or the error `not-a-choice`; a page that refuses the form shows the
//! choices it keeps with their labels; a disabled auto-complete takes nothing; the form works without the client; and
//! the markup of each state the server writes, of chips too, is that of the contract of `@antilia/rendered` (#400).

mod markup_contract;

use std::collections::BTreeSet;
use std::sync::Mutex;

use antilia_widgets::autocomplete::{ACTION_EVENT, CHOOSE_EVENT, MAX_FIELD, MAX_FIELDS};
use antilia_widgets::{
    Autocomplete, AutocompleteAction, Chips, ChoiceProvider, FindAutocomplete, Look, LookExt, MultiAutocomplete,
    SearchAutocomplete, WidgetTextsExt, WidgetsExt,
};
use bails::form::{Length, TextBounds, ValidationError, Validator};
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, EventContext, FeedbackPanel, Form, Handle, Label, Link, Mode,
    Page, PageContext, Result, TextField, Texts, TrustedHtml, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const ACTED: Handle = Handle::new();
const CHANGES: Handle = Handle::new();
const CUSTOMER_SHOWN: Handle = Handle::new();
const FORM_CUSTOMER: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();
const PICKED: Handle = Handle::new();

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Customer {
    id: u32,
    name: String,
}

/// The customers, as a database would find them: by a part of their names, regardless of case, and by their ids.
struct Customers;

const NAMES: [&str; 7] = [
    "Ana Pérez",
    "Andrés Gil",
    "Juana Ríos",
    "Luis Mora",
    "Mariana Paz",
    "Pedro Ana",
    r#"Tom & <Jerry> "T""#,
];

fn customer(id: u32) -> Option<Customer> {
    NAMES.get(id.checked_sub(1)? as usize).map(|name| Customer {
        id,
        name: (*name).to_owned(),
    })
}

/// The customers' cities, in the order of their ids.
const CITIES: [&str; 7] = [
    "Panamá",
    "Colón",
    "David",
    "Chitré",
    "Santiago",
    "Penonomé",
    "Aguadulce",
];

fn every() -> impl Iterator<Item = Customer> {
    (1..=NAMES.len() as u32).filter_map(customer)
}

impl<S: Sync> ChoiceProvider<S> for Customers {
    type Choice = Customer;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Customer>>> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            let term = term.to_lowercase();
            Ok(every()
                .filter(|customer| customer.name.to_lowercase().contains(&term))
                .take(max)
                .collect())
        })
    }

    fn key(&self, customer: &Customer) -> String {
        customer.id.to_string()
    }

    fn label(&self, customer: &Customer) -> String {
        customer.name.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Customer>> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            key.parse().ok().and_then(customer)
        })
    }

    fn field(&self, customer: &Customer, name: &str) -> Option<String> {
        match name {
            "city" => CITIES.get(customer.id as usize - 1).map(|city| (*city).to_owned()),
            "email" => Some(format!("customer{}@example.com", customer.id)),
            "note" => Some(format!("<{}>", "é".repeat(MAX_FIELD))),
            _ => None,
        }
    }
}

/// What the agents' provider was asked to search: only one test searches the agents.
static SEARCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The agents: every customer, whatever was typed and however many the field shows, and each search written down.
struct Agents;

impl<S: Sync> ChoiceProvider<S> for Agents {
    type Choice = Customer;

    fn search<'a>(
        &'a self,
        term: &'a str,
        _max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Customer>>> {
        SEARCHED.lock().unwrap().push(term.to_owned());
        Box::pin(async move { Ok(every().collect()) })
    }

    fn key(&self, customer: &Customer) -> String {
        customer.id.to_string()
    }

    fn label(&self, customer: &Customer) -> String {
        customer.name.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Customer>> {
        Box::pin(async move { key.parse().ok().and_then(customer) })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Invoice {
    customer: Option<Customer>,
    copies: Vec<Customer>,
    agent: Option<Customer>,
    bootstrap: Vec<Customer>,
    note: String,
    locked: bool,
    changes: u32,
}

#[template("templates/invoice.html")]
struct InvoiceView;

struct InvoicePage;

impl Page for InvoicePage {
    type Params = ();
    type State = Invoice;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Invoice> {
        Ok(Invoice {
            copies: vec![customer(4).unwrap()],
            agent: customer(7),
            bootstrap: vec![customer(1).unwrap()],
            ..Invoice::default()
        })
    }

    fn build(_invoice: &Invoice) -> Box<dyn Component<Invoice>> {
        Box::new(InvoiceView {
            customer_shown: Label::new(|invoice: &Invoice| {
                invoice.customer.as_ref().map(|c| c.name.clone()).unwrap_or_default()
            })
            .handle(CUSTOMER_SHOWN),
            copies_shown: Label::new(|invoice: &Invoice| {
                invoice
                    .copies
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            }),
            changes: Label::new(|invoice: &Invoice| invoice.changes.to_string()).handle(CHANGES),
            messages: FeedbackPanel::new(),
            lock: Link::new(|invoice: &mut Invoice, cx| {
                invoice.locked = true;
                cx.add(&FORM_CUSTOMER);
            }),
            form: Form::new(invoice_view::Form {
                customer: Autocomplete::new(lens!(Invoice => customer), Customers)
                    .required()
                    .max_choices(2)
                    .on_update("change", |invoice: &mut Invoice, cx| {
                        invoice.changes += 1;
                        cx.add(&CUSTOMER_SHOWN);
                        cx.add(&CHANGES);
                    })
                    .enabled_when(|invoice: &Invoice| !invoice.locked)
                    .handle(FORM_CUSTOMER),
                copies: MultiAutocomplete::new(lens!(Invoice => copies), Customers)
                    .configure(|options| options.min_length = Some(2)),
                agent: Autocomplete::new(lens!(Invoice => agent), Agents)
                    .max_choices(3)
                    .configure(|options| {
                        options.min_length = Some(3);
                        options.highlight_match = false;
                        options.placeholder = Some("Who sells?".into());
                    }),
                bootstrap: MultiAutocomplete::new(lens!(Invoice => bootstrap), Customers)
                    .look(|_: &Invoice| Look::BOOTSTRAP),
                note: TextField::new(lens!(Invoice => note)).validator(Length::max(3)),
                save: Button::new(|_: &mut Invoice, cx| cx.success("Saved.")),
            }),
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Order {
    every: Option<Customer>,
    short: Option<Customer>,
    typed: Option<Customer>,
    picked: Vec<Customer>,
    query: String,
    bounded: String,
    rows: Vec<Customer>,
}

/// Tells the browser a pattern, and refuses nothing itself.
struct Lowercase;

impl Validator<String> for Lowercase {
    fn text_bounds(&self) -> TextBounds {
        TextBounds {
            pattern: Some("[a-z ]*".into()),
            ..TextBounds::default()
        }
    }

    fn validate(&self, _value: &String) -> std::result::Result<(), ValidationError> {
        Ok(())
    }
}

#[template("templates/autocomplete_options.html")]
struct OptionsView;

/// The auto-completes of what `AutocompleteOptions` and the builders ask for: every choice for the empty box, and a
/// choice sending the form; a box of five characters; a box with the text-field attributes of its template; a find
/// bar, which keeps none of the customers it hands to its handler; and a search box of ten characters at most.
struct OptionsPage;

impl Page for OptionsPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OptionsView {
            picked: Label::new(|order: &Order| {
                order
                    .picked
                    .iter()
                    .map(|customer| customer.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .handle(PICKED),
            messages: FeedbackPanel::new().handle(MESSAGES),
            form: Form::new(options_view::Form {
                every: Autocomplete::new(lens!(Order => every), Customers)
                    .submit_on_choose()
                    .configure(|options| options.min_length = Some(0)),
                short: Autocomplete::new(lens!(Order => short), Customers)
                    .configure(|options| options.max_length = Some(5)),
                typed: Autocomplete::new(lens!(Order => typed), Customers),
                find: FindAutocomplete::new(Customers, |order: &mut Order, customer, cx: &mut EventContext<'_>| {
                    order.picked.push(customer);
                    cx.add(&PICKED);
                })
                .action(AutocompleteAction::new("keep", TrustedHtml::trust("+")).label("Keep {0}"))
                .on_action(|order: &mut Order, _: &str, customer, cx: &mut EventContext<'_>| {
                    order.picked.push(customer);
                    cx.add(&PICKED);
                }),
                rows: MultiAutocomplete::new(lens!(Order => rows), Customers).row(TrustedHtml::trust(
                    "<b>{{ @index }}.</b> {{{@labelMatch}}} #{{@id}} <i>{{note}}</i> {{fax}}",
                )),
                query: SearchAutocomplete::new(lens!(Order => query), Customers)
                    .validator(Length::min(2))
                    .configure(|options| options.max_length = Some(10))
                    .on_choose(|order: &mut Order, customer, cx: &mut EventContext<'_>| {
                        let name = format!("{} as {}", customer.name, order.query);
                        order.picked.push(Customer { name, ..customer });
                        cx.add(&PICKED);
                    })
                    .on_update_error(|_: &mut Order, cx| cx.add(&MESSAGES)),
                bounded: SearchAutocomplete::new(lens!(Order => bounded), Customers)
                    .validator(Length::between(2, 40).in_browser())
                    .validator(Length::max(6))
                    .validator(Lowercase),
                save: Button::new(|_: &mut Order, _| {}),
            }),
        })
    }
}

#[template("templates/autocomplete_contract.html")]
struct ContractView;

/// The choices of the auto-completes of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Copies {
    customer: Option<Customer>,
    chosen: Option<Customer>,
    copies: Vec<Customer>,
    tags: Vec<String>,
    locked: Option<Customer>,
    query: String,
    contact: Option<Customer>,
    acted: Vec<String>,
}

/// A page whose auto-completes have the values of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Copies;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Copies> {
        Ok(Copies {
            chosen: customer(7),
            copies: [1, 4].into_iter().filter_map(customer).collect(),
            tags: vec!["rust".into()],
            locked: customer(2),
            query: "ana".into(),
            ..Copies::default()
        })
    }

    fn build(_copies: &Copies) -> Box<dyn Component<Copies>> {
        Box::new(ContractView {
            acted: Label::new(|copies: &Copies| copies.acted.join(", ")).handle(ACTED),
            form: Form::new(contract_view::Form {
                customer: Autocomplete::new(lens!(Copies => customer), Customers)
                    .required()
                    .max_choices(20),
                chosen: Autocomplete::new(lens!(Copies => chosen), Customers).max_choices(20),
                copies: MultiAutocomplete::new(lens!(Copies => copies), Customers)
                    .max_values(5)
                    .max_choices(20),
                tags: Chips::new(lens!(Copies => tags))
                    .suggestions(|_: &Copies| ["rust", "wicket", "Café & <tea>", "Ánimo"].map(str::to_owned).to_vec()),
                locked: Autocomplete::new(lens!(Copies => locked), Customers)
                    .max_choices(20)
                    .enabled_when(|_: &Copies| false),
                find: FindAutocomplete::new(Customers, |_: &mut Copies, _: Customer, _: &mut EventContext<'_>| {})
                    .max_choices(20),
                query: SearchAutocomplete::new(lens!(Copies => query), Customers).max_choices(20),
                contact: Autocomplete::new(lens!(Copies => contact), Customers)
                    .max_choices(20)
                    .row(TrustedHtml::trust("{{@labelMatch}} <small>{{city}}</small>"))
                    .action(
                        AutocompleteAction::new("info", TrustedHtml::trust("ⓘ"))
                            .label("About {0}")
                            .tooltip(TrustedHtml::trust("<strong>{{@label}}</strong> {{email}}")),
                    )
                    .action(AutocompleteAction::new("mail", TrustedHtml::trust("✉")).label("Write to {0}"))
                    .on_action(
                        |copies: &mut Copies, action: &str, customer, cx: &mut EventContext<'_>| {
                            copies.acted.push(format!("{action} {}", customer.name));
                            cx.add(&ACTED);
                        },
                    ),
            }),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "typed-title = Who buys\ntyped-label = Buyer")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<InvoicePage>("/invoice")
        .mount::<OptionsPage>("/options")
        .mount::<ContractPage>("/autocompletes")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn invoice() -> Tester {
    let mut tester = tester();
    tester.start::<InvoicePage>(()).await;
    tester
}

/// The outer HTML of the auto-complete at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester
        .element(path)
        .expect("the auto-complete is there")
        .html()
        .to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

/// The chips the auto-complete at `path` shows: the key and the text of each.
fn chips(tester: &Tester, path: &str) -> Vec<(String, String)> {
    const CHIP: &str = r#"<span class="antilia-chip" data-id=""#;
    const TEXT: &str = r#""><span class="antilia-chip-text">"#;
    let html = written(tester, path);
    let field = &html[..html.find("<template>").expect("the auto-complete has its template")];
    field
        .split(CHIP)
        .skip(1)
        .map(|chip| {
            let (id, rest) = chip.split_once(TEXT).expect("a chip has its text");
            let label = &rest[..rest.find("</span>").expect("the text ends")];
            let unescaped = |text: &str| {
                text.replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&amp;", "&")
            };
            (unescaped(id), unescaped(label))
        })
        .collect()
}

fn chosen(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(id, label)| ((*id).to_owned(), (*label).to_owned()))
        .collect()
}

/// The token of the page's state.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// What the auto-complete at `path` answers for `term`, as its module asks for it.
async fn choices(tester: &mut Tester, path: &str, term: &str) -> bails_test::Fetched {
    let url = tester
        .element(path)
        .expect("the auto-complete is there")
        .attribute("data-url")
        .expect("the wrapper has the URL of its choices")
        .to_owned();
    let state = state(tester);
    tester.fetch_url(format!("{url}&term={term}&s={state}")).await
}

// The markup.

#[tokio::test]
async fn an_auto_complete_writes_its_input_then_a_field_with_its_chips_and_an_empty_list() {
    let tester = invoice().await;

    assert_eq!(
        written(&tester, "form:copies"),
        concat!(
            r#"<div class="antilia-autocomplete antilia-autocomplete-multiple" id="bails-form:copies" "#,
            r#"data-antilia-autocomplete="" data-active-class="antilia-autocomplete-active" "#,
            r#"data-url="/invoice?r=form:copies.choices" data-min-length="2" data-max="10" data-max-values="50" "#,
            r#"data-placeholder="Type to search…" data-searching="Searching…" data-no-match="No matches" "#,
            r#"data-remove="Remove {0}" data-multiple="" data-highlight="">"#,
            // the form's control, which the module keeps out of sight: the keys chosen, apart by commas
            r#"<input type="text" bails:id="copies" id="bails-form:copies-control" name="copies" value="4" "#,
            r#"class="antilia-autocomplete-native">"#,
            // the field: the chips, and the box to type in, which has no name
            r#"<div class="antilia-autocomplete-field"><span class="antilia-autocomplete-chips">"#,
            r#"<span class="antilia-chip" data-id="4"><span class="antilia-chip-text">Luis Mora</span>"#,
            r#"<span class="antilia-chip-remove" role="button" tabindex="-1" aria-label="Remove Luis Mora" "#,
            r#"title="Remove Luis Mora"></span></span></span>"#,
            r#"<input class="antilia-autocomplete-text" id="bails-form:copies-control-text" type="text" "#,
            r#"autocomplete="off" spellcheck="false" role="combobox" aria-autocomplete="list" "#,
            r#"aria-expanded="false" aria-controls="bails-form:copies-control-list" maxlength="200" "#,
            r#"placeholder=""></div>"#,
            // the list, empty and hidden until the module fills it
            r#"<div class="antilia-autocomplete-menu" hidden="" popover="manual"><div class="antilia-scrollbar">"#,
            r#"<ul class="antilia-autocomplete-list" id="bails-form:copies-control-list" role="listbox"></ul>"#,
            r#"</div><div class="antilia-autocomplete-status" role="status" hidden=""></div></div>"#,
            // the parts the module copies
            r#"<template><li class="antilia-autocomplete-option" role="option"></li>"#,
            r#"<mark class="antilia-autocomplete-match"></mark>"#,
            r#"<span class="antilia-chip" data-id=""><span class="antilia-chip-text"></span>"#,
            r#"<span class="antilia-chip-remove" role="button" tabindex="-1"></span></span></template></div>"#,
        )
    );
}

#[tokio::test]
async fn one_choice_hides_the_box_and_its_x_takes_the_focus_and_none_shows_the_placeholder() {
    let tester = invoice().await;

    let customer = written(&tester, "form:customer");
    assert!(
        customer.starts_with(concat!(
            r#"<div class="antilia-autocomplete" id="bails-form:customer" data-antilia-autocomplete="" "#,
            r#"data-active-class="antilia-autocomplete-active" data-url="/invoice?r=form:customer.choices" "#,
            r#"data-min-length="1" data-max="2" "#,
        )),
        "{customer}"
    );
    assert!(!customer.contains("data-multiple"), "{customer}");
    assert!(
        customer.contains(r#"name="customer" value="" aria-required="true" class="antilia-autocomplete-native">"#),
        "{customer}"
    );
    assert!(
        customer.contains(concat!(
            r#"<span class="antilia-autocomplete-chips"></span><input class="antilia-autocomplete-text" "#,
            r#"id="bails-form:customer-control-text" "#
        )),
        "{customer}"
    );
    assert!(
        customer.contains(r#"maxlength="200" aria-required="true" placeholder="Type to search…"></div>"#),
        "{customer}"
    );

    let agent = written(&tester, "form:agent");
    assert!(
        agent.contains(r#"data-min-length="3" data-max="3" data-placeholder="Who sells?" "#),
        "{agent}"
    );
    assert!(!agent.contains("data-highlight"), "{agent}");
    assert!(
        agent.contains(concat!(
            r#"<span class="antilia-chip" data-id="7"><span class="antilia-chip-text">"#,
            r#"Tom &amp; &lt;Jerry&gt; "T"</span><span class="antilia-chip-remove" role="button" tabindex="0" "#,
            r#"aria-label="Remove Tom &amp; &lt;Jerry&gt; &quot;T&quot;" "#,
            r#"title="Remove Tom &amp; &lt;Jerry&gt; &quot;T&quot;"></span></span></span>"#,
        )),
        "the label escaped in the chip and its x: {agent}"
    );
    assert!(
        agent.contains(r#"maxlength="200" placeholder="" hidden=""></div>"#),
        "the box is hidden while its one choice is chosen: {agent}"
    );
    tester.assert_not_contains("<Jerry>");
}

#[tokio::test]
async fn in_bootstraps_look_the_parts_take_their_classes() {
    let tester = invoice().await;

    let bootstrap = written(&tester, "form:bootstrap");
    for part in [
        r#"<div class="antilia-autocomplete antilia-autocomplete-multiple" "#,
        r#"<div class="antilia-autocomplete-field form-control">"#,
        r#"<div class="antilia-autocomplete-menu dropdown-menu" hidden="""#,
        r#"<li class="antilia-autocomplete-option dropdown-item" role="option">"#,
        r#"<div class="antilia-autocomplete-status dropdown-item-text" role="status" hidden="""#,
        r#"<span class="antilia-chip badge rounded-pill" data-id="1">"#,
    ] {
        assert!(bootstrap.contains(part), "{part} in {bootstrap}");
    }
}

#[tokio::test]
async fn the_page_loads_the_module_and_the_style_sheets_but_no_widget_script() {
    let tester = invoice().await;

    let head = tester.head();
    let urls: Vec<&str> = head.iter().map(|item| item.url.as_str()).collect();
    for (part, what) in [
        ("/widgets/modules/autocomplete-", "the module"),
        ("/widgets/autocomplete-", "Advanced Widgets' style sheet"),
        (
            "/widgets/server/autocomplete-",
            "the server's style sheet, also for a browser without script",
        ),
    ] {
        assert!(urls.iter().any(|url| url.contains(part)), "{what}: {urls:?}");
    }
    assert!(
        !urls
            .iter()
            .any(|url| url.contains("/widgets/autocomplete-") && url.ends_with(".js")),
        "the browser draws no auto-complete: {urls:?}"
    );
    tester.assert_not_contains("data-antilia-options");
}

// What the resource answers.

#[tokio::test]
async fn the_choices_answer_what_was_typed_trimmed_as_json_that_no_cache_keeps() {
    let mut tester = invoice().await;

    let fetched = choices(&mut tester, "form:customer", "%20ANA%20").await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    assert_eq!(
        fetched.text(),
        r#"[{"id":"1","label":"Ana Pérez"},{"id":"3","label":"Juana Ríos"}]"#,
        "the term trimmed, at most two"
    );
    assert_eq!(fetched.content_type(), Some("application/json"));
    assert_eq!(fetched.header("cache-control"), Some("no-store"));
    assert_eq!(fetched.header("x-content-type-options"), Some("nosniff"));

    let fetched = choices(&mut tester, "form:copies", "ana").await;
    assert_eq!(
        fetched.text(),
        r#"[{"id":"1","label":"Ana Pérez"},{"id":"3","label":"Juana Ríos"},{"id":"5","label":"Mariana Paz"},{"id":"6","label":"Pedro Ana"}]"#
    );

    let fetched = choices(&mut tester, "form:copies", "zz").await;
    assert_eq!(fetched.text(), "[]");
}

#[tokio::test]
async fn the_provider_gets_what_was_typed_without_control_characters_from_the_minimum_on_and_no_more_than_the_most() {
    let mut tester = invoice().await;

    let fetched = choices(&mut tester, "form:agent", "%20a%07b%20").await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.text(), "[]", "two characters, under the minimum of three");
    assert!(SEARCHED.lock().unwrap().is_empty(), "the provider is not asked");

    let fetched = choices(&mut tester, "form:agent", "%00%20To%0Am%20%1F").await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(*SEARCHED.lock().unwrap(), ["Tom"]);
    assert_eq!(
        fetched.text(),
        r#"[{"id":"1","label":"Ana Pérez"},{"id":"2","label":"Andrés Gil"},{"id":"3","label":"Juana Ríos"}]"#,
        "the provider found seven, the field shows three"
    );
}

#[tokio::test]
async fn what_was_typed_is_refused_past_two_hundred_characters() {
    let mut tester = invoice().await;

    // "é", escaped, is two bytes, and one character.
    let most = "%C3%A9".repeat(200);
    let fetched = choices(&mut tester, "form:customer", &most).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    assert_eq!(fetched.text(), "[]");

    let fetched = choices(&mut tester, "form:customer", &format!("{most}a")).await;
    assert_eq!(fetched.status(), StatusCode::BAD_REQUEST);
}

async fn options() -> Tester {
    let mut tester = tester();
    tester.start::<OptionsPage>(()).await;
    tester
}

#[tokio::test]
async fn a_minimum_of_none_lists_the_choices_for_the_empty_box() {
    let mut tester = options().await;
    assert!(written(&tester, "form:every").contains(r#" data-min-length="0" "#));

    for term in ["", "%20%07"] {
        let fetched = choices(&mut tester, "form:every", term).await;
        assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
        assert_eq!(
            fetched.text().matches(r#""id""#).count(),
            NAMES.len(),
            "{term}: {}",
            fetched.text()
        );
    }
}

#[tokio::test]
async fn the_box_takes_its_most_characters_and_the_choices_refuse_a_longer_text() {
    let mut tester = options().await;
    assert!(written(&tester, "form:short").contains(r#" maxlength="5" placeholder="#));
    assert!(written(&tester, "form:every").contains(r#" maxlength="200" placeholder="#));

    let fetched = choices(&mut tester, "form:short", "%20Pedro%20").await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    assert_eq!(fetched.text(), r#"[{"id":"6","label":"Pedro Ana"}]"#);

    let fetched = choices(&mut tester, "form:short", "Pedro%20A").await;
    assert_eq!(fetched.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_box_takes_the_text_field_attributes_of_the_template_and_keeps_its_own() {
    let tester = options().await;
    let typed = written(&tester, "form:typed");
    let html = &typed[typed
        .find(r#"<input class="antilia-autocomplete-text""#)
        .expect("the box")..];
    let html = &html[..=html.find('>').expect("the box's tag ends")];

    assert_eq!(
        html,
        concat!(
            r#"<input class="antilia-autocomplete-text" id="bails-form:typed-control-text" type="text" "#,
            r#"autocomplete="off" spellcheck="true" role="combobox" aria-autocomplete="list" "#,
            r#"aria-expanded="false" aria-controls="bails-form:typed-control-list" maxlength="200" "#,
            r#"autocapitalize="words" autocorrect="off" inputmode="search" enterkeyhint="go" title="Who buys" "#,
            r#"aria-label="Buyer" aria-describedby="typed-hint" aria-errormessage="typed-error" "#,
            r#"placeholder="Type to search…">"#,
        )
    );
    assert!(
        written(&tester, "form:every").contains(r#" autocomplete="off" spellcheck="false" role="combobox" "#),
        "no spell check unless the template asks for it"
    );
}

#[tokio::test]
async fn a_choice_sends_the_form_of_an_auto_complete_that_asks_for_it() {
    let tester = options().await;

    assert!(written(&tester, "form:every").contains(r#" data-highlight="" data-submit="">"#));
    assert!(!written(&tester, "form:short").contains("data-submit"));
}

#[tokio::test]
async fn a_find_bar_hands_the_choice_picked_to_its_handler_and_keeps_none() {
    let mut tester = options().await;
    let find = written(&tester, "form:find");
    assert!(
        find.starts_with(r#"<div class="antilia-autocomplete antilia-autocomplete-pick" "#),
        "{find}"
    );
    assert!(
        find.contains(r#" data-highlight="" data-pick="" data-bails-on-change="#),
        "{find}"
    );
    assert!(
        find.contains(r#" name="find" value="" class="antilia-autocomplete-native">"#),
        "{find}"
    );
    tester.assert_event_url("form:find", "change", "/options?e=form:find.change");

    tester
        .fire_with(
            "form:find",
            "change",
            &[("find", r#"[{"id":"3","label":"Juana Ríos"}]"#)],
        )
        .await;
    tester.assert_updated("picked").assert_text("picked", "Juana Ríos");
    tester.fire_with("form:find", "change", &[("find", "5")]).await;
    tester.assert_text("picked", "Juana Ríos, Mariana Paz");

    // A form sent changes nothing.
    tester.form("form").fill("find", "1").submit().await;
    tester.assert_text("picked", "Juana Ríos, Mariana Paz");
    assert!(written(&tester, "form:find").contains(r#" name="find" value="" "#));
}

#[tokio::test]
async fn a_choice_taken_goes_to_its_handler_once_the_field_took_its_input() {
    let mut tester = options().await;
    tester.assert_event_url("form:query", CHOOSE_EVENT, "/options?e=form:query.choose");
    assert!(!written(&tester, "form:short").contains("data-bails-on-choose"));

    tester
        .fire_with(
            "form:query",
            CHOOSE_EVENT,
            &[("query", "Ana Pérez"), ("antilia-chosen", "1")],
        )
        .await;
    tester
        .assert_updated("picked")
        .assert_text("picked", "Ana Pérez as Ana Pérez");
}

#[tokio::test]
async fn a_choice_whose_input_the_field_refuses_runs_the_error_handler_alone() {
    let mut tester = options().await;
    tester
        .fire_with("form:query", CHOOSE_EVENT, &[("query", "A"), ("antilia-chosen", "1")])
        .await;
    tester.assert_updated("messages").assert_text("picked", "");
}

#[tokio::test]
async fn a_choice_taken_of_no_key_or_a_key_of_no_choice_is_refused() {
    for sent in [&[("query", "Ana"), ("antilia-chosen", "99")][..], &[("query", "Ana")]] {
        let mut tester = options().await;
        tester.fire_with("form:query", CHOOSE_EVENT, sent).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_find_bar_refuses_a_key_of_no_choice_none_and_two() {
    for sent in [r#"[{"id":"99","label":"Juana Ríos"}]"#, "", "1, 2", r#"["<b>"]"#] {
        let mut tester = options().await;
        tester.fire_with("form:find", "change", &[("find", sent)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

// The rows and their actions (#353, #354).

async fn contract() -> Tester {
    let mut tester = tester();
    tester.start::<ContractPage>(()).await;
    tester
}

#[tokio::test]
async fn a_row_and_its_actions_go_into_the_template_and_their_tooltip_into_the_list() {
    let tester = contract().await;
    let contact = written(&tester, "form:contact");
    assert!(
        contact.contains(concat!(
            r#"<template><li class="antilia-autocomplete-option antilia-autocomplete-has-actions" role="option">"#,
            r#"<span class="antilia-autocomplete-content"><span data-antilia-field="@labelMatch"></span> <small>"#,
            r#"<span data-antilia-field="city"></span></small></span><span class="antilia-autocomplete-actions">"#,
            r#"<button class="antilia-autocomplete-action antilia-autocomplete-info" type="button" tabindex="-1" "#,
            r#"data-action="info" data-label="About {0}">ⓘ</button><button class="antilia-autocomplete-action" "#,
            r#"type="button" tabindex="-1" data-action="mail" data-label="Write to {0}">✉</button></span></li>"#,
        )),
        "{contact}"
    );
    assert!(
        contact.contains(concat!(
            r#"<div class="antilia-autocomplete-tooltip" id="contact-control-tooltip" role="tooltip" hidden="">"#,
            r#"</div></div><template>"#,
        )),
        "{contact}"
    );
    assert!(
        contact.contains(concat!(
            r#"<div class="antilia-autocomplete-tooltip" data-action="info"><strong>"#,
            r#"<span data-antilia-field="@label"></span></strong> <span data-antilia-field="email"></span></div>"#,
            "</template>",
        )),
        "{contact}"
    );
    tester.assert_event_url("form:contact", ACTION_EVENT, "/autocompletes?e=form:contact.action");

    // Without a row, the label with its matches; without a tooltip, no tooltip.
    let tester = options().await;
    let find = written(&tester, "form:find");
    assert!(
        find.contains(concat!(
            r#"<span class="antilia-autocomplete-content"><span data-antilia-field="@labelMatch"></span></span>"#,
            r#"<span class="antilia-autocomplete-actions"><button class="antilia-autocomplete-action" "#,
            r#"type="button" tabindex="-1" data-action="keep" data-label="Keep {0}">+</button></span></li>"#,
        )),
        "{find}"
    );
    assert!(!find.contains("antilia-autocomplete-tooltip"), "{find}");
    tester.assert_event_url("form:find", ACTION_EVENT, "/options?e=form:find.action");

    // Without actions, the row is the option's content, and no click tells the server.
    let rows = written(&tester, "form:rows");
    assert!(
        rows.contains(concat!(
            r#"<template><li class="antilia-autocomplete-option" role="option"><b>"#,
            r#"<span data-antilia-field="@index"></span>.</b> <span data-antilia-field="@labelMatch"></span> #"#,
            r#"<span data-antilia-field="@id"></span> <i><span data-antilia-field="note"></span></i> "#,
            r#"<span data-antilia-field="fax"></span></li>"#,
        )),
        "{rows}"
    );
    assert!(!rows.contains("data-bails-on-action"), "{rows}");
    assert!(!rows.contains("antilia-autocomplete-tooltip"), "{rows}");
}

#[tokio::test]
async fn the_choices_answer_the_fields_their_templates_name() {
    let mut tester = contract().await;
    let fetched = choices(&mut tester, "form:contact", "juana").await;
    assert_eq!(
        fetched.text(),
        r#"[{"id":"3","label":"Juana Ríos","fields":{"city":"David","email":"customer3@example.com"}}]"#
    );
    let fetched = choices(&mut tester, "form:customer", "juana").await;
    assert_eq!(
        fetched.text(),
        r#"[{"id":"3","label":"Juana Ríos"}]"#,
        "no templates, no fields"
    );

    // The key and the place of each, and a field cut; one the provider has not is left out.
    let mut tester = options().await;
    let fetched = choices(&mut tester, "form:rows", "an").await;
    let answer: serde_json::Value = serde_json::from_str(fetched.text()).expect("the answer is JSON");
    let note = format!("<{}", "é".repeat(MAX_FIELD - 1));
    assert_eq!(
        answer[1],
        serde_json::json!({"id": "2", "label": "Andrés Gil", "fields": {"@id": "2", "@index": "1", "note": note}})
    );
}

#[tokio::test]
async fn an_action_hands_the_choice_of_its_row_to_the_handler() {
    let mut tester = contract().await;
    tester
        .fire_with("form:contact", ACTION_EVENT, &[("action", "mail"), ("id", "3")])
        .await;
    tester.assert_updated("acted").assert_text("acted", "mail Juana Ríos");

    let mut tester = options().await;
    tester
        .fire_with("form:find", ACTION_EVENT, &[("action", "keep"), ("id", "5")])
        .await;
    tester.assert_updated("picked").assert_text("picked", "Mariana Paz");
}

#[tokio::test]
async fn an_action_with_a_tooltip_none_and_a_key_of_no_choice_are_refused() {
    for sent in [
        [("action", "info"), ("id", "3")],
        [("action", "call"), ("id", "3")],
        [("action", ""), ("id", "3")],
        [("action", "mail"), ("id", "99")],
        [("action", "mail"), ("id", "")],
    ] {
        let mut tester = contract().await;
        tester.fire_with("form:contact", ACTION_EVENT, &sent).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[test]
#[should_panic(expected = "has the value city in a tag")]
fn a_value_in_a_tag_is_refused() {
    let _: Autocomplete<_, _> = Autocomplete::new(lens!(Copies => contact), Customers)
        .row(TrustedHtml::trust(r#"<span title="{{city}}">{{@label}}</span>"#));
}

#[test]
#[should_panic(expected = "has braces it does not read")]
fn the_braces_of_another_engine_are_refused() {
    let _: Autocomplete<_, _> =
        Autocomplete::new(lens!(Copies => contact), Customers).row(TrustedHtml::trust("{{#if city}}{{city}}{{/if}}"));
}

#[test]
#[should_panic(expected = "names @name, which is none of")]
fn an_at_field_of_none_is_refused() {
    let _ = AutocompleteAction::new("info", TrustedHtml::trust("i")).tooltip(TrustedHtml::trust("{{@name}}"));
}

#[test]
#[should_panic(expected = "ASCII letters, digits, - and _")]
fn an_action_named_with_other_characters_is_refused() {
    let _ = AutocompleteAction::new("write to", TrustedHtml::trust("✉"));
}

#[test]
#[should_panic(expected = "has the action mail already")]
fn two_actions_of_one_name_are_refused() {
    let mail = AutocompleteAction::new("mail", TrustedHtml::trust("✉"));
    let _: Autocomplete<_, _> = Autocomplete::new(lens!(Copies => contact), Customers)
        .action(mail.clone())
        .action(mail);
}

#[test]
#[should_panic(expected = "name at most 32 fields")]
fn more_fields_than_the_module_takes_are_refused() {
    let row: String = (0..=MAX_FIELDS).map(|at| format!("{{{{f{at}}}}}")).collect();
    let _: SearchAutocomplete<_, _> =
        SearchAutocomplete::new(lens!(Copies => query), Customers).row(TrustedHtml::trust(row));
}

#[tokio::test]
async fn a_search_box_shows_its_text_in_its_box_and_its_input() {
    let mut tester = options().await;
    let query = written(&tester, "form:query");
    assert!(
        query.starts_with(r#"<div class="antilia-autocomplete antilia-autocomplete-free-text" "#),
        "{query}"
    );
    assert!(
        query.contains(r#" data-highlight="" data-text="" data-bails-on-choose="/options?e=form:query.choose">"#),
        "{query}"
    );
    assert!(
        query.contains(r#" name="query" value="" class="antilia-autocomplete-native">"#),
        "{query}"
    );
    assert!(
        query.contains(r#" maxlength="10" placeholder="Type to search…" value=""></div>"#),
        "{query}"
    );

    tester.form("form").fill("query", r#" Ana"<b>" "#).submit().await;
    let query = written(&tester, "form:query");
    assert!(
        query.contains(r#" name="query" value="Ana&quot;&lt;b&gt;&quot;" class="antilia-autocomplete-native">"#),
        "{query}"
    );
    assert!(
        query.contains(r#" placeholder="Type to search…" value="Ana&quot;&lt;b&gt;&quot;"></div>"#),
        "{query}"
    );

    let fetched = choices(&mut tester, "form:query", "pedro").await;
    assert_eq!(fetched.text(), r#"[{"id":"6","label":"Pedro Ana"}]"#);
}

#[tokio::test]
async fn a_search_box_takes_the_text_typed_checked_as_a_text_fields() {
    let mut tester = options().await;

    tester.form("form").fill("query", "  zz top  ").submit().await;
    tester.assert_feedback("messages", &[]);
    tester.form("form").fill("query", "").submit().await;
    tester.assert_feedback("messages", &[]);
    tester.form("form").fill("query", "Pedro Ana").submit().await;
    tester.assert_feedback("messages", &[]);

    // Refused, the box shows what was typed again.
    tester.form("form").fill("query", "z").submit().await;
    tester.assert_feedback("messages", &["query must be at least 2 characters long."]);
    assert!(written(&tester, "form:query").contains(r#" value="z"></div>"#));

    tester.form("form").fill("query", "Pedro Ana Gil").submit().await;
    tester.assert_feedback("messages", &["query must be at most 10 characters long."]);
}

#[tokio::test]
async fn a_search_box_has_the_bounds_of_its_validators() {
    let mut tester = options().await;
    let bounded = written(&tester, "form:bounded");
    assert!(
        bounded.contains(r#" maxlength="6" minlength="2" pattern="[a-z ]*" placeholder="#),
        "the box: {bounded}"
    );
    let native = &bounded[bounded.find("<input").expect("the input")..];
    let native = &native[..=native.find('>').expect("its tag ends")];
    assert!(native.contains(r#" maxlength="6""#), "{native}");
    assert!(native.contains(r#" minlength="2""#), "{native}");
    assert!(!native.contains("pattern"), "{native}");
    assert!(
        !written(&tester, "form:query").contains("minlength"),
        "only when asked for in the browser"
    );

    let fetched = choices(&mut tester, "form:bounded", "%20juana%20").await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    let fetched = choices(&mut tester, "form:bounded", "juana%20r").await;
    assert_eq!(fetched.status(), StatusCode::BAD_REQUEST);

    tester.form("form").fill("bounded", "juana r").submit().await;
    tester.assert_feedback("messages", &["bounded must be at most 6 characters long."]);
}

#[tokio::test]
async fn an_auto_complete_has_no_other_resource() {
    let mut tester = invoice().await;
    let url = format!("/invoice?r=form:customer.rows&s={}", state(&tester));

    let fetched = tester.fetch_url(url).await;

    assert_eq!(fetched.status(), StatusCode::NOT_FOUND);
}

// What the server takes.

#[tokio::test]
async fn a_submit_writes_the_choices_of_the_keys_into_the_state() {
    let mut tester = invoice().await;

    tester
        .form("form")
        .fill("customer", r#"[{"id":"5","label":"Mariana Paz"}]"#)
        .fill("copies", r#"["4", "1"]"#)
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("customer-shown", "Mariana Paz")
        .assert_text("copies-shown", "Luis Mora, Ana Pérez")
        .assert_value("form:customer", "5")
        .assert_value("form:copies", "4, 1");
    assert_eq!(chips(&tester, "form:customer"), chosen(&[("5", "Mariana Paz")]));
    assert_eq!(
        chips(&tester, "form:copies"),
        chosen(&[("4", "Luis Mora"), ("1", "Ana Pérez")])
    );
}

#[tokio::test]
async fn a_key_of_no_choice_is_refused_and_a_required_one_must_be_chosen() {
    let mut tester = invoice().await;

    tester
        .form("form")
        .fill("customer", "")
        .fill("copies", r#"["4","99"]"#)
        .submit_with("save")
        .await;

    tester
        .assert_feedback(
            "messages",
            &["customer is required.", "copies must be one of the choices."],
        )
        .assert_text("copies-shown", "Luis Mora");
    for path in ["form:customer", "form:copies"] {
        let html = written(&tester, path);
        assert!(
            html.contains(r#"class="antilia-autocomplete-native bails-invalid" aria-invalid="true">"#),
            "the input is invalid: {html}"
        );
        assert!(
            html.contains(r#"maxlength="200" aria-required="true" aria-invalid="true""#)
                || html.contains(r#"maxlength="200" aria-invalid="true""#),
            "and so is the box: {html}"
        );
    }

    tester
        .form("form")
        .fill("customer", r#"["1","2"]"#)
        .fill("copies", "")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["customer must be one of the choices."]);
}

#[tokio::test]
async fn an_auto_complete_of_several_takes_no_more_choices_than_its_most() {
    let mut tester = invoice().await;

    // Thousands of keys, as a forged request sends them: refused before the provider looks any up.
    let many = serde_json::to_string(&(0..5000).map(|n| n.to_string()).collect::<Vec<_>>()).unwrap();
    tester
        .form("form")
        .fill("customer", "1")
        .fill("copies", &many)
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["At most 50 values."])
        .assert_text("copies-shown", "Luis Mora");
}

#[tokio::test]
async fn a_change_by_ajax_chooses_and_a_forged_key_is_refused() {
    let mut tester = invoice().await;

    tester
        .fire_with(
            "form:customer",
            "change",
            &[("customer", r#"[{"id":"3","label":"Juana Ríos"}]"#)],
        )
        .await;
    tester
        .assert_updated("customer-shown")
        .assert_text("customer-shown", "Juana Ríos")
        .assert_text("changes", "1");

    // A key the provider has no choice of, as a forged request or an edited page sends it: the state keeps its choice.
    tester
        .fire_with(
            "form:customer",
            "change",
            &[("customer", r#"[{"id":"99","label":"Juana Ríos"}]"#)],
        )
        .await;
    tester
        .assert_text("customer-shown", "Juana Ríos")
        .assert_text("changes", "1");
    tester
        .fire_with("form:customer", "change", &[("customer", r#"["<b>"]"#)])
        .await;
    tester.assert_text("changes", "1");

    tester.fire_with("form:customer", "change", &[("customer", "2")]).await;
    tester
        .assert_text("customer-shown", "Andrés Gil")
        .assert_text("changes", "2");
}

#[tokio::test]
async fn a_refused_form_shows_the_choices_it_keeps_with_their_labels() {
    let mut tester = invoice().await;

    tester
        .form("form")
        .fill("customer", r#"[{"id":"2","label":"Andrés Gil"}]"#)
        .fill("copies", r#"["4",{"id":"6","label":"Pedro <Ana>"},"3"]"#)
        .fill("note", "too long")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["note must be at most 3 characters long."])
        .assert_text("customer-shown", "")
        .assert_value("form:customer", "2")
        .assert_value("form:copies", "4, 6, 3");
    assert_eq!(chips(&tester, "form:customer"), chosen(&[("2", "Andrés Gil")]));
    assert_eq!(
        chips(&tester, "form:copies"),
        chosen(&[("4", "Luis Mora"), ("6", "Pedro <Ana>"), ("3", "3")]),
        "the label the form sent, else that of the state's choice, else the key"
    );
    tester.assert_not_contains("<Ana>");
}

#[tokio::test]
async fn a_disabled_auto_complete_disables_its_input_and_its_box_and_takes_no_event() {
    let mut tester = invoice().await;
    tester
        .form("form")
        .fill("customer", "1")
        .fill("copies", "")
        .submit_with("save")
        .await;

    tester.click("lock").await;
    tester.assert_updated("form:customer");
    let customer = written(&tester, "form:customer");
    assert!(
        customer.starts_with(r#"<div class="antilia-autocomplete antilia-autocomplete-disabled" "#),
        "{customer}"
    );
    assert!(
        customer.contains(r#"name="customer" value="1" disabled="" aria-required="true" "#),
        "{customer}"
    );
    assert!(
        customer.contains(r#"placeholder="" hidden="" disabled=""></div>"#),
        "{customer}"
    );
    assert!(
        customer.contains(r#"<span class="antilia-chip-text">Ana Pérez</span></span>"#),
        "a chip without its x: {customer}"
    );
    assert!(!customer.contains("antilia-chip-remove"), "{customer}");
    assert!(
        !customer.contains("data-bails-on-change"),
        "it takes no change: {customer}"
    );

    // The form leaves it out, as the browser does a disabled field.
    tester.form("form").fill("copies", "2").submit_with("save").await;
    tester
        .assert_text("customer-shown", "Ana Pérez")
        .assert_text("changes", "0");
}

#[tokio::test]
async fn the_form_works_without_the_client_with_the_keys_typed() {
    let mut tester = invoice().await;
    tester.set_javascript(false);

    tester
        .form("form")
        .fill("customer", " 3 ")
        .fill("copies", "1, 2")
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("customer-shown", "Juana Ríos")
        .assert_text("copies-shown", "Ana Pérez, Andrés Gil")
        .assert_value("form:copies", "1, 2");
}

/// The states the server writes, each with a fixture of the contract and the auto-complete of the page that is it;
/// the others are the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str); 9] = [
    ("empty", "empty.html", "#customer"),
    ("one-chosen", "one-chosen.html", "#chosen"),
    ("several", "several.html", "#copies"),
    ("written", "written.html", "#tags"),
    ("disabled", "disabled.html", "#locked"),
    ("no-script", "no-script.html", "#copies"),
    ("pick", "pick.html", "#find"),
    ("search", "search.html", "#query"),
    ("templated", "templated.html", "#contact"),
];

/// The states the module leaves the auto-completes in.
const SHOWN: [&str; 7] = [
    "searching",
    "open",
    "no-match",
    "written-open",
    "search-open",
    "templated-open",
    "tooltip",
];

async fn contract_page() -> String {
    let mut tester = tester();
    tester.start::<ContractPage>(()).await;
    tester.html().to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("autocomplete");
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
                SHOWN.contains(&state.as_str()) || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn an_auto_complete_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("autocomplete");
    let html = contract_page().await;
    let check = |page: &str, state: &str, name: &str, element: &str| {
        markup_contract::check(&contract, state, name, page, element)
    };

    assert_eq!(
        check(
            &html.replacen(
                r#"data-active-class="antilia-autocomplete-active""#,
                r#"data-antilia-options="{}""#,
                1
            ),
            "empty",
            "empty.html",
            "#customer"
        )[..2],
        [
            "root has no data-active-class",
            "root has data-antilia-options, which the contract does not name",
        ]
    );
    assert!(
        check(
            &html.replacen(r#"data-id="7""#, r#"data-id="8""#, 1),
            "one-chosen",
            "one-chosen.html",
            "#chosen"
        )
        .iter()
        .any(|problem| problem.contains(r#""data-id": "8""#)),
        "a chip the fixture has not"
    );
    assert!(
        check(
            &html.replacen("<li>wicket</li>", "<li>wicket!</li>", 1),
            "written",
            "written.html",
            "#tags"
        )
        .iter()
        .any(|problem| problem.contains("wicket!")),
        "a suggestion the fixture has not"
    );
}
