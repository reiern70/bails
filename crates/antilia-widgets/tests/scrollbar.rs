//! The scroll bars (#329): any component marked for the module of `@antilia/rendered`, along the axes asked, below a
//! header, its module and style sheet in the page, an event's handler scrolling it, and each state the server writes
//! keeps the contract.

mod markup_contract;

use antilia_widgets::{Button, ButtonOptions, ScrollTo, Scrollbar, ScrollbarAxis, WidgetsExt, scroll};
use bails::{
    App, Component, ComponentExt, Container, EventContext, Handle, Label, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;

const REFUSALS: Handle = Handle::new();

#[template("templates/scrollbar.html")]
struct ScrollbarsView;

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    refusals: u32,
}

struct ScrollbarsPage;

/// A button scrolling the vertical notes as `to` says, smoothly or not.
fn scrolling(label: &'static str, to: ScrollTo, smooth: bool) -> impl Component<Notes> {
    Button::new(move |_: &Notes| ButtonOptions::new(label)).on(
        "click",
        move |_: &mut Notes, cx: &mut EventContext<'_>| {
            scroll(cx, "vertical", to.clone(), smooth).expect("a selector the module takes");
        },
    )
}

impl Page for ScrollbarsPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(ScrollbarsView {
            auto: Scrollbar::new(Container::empty()),
            vertical: Scrollbar::new(Container::empty()).axis(ScrollbarAxis::Y),
            both: Scrollbar::new(Container::empty()).axis(ScrollbarAxis::Both),
            header: Scrollbar::new(Container::empty())
                .axis(ScrollbarAxis::Y)
                .header(":scope > table > thead"),
            top: scrolling("Top", ScrollTo::Top, false),
            bottom: scrolling("Bottom", ScrollTo::Bottom, true),
            position: scrolling(
                "Position",
                ScrollTo::Position {
                    top: Some(100),
                    left: None,
                },
                false,
            ),
            element: scrolling("Oslo", ScrollTo::Element(":scope > p:nth-child(3)".into()), true),
            refused: Button::new(|_: &Notes| ButtonOptions::new("Refused")).on(
                "click",
                |notes: &mut Notes, cx: &mut EventContext<'_>| {
                    for selector in [String::new(), " ".to_owned(), "p".repeat(501)] {
                        if scroll(cx, "vertical", ScrollTo::Element(selector.into()), false).is_err() {
                            notes.refusals += 1;
                        }
                    }
                    cx.add(&REFUSALS);
                },
            ),
            refusals: Label::new(|notes: &Notes| notes.refusals.to_string()).handle(REFUSALS),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<ScrollbarsPage>("/scrollbars")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ScrollbarsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

#[tokio::test]
async fn an_element_is_marked_with_the_axes_of_its_bars_and_the_header_they_run_below() {
    let tester = page().await;

    assert!(written(&tester, "auto").contains(r#"data-antilia-scrollbar="""#));
    assert!(written(&tester, "vertical").contains(r#"data-antilia-scrollbar="y""#));
    assert!(written(&tester, "both").contains(r#"data-antilia-scrollbar="both""#));
    let header = written(&tester, "header");
    assert!(
        header.contains(r#"data-antilia-scrollbar="y" data-antilia-scrollbar-header=":scope &gt; table &gt; thead""#),
        "{header}"
    );
    assert!(!written(&tester, "auto").contains("data-antilia-scrollbar-header"));
}

#[tokio::test]
async fn the_page_brings_the_module_and_the_style_sheet_of_the_bars() {
    let tester = page().await;
    let html = tester.html();

    for asset in ["/widgets/modules/scrollbar-", "/widgets/scrollbar-", "/widgets/themes-"] {
        assert!(html.contains(asset), "{asset} in {html}");
    }
}

#[tokio::test]
async fn a_handler_scrolls_an_element_to_its_top_its_bottom_a_position_or_an_element_in_it() {
    let mut tester = page().await;
    let mut calls = Vec::new();
    for button in ["top", "bottom", "position", "element"] {
        tester.click(button).await;
        tester.assert_status(StatusCode::OK);
        calls.extend(tester.calls().into_iter().map(|call| (call.name, call.args)));
    }

    let sent = |args: serde_json::Value| ("antilia-scrollbar".to_owned(), vec![args]);
    assert_eq!(
        calls,
        [
            sent(json!({ "id": "bails-vertical", "to": "top" })),
            sent(json!({ "id": "bails-vertical", "to": "bottom", "smooth": true })),
            sent(json!({ "id": "bails-vertical", "top": 100 })),
            sent(json!({ "id": "bails-vertical", "element": ":scope > p:nth-child(3)", "smooth": true })),
        ]
    );
}

#[tokio::test]
async fn a_handler_cannot_scroll_to_an_element_of_a_selector_the_module_does_not_take() {
    let mut tester = page().await;

    tester.click("refused").await;

    tester.assert_text("refusals", "3");
    assert!(tester.calls().is_empty(), "{:?}", tester.calls());
}

/// The states the server writes, their fixtures and the elements that write them.
const WRITTEN: [(&str, &str, &str); 4] = [
    ("auto", "auto.html", "#bails-auto"),
    ("vertical", "vertical.html", "#bails-vertical"),
    ("both", "both.html", "#bails-both"),
    ("header", "header.html", "#bails-header"),
];

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("scrollbar");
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
            // the wrapper the server writes around the body of a data table, which its test checks
            let wrapped = state == "wrapped";
            assert!(
                wrapped || WRITTEN.iter().any(|(s, f, _)| s == state && f == fixture),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}
