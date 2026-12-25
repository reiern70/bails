//! The palettes of Advanced Widgets, drawn by the server with Bails' own module (#403), in a browser: the buttons, a
//! double click and the keys that move the choices, which the server takes in the order the user gave them; the
//! buttons, Alt and the arrows, and a drag that order them; a drag from one list to the other; the filter, which
//! underlines what matches; the next page of a list scrolled to its end; and the page without scripts, where the
//! `<select multiple>` is the field.

use antilia_widgets::{Palette, PaletteMatch, PaletteMatcher, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::asset::Asset;
use bails::form::{ChoiceRenderer, DisplayChoices, TagAttributes};
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use serde::{Deserialize, Serialize};

const SAID: Handle = Handle::new();

#[template("palette_page.html")]
struct PaletteView;

#[derive(Default, Serialize, Deserialize)]
struct Choices {
    colors: Vec<String>,
    columns: Vec<String>,
    countries: Vec<String>,
    initials: Vec<String>,
    /// What happened last.
    said: String,
}

fn colors(_: &Choices) -> Vec<String> {
    ["Red", "Green", "Blue", "Yellow", "Black"].map(str::to_owned).to_vec()
}

fn columns(_: &Choices) -> Vec<String> {
    ["Name", "Email", "Country", "Phone", "City"]
        .map(str::to_owned)
        .to_vec()
}

/// Ten countries: a filter, and lists of four rows at a time.
fn countries(_: &Choices) -> Vec<String> {
    [
        "Panama",
        "Peru",
        "Paraguay",
        "Portugal",
        "Poland",
        "South Africa",
        "South Georgia",
        "Spain",
        "Sweden",
        "Switzerland",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// A matcher of the page's own: each letter typed, in its order, the initial of a word of the label.
static INITIALS_JS: Asset = Asset::new(
    "tests/palette-initials.js",
    "text/javascript; charset=utf-8",
    br#"const initials = (label, text) => {
    const typed = text.replace(/\s+/g, "").toLowerCase();
    const ranges = [];
    let next = 0;
    for (const word of label.matchAll(/\S+/g)) {
        if (next < typed.length && word[0][0].toLowerCase() === typed[next]) {
            ranges.push([word.index, word.index + 1]);
            next += 1;
        }
    }
    return typed.length > 0 && next === typed.length ? ranges : null;
};
window.antiliaPaletteMatchers ??= new Map();
window.antiliaPaletteMatchers.set("initials", initials);
document.dispatchEvent(new Event("antilia-palette-matchers"));
"#,
);

struct PalettePage;

impl Page for PalettePage {
    type Params = ();
    type State = Choices;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Choices> {
        Ok(Choices {
            colors: vec!["Green".to_owned()],
            columns: vec!["Country".to_owned(), "Name".to_owned()],
            countries: vec!["Spain".to_owned()],
            ..Choices::default()
        })
    }

    fn build(_choices: &Choices) -> Box<dyn Component<Choices>> {
        Box::new(PaletteView {
            said: Label::new(|choices: &Choices| choices.said.clone()).handle(SAID),
            form: Form::new(palette_view::Form {
                colors: Palette::new(lens!(Choices => colors), colors)
                    .renderer(DisplayChoices.with_attributes(|color: &String| {
                        TagAttributes::new()
                            .class(format!("color {}", color.to_lowercase()))
                            .attribute("title", format!("The color <{color}>"))
                            .attribute("data-color", color.clone())
                    }))
                    .disabled_choices(|color: &String| color == "Black")
                    .on_update("change", |choices: &mut Choices, cx| {
                        choices.said = format!("colors {}", choices.colors.join(", "));
                        cx.add(&SAID);
                    }),
                columns: Palette::new(lens!(Choices => columns), columns)
                    .ordered()
                    .numbered()
                    .on_update("change", |choices: &mut Choices, cx| {
                        choices.said = format!("columns {}", choices.columns.join(", "));
                        cx.add(&SAID);
                    }),
                countries: Palette::new(lens!(Choices => countries), countries).configure(|options| {
                    options.matches = PaletteMatch::Words;
                    options.page_size = Some(4);
                }),
                initials: Palette::new(lens!(Choices => initials), countries)
                    .matcher(PaletteMatcher::new("initials", &INITIALS_JS)),
                send: Button::new(|choices: &mut Choices, _| {
                    choices.said = format!(
                        "sent {} / {} / {}",
                        choices.colors.join(", "),
                        choices.columns.join(", "),
                        choices.countries.join(", ")
                    );
                }),
            }),
        })
    }
}

/// Serves the page of the palettes.
async fn serve() -> Server {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<PalettePage>("/palette")
        .asset(&INITIALS_JS)
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// Serves the page of the palettes, and opens it once its palettes started.
async fn page() -> (Server, Browser, Tab) {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/palette")).await;
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         [...document.querySelectorAll('select.antilia-palette-native')].every((select) => select.tabIndex === -1)",
    )
    .await;
    (server, browser, tab)
}

/// The id of the list `side`, `available` or `selected`, of the palette at `path`.
fn list(path: &str, side: &str) -> String {
    format!("bails-{path}-control-{side}")
}

/// The CSS selector of the row of `choice` in the list `side` of the palette at `path`.
fn row(path: &str, side: &str, choice: &str) -> String {
    format!(
        "{} .antilia-palette-item[data-value={choice:?}]",
        by_id(&list(path, side))
    )
}

/// The CSS selector of the button `name`, `add`, `add-all`, `remove`, `remove-all`, `up` or `down`, of the palette at
/// `path`.
fn button(path: &str, name: &str) -> String {
    format!("{} .antilia-palette-{name}", by_id(&format!("bails-{path}")))
}

/// The labels of the rows the list `side` of the palette at `path` shows, in their order.
async fn rows(tab: &Tab, path: &str, side: &str) -> Vec<String> {
    tab.eval(&format!(
        "[...document.getElementById({:?}).querySelectorAll('.antilia-palette-item:not([hidden]) \
         .antilia-palette-text')].map((text) => text.textContent)",
        list(path, side)
    ))
    .await
}

/// The values the `<select>` of the palette at `path` sends, in their order.
async fn sent(tab: &Tab, path: &str) -> Vec<String> {
    tab.eval(&format!(
        "[...document.getElementById('bails-{path}-control').selectedOptions].map((option) => option.value)"
    ))
    .await
}

/// Waits until the label `said` shows `text`.
async fn said(tab: &Tab, text: &str) {
    tab.wait_for(&format!("byPath('said').textContent === {text:?}")).await;
}

/// The distance from the middle of the element `from` to a point of the element `to`, `down` of its height below its
/// top.
async fn offset(tab: &Tab, from: &str, to: &str, down: f64) -> (f64, f64) {
    tab.eval(&format!(
        "(() => {{ const a = document.querySelector({from:?}).getBoundingClientRect(); \
         const b = document.querySelector({to:?}).getBoundingClientRect(); \
         return [b.left + b.width / 2 - (a.left + a.width / 2), b.top + b.height * {down} - (a.top + a.height / 2)]; }})()"
    ))
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_buttons_a_double_click_and_the_keys_move_the_choices_and_the_server_takes_them() {
    let (server, browser, tab) = page().await;

    // A click highlights a row, and the button adds it.
    tab.click(&row("form:colors", "available", "Yellow")).await;
    tab.wait_for(&format!(
        "!document.querySelector({:?}).disabled",
        button("form:colors", "add")
    ))
    .await;
    tab.click(&button("form:colors", "add")).await;
    said(&tab, "colors Green, Yellow").await;
    assert_eq!(rows(&tab, "form:colors", "selected").await, ["Green", "Yellow"]);
    assert_eq!(rows(&tab, "form:colors", "available").await, ["Red", "Blue", "Black"]);

    // The row the module drew has the classes and the title of its option, as those the server drew.
    let drawn: Vec<String> = tab
        .eval(&format!(
            "(() => {{ const row = document.querySelector({:?}); \
             return [String(row.matches('.color.yellow')), row.title, String(row.hasAttribute('data-color'))]; }})()",
            row("form:colors", "selected", "Yellow")
        ))
        .await;
    assert_eq!(drawn, ["true", "The color <Yellow>", "false"]);

    // A double click moves a row at once.
    tab.double_click(&row("form:colors", "selected", "Green")).await;
    said(&tab, "colors Yellow").await;

    // The keys: Home and the arrows go through a list, Enter moves the row, ArrowLeft takes one away.
    tab.run(&format!(
        "document.getElementById({:?}).focus()",
        list("form:colors", "available")
    ))
    .await;
    tab.press("Home").await;
    tab.press("ArrowDown").await;
    tab.press("Enter").await;
    said(&tab, "colors Green, Yellow").await;
    tab.run(&format!(
        "document.getElementById({:?}).focus()",
        list("form:colors", "selected")
    ))
    .await;
    tab.press("End").await;
    tab.press("ArrowLeft").await;
    said(&tab, "colors Green").await;

    // A disabled one moves with none of them, and Add all leaves it.
    tab.double_click(&row("form:colors", "available", "Black")).await;
    tab.click(&button("form:colors", "add-all")).await;
    said(&tab, "colors Red, Green, Blue, Yellow").await;
    assert_eq!(rows(&tab, "form:colors", "available").await, ["Black"]);
    assert!(server.ajax().len() >= 5, "each change went to the server");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_chosen_ones_keep_the_order_the_buttons_the_keys_and_a_drag_give_them() {
    let (_server, browser, tab) = page().await;
    assert_eq!(rows(&tab, "form:columns", "selected").await, ["Country", "Name"]);

    // Up moves the highlighted one up, and the form sends them in their new order.
    tab.click(&row("form:columns", "selected", "Name")).await;
    tab.click(&button("form:columns", "up")).await;
    said(&tab, "columns Name, Country").await;
    assert_eq!(sent(&tab, "form:columns").await, ["Name", "Country"]);
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[...document.getElementById({:?}).querySelectorAll('.antilia-palette-number')]\
             .map((number) => number.textContent)",
            list("form:columns", "selected")
        ))
        .await,
        ["1.", "2."]
    );

    // Alt and an arrow move it back.
    tab.run(&format!(
        "document.getElementById({:?}).focus()",
        list("form:columns", "selected")
    ))
    .await;
    tab.press_alt("ArrowDown").await;
    said(&tab, "columns Country, Name").await;

    // A drag from the available ones to the top of the chosen ones adds it there.
    let from = row("form:columns", "available", "Phone");
    let (x, y) = offset(&tab, &from, &by_id(&list("form:columns", "selected")), 0.02).await;
    tab.drag(&from, x, y).await;
    said(&tab, "columns Phone, Country, Name").await;

    // A drag in the chosen ones moves one below the last.
    let from = row("form:columns", "selected", "Phone");
    let to = row("form:columns", "selected", "Name");
    let (x, y) = offset(&tab, &from, &to, 0.9).await;
    tab.drag(&from, x, y).await;
    said(&tab, "columns Country, Name, Phone").await;
    assert_eq!(
        rows(&tab, "form:columns", "selected").await,
        ["Country", "Name", "Phone"]
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_filter_underlines_what_matches_and_a_list_draws_its_next_page_at_its_end() {
    let (_server, browser, tab) = page().await;

    // Four rows at first; scrolled to its end, the list draws four more.
    assert_eq!(rows(&tab, "form:countries", "available").await.len(), 4);
    tab.run(&format!(
        "(() => {{ const list = document.getElementById({:?}); \
         const scroller = list.closest('.antilia-scrollbar') ?? list; \
         for (const each of [list, scroller]) {{ each.scrollTop = each.scrollHeight; \
         each.dispatchEvent(new Event('scroll')); }} }})()",
        list("form:countries", "available")
    ))
    .await;
    tab.wait_for(&format!(
        "document.getElementById({:?}).querySelectorAll('.antilia-palette-item').length > 4",
        list("form:countries", "available")
    ))
    .await;

    // The words typed at the start of the words of a label.
    tab.click(&format!("{} .antilia-palette-filter", by_id("bails-form:countries")))
        .await;
    tab.type_text("s ge").await;
    tab.wait_for(&format!(
        "document.getElementById({:?}).querySelectorAll('.antilia-palette-item:not([hidden])').length === 1",
        list("form:countries", "available")
    ))
    .await;
    assert_eq!(rows(&tab, "form:countries", "available").await, ["South Georgia"]);
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[...document.getElementById({:?}).querySelectorAll('.antilia-palette-match')]\
             .map((match) => match.textContent)",
            list("form:countries", "available")
        ))
        .await,
        ["S", "Ge"]
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_matcher_of_ones_own_filters_and_underlines_what_it_matched() {
    let (_server, browser, tab) = page().await;

    tab.click(&format!("{} .antilia-palette-filter", by_id("bails-form:initials")))
        .await;
    tab.type_text("sa").await;
    tab.wait_for(&format!(
        "document.getElementById({:?}).querySelectorAll('.antilia-palette-item:not([hidden])').length === 1",
        list("form:initials", "available")
    ))
    .await;
    assert_eq!(rows(&tab, "form:initials", "available").await, ["South Africa"]);
    assert_eq!(
        tab.eval::<Vec<String>>(&format!(
            "[...document.getElementById({:?}).querySelectorAll('.antilia-palette-match')]\
             .map((match) => match.textContent)",
            list("form:initials", "available")
        ))
        .await,
        ["S", "A"]
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_select_is_the_field_the_form_sends() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/palette")).await;

    let shows = |selector: String| {
        format!(
            "(() => {{ const box = document.querySelector({selector:?}).getBoundingClientRect(); \
             return box.width > 20 && box.height > 10; }})()"
        )
    };
    assert!(
        tab.eval::<bool>(&shows(by_id("bails-form:colors-control"))).await,
        "the <select> shows"
    );
    assert!(
        !tab.eval::<bool>(&shows(by_id(&list("form:colors", "available")))).await,
        "the lists do not"
    );
    // The user chooses in the <select>s, and the form posts them: the columns in the order of their options.
    tab.run(
        "document.getElementById('bails-form:colors-control').options[0].selected = true; \
         document.getElementById('bails-form:columns-control').options[1].selected = false;",
    )
    .await;
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === 'sent Red, Green / Country / Spain'",
        by_path("said")
    ))
    .await;
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}
