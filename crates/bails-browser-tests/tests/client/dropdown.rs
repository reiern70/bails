//! The drop-downs of Advanced Widgets, drawn by the server with Bails' own module (#229), in a browser: the keys that
//! open the list, move in it, choose and close it, and Tab that goes on; a label that gives its button the focus and
//! its name; the filter, which matches without case or accents and says when nothing does; the pointer, and a press
//! outside; the chips of a drop-down of several, their x and Backspace; a change the server refuses, and a value edited
//! into the page, which it never takes; an update while the list is open; Escape in a dialog; the list that opens above
//! when there is no room below; a change of a page whose state expired; and the page without scripts, where the
//! `<select>` is the field. The states the module leaves a drop-down in are those of the contract of
//! `@antilia/rendered` (#400).

use antilia_widgets::{Dialog, DialogState, Dropdown, MultiDropdown, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, ExpiredPages, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path, eventually};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::board::Forgetful;
use crate::markup_contract;

const FORM_COUNTRY: Handle = Handle::new();
const SAID: Handle = Handle::new();

#[template("dropdown_page.html")]
struct DropdownView;

#[derive(Default, Serialize, Deserialize)]
struct Choices {
    country: String,
    toppings: Vec<String>,
    sauce: String,
    bottom: String,
    drink: String,
    pick: String,
    dialog: DialogState,
    /// Whether the country is disabled: the server refuses its change, though the page still sends it.
    locked: bool,
    /// What happened last.
    said: String,
}

/// No country, then nine in three groups: ten choices, so the list has a filter.
fn countries(_: &Choices) -> Vec<String> {
    [
        "",
        "Argentina",
        "Bolivia",
        "Brazil",
        "Canada",
        "Costa Rica",
        "México",
        "Panamá",
        "España",
        "France",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn continent(country: &str) -> Option<String> {
    match country {
        "" => None,
        "Argentina" | "Bolivia" | "Brazil" => Some("South America".to_owned()),
        "España" | "France" => Some("Europe".to_owned()),
        _ => Some("North America".to_owned()),
    }
}

fn toppings(_: &Choices) -> Vec<String> {
    ["Ham", "Olives", "Pineapple", "Onion", "Basil", "Chili"]
        .map(str::to_owned)
        .to_vec()
}

fn sauces(_: &Choices) -> Vec<String> {
    ["Tomato", "Pesto", "Cream"].map(str::to_owned).to_vec()
}

/// Five drinks, of which the page disables the beer and the wine.
fn drinks(_: &Choices) -> Vec<String> {
    ["Water", "Beer", "Juice", "Wine", "Tea"].map(str::to_owned).to_vec()
}

struct DropdownPage;

impl Page for DropdownPage {
    type Params = ();
    type State = Choices;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Choices> {
        Ok(Choices {
            toppings: vec!["Ham".to_owned(), "Olives".to_owned()],
            sauce: "Pesto".to_owned(),
            ..Choices::default()
        })
    }

    fn build(_choices: &Choices) -> Box<dyn Component<Choices>> {
        Box::new(DropdownView {
            lock: Link::new(|choices: &mut Choices, cx| {
                choices.locked = true;
                cx.keep_page();
            }),
            again: Link::new(|_: &mut Choices, cx| cx.add(&FORM_COUNTRY)),
            open: Link::new(|choices: &mut Choices, cx| choices.dialog.open(cx, "dialog")),
            said: Label::new(|choices: &Choices| choices.said.clone()).handle(SAID),
            form: Form::new(dropdown_view::Form {
                country: Dropdown::new(lens!(Choices => country), countries)
                    .groups(|country: &String| continent(country))
                    .required()
                    .on_update("change", |choices: &mut Choices, cx| {
                        choices.said = format!("country {}", choices.country);
                        cx.add(&SAID);
                    })
                    .enabled_when(|choices: &Choices| !choices.locked)
                    .handle(FORM_COUNTRY),
                toppings: MultiDropdown::new(lens!(Choices => toppings), toppings).on_update(
                    "change",
                    |choices: &mut Choices, cx| {
                        choices.said = format!("toppings {}", choices.toppings.join(", "));
                        cx.add(&SAID);
                    },
                ),
                sauce: Dropdown::new(lens!(Choices => sauce), sauces),
                drink: Dropdown::new(lens!(Choices => drink), drinks)
                    .disabled_when(|_: &Choices, drink: &String| drink == "Beer" || drink == "Wine")
                    .configure(|options| options.filter_threshold = Some(1))
                    .on_update("change", |choices: &mut Choices, cx| {
                        choices.said = format!("drink {}", choices.drink);
                        cx.add(&SAID);
                    }),
                send: Button::new(|choices: &mut Choices, _| {
                    choices.said = format!(
                        "sent {} / {} / {}",
                        choices.country,
                        choices.toppings.join(", "),
                        choices.sauce
                    );
                }),
                bottom: Dropdown::new(lens!(Choices => bottom), toppings),
            }),
            dialog: Dialog::new(lens!(Choices => dialog)).with_children(dropdown_view::Dialog {
                inner: Form::new(dropdown_view::dialog::Inner {
                    pick: Dropdown::new(lens!(Choices => pick), sauces),
                }),
            }),
        })
    }
}

#[template("dropdown_contract.html")]
struct ContractView;

/// The choices of the drop-downs of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Pizza {
    sauce: String,
    size: String,
    toppings: Vec<String>,
}

/// A page whose drop-downs have the values of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Pizza;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Pizza> {
        Ok(Pizza {
            sauce: "Pesto".to_owned(),
            toppings: ["Ham", "Olives", "Pineapple", "Onion", r#"Chili "hot""#]
                .map(str::to_owned)
                .to_vec(),
            ..Pizza::default()
        })
    }

    fn build(_pizza: &Pizza) -> Box<dyn Component<Pizza>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                sauce: Dropdown::new(lens!(Pizza => sauce), |_: &Pizza| {
                    ["Tomato & <basil>", "Pesto", r#"Cream "fresca""#]
                        .map(str::to_owned)
                        .to_vec()
                }),
                size: Dropdown::new(lens!(Pizza => size), |_: &Pizza| {
                    ["", "XS", "S", "M", "L", "XL", "XXL", "XXXL"]
                        .map(str::to_owned)
                        .to_vec()
                })
                .required(),
                toppings: MultiDropdown::new(lens!(Pizza => toppings), |_: &Pizza| {
                    ["Ham", "Olives", "Pineapple", "Onion", "Basil", r#"Chili "hot""#]
                        .map(str::to_owned)
                        .to_vec()
                })
                .disabled_when(|_: &Pizza, topping: &String| topping == "Olives" || topping == r#"Chili "hot""#),
            }),
        })
    }
}

