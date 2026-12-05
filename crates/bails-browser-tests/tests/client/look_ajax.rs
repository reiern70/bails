//! A page whose look changes by Ajax (#104): its data table, its drop-down and its copy button, started in the light
//! look, show the dark one as they would had the page loaded in it, and are still the widgets they were.

use std::sync::Mutex;

use antilia_widgets::table::{AntiliaTable, Column, TableState};
use antilia_widgets::{Clipboard, Dropdown, Look, WidgetTextsExt, WidgetsExt, fields};
use axum::Router;
use bails::data::{DataProvider, Query};
use bails::{
    App, Component, ComponentExt, Container, Form, Keyed, Link, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_id, eventually};
use serde::{Deserialize, Serialize};

#[template("look_ajax.html")]
struct LooksView;

/// The fruits, which the table shows and the drop-down chooses among.
const FRUITS: [&str; 12] = [
    "Apple", "Banana", "Cherry", "Date", "Fig", "Grape", "Kiwi", "Lemon", "Mango", "Orange", "Pear", "Plum",
];

/// A fruit, a row of the table.
#[derive(Clone, Serialize, Deserialize)]
struct Fruit {
    id: usize,
    name: String,
}

impl Keyed for Fruit {
    type Key = usize;

    fn key(&self) -> usize {
        self.id
    }
}

/// The fruits, a page of them at a time.
struct Fruits;

impl DataProvider for Fruits {
    type Row = Fruit;
    type Filter = String;

    async fn count(&self, _filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(FRUITS.len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Fruit>> {
        let fruits: Vec<Fruit> = (0..FRUITS.len()).map(fruit).collect();
        Ok(query.slice(&fruits).to_vec())
    }

    async fn row(&self, id: &usize, _cx: &PageContext<'_>) -> Result<Option<Fruit>> {
        Ok((*id < FRUITS.len()).then(|| fruit(*id)))
    }
}

/// The fruit of number `id`.
fn fruit(id: usize) -> Fruit {
    Fruit {
        id,
        name: FRUITS[id].to_owned(),
    }
}

/// The page's state.
#[derive(Default, Serialize, Deserialize)]
struct Looks {
    look: Look,
    fruit: String,
    fruits: TableState<String>,
}

struct LooksPage;

impl Page for LooksPage {
    type Params = ();
    type State = Looks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Looks> {
        Ok(Looks {
            look: Look::Light,
            fruit: FRUITS[0].to_owned(),
            ..Looks::default()
        })
    }

    fn build(_looks: &Looks) -> Box<dyn Component<Looks>> {
        Box::new(LooksView {
            page: Container::new(looks_view::Page {
                light: look(Look::Light),
                dark: look(Look::Dark),
                form: Form::new(looks_view::page::Form {
                    fruit: Dropdown::new(lens!(Looks => fruit), |_: &Looks| {
                        FRUITS.iter().map(|fruit| (*fruit).to_owned()).collect::<Vec<_>>()
                    }),
                }),
                copy: Clipboard::copying(|_: &Looks| "A-1001".to_owned()),
                fruits: AntiliaTable::new(Fruits, lens!(Looks => fruits)).columns(looks_view::page::Fruits {
                    name: Column::new(fields!(Fruit: name)),
                }),
            })
            .append_attribute("class", |looks: &Looks| looks.look, " "),
        })
    }
}

/// The link that gives the page `chosen` look: the answer updates the whole `<body>`.
fn look(chosen: Look) -> impl Component<Looks> {
    Link::new(move |looks: &mut Looks, cx| {
        looks.look = chosen;
        cx.add("page");
    })
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "name = Name")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<LooksPage>("/")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build()
}

/// Defines `window.colors()`, the colors of every widget's element and of each element inside it, in the order of
/// the document: its background, its text's and its border's, and the color the scroll bars it holds paint below
/// them.
const COLORS: &str = "window.colors = () => Array.from(document.querySelectorAll('[data-antilia], [data-antilia] *'), \
     (element) => { const style = getComputedStyle(element); \
     return [element.tagName, element.className?.baseVal ?? element.className, style.backgroundColor, style.color, \
     style.borderTopColor, element.style.getPropertyValue('--antilia-scrollbar-background')].join(' '); })";

/// Waits until the widgets of the page are started: the table shows its fruits, the drop-down its button, and the
/// copy button copies.
async fn started(tab: &Tab) {
    tab.wait_for(&format!(
        "document.querySelectorAll('#bails-page\\\\:fruits tbody tr[data-key]').length === {} \
         && document.querySelector('[data-antilia=\"dropdown\"] [aria-haspopup=\"listbox\"]') !== null \
         && document.getElementById('bails-page:copy').hasAttribute('data-antilia-copy')",
        FRUITS.len()
    ))
    .await;
    tab.run(COLORS).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_widgets_take_the_look_an_ajax_answer_gives_the_page() {
    let server = bails_browser_tests::Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    started(&tab).await;
    let light = tab.eval::<Vec<String>>("colors()").await;
    tab.run(
        "window.widgets = Array.from(document.querySelectorAll('[data-antilia]')); \
         window.rows = document.querySelector('#bails-page\\\\:fruits tbody tr[data-key]')",
    )
    .await;

    // The page takes the dark look by Ajax.
    tab.click(&by_id("bails-page:dark")).await;
    tab.wait_for("document.body.classList.contains('antilia-theme-dark')")
        .await;

    // The page loaded anew, in a tab of its own, shows the widgets in the dark look.
    let url = tab.eval::<String>("location.href").await;
    let fresh = browser.open(&url).await;
    started(&fresh).await;
    let dark = fresh.eval::<Vec<String>>("colors()").await;
    assert_ne!(dark, light, "the dark look has other colors than the light one");
    assert!(
        dark.iter().any(|colors| colors.ends_with("rgb(30, 36, 44)")),
        "the drop-down's list has scroll bars on the dark surface: {dark:#?}"
    );

    // The first tab comes back to the front (#138): behind the new one the browser draws no frames for it, so a
    // transition the dark look started there just before, as the drop-down toggle's border color, waits at its first
    // color, the light look's, for as long as the tab stays behind.
    tab.page()
        .bring_to_front()
        .await
        .expect("the first tab comes to the front");

    // Every widget the page started in the light look shows the dark one so too.
    let last = Mutex::new(Vec::new());
    eventually(
        "the widgets in the dark look",
        || async {
            let colors = tab.eval::<Vec<String>>("colors()").await;
            let same = colors == dark;
            *last.lock().unwrap() = colors;
            same.then_some(())
        },
        || {
            let colors = last.lock().unwrap();
            let differ: Vec<_> = colors
                .iter()
                .zip(&dark)
                .filter(|(ajax, fresh)| ajax != fresh)
                .map(|(ajax, fresh)| format!("  after the answer: {ajax}\n  loaded anew:      {fresh}"))
                .collect();
            format!(
                "{} elements against {}; they differ in\n{}",
                colors.len(),
                dark.len(),
                differ.join("\n")
            )
        },
    )
    .await;

    // They are the widgets started in the light look, not started again: the client kept their elements and the
    // table's rows.
    assert!(
        tab.eval::<bool>(
            "window.widgets.length === 3 \
             && window.widgets.every((widget, i) => widget === document.querySelectorAll('[data-antilia]')[i]) \
             && window.rows === document.querySelector('#bails-page\\\\:fruits tbody tr[data-key]')"
        )
        .await
    );
    browser.close().await;
}
