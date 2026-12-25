//! What else takes a component's handle in place of its path (#1376, #1377): the calls for its element, a component
//! inside it, a download of its resource, and the indicator, the veils and the throttle of an element's Ajax calls. And
//! what a component that renders finds by a handle.

use std::time::Duration;

use bails::ajax::{AJAX_ATTRIBUTE, AjaxAttributes, Filter, Throttle};
use bails::{
    Answer, App, Component, ComponentExt, ComponentPath, Constant, Container, Download, Handle, Label, Link, ListView,
    Markup, Mode, Page, PageContext, RenderContext, ResourceName, Result, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[template("templates/handled_work.html")]
struct WorkView;

const CSV: ResourceName = ResourceName::new("csv");

/// What a test names too.
const CHART: Handle = Handle::new();

#[derive(Default, Serialize, Deserialize)]
struct Work {
    text: String,
    handle: Option<Handle>,
}

/// Writes what it finds by the handle the page's state keeps.
struct Ids(Handle);

impl Component<Work> for Ids {
    fn render(&self, markup: &Markup, work: &Work, cx: &mut RenderContext<'_>) -> Result<()> {
        let row = ComponentPath::parse("lines:2:call").expect("a path");
        let gone = ComponentPath::parse("lines:7:call").expect("a path");
        let found = [
            cx.id_of(&work.handle.expect("the handle the state was made with"))?,
            cx.path_near(&self.0, &row)?.to_string(),
            format!("{:?} {:?}", cx.element_id(&row), cx.element_id(&gone)),
        ];
        cx.open_tag(markup);
        cx.out().text(&found.join("|"));
        cx.close_tag(markup);
        Ok(())
    }
}

struct WorkPage;

impl Page for WorkPage {
    type Params = ();
    type State = Work;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Work> {
        Ok(Work {
            handle: Some(CHART),
            ..Work::default()
        })
    }

    fn build(_work: &Work) -> Box<dyn Component<Work>> {
        let plain = Handle::new();
        let items = Handle::new();
        let nowhere = Handle::new();
        let table = Handle::new();
        let twice = Handle::new();
        let saving = Handle::new();
        let cell = Handle::new();
        let export = |text: &'static str| {
            move |_: &bails::Params, _: &mut Work, _: &bails::ResourceContext<'_>| {
                Ok(Answer::text(text).download("a.csv"))
            }
        };
        let call = move |component: Handle| {
            Link::new(move |_: &mut Work, cx| {
                cx.call("first", Vec::new());
                cx.call_on(&component, "redraw", |id| vec![json!({ "id": id })]);
                cx.call("last", Vec::new());
            })
        };
        let download = |component: Handle| {
            Link::new(move |_: &mut Work, cx| {
                cx.download(Download::resource(&component, CSV).param("year", "2026"))
                    .expect("a resource's name");
            })
        };
        Box::new(WorkView {
            menu: Container::new(work_view::Menu {
                redraw: call(CHART),
                rows_too: Link::new(move |_: &mut Work, cx| {
                    cx.add_inside(&items, "rows:2:row");
                    cx.add_path_inside("main:items", "rows:1:row");
                    cx.call_on("main:plain", "redraw", |id| vec![json!(id)]);
                    cx.call_on_inside(&items, "rows:1:row", "redraw", |id| vec![json!(id)]);
                    cx.call_on_inside("main:items", "rows:2:row", "redraw", |id| vec![json!(id)]);
                }),
                lost_call: call(nowhere),
                export: download(table),
                export_lost: download(nowhere),
                export_two: download(twice),
                busy: Link::new(|_: &mut Work, _| {}).ajax_attributes(
                    "click",
                    AjaxAttributes::new().indicator(&saving).veil(&CHART).veil("own"),
                ),
                hold: Link::new(|_: &mut Work, _| {}).ajax_attributes(
                    "click",
                    AjaxAttributes::new().throttle_with(Throttle::new(Duration::from_millis(5)).id(&plain)),
                ),
                hold_too: Link::new(|_: &mut Work, _| {}).ajax_attributes(
                    "click",
                    AjaxAttributes::new().throttle_with(Throttle::new(Duration::from_millis(5)).id(&plain)),
                ),
                search: TextField::new(lens!(Work => text)).on_filter(
                    &Filter::new().delay(Duration::from_millis(5)).veil(&items),
                    |_: &mut Work, _| {},
                ),
            }),
            main: Container::new(work_view::Main {
                chart: Label::new(Constant("Chart")).handle(CHART),
                plain: Label::new(Constant("Plain")).handle(plain),
                saving: Container::empty().handle(saving),
                items: Container::new(work_view::main::Items {
                    rows: ListView::new(
                        |_: &Work| vec![1_u32, 2],
                        |_key: u32| work_view::main::items::Rows {
                            row: Label::new(|_: &Work| "Row").with_markup_id(),
                        },
                    ),
                })
                .handle(items),
                table: Container::empty().handle(table).with_resource(CSV, export("1,10")),
                one: Container::empty().handle(twice).with_resource(CSV, export("one")),
                two: Container::empty().handle(twice).with_resource(CSV, export("two")),
            }),
            lines: ListView::new(Constant(vec![1_u32, 2]), move |_key: u32| work_view::Lines {
                cell: Label::new(Constant("Cell")).handle(cell),
                call: call(cell),
                save: Link::new(|_: &mut Work, _| {}).ajax_attributes("click", AjaxAttributes::new().indicator(&cell)),
            }),
            ids: Ids(cell),
        })
    }
}

