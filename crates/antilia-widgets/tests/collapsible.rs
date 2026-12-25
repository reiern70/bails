//! The collapsible panels (#415): expanded or not, a toggle the browser reports into the state, the header's actions,
//! nested panels, and each state the server writes keeps the contract.

mod markup_contract;

use antilia_widgets::font_awesome::ERASER;
use antilia_widgets::{
    Button, ButtonOptions, ButtonSize, CollapsibleActions, CollapsiblePanel, Look, LookExt, WidgetsExt,
};
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const ACTIONS_PANEL: Handle = Handle::new();
const OUTER_INNER_TOGGLES: Handle = Handle::new();

#[template("templates/collapsible.html")]
struct CollapsiblesView;

#[derive(Default, Serialize, Deserialize)]
struct Book {
    collapsed: bool,
    expanded: bool,
    remembered: bool,
    remembered_open: bool,
    countries: Vec<String>,
    outer: bool,
    inner: bool,
    toggles: u32,
    bootstrap: bool,
}

struct CollapsiblesPage;

fn country(_: &Book) -> String {
    "Country".to_owned()
}

impl Page for CollapsiblesPage {
    type Params = ();
    type State = Book;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Book> {
        Ok(Book {
            expanded: true,
            remembered_open: true,
            countries: vec!["Panama".to_owned(), "Spain".to_owned()],
            outer: true,
            ..Book::default()
        })
    }

