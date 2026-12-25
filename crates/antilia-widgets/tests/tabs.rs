//! The tabs of Advanced Widgets (#65, #229), server side: their list of tabs, with their titles from the texts and
//! their links to the page at each tab, the menu of all tabs with the same links, and their panels; the tab chosen by
//! Ajax, kept in the page state and in its URL, so a page opened at that URL, or a tab's link followed without the
//! client, shows the tab; hidden and unknown tabs; lazy tabs, whose panel is rendered only once it is chosen, by Ajax;
//! and the classes of their look. Driven with the tester (#8), as the module drives the tabs in a browser: a click on
//! a tab sends its key, and the tab shown before, to the tabs' `data-bails-on-select`. Only the panel of the lazy tab
//! chosen hears what the page announces (#185). The markup the server writes is that of the contract of
//! `@antilia/rendered` (#400).

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::tabs::{Design, Orientation};
use antilia_widgets::{Icon, Look, LookExt, Tabs, WidgetTextsExt, WidgetsExt};
use bails::configure::Configure;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Label, Link, Markup, Mode, Page, PageContext,
    RenderContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const HEADING: Handle = Handle::new();
const SAID: Handle = Handle::new();
const TABS_BILLING: Handle = Handle::new();
const TABS_BILLING_PLAN: Handle = Handle::new();