/// Serves the page of the drop-downs, with a store that forgets when told.
async fn serve(store: &Forgetful) -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DropdownPage>("/dropdown")
        .mount::<ContractPage>("/contract")
        .widgets()
        .texts(texts)
        .store(store.clone())
        .expired_pages(ExpiredPages::Recreate { notice: false })
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// Serves the page of the drop-downs, and opens it once its drop-downs started.
async fn page(store: &Forgetful) -> (Server, Browser, Tab) {
    let server = serve(store).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/dropdown")).await;
    started(&tab).await;
    (server, browser, tab)
}

/// Waits until the client and the module started: every drop-down's `<select>` is hidden from the reader.
async fn started(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         [...document.querySelectorAll('select.antilia-dropdown-native')]\
         .every((select) => select.getAttribute('aria-hidden') === 'true')",
    )
    .await;
}

/// The id of the button of the drop-down at `path`.
fn toggle(path: &str) -> String {
    format!("bails-{path}-control-toggle")
}

/// The id of the `<select>` of the drop-down at `path`.
fn select(path: &str) -> String {
    format!("bails-{path}-control")
}

/// The id of the listbox's option at `index` of the drop-down at `path`.
fn option(path: &str, index: usize) -> String {
    format!("bails-{path}-control-option-{index}")
}

/// The JavaScript expression of the element of id `id`.
fn element(id: &str) -> String {
    format!("document.getElementById({id:?})")
}

/// The JavaScript expression of the menu of the drop-down at `path`: the one around the listbox its button controls.
fn menu(path: &str) -> String {
    format!(
        "document.getElementById({}.getAttribute('aria-controls')).closest('.antilia-dropdown-menu')",
        element(&toggle(path))
    )
}

/// The JavaScript expression of whether the list of the drop-down at `path` is open: its button says so and its menu
/// is shown in the top layer.
fn open(path: &str) -> String {
    format!(
        "({}.getAttribute('aria-expanded') === 'true' && {}.matches(':popover-open'))",
        element(&toggle(path)),
        menu(path)
    )
}

/// The JavaScript expression of whether the list of the drop-down at `path` is closed, and its menu hidden.
fn closed(path: &str) -> String {
    format!(
        "(() => {{ const menu = {}; return {}.getAttribute('aria-expanded') === 'false' && menu.hidden && \
         !menu.matches(':popover-open'); }})()",
        menu(path),
        element(&toggle(path))
    )
}

