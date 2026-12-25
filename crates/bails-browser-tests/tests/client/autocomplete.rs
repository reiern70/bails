//! The auto-completes of Advanced Widgets, drawn by the server with Bails' own module (#229), in a browser: one search
//! for what is typed fast, and none under the minimum; an answer to what was typed before, dropped; the status while
//! it searches and when nothing matches; an answer that fails, which shows no list; the keys that move in the list,
//! choose and close it, and Tab that goes on; a label that gives the box the focus and its name; the parts of the
//! labels that match marked, without case or accents, and the labels written as text; the pointer, and a press outside;
//! the chips of an auto-complete of several, their x and Backspace; only the hidden `<input>` sent; a change the server
//! refuses, and a key edited into the page, which it never takes; an update while the list is open; Escape in a
//! dialog; the list that opens above when there is no room below; ArrowDown in the empty box of a minimum of 0, and a
//! choice that sends the form; a find bar, empty again with the focus once the server has its choice; a search box,
//! whose text the choices only complete; a change of a page whose state expired; and the page
//! without scripts, where the `<input>` is the field, though a drop-down's style sheets came first. The states the
//! module leaves an auto-complete in, chips too, are those of the contract of `@antilia/rendered` (#400).

use std::time::Duration;

use antilia_widgets::{
    Autocomplete, AutocompleteAction, Chips, ChoiceProvider, Dialog, DialogState, Dropdown, FindAutocomplete,
    MultiAutocomplete, SearchAutocomplete, WidgetTextsExt, WidgetsExt,
};
use axum::Router;
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, Error, ErrorKind, EventContext, ExpiredPages, Form, Handle, Label,
    Link, Mode, Page, PageContext, Result, Texts, TrustedHtml, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path, eventually};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::board::Forgetful;
use crate::markup_contract;

const FORM_GUEST: Handle = Handle::new();
const SAID: Handle = Handle::new();

#[template("autocomplete_page.html")]
struct AutocompleteView;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Person {
    id: u32,
    name: String,
}

/// The people: some with accents, one whose name needs escaping, two the slow search finds, and thirty members.
fn people() -> Vec<Person> {
    let named = [
        "Ana Pérez",
        "Andrés Gil",
        "Diana Vega",
        "Fernando Díaz",
        "Juana Ríos",
        "Mariana Paz",
        "Santiago León",
        "Eduardo Lima",
        r#"Tom & <Jerry> "T""#,
        "Sloane Ray",
        "Slater Bo",
    ]
    .map(str::to_owned);
    let members = (1..=30).map(|number| format!("Member {number:02}"));
    named
        .into_iter()
        .chain(members)
        .enumerate()
        .map(|(at, name)| Person {
            id: at as u32 + 1,
            name,
        })
        .collect()
}

/// The people whose names hold what was typed, regardless of case and accents; `sl` takes a while, and `boom` fails.
struct People;

fn folded(text: &str) -> String {
    text.to_lowercase()
        .replace(['á', 'à'], "a")
        .replace('é', "e")
        .replace('í', "i")
        .replace('ó', "o")
        .replace('ú', "u")
}

impl<S: Sync> ChoiceProvider<S> for People {
    type Choice = Person;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Person>>> {
        Box::pin(async move {
            if term == "boom" {
                return Err(Error::new(ErrorKind::Internal, "the search failed"));
            }
            if term == "sl" {
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
            let term = folded(term);
            Ok(people()
                .into_iter()
                .filter(|person| folded(&person.name).contains(&term))
                .take(max)
                .collect())
        })
    }

    fn key(&self, person: &Person) -> String {
        person.id.to_string()
    }

    fn label(&self, person: &Person) -> String {
        person.name.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Person>> {
        Box::pin(async move { people().into_iter().find(|person| person.id.to_string() == key) })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Visit {
    /// A drop-down's, in a form of its own before the auto-completes, so that the page asks for its style sheets first.
    room: String,
    guest: Option<Person>,
    companions: Vec<Person>,
    host: Option<Person>,
    bottom: Option<Person>,
    pick: Option<Person>,
    dialog: DialogState,
    /// Whether the guest is disabled: the server refuses its change, though the page still sends it.
    locked: bool,
    /// What happened last.
    said: String,
}

fn names(people: &[Person]) -> String {
    people
        .iter()
        .map(|person| person.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn name(person: Option<&Person>) -> &str {
    person.map_or("", |person| person.name.as_str())
}

struct AutocompletePage;

impl Page for AutocompletePage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit::default())
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(AutocompleteView {
            lock: Link::new(|visit: &mut Visit, cx| {
                visit.locked = true;
                cx.keep_page();
            }),
            again: Link::new(|_: &mut Visit, cx| cx.add(&FORM_GUEST)),
            open: Link::new(|visit: &mut Visit, cx| visit.dialog.open(cx, "dialog")),
            said: Label::new(|visit: &Visit| visit.said.clone()).handle(SAID),
            first: Form::new(autocomplete_view::First {
                room: Dropdown::new(lens!(Visit => room), |_: &Visit| {
                    ["Single", "Double"].map(str::to_owned).to_vec()
                }),
            }),
            form: Form::new(autocomplete_view::Form {
                guest: Autocomplete::new(lens!(Visit => guest), People)
                    .on_update("change", |visit: &mut Visit, cx| {
                        visit.said = format!("guest {}", name(visit.guest.as_ref()));
                        cx.add(&SAID);
                    })
                    .enabled_when(|visit: &Visit| !visit.locked)
                    .handle(FORM_GUEST),
                companions: MultiAutocomplete::new(lens!(Visit => companions), People)
                    .max_choices(20)
                    .on_update("change", |visit: &mut Visit, cx| {
                        visit.said = format!("companions {}", names(&visit.companions));
                        cx.add(&SAID);
                    }),
                host: Autocomplete::new(lens!(Visit => host), People).configure(|options| options.min_length = Some(2)),
                send: Button::new(|visit: &mut Visit, _| {
                    visit.said = format!(
                        "sent {} / {} / {}",
                        name(visit.guest.as_ref()),
                        names(&visit.companions),
                        name(visit.host.as_ref())
                    );
                }),
                bottom: Autocomplete::new(lens!(Visit => bottom), People),
            }),
            dialog: Dialog::new(lens!(Visit => dialog)).with_children(autocomplete_view::Dialog {
                inner: Form::new(autocomplete_view::dialog::Inner {
                    pick: Autocomplete::new(lens!(Visit => pick), People),
                }),
            }),
        })
    }
}

#[template("autocomplete_options.html")]
struct OptionsView;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    every: Option<Person>,
    query: String,
    contact: Option<Person>,
    said: String,
}

/// A page whose auto-complete lists its first choices for the empty box, and whose choice sends the form; a find bar;
/// and a search box.
struct OptionsPage;

impl Page for OptionsPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OptionsView {
            said: Label::new(|order: &Order| order.said.clone()).handle(SAID),
            form: Form::new(options_view::Form {
                every: Autocomplete::new(lens!(Order => every), People)
                    .max_choices(3)
                    .submit_on_choose()
                    .configure(|options| options.min_length = Some(0)),
                find: FindAutocomplete::new(
                    People,
                    |order: &mut Order, person: Person, cx: &mut EventContext<'_>| {
                        order.said = format!("picked {}", person.name);
                        cx.add(&SAID);
                    },
                ),
                query: SearchAutocomplete::new(lens!(Order => query), People).on_choose(
                    |order: &mut Order, person: Person, cx: &mut EventContext<'_>| {
                        order.said = format!("chose {} as {}", person.name, order.query);
                        cx.add(&SAID);
                    },
                ),
                contact: Autocomplete::new(lens!(Order => contact), People)
                    .row(TrustedHtml::trust("{{@labelMatch}} <small>#{{@id}}</small>"))
                    .action(AutocompleteAction::new("mail", TrustedHtml::trust("✉")).label("Write to {0}"))
                    .action(
                        AutocompleteAction::new("info", TrustedHtml::trust("ⓘ"))
                            .label("About {0}")
                            .tooltip(TrustedHtml::trust("<b>{{@label}}</b> is number {{@index}}")),
                    )
                    .on_action(|order: &mut Order, action: &str, person, cx: &mut EventContext<'_>| {
                        order.said = format!("{action} {}", person.name);
                        cx.add(&SAID);
                    }),
                send: Button::new(|order: &mut Order, _| {
                    order.said = format!("sent {} / {}", name(order.every.as_ref()), order.query);
                }),
            }),
        })
    }
}