async fn page() -> Tester {
    let app = App::builder().mount::<WorkPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    assert_eq!(tester.status(), 200, "{}", tester.html());
    tester
}

/// The calls the answer to a click on `link` makes, each its name and arguments.
async fn calls(link: &str) -> Vec<(String, serde_json::Value)> {
    let mut tester = page().await;
    tester.click(link).await;
    let calls = tester.calls().into_iter();
    calls.map(|call| (call.name, json!(call.args))).collect()
}

#[tokio::test]
async fn a_function_is_called_with_the_id_of_the_component_s_element_in_its_turn() {
    let around = |id: &str| {
        [
            ("first".to_owned(), json!([])),
            ("redraw".to_owned(), json!([{ "id": id }])),
            ("last".to_owned(), json!([])),
        ]
    };
    assert_eq!(calls("menu:redraw").await, around("own-chart"), "the template's own id");
    assert_eq!(
        calls("lines:2:call").await,
        around("bails-lines:2:cell"),
        "the row's own"
    );
}

#[tokio::test]
async fn a_component_inside_another_is_added_by_the_other_s_handle() {
    let mut tester = page().await;
    tester.click("menu:rows_too").await;
    tester
        .assert_updated("main:items:rows:2:row")
        .assert_updated("main:items:rows:1:row")
        .assert_not_updated("main:items");
    let ids: Vec<_> = tester.calls().into_iter().flat_map(|call| call.args).collect();
    assert_eq!(
        ids,
        [
            "bails-main:plain",
            "bails-main:items:rows:1:row",
            "bails-main:items:rows:2:row"
        ]
    );
}

#[tokio::test]
async fn a_handle_nothing_carries_fails_the_call_and_the_download() {
    for link in ["menu:lost_call", "menu:export_lost", "menu:export_two"] {
        let mut tester = page().await;
        tester.click(link).await;
        assert_eq!(tester.status(), 500, "{link}");
    }
}

#[tokio::test]
async fn a_download_finds_the_component_that_has_the_resource() {
    let mut tester = page().await;
    tester.click("menu:export").await;
    let file = tester.downloaded().expect("the file");
    assert_eq!(file.text(), "1,10");

    // Without the client, the event's answer is the resource's.
    let mut tester = page().await;
    tester.set_javascript(false).click("menu:export").await;
    assert_eq!(tester.downloaded().expect("the file").text(), "1,10");
    for link in ["menu:export_lost", "menu:export_two"] {
        let mut tester = page().await;
        tester.set_javascript(false).click(link).await;
        assert_eq!(tester.status(), 500, "{link}");
    }
}

#[tokio::test]
async fn the_attributes_of_the_calls_name_the_elements_of_the_components() {
    let tester = page().await;
    tester
        .assert_attribute(
            "menu:busy",
            AJAX_ATTRIBUTE,
            r#"{"click":{"i":"bails-main:saving","v":["own","own-chart"]}}"#,
        )
        .assert_attribute(
            "menu:search",
            AJAX_ATTRIBUTE,
            r#"{"input":{"tr":{"d":5,"p":true},"v":["bails-main:items"]}}"#,
        )
        .assert_attribute(
            "lines:2:save",
            AJAX_ATTRIBUTE,
            r#"{"click":{"i":"bails-lines:2:cell"}}"#,
        );
    let hold = |link: &str| {
        let element = tester.element(link).expect("the link");
        element.attribute(AJAX_ATTRIBUTE).expect("its attributes").to_owned()
    };
    assert_eq!(hold("menu:hold"), hold("menu:hold_too"), "the two share their timer");
    assert!(hold("menu:hold").contains(r#""id":"handle-"#), "{}", hold("menu:hold"));
}

#[tokio::test]
async fn a_component_finds_the_elements_and_the_nearest_to_another_as_it_renders() {
    page()
        .await
        .assert_text("ids", r#"own-chart|lines:2:cell|Some("bails-lines:2:call") None"#);
}