/// The JavaScript expression of the id of the active option of the drop-down at `path`, as its filter or its listbox
/// says it.
fn active(path: &str) -> String {
    format!(
        "(() => {{ const menu = {}; \
         return (menu.querySelector('.antilia-dropdown-filter') ?? menu.querySelector('[role=\"listbox\"]'))\
         .getAttribute('aria-activedescendant'); }})()",
        menu(path)
    )
}

/// Waits until `condition` holds; when it does not in time, the failure says where the focus was, what the drop-down
/// at `path` showed and what the page said.
async fn until(tab: &Tab, path: &str, condition: &str) {
    let state = format!(
        "JSON.stringify({{ focused: document.activeElement?.id || document.activeElement?.className || \
         document.activeElement?.localName, expanded: {0}.getAttribute('aria-expanded'), \
         popover: {1}.matches(':popover-open'), hidden: {1}.hidden, \
         said: typeof byPath === 'function' ? byPath('said')?.textContent : null, \
         busy: document.documentElement.className }})",
        element(&toggle(path)),
        menu(path)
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

/// Waits until the list of the drop-down at `path` is open.
async fn opened(tab: &Tab, path: &str) {
    until(tab, path, &open(path)).await;
}

/// Waits until the list of the drop-down at `path` is closed.
async fn shut(tab: &Tab, path: &str) {
    until(tab, path, &closed(path)).await;
}

/// The JavaScript expression of the id of the element that has the focus.
const FOCUSED: &str = "document.activeElement?.id ?? ''";

/// Waits until the label `said` shows `text`.
async fn said(tab: &Tab, text: &str) {
    tab.wait_for(&format!("byPath('said').textContent === {text:?}")).await;
}

/// The texts of the chips of the drop-down at `path`, the one of the rest last.
async fn chips(tab: &Tab, path: &str) -> Vec<String> {
    tab.eval(&format!(
        "[...{}.querySelectorAll('.antilia-chip-text')].map((text) => text.textContent)",
        element(&toggle(path))
    ))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_open_the_list_move_in_it_choose_and_close_it_and_tab_goes_on() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    // The label gives the button the focus, and its name.
    tab.click("#country-label").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", toggle("form:country")))
        .await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-labelledby')",
            element(&toggle("form:country"))
        ))
        .await,
        "country-label"
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-label')",
            element(&toggle("form:toppings"))
        ))
        .await,
        "Toppings",
        "a label around the drop-down names it by its own text"
    );
    // The click a label passes on to its <select> is refused: the browser opens no list of its own, which would take
    // the keys.
    assert!(
        tab.eval::<bool>(&format!(
            "(() => {{ const select = {}; \
             const click = new MouseEvent('click', {{ bubbles: true, cancelable: true }}); \
             return !select.dispatchEvent(click) && !select.matches(':open'); }})()",
            element(&select("form:country"))
        ))
        .await,
        "the <select> opens nothing"
    );

    // ArrowDown opens the list on the chosen option, none, with the focus in the filter; Enter chooses.
    tab.press("ArrowDown").await;
    opened(&tab, "form:country").await;
    assert!(
        tab.eval::<bool>("document.activeElement.classList.contains('antilia-dropdown-filter')")
            .await
    );
    assert_eq!(
        tab.eval::<String>(&active("form:country")).await,
        option("form:country", 0)
    );
    tab.press("ArrowDown").await;
    tab.press("ArrowDown").await;
    assert_eq!(
        tab.eval::<String>(&active("form:country")).await,
        option("form:country", 2)
    );
    tab.press("Enter").await;
    shut(&tab, "form:country").await;
    assert_eq!(tab.eval::<String>(FOCUSED).await, toggle("form:country"));
    assert_eq!(tab.value(&by_id(&select("form:country"))).await, "Bolivia");
    said(&tab, "country Bolivia").await;
    assert_eq!(tab.text(&by_id(&toggle("form:country"))).await, "Bolivia");

    // ArrowUp opens it on the chosen option; Escape closes it and leaves the choice.
    tab.press("ArrowUp").await;
    opened(&tab, "form:country").await;
    assert_eq!(
        tab.eval::<String>(&active("form:country")).await,
        option("form:country", 2)
    );
    tab.press("Escape").await;
    shut(&tab, "form:country").await;
    assert_eq!(tab.eval::<String>(FOCUSED).await, toggle("form:country"));
    assert_eq!(tab.value(&by_id(&select("form:country"))).await, "Bolivia");

    // A letter opens the list and goes into its filter, with what follows it.
    tab.type_text("pana").await;
    opened(&tab, "form:country").await;
    assert_eq!(tab.eval::<String>("document.activeElement.value").await, "pana");
    assert_eq!(
        tab.eval::<String>(&active("form:country")).await,
        option("form:country", 7)
    );
    tab.press("Enter").await;
    said(&tab, "country Panamá").await;

    // Tab closes the list and goes on to the next field, past the hidden <select>.
    tab.press("ArrowDown").await;
    opened(&tab, "form:country").await;
    tab.press("Tab").await;
    shut(&tab, "form:country").await;
    tab.wait_for(&format!("{FOCUSED} === {:?}", toggle("form:toppings")))
        .await;

    // In the listbox of several, Home and End go to the ends, and Space takes or leaves the active option out.
    tab.press("ArrowDown").await;
    opened(&tab, "form:toppings").await;
    assert_eq!(tab.eval::<String>(FOCUSED).await, "bails-form:toppings-control-list");
    assert_eq!(
        tab.eval::<String>(&active("form:toppings")).await,
        option("form:toppings", 0)
    );
    tab.press("End").await;
    assert_eq!(
        tab.eval::<String>(&active("form:toppings")).await,
        option("form:toppings", 5)
    );
    tab.press("Home").await;
    tab.press(" ").await;
    said(&tab, "toppings Olives").await;
    assert!(
        tab.eval::<bool>(&open("form:toppings")).await,
        "the list of several stays open"
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-selected')",
            element(&option("form:toppings", 0))
        ))
        .await,
        "false"
    );
    tab.press("Escape").await;
    shut(&tab, "form:toppings").await;

    // Each change sent the drop-down's value; the filter's own events, as the change of what was typed in it as the
    // focus left it, were never the drop-down's.
    let changes: Vec<Vec<(String, String)>> = server
        .ajax()
        .into_iter()
        .map(|exchange| {
            exchange
                .fields
                .into_iter()
                .filter(|(name, _)| !name.starts_with("bails-"))
                .collect()
        })
        .collect();
    assert_eq!(
        changes,
        [
            vec![("country".to_owned(), "Bolivia".to_owned())],
            vec![("country".to_owned(), "Panamá".to_owned())],
            vec![("toppings".to_owned(), "Olives".to_owned())],
        ]
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_filter_matches_without_case_or_accents_and_says_when_nothing_does() {
    let (_server, browser, tab) = page(&Forgetful::default()).await;
    let shown = format!(
        "[...{}.querySelectorAll('[role=\"option\"]')].filter((option) => option.checkVisibility())\
         .map((option) => option.textContent)",
        menu("form:country")
    );
    let groups = format!(
        "[...{}.querySelectorAll('[role=\"group\"]')].filter((group) => !group.hidden)\
         .map((group) => group.firstElementChild.textContent)",
        menu("form:country")
    );
    let empty = format!(
        "{}.querySelector('.antilia-dropdown-empty').hidden",
        menu("form:country")
    );

    tab.click(&by_id(&toggle("form:country"))).await;
    opened(&tab, "form:country").await;
    tab.type_text("MEXI").await;
    assert_eq!(tab.eval::<Vec<String>>(&shown).await, ["México"]);
    assert_eq!(tab.eval::<Vec<String>>(&groups).await, ["North America"]);
    assert!(tab.eval::<bool>(&empty).await);
    assert_eq!(
        tab.eval::<String>(&active("form:country")).await,
        option("form:country", 6)
    );

    tab.type_text("zz").await;
    assert!(tab.eval::<Vec<String>>(&shown).await.is_empty());
    assert!(!tab.eval::<bool>(&empty).await, "it says nothing matches");
    assert_eq!(tab.eval::<Option<String>>(&active("form:country")).await, None);
    tab.press("Enter").await;
    assert!(tab.eval::<bool>(&open("form:country")).await, "Enter chooses nothing");

    for _ in 0..6 {
        tab.press("Backspace").await;
    }
    assert_eq!(tab.eval::<Vec<String>>(&shown).await.len(), 10);
    tab.press("Escape").await;
    shut(&tab, "form:country").await;

    // It opens again empty.
    tab.press("ArrowDown").await;
    opened(&tab, "form:country").await;
    assert_eq!(tab.eval::<String>("document.activeElement.value").await, "");
    assert_eq!(tab.eval::<Vec<String>>(&shown).await.len(), 10);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_pointer_opens_the_list_under_its_button_chooses_and_a_press_outside_closes_it() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    tab.click(&by_id(&toggle("form:sauce"))).await;
    opened(&tab, "form:sauce").await;
    let [button_left, button_bottom, menu_left, menu_top]: [f64; 4] = tab
        .eval(&format!(
            "(() => {{ const button = {0}.getBoundingClientRect(); \
             const menu = {1}.getBoundingClientRect(); \
             return [button.left, button.bottom, menu.left, menu.top]; }})()",
            element(&toggle("form:sauce")),
            menu("form:sauce")
        ))
        .await;
    assert!((menu_left - button_left).abs() < 1.0, "{menu_left} under {button_left}");
    assert!(
        (menu_top - button_bottom - 4.0).abs() < 1.0,
        "{menu_top} 4 pixels under {button_bottom}"
    );

    tab.hover(&by_id(&option("form:sauce", 2))).await;
    tab.wait_for(&format!(
        "{}.classList.contains('antilia-dropdown-active')",
        element(&option("form:sauce", 2))
    ))
    .await;
    tab.click(&by_id(&option("form:sauce", 2))).await;
    shut(&tab, "form:sauce").await;
    assert_eq!(tab.value(&by_id(&select("form:sauce"))).await, "Cream");
    assert_eq!(tab.text(&by_id(&toggle("form:sauce"))).await, "Cream");
    assert_eq!(
        tab.eval::<String>(&format!("{}.title", element(&toggle("form:sauce"))))
            .await,
        "Cream"
    );
    assert!(server.ajax().is_empty(), "a drop-down without Ajax sends nothing");

    tab.click(&by_id(&toggle("form:sauce"))).await;
    opened(&tab, "form:sauce").await;
    tab.click("#outside").await;
    shut(&tab, "form:sauce").await;
    assert_eq!(tab.eval::<String>(FOCUSED).await, "outside");

    // The form sends what the drop-downs hold.
    tab.click(&by_id(&toggle("form:country"))).await;
    tab.click(&by_id(&option("form:country", 4))).await;
    said(&tab, "country Canada").await;
    tab.click(&by_path("form:send")).await;
    said(&tab, "sent Canada / Ham, Olives / Cream").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_chips_x_and_backspace_leave_choices_out_and_the_list_of_several_takes_them() {
    let (_server, browser, tab) = page(&Forgetful::default()).await;
    assert_eq!(chips(&tab, "form:toppings").await, ["Ham", "Olives"]);

    tab.click(&by_id(&toggle("form:toppings"))).await;
    opened(&tab, "form:toppings").await;
    tab.click(&by_id(&option("form:toppings", 2))).await;
    said(&tab, "toppings Ham, Olives, Pineapple").await;
    tab.click(&by_id(&option("form:toppings", 3))).await;
    said(&tab, "toppings Ham, Olives, Pineapple, Onion").await;
    assert!(
        tab.eval::<bool>(&open("form:toppings")).await,
        "the list of several stays open"
    );
    assert_eq!(
        chips(&tab, "form:toppings").await,
        ["Ham", "Olives", "Pineapple", "+1 more"]
    );
    assert_eq!(
        tab.eval::<String>(&format!("{}.title", element(&toggle("form:toppings"))))
            .await,
        "Ham, Olives, Pineapple, Onion"
    );
    tab.press("Escape").await;
    shut(&tab, "form:toppings").await;

    // A chip's x leaves its choice out, and does not open the list.
    tab.click(&format!(
        "{} .antilia-chip[data-index=\"1\"] .antilia-chip-remove",
        by_id(&toggle("form:toppings"))
    ))
    .await;
    said(&tab, "toppings Ham, Pineapple, Onion").await;
    assert!(tab.eval::<bool>(&closed("form:toppings")).await);
    assert_eq!(chips(&tab, "form:toppings").await, ["Ham", "Pineapple", "Onion"]);
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.querySelector('.antilia-chip-remove').getAttribute('aria-label')",
            element(&toggle("form:toppings"))
        ))
        .await,
        "Remove Ham"
    );

    // Backspace on the button leaves the last out.
    tab.run(&format!("{}.focus()", element(&toggle("form:toppings")))).await;
    tab.press("Backspace").await;
    said(&tab, "toppings Ham, Pineapple").await;
    tab.press("Delete").await;
    said(&tab, "toppings Ham").await;
    tab.press("Backspace").await;
    said(&tab, "toppings ").await;
    tab.wait_for(&format!(
        "{}.querySelector('.antilia-dropdown-placeholder')?.textContent === 'Choose…'",
        element(&toggle("form:toppings"))
    ))
    .await;
    assert!(tab.eval::<bool>(&closed("form:toppings")).await);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_change_the_server_refuses_shows_the_choice_it_had() {
    let (server, browser, tab) = page(&Forgetful::default()).await;
    tab.click(&by_id(&toggle("form:country"))).await;
    tab.click(&by_id(&option("form:country", 1))).await;
    said(&tab, "country Argentina").await;

    // The server disables the drop-down, which the page still shows: its change is refused, as the event of any
    // disabled component is, and it shows again what the server took last.
    let before = server.ajax().len();
    tab.click(&by_path("lock")).await;
    server.wait_for_answers(before + 1).await;
    tab.click(&by_id(&toggle("form:country"))).await;
    tab.click(&by_id(&option("form:country", 4))).await;
    let exchanges = server.wait_for_answers(before + 2).await;
    assert_eq!(
        exchanges.last().and_then(|last| last.status),
        Some(StatusCode::FORBIDDEN)
    );
    tab.wait_for(&format!("{}.value === 'Argentina'", element(&select("form:country"))))
        .await;
    tab.wait_for(&format!(
        "{}.textContent === 'Argentina'",
        element(&toggle("form:country"))
    ))
    .await;
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-selected')",
            element(&option("form:country", 1))
        ))
        .await,
        "true"
    );
    assert_eq!(tab.text(&by_path("said")).await, "country Argentina");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_value_edited_into_the_select_is_never_taken() {
    let (server, browser, tab) = page(&Forgetful::default()).await;
    tab.run("window.marker = 'kept'").await;

    tab.run(&format!(
        "(() => {{ const select = {}; select.add(new Option('Atlantis', 'Atlantis')); select.value = 'Atlantis'; \
         select.dispatchEvent(new Event('change', {{ bubbles: true }})); }})()",
        element(&select("form:country"))
    ))
    .await;
    let exchanges = server.wait_for_answers(1).await;
    assert_eq!(exchanges[0].field("country"), Some("Atlantis"));
    assert!(
        exchanges[0].answered("redirect").is_some(),
        "the field refuses it, and the page shows it as the server renders it: {:?}",
        exchanges[0].answer
    );
    tab.wait_for("window.marker === undefined").await;
    started(&tab).await;
    assert_eq!(tab.text(&by_path("said")).await, "", "the handler never ran");
    assert_eq!(tab.value(&by_id(&select("form:country"))).await, "");
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.getAttribute('aria-invalid')",
            element(&toggle("form:country"))
        ))
        .await,
        "true"
    );

    // The list has only the server's choices, and one of them is taken.
    assert_eq!(
        tab.eval::<usize>(&format!(
            "{}.querySelectorAll('[role=\"option\"]').length",
            menu("form:country")
        ))
        .await,
        10
    );
    tab.click(&by_id(&toggle("form:country"))).await;
    tab.click(&by_id(&option("form:country", 9))).await;
    said(&tab, "country France").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_while_the_list_is_open_keeps_it_open_with_its_filter_and_its_active_option() {
    let (server, browser, tab) = page(&Forgetful::default()).await;

    tab.click(&by_id(&toggle("form:country"))).await;
    opened(&tab, "form:country").await;
    tab.type_text("a").await;
    tab.press("ArrowDown").await;
    let was = tab.eval::<String>(&active("form:country")).await;
    let before = server.ajax().len();

    // The update comes by a link the page clicks, so the press does not close the list.
    tab.run("byPath('again').click()").await;
    server.wait_for_answers(before + 1).await;
    opened(&tab, "form:country").await;
    assert_eq!(tab.eval::<String>(&active("form:country")).await, was);
    assert_eq!(tab.eval::<String>("document.activeElement.value").await, "a");
    assert!(
        tab.eval::<bool>("document.activeElement.classList.contains('antilia-dropdown-filter')")
            .await
    );
    tab.press("Enter").await;
    shut(&tab, "form:country").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn escape_in_a_dialog_closes_the_list_alone() {
    let (_server, browser, tab) = page(&Forgetful::default()).await;
    let shown = "document.querySelector('#dialog > .modal-dialog-overlay')?.hidden === false";

    tab.click(&by_path("open")).await;
    tab.wait_for(shown).await;
    started(&tab).await;
    tab.click(&by_id(&toggle("dialog:inner:pick"))).await;
    opened(&tab, "dialog:inner:pick").await;
    tab.press("Escape").await;
    shut(&tab, "dialog:inner:pick").await;
    assert!(tab.eval::<bool>(shown).await, "the dialog stays");
    assert_eq!(tab.eval::<String>(FOCUSED).await, toggle("dialog:inner:pick"));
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
async fn the_list_opens_above_its_button_when_there_is_no_room_below() {
    let (_server, browser, tab) = page(&Forgetful::default()).await;

    // The page's policy refuses a style attribute: the spacer that puts the drop-down below the window takes its
    // height through the CSSOM.
    tab.run("document.getElementById('spacer').style.height = '150vh'")
        .await;
    tab.run(&format!(
        "{}.scrollIntoView({{ block: 'end' }})",
        element(&toggle("form:bottom"))
    ))
    .await;
    tab.click(&by_id(&toggle("form:bottom"))).await;
    opened(&tab, "form:bottom").await;
    let [button_top, menu_bottom]: [f64; 2] = tab
        .eval(&format!(
            "(() => {{ const button = {0}.getBoundingClientRect(); \
             const menu = {1}.getBoundingClientRect(); return [button.top, menu.bottom]; }})()",
            element(&toggle("form:bottom")),
            menu("form:bottom")
        ))
        .await;
    assert!(
        (button_top - menu_bottom - 4.0).abs() < 1.0,
        "{menu_bottom} 4 pixels above {button_top}"
    );

    // Scrolling the page takes the list along with its button.
    tab.run("window.scrollBy(0, -40)").await;
    tab.wait_for(&format!(
        "(() => {{ const button = {0}.getBoundingClientRect(); \
         const menu = {1}.getBoundingClientRect(); \
         return Math.abs(button.top - menu.bottom - 4) < 1 || Math.abs(menu.top - button.bottom - 4) < 1; }})()",
        element(&toggle("form:bottom")),
        menu("form:bottom")
    ))
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_change_of_a_page_whose_state_expired_loads_it_again() {
    let store = Forgetful::default();
    let (server, browser, tab) = page(&store).await;
    tab.run("window.marker = 'kept'").await;

    store.forget();
    tab.click(&by_id(&toggle("form:country"))).await;
    tab.click(&by_id(&option("form:country", 3))).await;
    tab.wait_for("window.marker === undefined").await;
    started(&tab).await;
    let ajax = server.ajax();
    assert_eq!(
        ajax.last().and_then(|last| last.answer.clone()),
        Some(serde_json::json!({ "v": 1, "reload": true }))
    );
    assert_eq!(tab.value(&by_id(&select("form:country"))).await, "");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_select_is_the_field_the_form_sends() {
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/dropdown")).await;

    let shows = |id: String| {
        format!(
            "(() => {{ const box = {}.getBoundingClientRect(); return box.width > 20 && box.height > 10; }})()",
            element(&id)
        )
    };
    assert!(
        tab.eval::<bool>(&shows(select("form:country"))).await,
        "the <select> shows"
    );
    assert!(
        !tab.eval::<bool>(&shows(toggle("form:country"))).await,
        "the button does not"
    );
    assert_eq!(
        tab.eval::<Option<String>>(&format!(
            "{}.getAttribute('aria-hidden')",
            element(&select("form:country"))
        ))
        .await,
        None
    );
    // The user chooses in the <select>s, and the form posts them.
    tab.run(&format!(
        "{}.value = 'Canada'; {}.options[3].selected = true;",
        element(&select("form:country")),
        element(&select("form:toppings"))
    ))
    .await;
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === 'sent Canada / Ham, Olives, Onion / Pesto'",
        by_path("said")
    ))
    .await;
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}

/// The page, without the places the module gives the lists through the CSSOM, which a strict CSP lets it set, and
/// without the scroll bars the module of the scroll bars draws over them (#329).
async fn unplaced(tab: &Tab) -> String {
    tab.eval(
        "(() => { const page = document.documentElement.cloneNode(true); \
         for (const each of page.querySelectorAll('.antilia-dropdown-menu, .antilia-dropdown-list')) \
         { each.removeAttribute('style'); } \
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
    let tab = browser.open(&server.url("/contract")).await;
    started(&tab).await;
    let contract = markup_contract::contract("dropdown");
    let check = |state: &str, fixture: &str, html: &str, element: &str| {
        markup_contract::check(&contract, state, fixture, html, element)
    };

    tab.click("#sauce-control-toggle").await;
    tab.wait_for("document.getElementById('sauce').classList.contains('antilia-dropdown-open')")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("open", "open.html", &html, "#sauce"),
        Vec::<String>::new(),
        "{html}"
    );
    let tracks: Vec<String> = tab
        .eval(
            "Array.from(document.querySelectorAll('#sauce .antilia-scrollbar > .antilia-scrollbar-track'), \
             (track) => track.className)",
        )
        .await;
    assert_eq!(
        tracks,
        ["antilia-scrollbar-track antilia-scrollbar-track--y"],
        "the list scrolls in a vertical bar of its own (#329)"
    );

    tab.press("Escape").await;
    tab.click("#size-control-toggle").await;
    tab.wait_for("document.activeElement?.classList.contains('antilia-dropdown-filter')")
        .await;
    tab.type_text("x").await;
    tab.wait_for("document.querySelectorAll('#size-control-list [role=\"option\"][hidden]').length === 4")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("filtered", "filtered.html", &html, "#size"),
        Vec::<String>::new(),
        "{html}"
    );

    tab.press("Backspace").await;
    tab.type_text("zz").await;
    tab.wait_for("!document.querySelector('#size .antilia-dropdown-empty').hidden")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("no-match", "no-match.html", &html, "#size"),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_the_filter_and_the_pointer_skip_a_disabled_option() {
    const DRINK: &str = "form:drink";
    let (_server, browser, tab) = page(&Forgetful::default()).await;

    // The keys go from the water past the beer to the juice, past the wine to the tea, and back.
    tab.click(&by_id(&toggle(DRINK))).await;
    opened(&tab, DRINK).await;
    for (key, index) in [("ArrowDown", 2), ("ArrowDown", 4), ("ArrowUp", 2)] {
        tab.press(key).await;
        assert_eq!(tab.eval::<String>(&active(DRINK)).await, option(DRINK, index));
    }

    // A click on the beer chooses nothing, and leaves the list open.
    tab.click(&by_id(&option(DRINK, 1))).await;
    assert_eq!(tab.value(&by_id(&select(DRINK))).await, "Water");
    until(&tab, DRINK, &open(DRINK)).await;

    // The filter shows the beer, and Enter does not choose it.
    tab.type_text("beer").await;
    tab.wait_for(&format!("{}.hidden", element(&option(DRINK, 0)))).await;
    tab.press("Enter").await;
    assert_eq!(tab.value(&by_id(&select(DRINK))).await, "Water");

    // Another can still be chosen.
    tab.click("#outside").await;
    shut(&tab, DRINK).await;
    tab.click(&by_id(&toggle(DRINK))).await;
    opened(&tab, DRINK).await;
    tab.click(&by_id(&option(DRINK, 2))).await;
    said(&tab, "drink Juice").await;

    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_chosen_option_that_is_disabled_stays_chosen_and_its_chip_has_no_x() {
    const TOPPINGS: &str = "form:toppings";
    let server = serve(&Forgetful::default()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/contract")).await;
    started(&tab).await;
    let chosen = format!(
        "[...{}.selectedOptions].map((option) => option.value)",
        element(&select(TOPPINGS))
    );
    let removable = format!(
        "[...{}.querySelectorAll('.antilia-chip-remove')].map((x) => x.getAttribute('aria-label'))",
        element(&toggle(TOPPINGS))
    );
    assert_eq!(
        tab.eval::<Vec<String>>(&removable).await,
        ["Remove Ham", "Remove Pineapple"]
    );

    // The chips the module draws after a change have the x of the others only.
    tab.click(&format!(
        "{} .antilia-chip[data-index=\"0\"] .antilia-chip-remove",
        by_id(&toggle(TOPPINGS))
    ))
    .await;
    assert_eq!(
        tab.eval::<Vec<String>>(&chosen).await,
        ["Olives", "Pineapple", "Onion", r#"Chili "hot""#]
    );
    assert_eq!(
        tab.eval::<Vec<String>>(&removable).await,
        ["Remove Pineapple", "Remove Onion"]
    );

    // Backspace and Delete leave out the last that is not disabled, and then none.
    tab.run(&format!("{}.focus()", element(&toggle(TOPPINGS)))).await;
    tab.press("Backspace").await;
    assert_eq!(
        tab.eval::<Vec<String>>(&chosen).await,
        ["Olives", "Pineapple", r#"Chili "hot""#]
    );
    tab.press("Delete").await;
    tab.press("Backspace").await;
    assert_eq!(tab.eval::<Vec<String>>(&chosen).await, ["Olives", r#"Chili "hot""#]);
    assert_eq!(chips(&tab, TOPPINGS).await, ["Olives", r#"Chili "hot""#]);
    browser.close().await;
}
