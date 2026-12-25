//! An event of a component that submits a form (#1154).

use std::time::Duration;

use bails::ajax::AjaxAttributes;
use bails::form::FeedbackPanel;
use bails::{
    App, Component, ComponentExt, EventContext, Form, Handle, Label, Mode, Page, PageContext, Result, TextField, lens,
    template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const LOG: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();

#[template("templates/submit_on.html")]
struct SearchView;

#[derive(Default, Serialize, Deserialize)]
struct Search {
    term: String,
    kind: String,
    locked: String,
    from: String,
    far: String,
    log: Vec<String>,
}

fn log(entry: &'static str) -> impl Fn(&mut Search, &mut EventContext<'_>) + Send + Sync {
    move |search, cx| {
        search.log.push(format!("{entry}@{}", cx.path()));
        cx.add(&LOG);
        cx.add(&MESSAGES);
    }
}

struct SearchPage;

impl Page for SearchPage {
    type Params = ();
    type State = Search;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search::default())
    }

    fn build(_search: &Search) -> Box<dyn Component<Search>> {
        Box::new(SearchView {
            filter: Form::new(search_view::Filter {
                term: TextField::new(lens!(Search => term)).required(),
                kind: TextField::new(lens!(Search => kind))
                    .submit_on("change keyup", log("kind"))
                    .on_submit_error(|_: &mut Search, cx| {
                        cx.warning("Nothing was searched.");
                        cx.add(&MESSAGES);
                    })
                    .ajax_attributes("change", AjaxAttributes::new().debounce(Duration::from_millis(300))),
                locked: TextField::new(lens!(Search => locked))
                    .submit_on("change", log("locked"))
                    .enabled_when(|_: &Search| false),
                dates: Form::new(search_view::filter::Dates {
                    from: TextField::new(lens!(Search => from)).submit_on("change", log("from")),
                })
                .on_submit(log("dates")),
            })
            .on_submit(log("filter")),
            far: TextField::new(lens!(Search => far)).submit_form_on("filter", "change", log("far")),
            messages: FeedbackPanel::new().handle(MESSAGES),
            log: Label::new(|search: &Search| format!("{}/{} {}", search.term, search.kind, search.log.join(" ")))
                .handle(LOG),
        })
    }
}

async fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<SearchPage>("/search")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SearchPage>(()).await;
    tester
}

#[tokio::test]
async fn an_event_submits_the_form_around_the_component() {
    let mut tester = tester().await;
    for event in ["change", "keyup"] {
        tester
            .form("filter")
            .fill("term", "ants")
            .fill("kind", event)
            .submit_by("filter:kind", event)
            .await;
    }
    tester.assert_feedback("messages", &[]).assert_text(
        "log",
        "ants/keyup kind@filter:kind dates@filter:dates filter@filter \
         kind@filter:kind dates@filter:dates filter@filter",
    );
}

#[tokio::test]
async fn the_refusal_runs_the_handler_of_the_event_and_keeps_the_state() {
    let mut tester = tester().await;
    tester
        .form("filter")
        .fill("kind", "x")
        .submit_by("filter:kind", "change")
        .await;
    tester
        .assert_feedback("messages", &["term is required.", "Nothing was searched."])
        .assert_text("log", "/");
}

#[tokio::test]
async fn an_event_submits_the_innermost_form_or_the_one_it_names() {
    let mut tester = tester().await;
    tester
        .form("filter:dates")
        .fill("from", "today")
        .submit_by("filter:dates:from", "change")
        .await;
    tester.assert_text("log", "/ from@filter:dates:from dates@filter:dates");
    tester
        .form("filter")
        .fill("term", "ants")
        .submit_by("far", "change")
        .await;
    tester.assert_text(
        "log",
        "ants/ from@filter:dates:from dates@filter:dates far@far dates@filter:dates filter@filter",
    );
}

#[tokio::test]
async fn the_element_tells_the_client_the_form_and_keeps_its_own_attributes() {
    let tester = tester().await;
    let kind = tester.element("filter:kind").unwrap();
    let calls: serde_json::Value = serde_json::from_str(kind.attribute("data-bails-ajax").unwrap()).unwrap();
    assert_eq!(calls["change"]["f"], "the-filter");
    assert_eq!(calls["change"]["ep"], serde_json::json!([["~filter:kind", "change"]]));
    assert_eq!(calls["change"]["tr"]["d"], 300);
    assert_eq!(calls["keyup"]["f"], "the-filter");
}

#[tokio::test]
async fn an_event_of_a_disabled_component_or_for_another_form_is_refused() {
    for (path, event) in [
        ("filter:locked", "change"),
        ("filter:kind", "click"),
        ("filter:term", "change"),
        ("filter:dates:from", "change"),
    ] {
        let mut tester = tester().await;
        let name = format!("~{path}");
        tester
            .fire_with("filter", "submit", &[("term", "ants"), (&name, event)])
            .await;
        assert_eq!(tester.status(), StatusCode::FORBIDDEN, "{path} {event}");
    }
}
