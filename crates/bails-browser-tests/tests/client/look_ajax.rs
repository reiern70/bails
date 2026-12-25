//! A page whose theme changes by Ajax (#104): its data table, rendered on the server (#229), its drop-downs and its copy
//! button, started in the light theme, show the dark one as they would had the page loaded in it, and are still the
//! elements they were; and the
//! theme chosen in its `ThemeChoice` (#223) is the page's.

use std::sync::Mutex;

use antilia_widgets::table::{AntiliaTable, Column, Reading, TableData, TableState};
use antilia_widgets::{Clipboard, Dropdown, Theme, ThemeChoice, ThemeExt, WidgetTextsExt, WidgetsExt, fields};
use axum::Router;
use bails::data::{DataProvider, Query};
use bails::{
    App, Component, ComponentExt, Container, DataPage, DuplicateTabs, Form, Handle, InState, Keyed, Link, Loaded, Mode,
    PageContext, Result, Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Tab, by_id, by_path, eventually};
use serde::{Deserialize, Serialize};

const PAGE: Handle = Handle::new();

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
    theme: Theme,
    fruit: String,
    fruits: TableState<String>,
}

/// What the page reads for each request: the fruits the table shows.
struct Shown {
    fruits: TableData<Fruit>,
}

type View = Loaded<Looks, Shown>;

struct LooksPage;

impl DataPage for LooksPage {
    type Params = ();
    type State = Looks;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Looks> {
        Ok(Looks {
            theme: Theme::DEFAULT,
            fruit: FRUITS[0].to_owned(),
            ..Looks::default()
        })
    }