#[template("autocomplete_contract.html")]
struct ContractView;

/// The customers of the contract's fixtures, whose names hold what was typed; `sl` takes a while.
struct Customers;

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

/// The customers' names, their ids from 1.
const CUSTOMERS: [&str; 7] = [
    "Ana Pérez",
    "Andrés Gil",
    "Juana Ríos",
    "Luis Mora",
    "Mariana Paz",
    "Pedro Ana",
    r#"Tom & <Jerry> "T""#,
];

impl<S: Sync> ChoiceProvider<S> for Customers {
    type Choice = Person;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Person>>> {
        Box::pin(async move {
            if term == "sl" {
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
            Ok((1..)
                .zip(CUSTOMERS)
                .filter(|(_, name)| name.to_lowercase().contains(&term.to_lowercase()))
                .map(|(id, name)| Person {
                    id,
                    name: name.to_owned(),
                })
                .take(max)
                .collect())
        })
    }

    fn key(&self, person: &Person) -> String {
        person.id.to_string()
    }

    fn label(&self, person: &Person) -> String {
        person.name.clone()
    }

    fn choice<'a>(&'a self, _key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Person>> {
        Box::pin(async move { None })
    }

    fn field(&self, person: &Person, name: &str) -> Option<String> {
        match name {
            "city" => CITIES.get(person.id as usize - 1).map(|city| (*city).to_owned()),
            "email" => Some(format!("customer{}@example.com", person.id)),
            _ => None,
        }
    }
}

/// The choices of the auto-completes of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Copies {
    customer: Option<Person>,
    tags: Vec<String>,
    query: String,
    contact: Option<Person>,
}

/// A page whose auto-completes have the values of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Copies;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Copies> {
        Ok(Copies {
            tags: vec!["rust".into()],
            query: "ana".into(),
            ..Copies::default()
        })
    }

    fn build(_copies: &Copies) -> Box<dyn Component<Copies>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                customer: Autocomplete::new(lens!(Copies => customer), Customers)
                    .required()
                    .max_choices(20),
                tags: Chips::new(lens!(Copies => tags))
                    .suggestions(|_: &Copies| ["rust", "wicket", "Café & <tea>", "Ánimo"].map(str::to_owned).to_vec()),
                query: SearchAutocomplete::new(lens!(Copies => query), Customers).max_choices(20),
                contact: Autocomplete::new(lens!(Copies => contact), Customers)
                    .max_choices(20)
                    .row(TrustedHtml::trust("{{@labelMatch}} <small>{{city}}</small>"))
                    .action(
                        AutocompleteAction::new("info", TrustedHtml::trust("ⓘ"))
                            .label("About {0}")
                            .tooltip(TrustedHtml::trust("<strong>{{@label}}</strong> {{email}}")),
                    )
                    .action(AutocompleteAction::new("mail", TrustedHtml::trust("✉")).label("Write to {0}")),
            }),
        })
    }
}

/// Serves the page of the auto-completes, with a store that forgets when told.
async fn serve(store: &Forgetful) -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<AutocompletePage>("/autocomplete")
        .mount::<OptionsPage>("/autocomplete-options")
        .mount::<ContractPage>("/autocompletes")
        .widgets()
        .texts(texts)
        .store(store.clone())
        .expired_pages(ExpiredPages::Recreate { notice: false })
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// Serves the page of the auto-completes, and opens it once its auto-completes started.
async fn page(store: &Forgetful) -> (Server, Browser, Tab) {
    let server = serve(store).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/autocomplete")).await;
    started(&tab).await;
    (server, browser, tab)
}

