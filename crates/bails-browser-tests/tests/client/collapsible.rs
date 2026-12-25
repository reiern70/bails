//! The collapsible panels (#415) in a browser: one that remembers tells the server each toggle, which it keeps, one
//! that does not tells nothing, and a panel the server writes again open tells nothing either.

use antilia_widgets::font_awesome::ERASER;
use antilia_widgets::{Button, ButtonOptions, ButtonSize, CollapsibleActions, CollapsiblePanel, WidgetsExt};
use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const COUNTRIES: Handle = Handle::new();
const INNER_TOGGLES: Handle = Handle::new();
const OUTER_TOGGLES: Handle = Handle::new();

#[template("collapsible_page.html")]
struct CountriesView;

#[derive(Default, Serialize, Deserialize)]
struct Countries {
    plain: bool,
    outer: bool,
    inner: bool,
    listed: bool,
    outer_toggles: u32,
    inner_toggles: u32,
    countries: Vec<String>,
}

struct CountriesPage;

impl Page for CountriesPage {
    type Params = ();
    type State = Countries;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Countries> {
        Ok(Countries {
            outer: true,
            listed: true,
            countries: vec!["Panama".to_owned(), "Spain".to_owned()],
            ..Countries::default()
        })
    }

    fn build(_countries: &Countries) -> Box<dyn Component<Countries>> {
        Box::new(CountriesView {
            outer_toggles: Label::new(|c: &Countries| c.outer_toggles.to_string()).handle(OUTER_TOGGLES),
            inner_toggles: Label::new(|c: &Countries| c.inner_toggles.to_string()).handle(INNER_TOGGLES),
            plain: CollapsiblePanel::new(lens!(Countries => plain), |_: &Countries| "Plain".to_owned()),
            outer: CollapsiblePanel::new(lens!(Countries => outer), |_: &Countries| "Outer".to_owned())
                .remember()
                .on_toggle(|c: &mut Countries, cx| {
                    c.outer_toggles += 1;
                    cx.add(&OUTER_TOGGLES);
                })
                .with_children(countries_view::Outer {
                    inner: CollapsiblePanel::new(lens!(Countries => inner), |_: &Countries| "Inner".to_owned())
                        .remember()
                        .on_toggle(|c: &mut Countries, cx| {
                            c.inner_toggles += 1;
                            cx.add(&INNER_TOGGLES);
                        }),
                }),
            countries: CollapsiblePanel::new(lens!(Countries => listed), |c: &Countries| {
                format!("Country ({})", c.countries.len())
            })
            .remember()
            .with_children(countries_view::Countries {
                actions: CollapsibleActions::new(countries_view::countries::Actions {
                    clear: Button::new(|_: &Countries| {
                        ButtonOptions::new("Clear")
                            .icon(ERASER)
                            .size(ButtonSize::Small)
                            .icon_only()
                    })
                    .on("click", |c: &mut Countries, cx| {
                        c.countries.clear();
                        cx.add(&COUNTRIES);
                    }),
                }),
            })
            .handle(COUNTRIES),
        })
    }
}

async fn serve() -> Server {
    let app = App::builder()
        .mount::<CountriesPage>("/countries")
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

const OUTER: &str = "document.querySelector('#bails-outer > details')";
const INNER: &str = "document.querySelector('#bails-outer > details details')";

async fn ready(tab: &Tab) {
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
}

async fn text(tab: &Tab, id: &str) -> String {
    tab.eval(&format!("document.getElementById('{id}').textContent")).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_remembering_panel_tells_the_server_its_toggles_and_one_written_again_tells_nothing() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/countries")).await;
    ready(&tab).await;

    tab.click("#bails-plain summary").await;
    tab.wait_for("document.querySelector('#bails-plain > details').open")
        .await;
    tab.click("#bails-outer > details details > summary").await;
    let ajax = server.wait_for_answers(1).await;
    assert_eq!(ajax.len(), 1, "a panel that forgets tells nothing: {ajax:?}");
    assert_eq!(ajax[0].event().as_deref(), Some("outer:inner.toggle"));
    assert_eq!(ajax[0].field("open"), Some("true"));
    tab.wait_for("document.getElementById('bails-inner_toggles').textContent === '1'")
        .await;
    assert_eq!(
        text(&tab, "bails-outer_toggles").await,
        "0",
        "the outer panel did not toggle"
    );
    assert_eq!(
        tab.eval::<String>(&format!("{INNER}.dataset.antiliaExpanded")).await,
        "true"
    );

    tab.click("#bails-countries .antilia-collapsible-actions button").await;
    tab.wait_for("document.querySelector('#bails-countries summary').textContent === 'Country (0)'")
        .await;
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax.len(), 2, "the panel written again open tells nothing: {ajax:?}");
    assert!(
        tab.eval::<bool>("document.querySelector('#bails-countries > details').open")
            .await
    );

    tab.click("#bails-outer > details > summary").await;
    tab.wait_for("document.getElementById('bails-outer_toggles').textContent === '1'")
        .await;
    assert_eq!(server.wait_for_answers(3).await[2].field("open"), Some("false"));

    tab.reload().await;
    ready(&tab).await;
    assert!(
        !tab.eval::<bool>(&format!("{OUTER}.open")).await,
        "the server keeps the outer panel closed"
    );
    assert!(
        tab.eval::<bool>(&format!("{INNER}.open")).await,
        "and the inner one open"
    );
    assert!(
        !tab.eval::<bool>("document.querySelector('#bails-plain > details').open")
            .await
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_actions_of_a_panel_sit_on_its_header() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/countries")).await;
    ready(&tab).await;

    let inside: bool = tab
        .eval(
            "(() => { const header = document.querySelector('#bails-countries summary').getBoundingClientRect(); \
             const actions = document.querySelector('#bails-countries .antilia-collapsible-actions').getBoundingClientRect(); \
             const middle = (actions.top + actions.bottom) / 2; \
             return middle > header.top && middle < header.bottom && actions.right <= header.right; })()",
        )
        .await;
    assert!(inside, "the actions sit on the header");
}