    async fn load(looks: &Looks, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            fruits: Reading::new().load(&Fruits, &looks.fruits, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(LooksView {
            page: Container::new(looks_view::Page {
                light: theme(Theme::DEFAULT),
                dark: theme(Theme::DARK),
                theme: ThemeChoice::new(InState(lens!(Looks => theme)), "page"),
                form: Form::new(looks_view::page::Form {
                    fruit: Dropdown::new(InState(lens!(Looks => fruit)), |_: &View| {
                        FRUITS.iter().map(|fruit| (*fruit).to_owned()).collect::<Vec<_>>()
                    }),
                }),
                copy: Clipboard::copying(|_: &View| "A-1001".to_owned()),
                fruits: AntiliaTable::new(InState(lens!(Looks => fruits)), |page: &View| &page.data().fruits).columns(
                    looks_view::page::Fruits {
                        name: Column::new(fields!(Fruit: name)),
                    },
                ),
            })
            .theme(|page: &View| page.theme.clone())
            .handle(PAGE),
        })
    }
}

/// The link that gives the page `chosen` theme: the answer updates the whole `<body>`.
fn theme(chosen: Theme) -> impl Component<View> {
    Link::new(move |page: &mut View, cx| {
        page.theme = chosen.clone();
        cx.add(&PAGE);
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
        // The test loads the page's version anew in a second tab, which by default would go to the home page (#180).
        .duplicate_tabs(DuplicateTabs::Allow)
        .mode(Mode::Development)
        .build()
}

/// Defines `window.colors()`, the colors of every widget's element and of each element inside it, in the order of
/// the document: its background, its text's and its border's, and the color the scroll bars it holds paint below
/// them.
const COLORS: &str = "window.colors = () => Array.from(document.querySelectorAll(\
     '[data-antilia-table], [data-antilia-table] *, [data-antilia-dropdown], [data-antilia-dropdown] *, \
     [data-antilia-copy], [data-antilia-copy] *'), \
     (element) => { const style = getComputedStyle(element); \
     return [element.tagName, element.className?.baseVal ?? element.className, style.backgroundColor, style.color, \
     style.borderTopColor, element.style.getPropertyValue('--antilia-scrollbar-background')].join(' '); })";

/// The selector of the widgets an answer that changes the theme keeps: all but the theme choice, whose value changes.
const KEPT: &str = "'[data-antilia-table], [data-antilia-dropdown]:not([bails\\\\:path=\"page:theme\"]), \
     [data-antilia-copy]'";

/// Waits until the widgets of the page are started: the table shows its fruits, the drop-downs' module hides their
/// `<select>`s (#229), and the copy button copies.
async fn started(tab: &Tab) {
    tab.wait_for(&format!(
        "document.querySelectorAll('#bails-page\\\\:fruits tbody tr[data-key]').length === {} \
         && document.querySelectorAll('[data-antilia-dropdown] > select[aria-hidden=\"true\"]').length === 2 \
         && byPath('page:copy').hasAttribute('data-antilia-copy')",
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
    tab.run(&format!(
        "window.widgets = Array.from(document.querySelectorAll({KEPT})); \
         window.rows = document.querySelector('#bails-page\\\\:fruits tbody tr[data-key]')",
    ))
    .await;

    // The page takes the dark theme by Ajax.
    tab.click(&by_path("page:dark")).await;
    tab.wait_for("document.body.classList.contains('antilia-theme-dark')")
        .await;

    // The page loaded anew, in a tab of its own, shows the widgets in the dark theme.
    let url = tab.eval::<String>("location.href").await;
    let fresh = browser.open(&url).await;
    started(&fresh).await;
    let dark = fresh.eval::<Vec<String>>("colors()").await;
    assert_ne!(dark, light, "the dark theme has other colors than the light one");
    let toggle = |colors: &[String]| {
        colors
            .iter()
            .find(|colors| colors.starts_with("BUTTON antilia-dropdown-toggle "))
            .cloned()
    };
    assert!(
        toggle(&light).is_some(),
        "the drop-downs the server draws are there: {light:#?}"
    );
    assert_ne!(
        toggle(&dark),
        toggle(&light),
        "the drop-down's button takes the dark theme"
    );

    // The first tab comes back to the front (#138): behind the new one the browser draws no frames for it, so a
    // transition the dark theme started there just before, as the drop-down toggle's border color, waits at its first
    // color, the light theme's, for as long as the tab stays behind.
    tab.page()
        .bring_to_front()
        .await
        .expect("the first tab comes to the front");

    // Every widget the page started in the light theme shows the dark one so too.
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

    // They are the elements of the light theme, not drawn again: the client kept the widgets' elements and the
    // table's rows. The theme choice, whose value the answer changed, was drawn anew.
    assert!(
        tab.eval::<bool>(&format!(
            "window.widgets.length === 3 \
             && window.widgets.every((widget, i) => widget === document.querySelectorAll({KEPT})[i]) \
             && window.rows === document.querySelector('#bails-page\\\\:fruits tbody tr[data-key]')"
        ))
        .await
    );
    browser.close().await;
}

/// Clicks the option of the open list of the theme choice whose text is `text`, once it is there.
async fn choose(tab: &Tab, text: &str) {
    let options = "Array.from(byPath('page:theme').querySelectorAll('[role=\"option\"]'))";
    tab.wait_for(&format!(
        "{options}.some((option) => option.textContent.trim() === '{text}')"
    ))
    .await;
    tab.run(&format!(
        "{options}.find((option) => option.textContent.trim() === '{text}').click()"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_theme_chosen_in_the_theme_choice_is_the_pages() {
    let server = bails_browser_tests::Server::start(Router::new().bails(app())).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    started(&tab).await;
    let open = format!("{} > button", by_path("page:theme"));

    // The navy theme, with its page's background, `--antilia-theme-page`.
    tab.click(&open).await;
    choose(&tab, "Navy blue").await;
    tab.wait_for(
        "document.body.classList.contains('antilia-theme-navy') \
         && getComputedStyle(document.body).backgroundColor === 'rgb(240, 241, 245)'",
    )
    .await;
    assert_eq!(tab.value(&by_id("bails-page:theme-control")).await, "navy");
    assert!(!tab.eval::<bool>("document.body.hasAttribute('data-bs-theme')").await);

    // Bootstrap's dark theme also sets Bootstrap's mode, which the next theme takes away.
    tab.click(&open).await;
    choose(&tab, "Bootstrap (dark)").await;
    tab.wait_for(
        "document.body.classList.contains('antilia-theme-bootstrap-dark') \
         && document.body.getAttribute('data-bs-theme') === 'dark'",
    )
    .await;
    tab.click(&open).await;
    choose(&tab, "Dark").await;
    tab.wait_for(
        "document.body.classList.contains('antilia-theme-dark') && !document.body.hasAttribute('data-bs-theme')",
    )
    .await;
    browser.close().await;
}
