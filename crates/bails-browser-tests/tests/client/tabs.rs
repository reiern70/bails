//! The tabs of Advanced Widgets (#65, #229) in a browser, with Bails' own module: on the account example, a click on
//! a tab shows its panel, which the answer of its event brings, takes the panel left out and puts the tab into the
//! address bar, without loading the page; a handler in a panel updates it; and the page opens at the tab its URL
//! names. On a page of their own: a select the server refuses, or a page whose state expired, chooses the tab shown
//! before again; a tab chosen while an answer that draws the tabs is on its way stays chosen (#484); the menu of all tabs shows while the tabs overflow, an update of the tabs included, and opens and is
//! moved through by the pointer and the keys; and Home and End choose the first and the last tab. The page the module
//! leaves keeps the states of the contract of `@antilia/rendered` (#400).

use antilia_widgets::tabs::{Closing, Design, Orientation, TabsAt};
use antilia_widgets::{Tabs, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, Texts,
    lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::board::Forgetful;
use crate::markup_contract;

const TABS: Handle = Handle::new();
const TABS_BILLING_PLAN: Handle = Handle::new();

/// The JavaScript expression of the element of the panel of tab `key`.
fn panel(key: &str) -> String {
    format!("byPath('tabs:{key}')")
}

/// Waits until the tabs show tab `key`: its link is chosen, its panel shown and rendered, the others hidden.
async fn shows(tab: &Tab, key: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-tabs-tab-{key}').getAttribute('aria-selected') === 'true' && \
         !{panel}.hidden && !{panel}.hasAttribute('data-load') && !{panel}.hasAttribute('aria-busy') && \
         Array.from(document.querySelectorAll('#bails-tabs .antilia-tabs-panel'))\
             .every((other) => other === {panel} || other.hidden)",
        panel = panel(key)
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_tab_clicked_shows_its_panel_by_ajax_and_goes_into_the_address_bar() {
    let server = Server::start(Router::new().bails(account::app(Mode::Development))).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for("window.Bails !== undefined").await;

    // The tabs start with the page, at the first tab, with the menu of all tabs.
    tab.wait_for("document.querySelector('#bails-tabs .antilia-tabs-overflow-button') !== null")
        .await;
    shows(&tab, "profile").await;
    assert_eq!(tab.text(&by_path("tabs:profile:name")).await, "Ada Lovelace");
    assert!(
        tab.eval::<bool>(&format!("{}.hasAttribute('data-load')", panel("plan")))
            .await
    );
    tab.run("window.marker = 'kept'").await;

    // A click on the plan's tab brings its panel, and empties the profile's, without loading the page.
    tab.click(&by_id("bails-tabs-tab-plan")).await;
    shows(&tab, "plan").await;
    assert_eq!(tab.text(&by_path("tabs:plan:current")).await, "Free");
    assert!(
        !tab.has(&by_path("tabs:profile:name")).await,
        "the panel left is out of the page"
    );
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");
    assert_eq!(
        tab.eval::<String>("location.pathname + location.search.replace(/&s=.*/, '')")
            .await,
        "/?tab=plan"
    );

    // A link in the panel updates it.
    tab.click(&by_path("tabs:plan:upgrade")).await;
    tab.wait_for("byPath('tabs:plan:current').textContent === 'Pro'").await;

    // The invoices' tab shows the invoice the upgrade added.
    tab.click(&by_id("bails-tabs-tab-invoices")).await;
    shows(&tab, "invoices").await;
    assert_eq!(tab.text(&by_path("tabs:invoices:rows:0:what")).await, "Pro");

    // Back to the plan, rendered again, by the keyboard: the arrow keys move between the tabs.
    tab.run("document.getElementById('bails-tabs-tab-invoices').focus()")
        .await;
    tab.press("ArrowLeft").await;
    shows(&tab, "plan").await;
    assert_eq!(tab.text(&by_path("tabs:plan:current")).await, "Pro");
    assert_eq!(tab.eval::<String>("window.marker").await, "kept");

    // The page loaded again opens at the tab its URL names.
    tab.reload().await;
    tab.wait_for("window.marker === undefined && window.Bails !== undefined")
        .await;
    shows(&tab, "plan").await;
    assert_eq!(tab.text(&by_path("tabs:plan:current")).await, "Pro");

    let other = browser.open(&server.url("/?tab=invoices")).await;
    shows(&other, "invoices").await;
    assert_eq!(other.text(&by_path("tabs:invoices:none")).await, "No invoices yet.");
}

#[template("tabs_refused.html")]
struct RefusedView;

#[derive(Default, Serialize, Deserialize)]
struct Refused {
    tab: String,
    /// Whether the billing's tab is hidden: the server no longer shows it, though the page still does.
    hidden: bool,
}

struct RefusedPage;

impl Page for RefusedPage {
    type Params = ();
    type State = Refused;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Refused> {
        Ok(Refused::default())
    }

    fn build(_refused: &Refused) -> Box<dyn Component<Refused>> {
        Box::new(RefusedView {
            hide: Link::new(|refused: &mut Refused, cx| {
                refused.hidden = true;
                cx.keep_page();
            }),
            again: Link::new(|_: &mut Refused, cx| cx.add(&TABS)),
            tabs: Tabs::new("tab", lens!(Refused => tab))
                .lazy()
                .with_children(refused_view::Tabs {
                    profile: Container::new(refused_view::tabs::Profile {
                        name: Label::new(|_: &Refused| "Ada"),
                    }),
                    billing: Container::new(refused_view::tabs::Billing {
                        plan: Label::new(|_: &Refused| "Free"),
                    })
                    .visible_when(|refused: &Refused| !refused.hidden),
                    history: Container::new(refused_view::tabs::History {
                        visits: Label::new(|_: &Refused| 3),
                    }),
                })
                .handle(TABS),
        })
    }
}

/// Serves the page of the tabs, with a store that forgets when told.
async fn refused(store: &Forgetful) -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "profile = Profile\nbilling = Billing\nhistory = History\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<RefusedPage>("/tabs")
        .widgets()
        .texts(texts)
        .store(store.clone())
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/tabs")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

/// Waits until the tabs of the page of their own show tab `key`, and its panel alone, none of them busy.
async fn settled(tab: &Tab, key: &str) {
    tab.wait_for(&format!(
        "document.getElementById('tabs-tab-{key}').getAttribute('aria-selected') === 'true' && \
         document.querySelectorAll('#tabs [aria-selected=\"true\"]').length === 1 && \
         [...document.querySelectorAll('#tabs .antilia-tabs-panel')]\
             .every((panel) => panel.hidden === (panel.dataset.tab !== '{key}') && !panel.hasAttribute('aria-busy'))"
    ))
    .await;
}

/// The `data-tab` of the element with the focus.
async fn focused(tab: &Tab) -> String {
    tab.eval("document.activeElement?.dataset.tab ?? document.activeElement?.parentElement?.dataset.tab ?? ''")
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_select_the_server_refuses_chooses_the_tab_shown_before_again() {
    let (server, _browser, tab) = refused(&Forgetful::default()).await;
    settled(&tab, "profile").await;
    tab.run("Bails.configure({ veilDelay: 60000 })").await;

    // The server hides the billing's tab, which the page still shows.
    tab.click(&by_path("hide")).await;
    server.wait_for_answers(1).await;

    // The keyboard chooses it: it shows at once, its panel busy until the answer.
    tab.run("document.getElementById('tabs-tab-profile').focus()").await;
    server.hold();
    tab.press("ArrowRight").await;
    tab.wait_for(
        "document.getElementById('tabs-tab-billing').getAttribute('aria-selected') === 'true' && \
         !byPath('tabs:billing').hidden && \
         byPath('tabs:billing').getAttribute('aria-busy') === 'true' && \
         byPath('tabs:profile').hidden",
    )
    .await;
    assert_eq!(focused(&tab).await, "billing");
    server.open();

    // Refused: the profile's tab again, nothing busy, and the focus back on it.
    settled(&tab, "profile").await;
    assert_eq!(focused(&tab).await, "profile", "the focus goes back to the tab shown");
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax[1].field("tab"), Some("billing"));
    assert_eq!(ajax[1].status, Some(StatusCode::NOT_FOUND));
    assert_eq!(
        tab.eval::<String>("byPath('tabs:profile').textContent.trim()").await,
        "Ada",
        "the panel shown before is left as it was"
    );

    // The tabs it still shows are chosen as before.
    tab.click(&by_id("tabs-tab-history")).await;
    settled(&tab, "history").await;
    assert_eq!(tab.text(&by_path("tabs:history:visits")).await, "3");
}

/// The ids of the tabs' links that Tab reaches.
async fn tab_stops(tab: &Tab) -> Vec<String> {
    tab.eval(
        "[...document.querySelectorAll('#tabs [role=tab]')].filter((link) => link.tabIndex >= 0).map((link) => link.id)",
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn tab_reaches_every_tab_without_scripts_and_the_chosen_one_with_them() {
    let (server, browser, tab) = refused(&Forgetful::default()).await;
    settled(&tab, "profile").await;
    assert_eq!(tab_stops(&tab).await, ["tabs-tab-profile"]);

    // An update writes the links as the server does, and the module takes the others out of the order again.
    tab.click(&by_path("again")).await;
    server.wait_for_answers(1).await;
    settled(&tab, "profile").await;
    tab.wait_for(
        "[...document.querySelectorAll('#tabs [role=tab]')].filter((link) => link.tabIndex >= 0).length === 1",
    )
    .await;
    assert_eq!(tab_stops(&tab).await, ["tabs-tab-profile"]);

    // Without scripts Tab goes through them all (#1116), and Enter follows the link.
    let plain = browser.open_without_scripts(&server.url("/tabs")).await;
    plain.run("document.getElementById('tabs-tab-profile').focus()").await;
    for key in ["billing", "history"] {
        plain.press("Tab").await;
        plain
            .wait_for(&format!("document.activeElement?.id === 'tabs-tab-{key}'"))
            .await;
    }
    plain.press("Enter").await;
    plain
        .wait_for("new URLSearchParams(location.search).get('tab') === 'history'")
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_tab_chosen_while_an_answer_that_draws_the_tabs_is_on_its_way_stays_chosen() {
    let (server, _browser, tab) = refused(&Forgetful::default()).await;
    settled(&tab, "profile").await;
    tab.run("Bails.configure({ veilDelay: 60000 })").await;

    // An event whose answer draws the tabs is held, and a tab chosen meanwhile waits behind it.
    server.hold();
    tab.click(&by_path("again")).await;
    server.wait_for_ajax(1).await;
    tab.click(&by_id("tabs-tab-history")).await;
    tab.wait_for("document.getElementById('tabs-tab-history').getAttribute('aria-selected') === 'true'")
        .await;
    server.open();

    // The tabs come back as the server had them, with the profile's tab, before the select makes the history's its own.
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax[1].field("tab"), Some("history"));
    settled(&tab, "history").await;
    assert_eq!(tab.text(&by_path("tabs:history:visits")).await, "3");

    // The server has it: the next answer that draws the tabs draws them at it.
    tab.click(&by_path("again")).await;
    server.wait_for_answers(3).await;
    settled(&tab, "history").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_select_for_a_page_whose_state_expired_loads_it_again_at_the_tab_before() {
    let store = Forgetful::default();
    let (server, _browser, tab) = refused(&store).await;
    settled(&tab, "profile").await;
    tab.run("window.marker = 'kept'").await;

    store.forget();
    tab.click(&by_id("tabs-tab-history")).await;

    // The answer loads the page's address again, a fresh page at its first tab: the one shown before.
    tab.wait_for("window.marker === undefined && window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let ajax = server.ajax();
    assert_eq!(ajax.last().and_then(|last| last.field("tab")), Some("history"));
    assert_eq!(
        ajax.last().and_then(|last| last.answer.clone()),
        Some(serde_json::json!({ "v": 1, "reload": true }))
    );
    settled(&tab, "profile").await;
    assert_eq!(tab.text(&by_path("tabs:profile:name")).await, "Ada");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_menu_of_all_tabs_shows_while_they_overflow_and_chooses_a_tab() {
    let (server, _browser, tab) = refused(&Forgetful::default()).await;
    settled(&tab, "profile").await;
    let menu_hidden = "document.getElementById('tabs-all').hidden";
    assert!(tab.eval::<bool>(menu_hidden).await, "the tabs fit: no menu");

    // Narrower than its tabs, the list shows the menu's button. The page around them is narrowed, as an update of the
    // tabs writes their element as the server does.
    tab.run("document.body.style.width = '9em'").await;
    tab.wait_for(&format!("!{menu_hidden}")).await;

    // The pointer opens it, the focus staying on the button.
    let open = "!document.getElementById('tabs-all-menu').hidden && \
                document.getElementById('tabs-all-button').getAttribute('aria-expanded') === 'true'";
    tab.click(&by_id("tabs-all-button")).await;
    tab.wait_for(open).await;
    assert_eq!(tab.eval::<String>("document.activeElement.id").await, "tabs-all-button");
    assert!(
        tab.eval::<bool>(
            "(() => { const menu = document.getElementById('tabs-all-menu').getBoundingClientRect(); \
             return menu.left >= 0 && menu.right <= innerWidth && menu.top >= \
             document.getElementById('tabs-all-button').getBoundingClientRect().bottom - 1; })()"
        )
        .await,
        "the menu opens under its button, in the window"
    );

    // The keys move through its entries; Escape closes it, the focus back on the button.
    tab.press("ArrowDown").await;
    assert_eq!(focused(&tab).await, "profile");
    tab.press("ArrowDown").await;
    assert_eq!(focused(&tab).await, "billing");
    tab.press("End").await;
    assert_eq!(focused(&tab).await, "history");
    tab.press("Home").await;
    assert_eq!(focused(&tab).await, "profile");
    tab.press("ArrowUp").await;
    assert_eq!(focused(&tab).await, "history");
    tab.press("Escape").await;
    tab.wait_for("document.getElementById('tabs-all-menu').hidden").await;
    assert_eq!(tab.eval::<String>("document.activeElement.id").await, "tabs-all-button");

    // ArrowUp opens it at its last entry, and Enter chooses it: its tab, in view, with the focus.
    tab.press("ArrowUp").await;
    tab.wait_for(open).await;
    assert_eq!(focused(&tab).await, "history");
    tab.press("Enter").await;
    settled(&tab, "history").await;
    assert_eq!(tab.text(&by_path("tabs:history:visits")).await, "3");
    assert!(
        tab.eval::<bool>("document.getElementById('tabs-all-menu').hidden")
            .await
    );
    assert_eq!(
        tab.eval::<String>("document.activeElement.id").await,
        "tabs-tab-history"
    );
    // The tab chosen is clear of the menu's button.
    tab.wait_for(
        "document.getElementById('tabs-tab-history').getBoundingClientRect().right <= \
         document.getElementById('tabs-all').getBoundingClientRect().left + 1",
    )
    .await;

    // A click outside the menu closes it.
    tab.click(&by_id("tabs-all-button")).await;
    tab.wait_for(open).await;
    tab.click("h1").await;
    tab.wait_for("document.getElementById('tabs-all-menu').hidden").await;

    // An update of the tabs writes the menu hidden: it shows again, as they still overflow.
    let answers = server.ajax().len();
    tab.click(&by_path("again")).await;
    server.wait_for_answers(answers + 1).await;
    tab.wait_for(&format!("!{menu_hidden}")).await;
    settled(&tab, "history").await;

    // Wide again, the tabs fit, and the button goes.
    tab.run("document.body.style.width = ''").await;
    tab.wait_for(menu_hidden).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn home_and_end_choose_the_first_and_the_last_tab() {
    let (_server, _browser, tab) = refused(&Forgetful::default()).await;
    settled(&tab, "profile").await;
    tab.run("document.getElementById('tabs-tab-profile').focus()").await;

    tab.press("End").await;
    settled(&tab, "history").await;
    assert_eq!(focused(&tab).await, "history");
    assert_eq!(tab.text(&by_path("tabs:history:visits")).await, "3");

    tab.press("Home").await;
    settled(&tab, "profile").await;
    assert_eq!(focused(&tab).await, "profile");
    assert_eq!(tab.text(&by_path("tabs:profile:name")).await, "Ada");

    // The arrows go round.
    tab.press("ArrowLeft").await;
    settled(&tab, "history").await;
    tab.press("ArrowRight").await;
    settled(&tab, "profile").await;
}

// The contract of `@antilia/rendered`: the pages of the crate's own test, whose markup is that of its fixtures.

#[template("tabs_settings.html")]
struct SettingsView;

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    tab: String,
    plan: String,
}

struct SettingsPage;

impl Page for SettingsPage {
    type Params = ();
    type State = Settings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings {
            tab: String::new(),
            plan: "Free".into(),
        })
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(SettingsView {
            tabs: Tabs::new("tab", lens!(Settings => tab)).with_children(settings_view::Tabs {
                profile: Container::new(settings_view::tabs::Profile {
                    name: Label::new(|_: &Settings| "Ana"),
                }),
                billing: Container::new(settings_view::tabs::Billing {
                    plan: Label::new(|settings: &Settings| settings.plan.clone()).handle(TABS_BILLING_PLAN),
                    upgrade: Link::new(|settings: &mut Settings, cx| {
                        settings.plan = "Pro".into();
                        cx.add(&TABS_BILLING_PLAN);
                    }),
                }),
            }),
        })
    }
}

#[template("tabs_reports.html")]
struct ReportsView;

#[derive(Default, Serialize, Deserialize)]
struct Reports {
    report: String,
}

struct ReportsPage;

impl Page for ReportsPage {
    type Params = ();
    type State = Reports;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Reports> {
        Ok(Reports { report: "sales".into() })
    }

    fn build(_reports: &Reports) -> Box<dyn Component<Reports>> {
        Box::new(ReportsView {
            reports: Tabs::new("report", lens!(Reports => report))
                .lazy()
                .orientation(Orientation::Vertical)
                .design(Design::Pills)
                .with_children(reports_view::Reports {
                    sales: Container::new(reports_view::reports::Sales {
                        total: Label::new(|_: &Reports| 1200),
                    }),
                    stock: Container::new(reports_view::reports::Stock {
                        items: Label::new(|_: &Reports| 40),
                    }),
                    staff: Container::new(reports_view::reports::Staff {
                        people: Label::new(|_: &Reports| 7),
                    }),
                }),
        })
    }
}

/// The application of the settings and the reports.
fn contract_app() -> Router {
    let texts = Texts::builder()
        .add(
            "en",
            "profile = Your profile\nbilling = Billing\nsales = Sales\nstock = Stock\nstaff = Staff\n",
        )
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    Router::new().bails(
        App::builder()
            .mount::<SettingsPage>("/settings")
            .mount::<ReportsPage>("/reports")
            .widgets()
            .texts(texts)
            .mode(Mode::Development)
            .build(),
    )
}

/// The JavaScript expression of the page as the contract checks it: its markup, without the style attributes the module
/// sets through the CSSOM, which a strict Content Security Policy lets it set.
const MARKUP: &str = "(() => { const copy = document.documentElement.cloneNode(true); \
                      copy.querySelectorAll('[style]').forEach((element) => element.removeAttribute('style')); \
                      return copy.outerHTML; })()";

/// What in the page `html` breaks the contract's `state`, whose fixture `fixture` its tabs should be.
fn broken(html: &str, state: &str, fixture: &str) -> Vec<String> {
    markup_contract::check(
        &markup_contract::contract("tabs"),
        state,
        fixture,
        html,
        "[data-antilia-tabs]",
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_the_module_leaves_keeps_the_states_of_the_contract_of_advanced_widgets() {
    let server = Server::start(contract_app()).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/settings")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    // Overflowing: narrower than its tabs, the list shows the menu's button.
    tab.run("document.body.style.width = '9em'").await;
    tab.wait_for("!document.getElementById('bails-tabs-all').hidden").await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "overflowing", "overflowing.html"),
        Vec::<String>::new(),
        "{html}"
    );

    // Menu open: the button opens the menu of all tabs.
    tab.click(&by_id("bails-tabs-all-button")).await;
    tab.wait_for("!document.getElementById('bails-tabs-all-menu').hidden")
        .await;
    let html: String = tab.eval(MARKUP).await;
    assert_eq!(
        broken(&html, "menu-open", "menu-open.html"),
        Vec::<String>::new(),
        "{html}"
    );

    // Loading: a lazy tab chosen, its panel busy until the answer brings it.
    let tab = browser.open(&server.url("/reports")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    tab.run(&format!(
        "window.loading = null; \
         new MutationObserver((_, observer) => {{ \
             if (document.querySelector('.antilia-tabs-panel[aria-busy]')) {{ \
                 window.loading = {MARKUP}; observer.disconnect(); }} }}) \
             .observe(document.body, {{ subtree: true, attributes: true, attributeFilter: ['aria-busy'] }}); \
         document.getElementById('reports-tab-stock').click()"
    ))
    .await;
    tab.wait_for("window.loading !== null").await;
    let html: String = tab.eval("window.loading").await;
    assert_eq!(broken(&html, "loading", "loading.html"), Vec::<String>::new(), "{html}");
    tab.wait_for("byPath('reports:stock').textContent === '40'").await;
    browser.close().await;
}

#[template("tabs_closed.html")]
struct ClosedView;

#[derive(Serialize, Deserialize)]
struct Files {
    file: String,
    files: Vec<String>,
}

struct ClosedPage;

impl Page for ClosedPage {
    type Params = ();
    type State = Files;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Files> {
        Ok(Files {
            file: String::new(),
            files: ["a", "b", "c", "d", "e"].map(str::to_owned).to_vec(),
        })
    }

    fn build(_files: &Files) -> Box<dyn Component<Files>> {
        Box::new(ClosedView {
            several: Link::new(|files: &mut Files, cx| {
                files.files.retain(|file| file != "a" && file != "d");
                TabsAt::new("tabs").remove(cx, "a");
                TabsAt::new("tabs").remove(cx, "d");
            }),
            reopen: Link::new(|files: &mut Files, cx| {
                files.files.insert(0, "b".to_owned());
                TabsAt::new("tabs").insert(cx, "b", files.files.get(1).map(String::as_str));
            }),
            tabs: Tabs::new("file", lens!(Files => file))
                .listed("file")
                .closing(
                    |_: &Files, _| true,
                    |files: &mut Files, _, closing: Closing<'_>| files.files.retain(|file| file != closing.tab),
                )
                .with_children(closed_view::Tabs {
                    file: ListView::new(
                        |files: &Files| files.files.clone(),
                        |key: String| closed_view::tabs::File {
                            done: Link::new(move |files: &mut Files, cx| {
                                files.files.retain(|file| *file != key);
                                TabsAt::new("tabs").remove(cx, &key);
                            }),
                        },
                    ),
                }),
        })
    }
}

/// Waits until the tabs are `keys`, with a panel each and nothing else among the panels, and `chosen` is chosen.
async fn left(tab: &Tab, keys: &str, chosen: &str) {
    tab.wait_for(&format!(
        "[...document.querySelectorAll('.antilia-tabs-list > .antilia-tab')].map((tab) => tab.dataset.tab).join() \
             === '{keys}' && \
         [...document.querySelector('.antilia-tabs-panels').children].map((panel) => panel.dataset.tab).join() \
             === '{keys}' && \
         [...document.querySelectorAll('.antilia-tabs-panel')]\
             .every((panel) => panel.hidden === (panel.dataset.tab !== '{chosen}'))"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_panel_of_a_closed_tab_leaves_the_page_and_the_focus_goes_to_the_tab_beside() {
    let texts = Texts::builder()
        .add("en", "a = A\nb = B\nc = C\nd = D\ne = E\n")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ClosedPage>("/tabs")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/tabs")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    left(&tab, "a,b,c,d,e", "a").await;
    tab.click("[id=\"bails-tabs-tab-b\"]").await;
    left(&tab, "a,b,c,d,e", "b").await;

    // Closed by its button: the focus goes from it to the tab after, though the server chooses the first.
    tab.click("[data-tab=\"b\"] > .antilia-tab-close").await;
    left(&tab, "a,c,d,e", "c").await;
    tab.wait_for("document.activeElement.id === 'bails-tabs-tab-c'").await;

    // Closed from within its panel: the same, and the client does not make the panels take the focus.
    tab.click(&by_path("tabs:c:done")).await;
    left(&tab, "a,d,e", "d").await;
    tab.wait_for("document.activeElement.id === 'bails-tabs-tab-d'").await;
    assert!(!tab.has(".antilia-tabs-panels[tabindex]").await);

    // Two in one answer, the one chosen among them; the focus outside stays.
    tab.click(&by_path("several")).await;
    left(&tab, "e", "e").await;
    assert!(
        tab.eval::<bool>("document.activeElement === byPath('several')").await,
        "the focus stays where it was"
    );

    // A tab opened again goes to its place.
    tab.click(&by_path("reopen")).await;
    left(&tab, "b,e", "e").await;
    assert!(browser.take_violations().is_empty());
}