/// Waits until the client and the module started: every auto-complete's `<input>` is hidden from the reader.
async fn started(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         [...document.querySelectorAll('input.antilia-autocomplete-native')]\
         .every((input) => input.getAttribute('aria-hidden') === 'true')",
    )
    .await;
}

/// The id of the box to type in of the auto-complete at `path`.
fn text(path: &str) -> String {
    format!("bails-{path}-control-text")
}

/// The id of the `<input>` of the auto-complete at `path`.
fn input(path: &str) -> String {
    format!("bails-{path}-control")
}

/// The id of the listbox's option at `index` of the auto-complete at `path`.
fn option(path: &str, index: usize) -> String {
    format!("bails-{path}-control-option-{index}")
}

/// The JavaScript expression of the element of id `id`.
fn element(id: &str) -> String {
    format!("document.getElementById({id:?})")
}

/// The JavaScript expression of the menu of the auto-complete at `path`: the one around the listbox its box controls.
fn menu(path: &str) -> String {
    format!(
        "document.getElementById({}.getAttribute('aria-controls')).closest('.antilia-autocomplete-menu')",
        element(&text(path))
    )
}

/// The JavaScript expression of whether the list of the auto-complete at `path` is open: its box says so and its menu
/// is shown in the top layer.
fn open(path: &str) -> String {
    format!(
        "({}.getAttribute('aria-expanded') === 'true' && {}.matches(':popover-open'))",
        element(&text(path)),
        menu(path)
    )
}

/// The JavaScript expression of whether the list of the auto-complete at `path` is closed, and its menu hidden.
fn closed(path: &str) -> String {
    format!(
        "(() => {{ const menu = {}; return {}.getAttribute('aria-expanded') === 'false' && menu.hidden && \
         !menu.matches(':popover-open'); }})()",
        menu(path),
        element(&text(path))
    )
}

/// The JavaScript expression of the id of the active option of the auto-complete at `path`, as its box says it.
fn active(path: &str) -> String {
    format!("{}.getAttribute('aria-activedescendant')", element(&text(path)))
}

/// The JavaScript expression of the texts of the options the list of the auto-complete at `path` shows.
fn shown(path: &str) -> String {
    format!(
        "[...{}.querySelectorAll('[role=\"option\"]')].map((option) => option.textContent)",
        menu(path)
    )
}

/// The JavaScript expression of what the status of the auto-complete at `path` says, or null while it is hidden.
fn status(path: &str) -> String {
    format!(
        "(() => {{ const status = {}.querySelector('.antilia-autocomplete-status'); \
         return status.hidden ? null : status.textContent; }})()",
        menu(path)
    )
}

/// Waits until `condition` holds; when it does not in time, the failure says where the focus was, what the
/// auto-complete at `path` showed and what the page said.
async fn until(tab: &Tab, path: &str, condition: &str) {
    let state = format!(
        "JSON.stringify({{ focused: document.activeElement?.id || document.activeElement?.className || \
         document.activeElement?.localName, text: {0}.value, expanded: {0}.getAttribute('aria-expanded'), \
         popover: {1}.matches(':popover-open'), hidden: {1}.hidden, options: {2}, status: {3}, \
         said: typeof byPath === 'function' ? byPath('said')?.textContent : null, \
         busy: document.documentElement.className }})",
        element(&text(path)),
        menu(path),
        shown(path),
        status(path)
    );
    let last = std::sync::Mutex::new(String::new());
    eventually(
        condition,
        || async {
            let (holds, seen): (bool, String) = tab.eval(&format!("[!!({condition}), {state}]")).await;
            *last.lock().expect("no test panicked holding it") = seen;
            holds.then_some(())
        },
        || format!("the page showed {}", last.lock().expect("no test panicked holding it")),
    )
    .await;
}

/// Waits until the list of the auto-complete at `path` is open.
async fn opened(tab: &Tab, path: &str) {
    until(tab, path, &open(path)).await;
}

/// Waits until the list of the auto-complete at `path` is closed.
async fn shut(tab: &Tab, path: &str) {
    until(tab, path, &closed(path)).await;
}

/// Waits until the list of the auto-complete at `path` is open and shows `options`.
async fn showing(tab: &Tab, path: &str, options: &[&str]) {
    let wanted = serde_json::to_string(options).expect("texts are JSON");
    until(
        tab,
        path,
        &format!("{} && JSON.stringify({}) === {wanted:?}", open(path), shown(path)),
    )
    .await;
}

/// The JavaScript expression of the id of the element that has the focus.
const FOCUSED: &str = "document.activeElement?.id ?? ''";

/// Waits until the label `said` shows `text`.
async fn said(tab: &Tab, text: &str) {
    tab.wait_for(&format!("byPath('said').textContent === {text:?}")).await;
}

/// The texts of the chips of the auto-complete at `path`.
async fn chips(tab: &Tab, path: &str) -> Vec<String> {
    tab.eval(&format!(
        "[...{}.closest('.antilia-autocomplete-field').querySelectorAll('.antilia-chip-text')]\
         .map((text) => text.textContent)",
        element(&text(path))
    ))
    .await
}

/// Presses Enter on the x of the chip of the auto-complete at `path`, as the keyboard does.
async fn press_on_x(tab: &Tab, path: &str) {
    tab.run(&format!(
        "document.getElementById({:?}).querySelector('.antilia-autocomplete-field .antilia-chip-remove').focus()",
        format!("bails-{path}")
    ))
    .await;
    tab.press("Enter").await;
}

/// The JavaScript expression of whether the chips of the auto-complete at `path` show `labels`.
fn chipped(path: &str, labels: &[&str]) -> String {
    format!(
        "JSON.stringify([...{}.closest('.antilia-autocomplete-field').querySelectorAll('.antilia-chip-text')]\
         .map((text) => text.textContent)) === {:?}",
        element(&text(path)),
        serde_json::to_string(labels).expect("texts are JSON")
    )
}