const TEXTS: &str = "
profile = Profile
billing = Billing
history = History
sales = Sales
stock = Stock
staff = Staff
one = One
two = Two
first = First
second = Second
pills-name = Pills & <looks>
notes = Notes
draft = Draft
report = Report
help = Help
open-files = Open files
share = Share { $tab }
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
    selected: u32,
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
            selected: 0,
        })
    }

    fn params(settings: &Settings) -> Option<Tab> {
        Some(Tab {
            tab: Some(settings.tab.clone()).filter(|tab| !tab.is_empty()),
        })
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        Box::new(SettingsView {
            heading: Label::new(|settings: &Settings| format!("{} ({})", settings.tab, settings.selected))
                .handle(HEADING),
            tabs: Tabs::new("tab", lens!(Settings => tab))
                .on_select(|settings: &mut Settings, cx, key| {
                    assert_eq!(settings.tab, key, "the handler runs once the state has the tab");
                    settings.selected += 1;
                    cx.add(&HEADING);
                })
                .with_children(settings_view::Tabs {
                    profile: Container::new(settings_view::tabs::Profile {
                        name: Label::new(|_: &Settings| "Ana"),
                    }),
                    billing: Container::new(settings_view::tabs::Billing {
                        plan: Label::new(|settings: &Settings| settings.plan.clone()).handle(TABS_BILLING_PLAN),
                        upgrade: Link::new(|settings: &mut Settings, cx| {
                            settings.plan = "Pro".into();
                            settings.visits += 1;
                            cx.add(&TABS_BILLING_PLAN);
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

// The settings again, the profile and the history hidden by their configure steps until there were visits (#777).

struct ConfiguredPage;

impl Page for ConfiguredPage {
    type Params = Tab;
    type State = Settings;

    async fn init(params: Tab, cx: &PageContext<'_>) -> Result<Settings> {
        SettingsPage::init(params, cx).await
    }

    fn build(_settings: &Settings) -> Box<dyn Component<Settings>> {
        let visited = |settings: &Settings, configure: &mut Configure| configure.set_visible(settings.visits > 0);
        Box::new(SettingsView {
            heading: Label::new(|settings: &Settings| settings.tab.clone()),
            tabs: Tabs::new("tab", lens!(Settings => tab)).with_children(settings_view::Tabs {
                profile: Container::new(settings_view::tabs::Profile {
                    name: Label::new(|_: &Settings| "Ana"),
                })
                .on_configure(visited),
                billing: Container::new(settings_view::tabs::Billing {
                    plan: Label::new(|settings: &Settings| settings.plan.clone())
                        .on("click", |_: &mut Settings, cx| cx.add(&TABS_BILLING)),
                    upgrade: Link::new(|settings: &mut Settings, _| settings.visits += 1),
                })
                .handle(TABS_BILLING),
                history: Container::new(settings_view::tabs::History {
                    visits: Label::new(|settings: &Settings| settings.visits),
                })
                .on_configure(visited),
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

// The looks: tabs inside a component in Bootstrap's look, and lazy tabs in daisyUI's of their own, each panel showing
// the look around it.

#[template("templates/looks_tabs.html")]
struct LooksView;

#[derive(Serialize, Deserialize)]
struct Looks {
    pills: String,
    own: String,
}

/// Shows the look around it.
struct Seen;

impl<S> Component<S> for Seen {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let look = Look::around(cx).name();
        cx.open_tag(markup);
        cx.out().text(&look);
        cx.close_tag(markup);
        Ok(())
    }
}

struct LooksPage;

impl Page for LooksPage {
    type Params = ();
    type State = Looks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Looks> {
        Ok(Looks {
            pills: String::new(),
            own: String::new(),
        })
    }

    fn build(_looks: &Looks) -> Box<dyn Component<Looks>> {
        Box::new(LooksView {
            around: Container::new(looks_view::Around {
                pills: Tabs::new("pills", lens!(Looks => pills))
                    .design(Design::Pills)
                    .label("pills-name")
                    .with_children(looks_view::around::Pills {
                        one: Container::new(looks_view::around::pills::One { seen: Seen }),
                        two: Container::new(looks_view::around::pills::Two { seen: Seen }),
                    }),
            })
            .look(|_: &Looks| Look::BOOTSTRAP),
            own: Tabs::new("own", lens!(Looks => own))
                .lazy()
                .look(|_: &Looks| Look::DAISYUI)
                .closing(|_: &Looks, key| key == "second", |_: &mut Looks, _, _| {})
                .with_children(looks_view::Own {
                    first: Container::new(looks_view::own::First { seen: Seen }),
                    second: Container::new(looks_view::own::Second { seen: Seen }),
                }),
        })
    }
}

// The editor: files in tabs, each with an icon, closed at once or by asking the server, marked when the state says
// they have changes, and shared by an action.

#[template("templates/tabs_editor.html")]
struct EditorView;

#[derive(Serialize, Deserialize)]
struct Editor {
    tab: String,
    open: Vec<String>,
    draft_changed: bool,
    said: String,
}

const FILE: Icon = Icon::svg(
    "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" aria-hidden=\"true\" focusable=\"false\">\
     <path d=\"M6 3h9l4 4v14H6z\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"></path></svg>",
);

const SHARE: Icon = Icon::svg(
    "<svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" aria-hidden=\"true\" focusable=\"false\">\
     <path d=\"M12 15V3 M7 8l5-5 5 5 M5 13v8h14v-8\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" \
     stroke-linecap=\"round\"></path></svg>",
);

struct EditorPage;

impl Page for EditorPage {
    type Params = Tab;
    type State = Editor;

    async fn init(params: Tab, _cx: &PageContext<'_>) -> Result<Editor> {
        Ok(Editor {
            tab: params.tab.unwrap_or_default(),
            open: ["notes", "draft", "report", "help"].map(str::to_owned).to_vec(),
            draft_changed: true,
            said: "nothing".into(),
        })
    }

    fn params(editor: &Editor) -> Option<Tab> {
        Some(Tab {
            tab: Some(editor.tab.clone()).filter(|tab| !tab.is_empty()),
        })
    }

    fn build(_editor: &Editor) -> Box<dyn Component<Editor>> {
        let open = |key: &'static str| move |editor: &Editor| editor.open.iter().any(|open| open == key);
        Box::new(EditorView {
            editor: Tabs::new("tab", lens!(Editor => tab))
                .label("open-files")
                .icon(|_: &Editor, key| (key != "help").then_some(FILE))
                .modified(|editor: &Editor, key| (key == "draft" && editor.draft_changed).then_some(true))
                .closing(
                    |_: &Editor, key| key != "help",
                    |editor: &mut Editor, cx, closing| {
                        editor.said = format!("Asked to close {} ({})", closing.tab, closing.modified);
                        cx.add(&SAID);
                    },
                )
                .closed(
                    |_: &Editor, key| key != "report",
                    |editor: &mut Editor, cx, key| {
                        if key == "draft" {
                            editor.said = "Kept draft".into();
                        } else {
                            editor.open.retain(|open| open != key);
                            editor.said = format!("Closed {key}");
                        }
                        cx.add(&SAID);
                    },
                )
                .action(
                    "share",
                    SHARE,
                    |_: &Editor, key| key == "notes" || key == "draft",
                    |editor: &mut Editor, cx, key| {
                        editor.said = format!("Shared {key}");
                        cx.add(&SAID);
                    },
                )
                .with_children(editor_view::Editor {
                    notes: Container::empty().visible_when(open("notes")),
                    draft: Container::empty().visible_when(open("draft")),
                    report: Container::empty().visible_when(open("report")),
                    help: Container::empty().visible_when(open("help")),
                }),
            said: Label::new(|editor: &Editor| editor.said.clone()).handle(SAID),
        })
    }
}

async fn editor() -> Tester {
    let mut tester = tester();
    tester.start::<EditorPage>(Tab::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The `id` of the button of the tab `key` of the editor whose label is `label`.
fn button_of(tester: &Tester, label: &str) -> String {
    let html = tester
        .element("editor:-list")
        .expect("the editor has its list")
        .html()
        .to_owned();
    let at = html
        .find(&format!("aria-label=\"{label}\""))
        .unwrap_or_else(|| panic!("a button `{label}`: {html}"));
    let start = html[..at].rfind("<button").expect("a button");
    let id = start + html[start..].find("id=\"").expect("the button has an id") + "id=\"".len();
    html[id..id + html[id..].find('"').expect("the id ends")].to_owned()
}

fn tester() -> Tester {
    Tester::new(app().build())
}

fn app() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .add_template("settings", "en", "tabs-profile = Your profile")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<SettingsPage>("/settings")
        .mount::<ConfiguredPage>("/configured")
        .mount::<ReportsPage>("/reports")
        .mount::<LooksPage>("/looks")
        .mount::<EditorPage>("/editor")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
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

async fn configured() -> Tester {
    let mut tester = tester();
    tester.start::<ConfiguredPage>(Tab::default()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn reports() -> Tester {
    reports_at(None).await
}

async fn reports_at(report: Option<&str>) -> Tester {
    let mut tester = tester();
    tester
        .start::<ReportsPage>(Report {
            report: report.map(str::to_owned),
        })
        .await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The key of the tab chosen of the tabs at `path` on the current page, as their list of tabs says.
fn chosen(tester: &Tester, path: &str) -> String {
    let html = tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .html()
        .to_owned();
    let at = html.find("aria-selected=\"true\"").expect("the tabs have a tab chosen");
    let wrapper = html[..at].rfind("data-tab=\"").expect("the tab has its key") + "data-tab=\"".len();
    let end = wrapper + html[wrapper..].find('"').expect("the key ends");
    assert_eq!(
        html.matches("aria-selected=\"true\"").count(),
        1,
        "one tab is chosen: {html}"
    );
    html[wrapper..end].to_owned()
}

/// The menu of all tabs of the tabs at `path`, as the page writes it.
fn menu(tester: &Tester, path: &str) -> String {
    let html = tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .html()
        .to_owned();
    let start = html
        .find("<div class=\"antilia-tabs-overflow")
        .expect("the tabs have their menu of all tabs");
    let end =
        start + html[start..].find("</ul></li></ul></div>").expect("the menu ends") + "</ul></li></ul></div>".len();
    // The menu's version, made of its markup, which an update leaves alone while it stays the same (#409).
    let version = html[start..end]
        .find(" data-bails-widget=\"")
        .map(|at| start + at)
        .expect("the menu has a version");
    let value = &html[version + " data-bails-widget=\"".len()..version + " data-bails-widget=\"".len() + 9];
    assert!(
        value.ends_with('"') && value[..8].bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{value}"
    );
    format!(
        "{}{}",
        &html[start..version],
        &html[version + " data-bails-widget=\"\"".len() + 8..end]
    )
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
        .assert_attribute("tabs", "data-antilia-tabs", "")
        .assert_no_attribute("tabs", "data-antilia")
        .assert_no_attribute("tabs", "data-antilia-options")
        .assert_no_attribute("tabs", "data-bails-widget")
        .assert_attribute(
            "tabs",
            "class",
            "antilia-tabs antilia-tabs-horizontal antilia-tabs-tabs",
        )
        .assert_text("tabs:profile:name", "Ana")
        .assert_text("tabs:billing:plan", "Free")
        .assert_contains(
            "<div class=\"antilia-tabs-list\" role=\"tablist\" aria-orientation=\"horizontal\" id=\"bails-tabs:-list\" \
             bails:path=\"tabs:-list\">",
        )
        .assert_contains("<span class=\"antilia-tab-title\">Your profile</span>")
        .assert_contains("<span class=\"antilia-tab-title\">Billing</span>")
        .assert_not_contains("History");
    assert_eq!(
        chosen(&tester, "tabs"),
        "profile",
        "the first tab is chosen when the state names none"
    );
    assert!(
        attribute(&tester, "tabs", "data-bails-on-select").is_some(),
        "the tabs take the event select"
    );
    assert!(tester.element("tabs:history").is_none(), "a hidden tab has no panel");
    let head: Vec<String> = tester.head().into_iter().map(|item| item.url.to_string()).collect();
    let asks = |start: &str, end: &str| head.iter().any(|url| url.starts_with(start) && url.ends_with(end));
    assert!(
        asks("/_bails/widgets/modules/tabs-", ".js")
            && asks("/_bails/widgets/tabs-", ".css")
            && asks("/_bails/widgets/themes-", ".css")
            && asks("/_bails/widgets/look-", ".css"),
        "the page loads the tabs' module and style sheets: {head:?}"
    );
    assert!(
        !asks("/_bails/widgets/tabs-", ".js"),
        "Advanced Widgets' script of the tabs is gone: {head:?}"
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
        billing.contains("aria-selected=\"false\"") && !billing.contains("tabindex"),
        "Tab reaches it without scripts (#1116): {billing}"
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

#[tokio::test]
async fn the_menu_of_all_tabs_has_a_link_to_each_tab_hidden_until_the_module_shows_it() {
    let mut tester = settings(Some("billing")).await;
    let tabs = attribute(&tester, "tabs", "id").unwrap();

    assert_eq!(
        menu(&tester, "tabs"),
        format!(
            "<div class=\"antilia-tabs-overflow antilia-menu antilia-menu-horizontal antilia-menu-bar\" id=\"{tabs}-all\" \
             data-current-classes=\"antilia-menu-current\" hidden=\"\"><ul class=\"antilia-menu-list\" role=\"menubar\" \
             aria-orientation=\"horizontal\"><li class=\"antilia-menu-item\" role=\"none\"><button type=\"button\" \
             class=\"antilia-menu-link antilia-tabs-overflow-button antilia-menu-current-parent\" title=\"All tabs\" \
             aria-label=\"All tabs\" role=\"menuitem\" tabindex=\"0\" id=\"{tabs}-all-button\" aria-haspopup=\"menu\" \
             aria-controls=\"{tabs}-all-menu\" aria-expanded=\"false\"><svg viewBox=\"0 0 24 24\" width=\"14\" \
             height=\"14\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M6 9l6 6 6-6\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"2.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"></path></svg>\
             </button><ul class=\"antilia-menu-submenu\" id=\"{tabs}-all-menu\" role=\"menu\" \
             aria-labelledby=\"{tabs}-all-button\" hidden=\"\"><li class=\"antilia-menu-submenu-item\" role=\"none\"><a \
             class=\"antilia-menu-submenu-link\" href=\"/settings?tab=profile\" data-tab=\"profile\" role=\"menuitem\" \
             tabindex=\"-1\"><span class=\"antilia-menu-label\">Your profile</span></a></li><li \
             class=\"antilia-menu-submenu-item\" role=\"none\"><a class=\"antilia-menu-submenu-link antilia-menu-current\" \
             href=\"/settings?tab=billing\" data-tab=\"billing\" aria-current=\"true\" role=\"menuitem\" \
             tabindex=\"-1\"><span class=\"antilia-menu-label\">Billing</span></a></li></ul></li></ul></div>"
        ),
        "the menu is written as Advanced Widgets' menu of all tabs, with links: the tab hidden has none"
    );
    for key in ["profile", "billing"] {
        assert!(
            menu(&tester, "tabs").contains(&format!("href=\"{}\"", href(&tester, &tabs, key))),
            "the entry of {key} goes where its tab goes"
        );
    }

    // Without the client, the entries are links as the tabs are.
    tester.set_javascript(false);
    tester.get("/settings?tab=profile").await;
    assert_eq!(chosen(&tester, "tabs"), "profile");
    assert!(menu(&tester, "tabs").contains(
        "<a class=\"antilia-menu-submenu-link antilia-menu-current\" href=\"/settings?tab=profile\" data-tab=\"profile\" \
         aria-current=\"true\""
    ));
}

#[tokio::test]
async fn the_tabs_take_the_classes_of_their_look_and_give_it_to_their_panels() {
    let mut tester = tester();
    tester.start::<LooksPage>(()).await;
    tester.assert_status(StatusCode::OK);

    // In Bootstrap's look, around them: Bootstrap's pills, and its menu bar and current entry.
    let pills = tester.element("around:pills").unwrap().html().to_owned();
    assert!(
        pills.contains("<div class=\"antilia-tabs-list nav nav-pills\" role=\"tablist\""),
        "{pills}"
    );
    assert!(
        pills.contains("data-current-classes=\"antilia-menu-current active\"")
            && pills.contains("<ul class=\"antilia-menu-list nav bg-body-tertiary border rounded\" role=\"menubar\"")
            && pills.contains("<a class=\"antilia-menu-submenu-link dropdown-item antilia-menu-current active\"")
            && pills.contains("<ul class=\"antilia-menu-submenu dropdown-menu\"")
            && pills.contains("<div class=\"antilia-tab nav-item\""),
        "{pills}"
    );
    tester
        .assert_attribute(
            "around:pills",
            "class",
            "antilia-tabs antilia-tabs-horizontal antilia-tabs-pills",
        )
        .assert_text("around:pills:one:seen", "bootstrap")
        .assert_text("around:pills:two:seen", "bootstrap");

    // Their own, daisyUI's: its lifted tabs, and the panels' widgets take it.
    let own = tester.element("own").unwrap().html().to_owned();
    assert!(
        own.contains("<div class=\"antilia-tabs-list tabs tabs-lift\" role=\"tablist\"")
            && own.contains("data-current-classes=\"antilia-menu-current menu-active\"")
            && own.contains("<ul class=\"antilia-menu-list menu bg-base-200 rounded-box\" role=\"menubar\"")
            && own.contains("<ul class=\"antilia-menu-submenu menu bg-base-100 rounded-box\"")
            && own.contains("<div class=\"antilia-tab tab\"")
            && own.contains("class=\"antilia-tab-close btn btn-xs btn-circle btn-ghost\""),
        "{own}"
    );
    tester.assert_text("own:first:seen", "daisyui");

    // A lazy panel the answer of the select renders takes it too.
    tester
        .fire_with("own", "select", &[("tab", "second"), ("from", "first")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("own:second")
        .assert_text("own:second:seen", "daisyui");

    // The application's look, for tabs with none around them.
    let mut tester = Tester::new(app().default_look(|_| Look::DAISYUI).build());
    tester.start::<SettingsPage>(Tab::default()).await;
    tester.assert_contains("<div class=\"antilia-tabs-list tabs tabs-lift\" role=\"tablist\"");
}

// The tab chosen.

#[tokio::test]
async fn the_list_of_tabs_is_named_by_the_text_of_their_label_escaped_and_unnamed_without_it() {
    let mut tester = tester();
    tester.start::<LooksPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let tablist = |path: &str| {
        let html = tester.element(path).unwrap().html().to_owned();
        let start = html
            .find("<div class=\"antilia-tabs-list")
            .expect("the tabs have their list");
        let end = start + html[start..].find('>').expect("the list's tag ends");
        html[start..=end].to_owned()
    };

    let pills = tablist("around:pills");
    assert!(
        pills.contains(" role=\"tablist\" aria-orientation=\"horizontal\" aria-label=\"Pills &amp; &lt;looks&gt;\""),
        "{pills}"
    );
    let own = tablist("own");
    assert!(!own.contains("aria-label"), "{own}");
}

#[tokio::test]
async fn a_tab_chosen_by_ajax_is_kept_in_the_state_and_in_the_url() {
    let mut tester = settings(None).await;

    tester.fire_with("tabs", "select", &[("tab", "billing")]).await;

    tester.assert_status(StatusCode::OK).assert_not_updated("tabs");
    assert!(tester.url().starts_with("/settings?tab=billing&"), "{}", tester.url());

    tester.reload().await;

    assert_eq!(
        chosen(&tester, "tabs"),
        "billing",
        "a page loaded again shows the same tab"
    );
    tester.assert_no_attribute("tabs:billing", "hidden");
    assert!(attribute(&tester, "tabs:profile", "hidden").is_some());
    let tabs = attribute(&tester, "tabs", "id").unwrap();
    assert!(link(&tester, &tabs, "billing").contains("aria-selected=\"true\""));
    assert!(
        menu(&tester, "tabs").contains(
            "<a class=\"antilia-menu-submenu-link antilia-menu-current\" href=\"/settings?tab=billing\" \
             data-tab=\"billing\" aria-current=\"true\""
        ),
        "the menu marks the tab chosen: {}",
        menu(&tester, "tabs")
    );
}

#[tokio::test]
async fn the_handler_of_the_tab_chosen_updates_what_is_outside_the_tabs_in_the_same_answer() {
    let mut tester = settings(None).await;
    tester.assert_text("heading", "(0)");

    tester
        .fire_with("tabs", "select", &[("tab", "billing"), ("from", "profile")])
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_updated("heading")
        .assert_not_updated("tabs")
        .assert_text("heading", "billing (1)");

    tester.fire_with("tabs", "select", &[("tab", "billing")]).await;

    tester.assert_status(StatusCode::OK).assert_not_updated("heading");

    tester
        .fire_with("tabs", "select", &[("tab", "profile"), ("from", "billing")])
        .await;

    tester.assert_updated("heading").assert_text("heading", "profile (2)");
}

#[tokio::test]
async fn without_the_client_the_page_opened_at_a_tab_shows_it_outside_the_tabs_without_the_handler() {
    let mut tester = settings(None).await;
    tester.set_javascript(false);
    let tabs = attribute(&tester, "tabs", "id").unwrap();

    tester.get(&href(&tester, &tabs, "billing")).await;

    assert_eq!(chosen(&tester, "tabs"), "billing");
    tester.assert_text("heading", "billing (0)");
}

#[tokio::test]
async fn a_page_opened_at_a_tab_s_url_shows_the_tab() {
    let mut tester = tester();

    tester.get("/settings?tab=billing").await;

    tester.assert_status(StatusCode::OK);
    assert_eq!(chosen(&tester, "tabs"), "billing");
    tester.assert_no_attribute("tabs:billing", "hidden");

    tester.get("/settings?tab=nowhere").await;

    assert_eq!(
        chosen(&tester, "tabs"),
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

    assert_eq!(chosen(&tester, "tabs"), "billing");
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
    assert_eq!(chosen(&tester, "tabs"), "history");
    tester.assert_text("tabs:history:visits", "1");
}

#[tokio::test]
async fn the_tabs_list_and_choose_only_the_tabs_their_configure_steps_show() {
    let mut tester = configured().await;

    tester
        .assert_not_contains("Your profile")
        .assert_not_contains("History");
    assert_eq!(chosen(&tester, "tabs"), "billing", "the first tab shown is chosen");
    assert!(tester.element("tabs:profile").is_none(), "a hidden tab has no panel");

    tester.fire_with("tabs", "select", &[("tab", "history")]).await;

    tester.assert_status(StatusCode::NOT_FOUND);

    let mut tester = configured().await;
    tester.click("tabs:billing:upgrade").await;
    tester.reload().await;
    tester
        .assert_contains("<span class=\"antilia-tab-title\">Your profile</span>")
        .assert_contains("<span class=\"antilia-tab-title\">History</span>");
    tester.fire_with("tabs", "select", &[("tab", "history")]).await;

    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    assert_eq!(chosen(&tester, "tabs"), "history");
}

#[tokio::test]
async fn a_panel_updated_alone_is_chosen_as_the_tabs_configure_steps_choose_it() {
    let mut tester = configured().await;
    assert_eq!(attribute(&tester, "tabs:billing", "hidden"), None);

    tester.fire("tabs:billing:plan", "click").await;

    tester.assert_status(StatusCode::OK).assert_updated("tabs:billing");
    assert_eq!(
        attribute(&tester, "tabs:billing", "hidden"),
        None,
        "the first tab shown, not the hidden first one, is chosen (#818)"
    );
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
    assert_eq!(chosen(&tester, "reports"), "sales");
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

#[tokio::test]
async fn the_state_marks_a_tab_with_changes_or_leaves_it_to_the_browser() {
    let tester = editor().await;
    let list = tester.element("editor:-list").unwrap().html().to_owned();
    assert!(
        list.contains("class=\"antilia-tab antilia-tab-modified\"")
            && list.contains("data-tab=\"draft\" data-modified=\"true\""),
        "{list}"
    );
    assert_eq!(list.matches("data-modified").count(), 1, "{list}");
    assert_eq!(
        list.matches("aria-label=\"Changes not saved\"></span>").count(),
        2,
        "the draft's mark is shown, in the tab and in the menu: {list}"
    );
    assert_eq!(
        list.matches("aria-label=\"Changes not saved\" hidden=\"\"></span>")
            .count(),
        4,
        "the others' are hidden: {list}"
    );
}

#[tokio::test]
async fn a_tab_closed_at_once_by_the_browser_leaves_the_state_and_the_page() {
    let mut tester = editor().await;
    let editor_id = attribute(&tester, "editor", "id").unwrap();
    assert!(attribute(&tester, "editor", "data-bails-on-close").is_some());

    tester.fire_with("editor", "close", &[("tab", "notes")]).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("said", "Closed notes")
        .assert_updated("editor:-list");
    assert!(
        !tester
            .element("editor:-list")
            .unwrap()
            .html()
            .contains("data-tab=\"notes\"")
    );
    assert!(!link(&tester, &editor_id, "draft").is_empty());

    tester.fire_with("editor", "close", &[("tab", "draft")]).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("said", "Kept draft")
        .assert_updated("editor:-list");
    assert!(
        tester
            .element("editor:-list")
            .unwrap()
            .html()
            .contains("data-tab=\"draft\""),
        "a tab the handler keeps is written again"
    );

    tester.fire_with("editor", "close", &[("tab", "notes")]).await;
    tester.assert_status(StatusCode::NOT_FOUND);

    for (tab, why) in [
        ("report", "a tab the server closes on request"),
        ("help", "a tab not closed"),
    ] {
        let mut tester = editor().await;
        tester.fire_with("editor", "close", &[("tab", tab)]).await;
        assert_eq!(tester.status(), StatusCode::NOT_FOUND, "{why}");
    }
}

#[tokio::test]
async fn a_tab_s_action_is_a_button_whose_click_the_server_hears_with_the_tab() {
    let mut tester = editor().await;
    let list = tester.element("editor:-list").unwrap().html().to_owned();
    assert!(attribute(&tester, "editor:-list", "data-bails-on-click").is_some());
    assert!(
        attribute(&tester, "editor:-list", "data-bails-ajax")
            .is_some_and(|ajax| ajax.contains(".antilia-tab-actions > button[id]")),
        "{list}"
    );
    assert_eq!(list.matches("class=\"antilia-tab-actions\"").count(), 2, "{list}");
    let draft = button_of(&tester, "Share Draft");

    tester
        .fire_with("editor:-list", "click", &[("bails-child", draft.as_str())])
        .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("said", "Shared draft")
        .assert_not_updated("editor:-list");

    for child in [
        "bails-editor:-list.help.share",
        "bails-editor:-list.draft.print",
        "elsewhere",
    ] {
        let mut tester = editor().await;
        tester
            .fire_with("editor:-list", "click", &[("bails-child", child)])
            .await;
        assert_eq!(tester.status(), StatusCode::NOT_FOUND, "{child}");
    }
}

// The contract of `@antilia/rendered`.

/// The states the server writes, each with a fixture of the contract, its tabs, and the tab the page chose, if any;
/// the others are the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str, Option<&str>); 5] = [
    ("chosen", "settings.html", "tabs", None),
    ("chosen", "billing.html", "tabs", Some("billing")),
    ("lazy", "reports.html", "reports", None),
    ("lazy", "reports-stock.html", "reports", Some("stock")),
    ("editing", "editor.html", "editor", None),
];

/// The states of the contract the module makes in the browser.
const MODULE_STATES: [&str; 4] = ["loading", "overflowing", "menu-open", "closed"];

/// The element of the tabs.
const HOST: &str = "[data-antilia-tabs]";

/// The markup of the tabs at `path`, on the settings, the editor or the reports, with `tab` chosen, if any.
async fn contract_markup(path: &str, tab: Option<&str>) -> String {
    let tester = match path {
        "tabs" => settings(tab).await,
        "editor" => editor().await,
        _ => reports_at(tab).await,
    };
    tester
        .element(path)
        .unwrap_or_else(|| panic!("the page shows `{path}`"))
        .html()
        .to_owned()
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("tabs");

    for (state, fixture, path, tab) in WRITTEN {
        let html = contract_markup(path, tab).await;
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, HOST),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, ..)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                MODULE_STATES.contains(&state.as_str()) || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn markup_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("tabs");
    let html = contract_markup("tabs", None).await;
    let check = |page: &str| markup_contract::check(&contract, "chosen", "settings.html", page, HOST);
    let select = between(&html, "data-bails-on-select=\"", "\"");

    assert_eq!(
        check(&html.replacen(r#"data-antilia-tabs="""#, r#"data-antilia-tabs="side""#, 1))[0],
        r#"root has data-antilia-tabs="side", which the contract does not take"#
    );
    assert_eq!(
        check(&html.replacen(r#" role="tablist""#, "", 1)),
        [
            r#"<div> 1:<div> has the attributes {"aria-orientation": "horizontal", "class": "antilia-tabs-list"}, not {"aria-orientation": "horizontal", "class": "antilia-tabs-list", "role": "tablist"}"#
        ]
    );
    // An id stands for one of the fixture's, the same everywhere: the panel is not labelled by the other tab.
    assert_eq!(
        check(&html.replacen(
            r#"aria-labelledby="bails-tabs-tab-profile""#,
            r#"aria-labelledby="bails-tabs-tab-billing""#,
            1
        )),
        [
            r#"<div> 2:<div> 1:<div> has the attributes {"aria-labelledby": "tabs-tab-billing", "class": "antilia-tabs-panel", "data-tab": "profile", "id": "tabs-profile", "role": "tabpanel"}, not {"aria-labelledby": "tabs-tab-profile", "class": "antilia-tabs-panel", "data-tab": "profile", "id": "tabs-profile", "role": "tabpanel"}"#
        ]
    );
    // A tab's link that is the URL of the tabs' event is no link to the page at the tab.
    assert_eq!(
        check(&html.replacen(r#"href="/settings?tab=profile""#, &format!(r#"href="{select}""#), 1)),
        [format!(
            "<div> 1:<div> 1:<div> 1:<a> has the attributes {}\"{select}\"{}, not {}\"/settings?tab=profile\"{}",
            TAB_LINK.0, TAB_LINK.1, TAB_LINK.0, TAB_LINK.1
        )]
    );
    // The URL of a link whose click is its own event is Bails' own, unless the click is not.
    let upgrade = between(&html, "<a href=\"", "\"");
    assert_eq!(check(&html.replacen(upgrade, "/elsewhere", 1)), Vec::<String>::new());
    assert_eq!(
        check(&html.replacen(r#" data-bails-on-click="""#, "", 1)),
        [format!(
            r#"<div> 2:<div> 2:<div> 3:<a> has the attributes {{"href": "{}"}}, not {{"href": "/settings"}}"#,
            upgrade.replace("&amp;", "&")
        )]
    );
}

/// The attributes of the chosen tab's link of the settings, as the check writes them, before and after its `href`.
const TAB_LINK: (&str, &str) = (
    r#"{"aria-controls": "tabs-profile", "aria-selected": "true", "class": "antilia-tab-button", "href": "#,
    r#", "id": "tabs-tab-profile", "role": "tab", "tabindex": "0"}"#,
);

/// The text of `text` between `start` and the next `end`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("{start} in {text}")) + start.len();
    &text[from..from + text[from..].find(end).unwrap_or_else(|| panic!("{end} after {start}"))]
}