    fn build(_book: &Book) -> Box<dyn Component<Book>> {
        Box::new(CollapsiblesView {
            collapsed: CollapsiblePanel::new(lens!(Book => collapsed), country),
            expanded: CollapsiblePanel::new(lens!(Book => expanded), country),
            remembered: CollapsiblePanel::new(lens!(Book => remembered), country).remember(),
            remembered_open: CollapsiblePanel::new(lens!(Book => remembered_open), country).remember(),
            actions_panel: CollapsiblePanel::new(lens!(Book => expanded), |book: &Book| {
                format!("Country ({})", book.countries.len())
            })
            .with_children(collapsibles_view::ActionsPanel {
                actions: CollapsibleActions::new(collapsibles_view::actions_panel::Actions {
                    clear: Button::new(|_: &Book| {
                        ButtonOptions::new("Clear")
                            .icon(ERASER)
                            .size(ButtonSize::Small)
                            .icon_only()
                    })
                    .with_markup_id()
                    .visible_when(|book: &Book| !book.countries.is_empty())
                    .on("click", |book: &mut Book, cx| {
                        book.countries.clear();
                        cx.add(&ACTIONS_PANEL);
                    }),
                }),
            })
            .handle(ACTIONS_PANEL),
            outer: CollapsiblePanel::new(lens!(Book => outer), |_: &Book| "Outer".to_owned())
                .remember()
                .with_children(collapsibles_view::Outer {
                    inner: CollapsiblePanel::new(lens!(Book => inner), |_: &Book| "Inner".to_owned())
                        .remember()
                        .on_toggle(|book: &mut Book, cx| {
                            book.toggles += 1;
                            cx.add(&OUTER_INNER_TOGGLES);
                        })
                        .with_children(collapsibles_view::outer::Inner {
                            toggles: Label::new(|book: &Book| book.toggles.to_string()).handle(OUTER_INNER_TOGGLES),
                        }),
                }),
            bootstrap: CollapsiblePanel::new(lens!(Book => bootstrap), country).look(|_: &Book| Look::BOOTSTRAP),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<CollapsiblesPage>("/collapsibles")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<CollapsiblesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the panel is there").html().to_owned()
}

#[tokio::test]
async fn a_panel_is_a_details_expanded_as_its_state_says_its_title_escaped() {
    let tester = page().await;

    let collapsed = written(&tester, "collapsed");
    assert!(
        collapsed.contains(r#"<details class="antilia-collapsible">"#),
        "{collapsed}"
    );
    assert!(
        collapsed.contains(r#"class="antilia-collapsible-title">Country</summary>"#),
        "{collapsed}"
    );
    assert!(
        collapsed.contains("Panama &lt;&amp;&gt; Spain</div></details>"),
        "{collapsed}"
    );
    assert!(written(&tester, "expanded").contains(r#"<details class="antilia-collapsible" open="">"#));
    assert!(!collapsed.contains("data-bails-on-toggle") && !collapsed.contains("data-antilia-expanded"));
}

#[tokio::test]
async fn a_remembering_panel_takes_the_toggles_the_browser_reports() {
    let mut tester = page().await;
    let remembered = written(&tester, "remembered");
    assert!(remembered.contains(r#"data-antilia-expanded="false""#), "{remembered}");
    assert!(remembered.contains("data-bails-on-toggle="), "{remembered}");
    // The toggles leave the page neither busy nor veiled (#487).
    assert!(
        remembered.contains(r#"data-bails-ajax="{&quot;toggle&quot;:{&quot;nv&quot;:true}}""#),
        "{remembered}"
    );

    tester.fire_with("outer:inner", "toggle", &[("open", "true")]).await;
    tester.assert_text("outer:inner:toggles", "1");
    tester.fire_with("outer:inner", "toggle", &[("open", "true")]).await;
    tester.assert_text("outer:inner:toggles", "1");
    tester.reload().await;
    assert!(written(&tester, "outer:inner").contains(r#"open="" data-antilia-expanded="true""#));

    tester.fire_with("outer", "toggle", &[("open", "false")]).await;
    tester.reload().await;
    assert!(
        written(&tester, "outer").contains(r#"<details class="antilia-collapsible" data-antilia-expanded="false""#)
    );
}

#[tokio::test]
async fn a_toggle_without_its_state_is_refused() {
    let mut tester = page().await;
    tester.fire_with("remembered", "toggle", &[("open", "maybe")]).await;
    tester.assert_status(StatusCode::BAD_REQUEST);

    let mut tester = page().await;
    tester.fire("remembered", "toggle").await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_action_of_the_header_runs_and_leaves_the_panel_as_it_is() {
    let mut tester = page().await;
    let html = written(&tester, "actions_panel");
    assert!(
        html.contains("</details><div"),
        "the actions are not in the summary: {html}"
    );
    assert!(html.contains(r#"aria-label="Clear""#), "{html}");

    tester.click("actions_panel:actions:clear").await;
    tester.assert_updated("actions_panel");
    let html = written(&tester, "actions_panel");
    assert!(html.contains("Country (0)") && !html.contains("Clear"), "{html}");
    assert!(html.contains(r#"open="""#), "{html}");
}

#[tokio::test]
async fn a_panel_takes_the_look_around_it() {
    let tester = page().await;
    let html = written(&tester, "bootstrap");

    assert!(html.contains("antilia-collapsible-title card-header"), "{html}");
}

#[tokio::test]
async fn a_panel_brings_its_style_sheets_and_the_module_when_it_remembers() {
    let tester = page().await;
    let html = tester.html();

    for asset in ["/widgets/modules/collapsible-", "/widgets/collapsible-"] {
        assert!(html.contains(asset), "{asset} in {html}");
    }
}

/// The states the server writes, their fixtures and the panels that write them.
const WRITTEN: [(&str, &str, &str); 5] = [
    ("collapsed", "collapsed.html", "#bails-collapsed"),
    ("expanded", "expanded.html", "#bails-expanded"),
    ("remembered", "remembered.html", "#bails-remembered"),
    (
        "remembered-open",
        "remembered-open.html",
        "[id=\"bails-remembered_open\"]",
    ),
    ("actions", "actions.html", "[id=\"bails-actions_panel\"]"),
];

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("collapsible");
    let html = page().await.html().to_owned();

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                WRITTEN.iter().any(|(s, f, _)| s == state && f == fixture),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}