/// What the page asked the resource of the auto-complete at `path` to search, in order.
fn searches(server: &Server, path: &str) -> Vec<String> {
    let resource = format!("r={path}.choices");
    server
        .exchanges()
        .into_iter()
        .filter_map(|exchange| {
            let (_, query) = exchange.uri.split_once('?')?;
            let decoded: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
            let asks = query.split('&').any(|pair| pair == resource)
                || decoded
                    .iter()
                    .any(|(name, value)| name == "r" && *value == format!("{path}.choices"));
            asks.then(|| {
                decoded
                    .into_iter()
                    .find(|(name, _)| name == "term")
                    .map(|(_, term)| term)
                    .unwrap_or_default()
            })
        })
        .collect()
}

/// The JavaScript statement that puts `value` into the box of the auto-complete at `path` at once, as typed.
fn typed(path: &str, value: &str) -> String {
    format!(
        "(() => {{ const box = {}; box.value = {value:?}; box.dispatchEvent(new Event('input', {{ bubbles: true }})); }})()",
        element(&text(path))
    )
}

/// The fields the Ajax requests sent, without the client's own.
fn sent(server: &Server) -> Vec<Vec<(String, String)>> {
    server
        .ajax()
        .into_iter()
        .map(|exchange| {
            exchange
                .fields
                .into_iter()
                .filter(|(name, _)| !name.starts_with("bails-"))
                .collect()
        })
        .collect()
}

fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_move_in_the_list_choose_and_close_it_and_tab_goes_on() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    // The label gives the box the focus, and its name.
    tab.click("#guest-label").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:guest"))).await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-labelledby')",
            element(&text("form:guest"))
        ))
        .await,
        "guest-label"
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-label')",
            element(&text("form:companions"))
        ))
        .await,
        "Companions",
        "a label around the auto-complete names it by its own text"
    );

    // What is typed fast is searched once, as the user rests.
    tab.run(&format!("{}; {}", typed("form:guest", "a"), typed("form:guest", "an")))
        .await;
    showing(
        &tab,
        "form:guest",
        &[
            "Ana Pérez",
            "Andrés Gil",
            "Diana Vega",
            "Fernando Díaz",
            "Juana Ríos",
            "Mariana Paz",
            "Santiago León",
            "Sloane Ray",
        ],
    )
    .await;
    assert_eq!(searches(&server, "form:guest"), ["an"]);
    assert_eq!(tab.eval::<String>(&active("form:guest")).await, option("form:guest", 0));

    // ArrowDown and ArrowUp move the active choice; Enter chooses it, and the x of its chip takes the focus.
    tab.press("ArrowDown").await;
    assert_eq!(tab.eval::<String>(&active("form:guest")).await, option("form:guest", 1));
    tab.press("ArrowUp").await;
    tab.press("ArrowUp").await;
    assert_eq!(tab.eval::<String>(&active("form:guest")).await, option("form:guest", 0));
    tab.press("Enter").await;
    said(&tab, "guest Ana Pérez").await;
    shut(&tab, "form:guest").await;
    assert_eq!(chips(&tab, "form:guest").await, ["Ana Pérez"]);
    assert!(
        tab.eval::<bool>(&format!("{}.hidden", element(&text("form:guest"))))
            .await
    );
    assert!(
        tab.eval::<bool>("document.activeElement.classList.contains('antilia-chip-remove')")
            .await
    );
    assert_eq!(
        tab.value(&by_id(&input("form:guest"))).await,
        r#"[{"id":"1","label":"Ana Pérez"}]"#
    );

    // Enter on the x takes the choice out, and the box is back with the focus.
    tab.press("Enter").await;
    said(&tab, "guest ").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:guest"))).await;
    assert!(chips(&tab, "form:guest").await.is_empty());

    // Nothing matches: the status says so, and Enter chooses nothing; Escape closes the list and keeps the text.
    tab.type_text("zz").await;
    opened(&tab, "form:guest").await;
    until(
        &tab,
        "form:guest",
        &format!("{} === 'No matches'", status("form:guest")),
    )
    .await;
    assert_eq!(tab.eval::<Option<String>>(&active("form:guest")).await, None);
    tab.press("Enter").await;
    assert!(tab.eval::<bool>(&open("form:guest")).await, "Enter chooses nothing");
    tab.press("Escape").await;
    shut(&tab, "form:guest").await;
    assert_eq!(tab.eval::<String>("document.activeElement.value").await, "zz");

    // Under one character, nothing is searched, and the list is closed.
    tab.press("Backspace").await;
    tab.press("Backspace").await;
    shut(&tab, "form:guest").await;

    // ArrowDown searches again what is typed, and Tab closes the list without a choice and goes on.
    tab.type_text("mar").await;
    showing(&tab, "form:guest", &["Mariana Paz"]).await;
    tab.press("Escape").await;
    shut(&tab, "form:guest").await;
    tab.press("ArrowDown").await;
    showing(&tab, "form:guest", &["Mariana Paz"]).await;
    tab.press("Tab").await;
    shut(&tab, "form:guest").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:companions")))
        .await;
    assert!(chips(&tab, "form:guest").await.is_empty());

    // Each change sent the auto-complete's <input>; the box's own events, as the change of what was typed in it as the
    // focus left it, were never the auto-complete's.
    assert_eq!(
        sent(&server),
        [
            fields(&[("guest", r#"[{"id":"1","label":"Ana Pérez"}]"#)]),
            fields(&[("guest", "")]),
        ]
    );
    let terms = searches(&server, "form:guest");
    assert!(!terms.iter().any(String::is_empty), "{terms:?}");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn arrow_down_in_the_empty_box_lists_the_first_choices_and_a_choice_sends_the_form() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/autocomplete-options")).await;
    started(&tab).await;

    tab.click(&by_id(&text("form:every"))).await;
    tab.press("ArrowDown").await;
    showing(&tab, "form:every", &["Ana Pérez", "Andrés Gil", "Diana Vega"]).await;
    assert_eq!(searches(&server, "form:every"), [""]);

    tab.press("ArrowDown").await;
    tab.press("Enter").await;
    said(&tab, "sent Andrés Gil / ").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_find_bar_tells_the_server_its_choice_and_is_empty_again_with_the_focus() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/autocomplete-options")).await;
    started(&tab).await;

    tab.click(&by_id(&text("form:find"))).await;
    tab.type_text("vega").await;
    showing(&tab, "form:find", &["Diana Vega"]).await;
    tab.press("Enter").await;
    said(&tab, "picked Diana Vega").await;
    shut(&tab, "form:find").await;
    assert_eq!(
        sent(&server).last(),
        Some(&fields(&[("find", r#"[{"id":"3","label":"Diana Vega"}]"#)]))
    );
    assert_eq!(tab.eval::<String>(FOCUSED).await, text("form:find"));
    assert_eq!(tab.value(&by_id(&text("form:find"))).await, "");
    assert_eq!(tab.value(&by_id(&input("form:find"))).await, "");
    assert!(chips(&tab, "form:find").await.is_empty());

    tab.type_text("lima").await;
    showing(&tab, "form:find", &["Eduardo Lima"]).await;
    tab.click(&by_id(&option("form:find", 0))).await;
    said(&tab, "picked Eduardo Lima").await;
    assert_eq!(tab.value(&by_id(&text("form:find"))).await, "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_search_box_sends_the_text_typed_which_a_choice_only_completes() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/autocomplete-options")).await;
    started(&tab).await;
    let query = by_id(&text("form:query"));

    // No choice is active until a key reaches one; Up above the first and Escape bring the text typed back.
    tab.click(&query).await;
    tab.type_text("dia").await;
    showing(&tab, "form:query", &["Diana Vega", "Fernando Díaz"]).await;
    assert_eq!(tab.eval::<Option<String>>(&active("form:query")).await, None);
    tab.press("ArrowDown").await;
    assert_eq!(tab.value(&query).await, "Diana Vega");
    tab.press("ArrowDown").await;
    assert_eq!(tab.value(&query).await, "Fernando Díaz");
    tab.press("ArrowUp").await;
    tab.press("ArrowUp").await;
    assert_eq!(tab.value(&query).await, "dia");
    tab.press("ArrowDown").await;
    tab.press("Escape").await;
    assert_eq!(tab.value(&query).await, "dia");
    assert_eq!(tab.value(&by_id(&input("form:query"))).await, "dia");

    // Enter with no choice reached sends the form, with the text typed.
    tab.press("Enter").await;
    said(&tab, "sent  / dia").await;

    // A choice puts its label in the box, and the form sends it.
    tab.click(&by_id(&text("form:query"))).await;
    tab.run(&format!("{}.select()", element(&text("form:query")))).await;
    tab.type_text("vega").await;
    showing(&tab, "form:query", &["Diana Vega"]).await;
    tab.click(&by_id(&option("form:query", 0))).await;
    shut(&tab, "form:query").await;
    said(&tab, "chose Diana Vega as Diana Vega").await;
    assert_eq!(
        sent(&server).last(),
        Some(&fields(&[("query", "Diana Vega"), ("antilia-chosen", "3")]))
    );
    assert_eq!(tab.value(&by_id(&text("form:query"))).await, "Diana Vega");
    assert_eq!(tab.value(&by_id(&input("form:query"))).await, "Diana Vega");
    tab.press("Enter").await;
    said(&tab, "sent  / Diana Vega").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_answer_to_what_was_typed_before_is_dropped_and_one_that_fails_shows_no_list() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    // "sl" takes a while: the status says it searches.
    tab.click(&by_id(&text("form:guest"))).await;
    tab.run(&typed("form:guest", "sl")).await;
    until(
        &tab,
        "form:guest",
        &format!("{} === 'Searching…'", status("form:guest")),
    )
    .await;
    assert!(tab.eval::<bool>(&open("form:guest")).await);

    // "slo" answers first; the answer to "sl", which comes later, is dropped.
    tab.type_text("o").await;
    showing(&tab, "form:guest", &["Sloane Ray"]).await;
    assert_eq!(tab.eval::<Option<String>>(&status("form:guest")).await, None);
    tokio::time::sleep(Duration::from_millis(1800)).await;
    assert_eq!(tab.eval::<Vec<String>>(&shown("form:guest")).await, ["Sloane Ray"]);
    assert_eq!(searches(&server, "form:guest"), ["sl", "slo"]);

    // A search that fails shows no list.
    tab.run(&typed("form:guest", "boom")).await;
    eventually(
        "the failed search",
        || async {
            searches(&server, "form:guest")
                .contains(&"boom".to_owned())
                .then_some(())
        },
        || format!("{:?}", searches(&server, "form:guest")),
    )
    .await;
    shut(&tab, "form:guest").await;
    assert_eq!(tab.eval::<String>("document.activeElement.value").await, "boom");
    assert!(sent(&server).is_empty(), "a search changes nothing");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_pointer_chooses_under_the_field_with_the_matches_marked_and_a_press_outside_closes_the_list() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    // One character is under the minimum of two.
    tab.click(&by_id(&text("form:host"))).await;
    tab.type_text("d").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(searches(&server, "form:host").is_empty());
    assert!(tab.eval::<bool>(&closed("form:host")).await);

    tab.type_text("i").await;
    showing(&tab, "form:host", &["Diana Vega", "Fernando Díaz"]).await;
    let [field_left, field_bottom, menu_left, menu_top]: [f64; 4] = tab
        .eval(&format!(
            "(() => {{ const field = {0}.closest('.antilia-autocomplete-field').getBoundingClientRect(); \
             const menu = {1}.getBoundingClientRect(); \
             return [field.left, field.bottom, menu.left, menu.top]; }})()",
            element(&text("form:host")),
            menu("form:host")
        ))
        .await;
    assert!((menu_left - field_left).abs() < 1.0, "{menu_left} under {field_left}");
    assert!(
        (menu_top - field_bottom - 4.0).abs() < 1.0,
        "{menu_top} 4 pixels under {field_bottom}"
    );
    // The matches are marked regardless of case and accents.
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[...{}.querySelectorAll('mark.antilia-autocomplete-match')].map((mark) => mark.textContent)",
            menu("form:host")
        ))
        .await,
        ["Di", "Dí"]
    );

    tab.hover(&by_id(&option("form:host", 1))).await;
    tab.wait_for(&format!(
        "{}.classList.contains('antilia-autocomplete-active')",
        element(&option("form:host", 1))
    ))
    .await;
    assert_eq!(tab.eval::<String>(&active("form:host")).await, option("form:host", 1));
    tab.click(&by_id(&option("form:host", 1))).await;
    shut(&tab, "form:host").await;
    assert_eq!(chips(&tab, "form:host").await, ["Fernando Díaz"]);
    assert_eq!(
        tab.value(&by_id(&input("form:host"))).await,
        r#"[{"id":"4","label":"Fernando Díaz"}]"#
    );
    assert!(server.ajax().is_empty(), "an auto-complete without Ajax sends nothing");

    // A label that needs escaping is written as text.
    tab.click(&by_id(&text("form:companions"))).await;
    tab.type_text("jer").await;
    showing(&tab, "form:companions", &[r#"Tom & <Jerry> "T""#]).await;
    assert_eq!(
        tab.eval::<usize>(&format!("{}.querySelectorAll('jerry').length", menu("form:companions")))
            .await,
        0
    );
    tab.click("#outside").await;
    shut(&tab, "form:companions").await;
    assert_eq!(tab.eval::<String>(FOCUSED).await, "outside");

    // The form sends what the auto-completes hold, and nothing of their boxes.
    tab.click(&by_id(&text("form:guest"))).await;
    tab.type_text("vega").await;
    showing(&tab, "form:guest", &["Diana Vega"]).await;
    tab.click(&by_id(&option("form:guest", 0))).await;
    said(&tab, "guest Diana Vega").await;
    let before = server.ajax().len();
    tab.click(&by_path("form:send")).await;
    said(&tab, "sent Diana Vega /  / Fernando Díaz").await;
    let send = server.wait_for_answers(before + 1).await.pop().expect("the send");
    let names: Vec<&str> = send
        .fields
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !name.starts_with("bails-"))
        .collect();
    assert_eq!(
        names,
        ["guest", "companions", "host", "bottom", "send"],
        "{:?}",
        send.fields
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_chips_x_and_backspace_leave_choices_out_and_the_list_of_several_leaves_out_those_chosen() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    tab.click(&by_id(&text("form:companions"))).await;
    tab.type_text("an").await;
    opened(&tab, "form:companions").await;
    tab.press("Enter").await;
    said(&tab, "companions Ana Pérez").await;
    shut(&tab, "form:companions").await;
    assert_eq!(tab.eval::<String>(FOCUSED).await, text("form:companions"));
    assert_eq!(tab.eval::<String>("document.activeElement.value").await, "");

    // The list leaves out what is chosen; PageDown and PageUp move by ten.
    tab.type_text("an").await;
    showing(
        &tab,
        "form:companions",
        &[
            "Andrés Gil",
            "Diana Vega",
            "Fernando Díaz",
            "Juana Ríos",
            "Mariana Paz",
            "Santiago León",
            "Sloane Ray",
        ],
    )
    .await;
    tab.click(&by_id(&option("form:companions", 0))).await;
    said(&tab, "companions Ana Pérez, Andrés Gil").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:companions")))
        .await;
    tab.type_text("mem").await;
    until(
        &tab,
        "form:companions",
        &format!(
            "{} && {}.length === 20",
            open("form:companions"),
            shown("form:companions")
        ),
    )
    .await;
    tab.press("PageDown").await;
    assert_eq!(
        tab.eval::<String>(&active("form:companions")).await,
        option("form:companions", 10)
    );
    tab.press("PageDown").await;
    assert_eq!(
        tab.eval::<String>(&active("form:companions")).await,
        option("form:companions", 19)
    );
    tab.press("PageUp").await;
    assert_eq!(
        tab.eval::<String>(&active("form:companions")).await,
        option("form:companions", 9)
    );
    tab.press("Enter").await;
    said(&tab, "companions Ana Pérez, Andrés Gil, Member 10").await;

    // Backspace in the empty box leaves the last out; a chip's x leaves its own out.
    tab.press("Backspace").await;
    said(&tab, "companions Ana Pérez, Andrés Gil").await;
    tab.click(&format!(
        "{} .antilia-chip[data-id=\"1\"] .antilia-chip-remove",
        by_id("bails-form:companions")
    ))
    .await;
    said(&tab, "companions Andrés Gil").await;
    assert_eq!(chips(&tab, "form:companions").await, ["Andrés Gil"]);
    assert!(tab.eval::<bool>(&closed("form:companions")).await);
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.closest('.antilia-autocomplete-field').querySelector('.antilia-chip-remove').getAttribute('aria-label')",
            element(&text("form:companions"))
        ))
        .await,
        "Remove Andrés Gil"
    );
    assert_eq!(
        sent(&server).last(),
        Some(&fields(&[("companions", r#"[{"id":"2","label":"Andrés Gil"}]"#)]))
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_change_the_server_refuses_shows_the_choice_it_had() {
    let (server, browser, tab) = page(&Forgetful::default()).await;
    tab.click(&by_id(&text("form:guest"))).await;
    tab.type_text("gil").await;
    showing(&tab, "form:guest", &["Andrés Gil"]).await;
    tab.press("Enter").await;
    said(&tab, "guest Andrés Gil").await;

    // The server disables the auto-complete, which the page still shows: its change is refused, as the event of any
    // disabled component is, and it shows again what the server took last.
    let before = server.ajax().len();
    tab.click(&by_path("lock")).await;
    server.wait_for_answers(before + 1).await;
    press_on_x(&tab, "form:guest").await;
    let exchanges = server.wait_for_answers(before + 2).await;
    assert_eq!(exchanges[before + 1].field("guest"), Some(""));
    assert_eq!(exchanges[before + 1].status, Some(StatusCode::FORBIDDEN));
    until(&tab, "form:guest", &chipped("form:guest", &["Andrés Gil"])).await;
    assert_eq!(
        tab.value(&by_id(&input("form:guest"))).await,
        r#"[{"id":"2","label":"Andrés Gil"}]"#
    );
    assert_eq!(tab.text(&by_path("said")).await, "guest Andrés Gil");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_key_edited_into_the_input_is_never_taken() {
    let (server, browser, tab) = page(&Forgetful::default()).await;
    tab.run("window.marker = 'kept'").await;

    tab.run(&format!(
        "(() => {{ const input = {}; input.value = '[{{\"id\":\"99\",\"label\":\"Forged\"}}]'; \
         input.dispatchEvent(new Event('change', {{ bubbles: true }})); }})()",
        element(&input("form:guest"))
    ))
    .await;
    let exchanges = server.wait_for_answers(1).await;
    assert_eq!(exchanges[0].field("guest"), Some(r#"[{"id":"99","label":"Forged"}]"#));
    assert!(
        exchanges[0].answered("redirect").is_some(),
        "the field refuses it, and the page shows it as the server renders it: {:?}",
        exchanges[0].answer
    );
    tab.wait_for("window.marker === undefined").await;
    started(&tab).await;
    assert_eq!(tab.text(&by_path("said")).await, "", "the handler never ran");
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-invalid')",
            element(&input("form:guest"))
        ))
        .await,
        "true"
    );

    // The page shows the choice it was sent, which the user takes out for one of the provider's.
    assert_eq!(chips(&tab, "form:guest").await, ["Forged"]);
    press_on_x(&tab, "form:guest").await;
    said(&tab, "guest ").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:guest"))).await;
    tab.type_text("rios").await;
    showing(&tab, "form:guest", &["Juana Ríos"]).await;
    tab.press("Enter").await;
    said(&tab, "guest Juana Ríos").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_while_the_list_is_open_keeps_it_open_with_its_choices_and_its_active_one() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    tab.click(&by_id(&text("form:guest"))).await;
    tab.type_text("an").await;
    opened(&tab, "form:guest").await;
    tab.press("ArrowDown").await;
    let was = tab.eval::<String>(&active("form:guest")).await;
    let options = tab.eval::<Vec<String>>(&shown("form:guest")).await;
    let before = server.ajax().len();

    // The update comes by a link the page clicks, so the press does not close the list.
    tab.run("byPath('again').click()").await;
    server.wait_for_answers(before + 1).await;
    opened(&tab, "form:guest").await;
    assert_eq!(tab.eval::<String>(&active("form:guest")).await, was);
    assert_eq!(tab.eval::<Vec<String>>(&shown("form:guest")).await, options);
    assert_eq!(
        tab.eval::<String>(&format!("{}.value", element(&text("form:guest"))))
            .await,
        "an"
    );
    tab.wait_for(&format!("{FOCUSED} === {:?}", text("form:guest"))).await;
    tab.press("Enter").await;
    said(&tab, "guest Andrés Gil").await;
    shut(&tab, "form:guest").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn escape_in_a_dialog_closes_the_list_alone() {
    let (_server, browser, tab) = page(&Forgetful::default()).await;
    let dialog = "document.querySelector('#dialog > .modal-dialog-overlay')?.hidden === false";

    tab.click(&by_path("open")).await;
    tab.wait_for(dialog).await;
    started(&tab).await;
    tab.click(&by_id(&text("dialog:inner:pick"))).await;
    tab.type_text("an").await;
    opened(&tab, "dialog:inner:pick").await;
    tab.press("Escape").await;
    shut(&tab, "dialog:inner:pick").await;
    assert!(tab.eval::<bool>(dialog).await, "the dialog stays");
    assert_eq!(tab.eval::<String>(FOCUSED).await, text("dialog:inner:pick"));
    tab.press("Escape").await;
    tab.wait_for(
        "document.querySelector('#dialog > .modal-dialog-overlay') === null || \
                  document.querySelector('#dialog > .modal-dialog-overlay').hidden",
    )
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_list_opens_above_its_field_when_there_is_no_room_below() {
    let (_server, browser, tab) = page(&Forgetful::default()).await;
    let field = format!(
        "{}.closest('.antilia-autocomplete-field')",
        element(&text("form:bottom"))
    );

    // The page's policy refuses a style attribute: the spacer that puts the auto-complete below the window takes its
    // height through the CSSOM.
    tab.run("document.getElementById('spacer').style.height = '150vh'")
        .await;
    tab.run(&format!("{field}.scrollIntoView({{ block: 'end' }})")).await;
    tab.click(&by_id(&text("form:bottom"))).await;
    tab.type_text("a").await;
    opened(&tab, "form:bottom").await;
    let [field_top, menu_bottom]: [f64; 2] = tab
        .eval(&format!(
            "(() => {{ const field = {field}.getBoundingClientRect(); \
             const menu = {}.getBoundingClientRect(); return [field.top, menu.bottom]; }})()",
            menu("form:bottom")
        ))
        .await;
    assert!(
        (field_top - menu_bottom - 4.0).abs() < 1.0,
        "{menu_bottom} 4 pixels above {field_top}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_change_of_a_page_whose_state_expired_loads_it_again() {
    let store = Forgetful::default();
    let (server, browser, tab) = page(&store).await;
    tab.click(&by_id(&text("form:guest"))).await;
    tab.type_text("paz").await;
    showing(&tab, "form:guest", &["Mariana Paz"]).await;
    tab.run("window.marker = 'kept'").await;

    store.forget();
    tab.press("Enter").await;
    tab.wait_for("window.marker === undefined").await;
    started(&tab).await;
    let ajax = server.ajax();
    assert_eq!(
        ajax.last().and_then(|last| last.answer.clone()),
        Some(serde_json::json!({ "v": 1, "reload": true }))
    );
    assert_eq!(tab.value(&by_id(&input("form:guest"))).await, "");
    assert!(chips(&tab, "form:guest").await.is_empty());
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_input_is_the_field_the_form_sends() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/autocomplete")).await;

    let shows = |id: String| {
        format!(
            "(() => {{ const box = {}.getBoundingClientRect(); return box.width > 20 && box.height > 10; }})()",
            element(&id)
        )
    };
    // The drop-down before them asked for the style sheet of the widgets without script first; the auto-complete's own
    // still comes after its rule that hides the <input>.
    assert!(
        tab.eval::<bool>(&shows(input("first:room"))).await,
        "the drop-down's <select> shows"
    );
    assert!(tab.eval::<bool>(&shows(input("form:guest"))).await, "the <input> shows");
    assert!(!tab.eval::<bool>(&shows(text("form:guest"))).await, "the box does not");
    assert_eq!(
        tab.eval::<Option<String>>(&format!(
            "{}.getAttribute('aria-hidden')",
            element(&input("form:guest"))
        ))
        .await,
        None
    );
    // The user types the keys into the <input>s, and the form posts them.
    tab.run(&format!(
        "{}.value = '3'; {}.value = '1, 2'; {}.value = '7';",
        element(&input("form:guest")),
        element(&input("form:companions")),
        element(&input("form:host"))
    ))
    .await;
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === 'sent Diana Vega / Ana Pérez, Andrés Gil / Santiago León'",
        by_path("said")
    ))
    .await;
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}

/// The page's markup without the places the module gives the lists through the CSSOM, and without the scroll bars the
/// module of the scroll bars draws over them (#329).
async fn unplaced(tab: &Tab) -> String {
    tab.eval(
        "(() => { const page = document.documentElement.cloneNode(true); \
         for (const each of page.querySelectorAll('.antilia-autocomplete-menu, .antilia-autocomplete-list, \
         .antilia-autocomplete-tooltip')) { each.removeAttribute('style'); \
         each.classList.remove('antilia-autocomplete-tooltip-below'); } \
         for (const track of page.querySelectorAll('.antilia-scrollbar-track')) { track.remove(); } \
         for (const wrapper of page.querySelectorAll('.antilia-scrollbar')) \
         { wrapper.removeAttribute('style'); wrapper.classList.remove('antilia-scrollbar--both'); } \
         for (const host of page.querySelectorAll('.antilia-scrollbar-host')) \
         { host.classList.remove('antilia-scrollbar-host'); } return page.outerHTML; })()",
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_states_the_module_leaves_keep_the_contract_of_advanced_widgets() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/autocompletes")).await;
    started(&tab).await;
    let contract = markup_contract::contract("autocomplete");
    let check = |state: &str, fixture: &str, html: &str, element: &str| {
        markup_contract::check(&contract, state, fixture, html, element)
    };

    tab.click("#customer-control-text").await;
    tab.type_text("an").await;
    tab.wait_for("document.querySelectorAll('#customer-control-list [role=\"option\"]').length === 5")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("open", "open.html", &html, "#customer"),
        Vec::<String>::new(),
        "{html}"
    );

    tab.press("Backspace").await;
    tab.press("Backspace").await;
    tab.type_text("zz").await;
    tab.wait_for(
        "(() => { const status = document.querySelector('#customer .antilia-autocomplete-status'); \
         return !status.hidden && status.textContent === 'No matches'; })()",
    )
    .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("no-match", "no-match.html", &html, "#customer"),
        Vec::<String>::new(),
        "{html}"
    );

    tab.press("Backspace").await;
    tab.press("Backspace").await;
    tab.type_text("sl").await;
    tab.wait_for(
        "(() => { const status = document.querySelector('#customer .antilia-autocomplete-status'); \
         return !status.hidden && status.textContent === 'Searching…'; })()",
    )
    .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("searching", "searching.html", &html, "#customer"),
        Vec::<String>::new(),
        "{html}"
    );

    tab.click("#tags-control-text").await;
    tab.type_text("a").await;
    tab.wait_for("document.querySelectorAll('#tags-control-list [role=\"option\"]').length === 3")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("written-open", "written-open.html", &html, "#tags"),
        Vec::<String>::new(),
        "{html}"
    );

    // The text the server wrote, searched by ArrowDown.
    tab.click("#query-control-text").await;
    tab.press("ArrowDown").await;
    tab.wait_for("document.querySelectorAll('#query-control-list [role=\"option\"]').length === 4")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("search-open", "search-open.html", &html, "#query"),
        Vec::<String>::new(),
        "{html}"
    );

    // The row of each choice, with its fields and its actions, and the tooltip of the active one, F1 shows.
    tab.click("#contact-control-text").await;
    tab.type_text("an").await;
    tab.wait_for("document.querySelectorAll('#contact-control-list [role=\"option\"]').length === 5")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("templated-open", "templated-open.html", &html, "#contact"),
        Vec::<String>::new(),
        "{html}"
    );
    tab.press("F1").await;
    tab.wait_for("!document.getElementById('contact-control-tooltip').hidden")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("tooltip", "tooltip.html", &html, "#contact"),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_action_tells_the_server_its_row_and_one_with_a_tooltip_shows_it() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/autocomplete-options")).await;
    started(&tab).await;
    let tooltip = format!("{}.querySelector('[role=\"tooltip\"]')", menu("form:contact"));

    tab.click(&by_id(&text("form:contact"))).await;
    tab.type_text("vega").await;
    showing(&tab, "form:contact", &["Diana Vega #3✉ⓘ"]).await;
    let mail = format!("{} [data-action=\"mail\"]", by_id(&option("form:contact", 0)));
    assert_eq!(
        tab.eval::<String>(&format!("document.querySelector({mail:?}).getAttribute('aria-label')"))
            .await,
        "Write to Diana Vega"
    );

    // F1 toggles the tooltip of the active row, the action's template filled with its fields.
    tab.press("ArrowDown").await;
    tab.press("F1").await;
    tab.wait_for(&format!("!{tooltip}.hidden")).await;
    assert_eq!(
        tab.eval::<String>(&format!("{tooltip}.innerHTML")).await,
        "<b>Diana Vega</b> is number 0"
    );
    tab.press("F1").await;
    tab.wait_for(&format!("{tooltip}.hidden")).await;

    // A click on an action without a tooltip tells the server, which hands the choice of the row to the handler.
    tab.click(&mail).await;
    said(&tab, "mail Diana Vega").await;
    assert_eq!(sent(&server).last(), Some(&fields(&[("action", "mail"), ("id", "3")])));
    browser.close().await;
}
