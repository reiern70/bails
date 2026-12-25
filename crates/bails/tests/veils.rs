//! The veils a page adds (#800, #784): the page's own, after its delay, as Advanced Widgets' `PageVeilBehavior`; one
//! over a component alone, as its `LocalVeilBehavior`; and a filter field that veils what it fills, not the page, as its
//! `FilterBehavior`.

use std::time::Duration;

use bails::ajax::{Filter, PageVeil};
use bails::{
    App, Component, ComponentExt, Container, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const ROWS: Handle = Handle::new();

#[template("templates/veils.html")]
struct View;

const NAMES: [&str; 4] = ["Ada", "Alan", "Grace", "Linus"];

#[derive(Default, Serialize, Deserialize)]
struct Search {
    text: String,
}

fn rows(search: &Search) -> String {
    NAMES
        .iter()
        .filter(|name| name.to_lowercase().contains(&search.text.to_lowercase()))
        .copied()
        .collect::<Vec<_>>()
        .join(", ")
}

struct SearchPage;

impl Page for SearchPage {
    type Params = ();
    type State = Search;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search::default())
    }

    fn build(_state: &Search) -> Box<dyn Component<Search>> {
        Box::new(View {
            veil: PageVeil::new(),
            search: Form::new(view::Search {
                filter: TextField::new(lens!(Search => text))
                    .on_filter(&Filter::new().veil("rows").veil("delete"), |_: &mut Search, cx| {
                        cx.add(&ROWS)
                    }),
            }),
            rows: Label::new(rows).handle(ROWS),
            delete: Container::empty().with_markup_id(),
            panel: Container::empty().local_veil(),
        })
    }
}

struct SlowPage;

impl Page for SlowPage {
    type Params = ();
    type State = Search;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search::default())
    }

    fn build(_state: &Search) -> Box<dyn Component<Search>> {
        Box::new(View {
            veil: PageVeil::after(Duration::from_millis(1200)),
            search: Form::new(view::Search {
                filter: TextField::new(lens!(Search => text)),
            }),
            rows: Label::new(rows),
            delete: Container::empty(),
            panel: Container::empty(),
        })
    }
}

fn tester() -> Tester {
    Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<SearchPage>("/")
            .mount::<SlowPage>("/slow")
            .build(),
    )
}

#[tokio::test]
async fn a_page_veil_waits_300_milliseconds_unless_told() {
    let mut tester = tester();
    tester.start::<SearchPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<meta name=\"bails-veil\" content=\"300\">");

    tester.start::<SlowPage>(()).await;
    tester.assert_contains("<meta name=\"bails-veil\" content=\"1200\">");
}

#[tokio::test]
async fn a_local_veil_marks_its_component_s_element() {
    let mut tester = tester();
    tester.start::<SearchPage>(()).await;
    tester.assert_attribute("panel", "data-bails-veil", "");
    tester.assert_attribute("panel", "id", "bails-panel");
}

#[tokio::test]
async fn a_filter_is_debounced_and_veils_what_it_fills_not_the_page() {
    let mut tester = tester();
    tester.start::<SearchPage>(()).await;
    tester.assert_attribute(
        "search:filter",
        "data-bails-ajax",
        r#"{"input":{"tr":{"d":150,"p":true},"v":["bails-rows","bails-delete"]}}"#,
    );
    tester.assert_text("rows", "Ada, Alan, Grace, Linus");

    tester.fire_with("search:filter", "input", &[("filter", "al")]).await;
    tester.assert_updated("rows").assert_text("rows", "Alan");
}
