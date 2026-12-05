//! The tabs of Advanced Widgets (#65), server side: their list of tabs, with their titles from the texts and their
//! links to the page at each tab, and their panels; the tab chosen by Ajax, kept in the page state and in its URL, so a
//! page opened at that URL, or a tab's link followed without the client, shows the tab; hidden and unknown tabs; and
//! lazy tabs, whose panel is rendered only once it is chosen, by Ajax. Driven with the tester (#8), as the widget drives
//! the tabs in a browser: a click on a tab sends its key, and `load` when its panel is not in the page, to the tabs'
//! `data-bails-on-select`. Only the panel of the lazy tab chosen hears what the page announces (#185).

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::tabs::{Design, Orientation, TabsOptions};
use antilia_widgets::{Tabs, WidgetsExt};
use bails::{
    App, Component, ComponentExt, Container, Label, Link, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const TEXTS: &str = "
profile = Profile
billing = Billing
history = History
sales = Sales
stock = Stock
staff = Staff
";

// The settings: eager tabs, the history shown once there were visits.

#[template("templates/settings.html")]
struct SettingsView;

/// The page's parameters: the tab it opens at.
#[derive(Default, Serialize, Deserialize)]
struct Tab {
    tab: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Settings {
    tab: String,
    plan: String,
    visits: u32,
}

struct SettingsPage;

impl Page for SettingsPage {
    type Params = Tab;
    type State = Settings;

    async fn init(params: Tab, _cx: &PageContext<'_>) -> Result<Settings> {
        Ok(Settings {
            tab: params.tab.unwrap_or_default(),
            plan: "Free".into(),
            visits: 0,
        })
    }

    fn params(settings: &Settings) -> Option<Tab> {
        Some(Tab {
            tab: Some(settings.tab.clone()).filter(|tab| !tab.is_empty()),
        })
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(SettingsView {
            tabs: Tabs::new("tab", lens!(Settings => tab)).with_children(settings_view::Tabs {
                profile: Container::new(settings_view::tabs::Profile {
                    name: Label::new(|_: &Settings| "Ana"),
                }),
                billing: Container::new(settings_view::tabs::Billing {
                    plan: Label::new(|settings: &Settings| settings.plan.clone()),
                    upgrade: Link::new(|settings: &mut Settings, cx| {
                        settings.plan = "Pro".into();
                        settings.visits += 1;
                        cx.add("tabs:billing:plan");
                    }),
                }),
                history: Container::new(settings_view::tabs::History {
                    visits: Label::new(|settings: &Settings| settings.visits),
                })
                .visible_when(|settings: &Settings| settings.visits > 0),
            }),
        })
    }
}

// The reports: lazy tabs down the side, drawn as pills.

#[template("templates/reports.html")]
struct ReportsView;

#[derive(Default, Serialize, Deserialize)]
struct Report {
    report: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Reports {
    report: String,
    /// The panels that heard the page count (#185).
    heard: Vec<String>,
}

/// What the page announces: count yourselves (#185).
struct Count;

/// A panel's listener, which notes that the panel heard.
fn heard(panel: &'static str) -> impl Fn(&Count, &mut Reports, &mut bails::EventContext<'_>) + Send + Sync {
    move |_, reports, _| reports.heard.push(panel.to_owned())
}

struct ReportsPage;

impl Page for ReportsPage {
    type Params = Report;
    type State = Reports;

    async fn init(params: Report, _cx: &PageContext<'_>) -> Result<Reports> {
        Ok(Reports {
            report: params.report.unwrap_or_else(|| "sales".into()),
            heard: Vec::new(),
        })
    }

    fn params(reports: &Reports) -> Option<Report> {
        Some(Report {
            report: Some(reports.report.clone()),
        })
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
                    })
                    .on_announce(heard("sales")),
                    stock: Container::new(reports_view::reports::Stock {
                        items: Label::new(|_: &Reports| 40),
                    })
                    .on_announce(heard("stock")),
                    staff: Container::new(reports_view::reports::Staff {
                        people: Label::new(|_: &Reports| 7),
                    })
                    .on_announce(heard("staff")),
                }),
            count: Link::new(|reports: &mut Reports, cx| {
                reports.heard.clear();
                cx.announce(Count);
            }),
            heard: Label::new(|reports: &Reports| reports.heard.join(" ")),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .add_template("settings", "en", "tabs-profile = Your profile")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<SettingsPage>("/settings")
        .mount::<ReportsPage>("/reports")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn settings(tab: Option<&str>) -> Tester {
    let mut tester = tester();
    tester
        .start::<SettingsPage>(Tab {
            tab: tab.map(str::to_owned),
        })
        .await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn reports() -> Tester {
    let mut tester = tester();
    tester.start::<ReportsPage>(Report::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The options of the tabs at `path` on the current page.
fn options(tester: &Tester, path: &str) -> TabsOptions {
    let options = tester
        .element(path)
        .and_then(|tabs| tabs.attribute("data-antilia-options").map(str::to_owned))
        .expect("the tabs have their options");
    serde_json::from_str(&options).expect("the options are the tabs'")
}

/// The attribute `name` of the element of the component at `path`.
fn attribute(tester: &Tester, path: &str, name: &str) -> Option<String> {
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .attribute(name)
        .map(str::to_owned)
}

/// The link of tab `key` of the tabs whose `id` is `tabs`, as the page writes it.
fn link(tester: &Tester, tabs: &str, key: &str) -> String {
    let id = format!("id=\"{tabs}-tab-{key}\"");
    let html = tester.html();
    let at = html.find(&id).unwrap_or_else(|| panic!("the page has no tab `{key}`"));
    let start = html[..at].rfind("<a ").expect("the tab is a link");
    let end = at + html[at..].find("</a>").expect("the link ends") + "</a>".len();
    html[start..end].to_owned()
}

/// The `href` of tab `key`'s link.
fn href(tester: &Tester, tabs: &str, key: &str) -> String {
    let link = link(tester, tabs, key);
    let start = link.find("href=\"").expect("the link has an href") + "href=\"".len();
    let end = start + link[start..].find('"').expect("the href ends");
    link[start..end].replace("&amp;", "&")
}

// The markup.

#[tokio::test]
async fn the_tabs_list_their_tabs_with_their_titles_before_their_panels() {
    let tester = settings(None).await;

    tester
        .assert_attribute("tabs", "data-antilia", "tabs")
        .assert_attribute(
            "tabs",
            "class",
            "antilia-tabs antilia-tabs-horizontal antilia-tabs-tabs",
        )
        .assert_text("tabs:profile:name", "Ana")
        .assert_text("tabs:billing:plan", "Free")
        .assert_contains("<div class=\"antilia-tabs-list\" role=\"tablist\" aria-orientation=\"horizontal\">")
        .assert_contains("<span class=\"antilia-tab-title\">Your profile</span>")
        .assert_contains("<span class=\"antilia-tab-title\">Billing</span>")
        .assert_not_contains("History");
    assert_eq!(
        options(&tester, "tabs"),
        TabsOptions {
            selected: "profile".into(),
            orientation: Orientation::Horizontal,
            design: Design::Tabs,
            all: "All tabs".into(),
        },
        "the first tab is chosen when the state names none"
    );
    assert!(
        attribute(&tester, "tabs", "data-bails-on-select").is_some(),
        "the tabs take the event select"
    );
    assert!(tester.element("tabs:history").is_none(), "a hidden tab has no panel");
    let head: Vec<String> = tester.head().into_iter().map(|item| item.url.to_string()).collect();
    assert!(
        head.iter()
            .any(|url| url.starts_with("/_bails/widgets/tabs-") && url.ends_with(".js"))
            && head
                .iter()
                .any(|url| url.starts_with("/_bails/widgets/tabs-") && url.ends_with(".css")),
        "the page loads the tabs' script and style sheet: {head:?}"
    );

    let tabs = attribute(&tester, "tabs", "id").expect("the tabs have an id");
    let profile = link(&tester, &tabs, "profile");
    assert!(
        profile.contains("role=\"tab\"")
            && profile.contains("aria-selected=\"true\"")
            && profile.contains("tabindex=\"0\"")
            && profile.contains("class=\"antilia-tab-button\""),
        "{profile}"
    );
    let billing = link(&tester, &tabs, "billing");
    assert!(
        billing.contains("aria-selected=\"false\"") && billing.contains("tabindex=\"-1\""),
        "{billing}"
    );
    for key in ["profile", "billing"] {
        let path = format!("tabs:{key}");
        let panel = attribute(&tester, &path, "id").expect("a panel has an id");
        assert!(
            link(&tester, &tabs, key).contains(&format!("aria-controls=\"{panel}\"")),
            "the tab's link controls its panel"
        );
        tester
            .assert_attribute(&path, "role", "tabpanel")
            .assert_attribute(&path, "data-tab", key)
            .assert_attribute(&path, "aria-labelledby", &format!("{tabs}-tab-{key}"))
            .assert_no_attribute(&path, "data-load");
    }
    tester.assert_no_attribute("tabs:profile", "hidden");
    assert!(
        attribute(&tester, "tabs:billing", "hidden").is_some(),
        "the panel of a tab not chosen is hidden"
    );
}

// The tab chosen.

#[tokio::test]
async fn a_tab_chosen_by_ajax_is_kept_in_the_state_and_in_the_url() {
    let mut tester = settings(None).await;
    let version = attribute(&tester, "tabs", "data-bails-widget");

    tester.fire_with("tabs", "select", &[("tab", "billing")]).await;

    tester.assert_status(StatusCode::OK).assert_not_updated("tabs");
    assert!(tester.url().starts_with("/settings?tab=billing&"), "{}", tester.url());

    tester.reload().await;

    assert_eq!(
        options(&tester, "tabs").selected,
        "billing",
        "a page loaded again shows the same tab"
    );
    tester.assert_no_attribute("tabs:billing", "hidden");
    assert!(attribute(&tester, "tabs:profile", "hidden").is_some());
    let tabs = attribute(&tester, "tabs", "id").unwrap();
    assert!(link(&tester, &tabs, "billing").contains("aria-selected=\"true\""));
    assert_ne!(
        attribute(&tester, "tabs", "data-bails-widget"),
        version,
        "the tabs are drawn again when an update renders them with another tab"
    );
}

#[tokio::test]
async fn a_page_opened_at_a_tab_s_url_shows_the_tab() {
    let mut tester = tester();

    tester.get("/settings?tab=billing").await;

    tester.assert_status(StatusCode::OK);
    assert_eq!(options(&tester, "tabs").selected, "billing");
    tester.assert_no_attribute("tabs:billing", "hidden");

    tester.get("/settings?tab=nowhere").await;

    assert_eq!(
        options(&tester, "tabs").selected,
        "profile",
        "an unknown tab chooses the first one"
    );
}

#[tokio::test]
async fn the_tabs_links_open_the_page_at_their_tab_without_the_client() {
    let mut tester = settings(None).await;
    tester.set_javascript(false);
    let tabs = attribute(&tester, "tabs", "id").unwrap();
    let billing = href(&tester, &tabs, "billing");
    assert_eq!(billing, "/settings?tab=billing");

    tester.get(&billing).await;

    assert_eq!(options(&tester, "tabs").selected, "billing");
    assert_eq!(
        href(&tester, &tabs, "profile"),
        "/settings?tab=profile",
        "the links go to the page's URL with the other tab"
    );
}

#[tokio::test]
async fn a_tab_shown_once_the_state_says_so_is_chosen_as_any() {
    let mut tester = settings(Some("billing")).await;

    tester.fire_with("tabs", "select", &[("tab", "history")]).await;

    tester.assert_status(StatusCode::NOT_FOUND);

    let mut tester = settings(Some("billing")).await;
    tester.click("tabs:billing:upgrade").await;

    tester
        .assert_updated("tabs:billing:plan")
        .assert_not_updated("tabs")
        .assert_text("tabs:billing:plan", "Pro");

    tester.reload().await;
    tester.fire_with("tabs", "select", &[("tab", "history")]).await;

    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    assert_eq!(options(&tester, "tabs").selected, "history");
    tester.assert_text("tabs:history:visits", "1");
}

#[tokio::test]
async fn the_tabs_refuse_a_tab_they_do_not_have() {
    let mut tester = settings(None).await;

    tester.fire_with("tabs", "select", &[("tab", "nowhere")]).await;

    tester.assert_status(StatusCode::NOT_FOUND);

    let mut tester = settings(None).await;

    tester.fire("tabs", "select").await;

    tester.assert_status(StatusCode::BAD_REQUEST);
}

// Lazy tabs.

#[tokio::test]
async fn a_lazy_tab_s_panel_is_rendered_only_when_it_is_chosen() {
    let mut tester = reports().await;

    tester
        .assert_attribute(
            "reports",
            "class",
            "antilia-tabs antilia-tabs-vertical antilia-tabs-pills",
        )
        .assert_contains("aria-orientation=\"vertical\"")
        .assert_text("reports:sales:total", "1200")
        .assert_no_attribute("reports:sales", "data-load");
    assert_eq!(
        options(&tester, "reports"),
        TabsOptions {
            selected: "sales".into(),
            orientation: Orientation::Vertical,
            design: Design::Pills,
            all: "All tabs".into(),
        }
    );
    for key in ["stock", "staff"] {
        let path = format!("reports:{key}");
        assert!(
            attribute(&tester, &path, "data-load").is_some(),
            "{key} waits for its panel"
        );
        assert!(attribute(&tester, &path, "hidden").is_some());
        assert_eq!(
            tester.element(&path).unwrap().html().matches("bails:path").count(),
            1,
            "{key} is empty"
        );
    }
    assert!(tester.element("reports:stock:items").is_none());
    assert_eq!(attribute(&tester, "reports", "id").as_deref(), Some("reports"));
    assert!(link(&tester, "reports", "staff").contains("aria-controls=\"staff-panel\""));
    tester.assert_attribute("reports:staff", "id", "staff-panel");

    tester
        .fire_with("reports", "select", &[("tab", "stock"), ("from", "sales")])
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_updated("reports:stock")
        .assert_updated("reports:sales")
        .assert_not_updated("reports:staff")
        .assert_not_updated("reports")
        .assert_text("reports:stock:items", "40")
        .assert_no_attribute("reports:stock", "data-load")
        .assert_no_attribute("reports:stock", "hidden");
    assert!(
        tester.element("reports:sales:total").is_none(),
        "the panel left is emptied"
    );
    assert!(attribute(&tester, "reports:sales", "data-load").is_some());
    assert!(attribute(&tester, "reports:sales", "hidden").is_some());
    assert!(
        tester.element("reports:staff:people").is_none(),
        "the other lazy panels stay empty"
    );
    assert!(tester.url().starts_with("/reports?report=stock&"), "{}", tester.url());

    tester.fire_with("reports", "select", &[("tab", "stock")]).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_not_updated("reports:stock")
        .assert_text("reports:stock:items", "40");

    tester.fire_with("reports", "select", &[("tab", "sales")]).await;

    tester
        .assert_updated("reports:sales")
        .assert_updated("reports:stock")
        .assert_text("reports:sales:total", "1200");
    assert!(tester.element("reports:stock:items").is_none());

    tester.reload().await;

    tester.assert_text("reports:sales:total", "1200");
    assert!(
        attribute(&tester, "reports:stock", "data-load").is_some(),
        "a page loaded again renders the panel of its tab alone"
    );
}

#[tokio::test]
async fn lazy_tabs_empty_the_panel_the_browser_showed_when_the_state_named_none() {
    let mut tester = tester();
    tester.get("/reports?report=nowhere").await;
    tester.assert_text("reports:sales:total", "1200");

    tester
        .fire_with("reports", "select", &[("tab", "staff"), ("from", "sales")])
        .await;

    tester
        .assert_updated("reports:staff")
        .assert_updated("reports:sales")
        .assert_text("reports:staff:people", "7");
    assert!(tester.element("reports:sales:total").is_none());
}

#[tokio::test]
async fn a_lazy_tab_opened_by_its_url_renders_its_panel() {
    let mut tester = tester();

    tester.get("/reports?report=staff").await;

    tester
        .assert_text("reports:staff:people", "7")
        .assert_no_attribute("reports:staff", "data-load");
    assert!(attribute(&tester, "reports:sales", "data-load").is_some());
    assert!(tester.element("reports:sales:total").is_none());
}

#[tokio::test]
async fn only_the_panel_of_the_lazy_tab_chosen_hears_what_the_page_announces() {
    let mut tester = reports().await;

    tester.click("count").await;
    tester.assert_text("heard", "sales");

    tester
        .fire_with("reports", "select", &[("tab", "staff"), ("from", "sales")])
        .await;
    tester.click("count").await;
    tester.assert_text("heard", "staff");
}
