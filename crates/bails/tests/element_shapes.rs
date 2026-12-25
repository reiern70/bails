//! An element the state renames or leaves out (#1141).

use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const MORE: Handle = Handle::new();
const NEXT: Handle = Handle::new();
const TITLE: Handle = Handle::new();

#[template("templates/element_shapes.html")]
struct ShapesView;

#[template("templates/element_shape.html")]
struct RefusedView;

#[derive(Serialize, Deserialize)]
struct Shapes {
    level: u8,
    last: bool,
}

struct ShapesPage;

impl Page for ShapesPage {
    type Params = ();
    type State = Shapes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shapes> {
        Ok(Shapes { level: 2, last: false })
    }

    fn build(_shapes: &Shapes) -> Box<dyn Component<Shapes>> {
        Box::new(ShapesView {
            title: Label::new(|shapes: &Shapes| format!("<{}>", shapes.level))
                .element_name(|shapes: &Shapes| (shapes.level == 3).then_some("h3"))
                .handle(TITLE),
            next: Container::empty()
                .element_name(|shapes: &Shapes| if shapes.last { "span" } else { "a" })
                .handle(NEXT),
            more: Link::new(|shapes: &mut Shapes, cx| {
                shapes.level = 3;
                shapes.last = true;
                cx.add(&TITLE);
                cx.add(&NEXT);
                cx.add(&MORE);
            })
            .element_name(|shapes: &Shapes| shapes.last.then_some("button"))
            .handle(MORE),
            rows: ListView::new(
                |_: &Shapes| vec![1, 2],
                |_: i32| shapes_view::Rows {
                    cell: Container::empty().body_only_when(|shapes: &Shapes| !shapes.last),
                },
            ),
        })
    }
}

#[tokio::test]
async fn an_element_takes_the_name_the_state_gives_or_leaves_its_body_alone() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ShapesPage>("/shapes")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ShapesPage>(()).await;
    let name = |tester: &Tester, path: &str| tester.element(path).expect("it is shown").name().to_owned();
    assert_eq!(name(&tester, "title"), "h2");
    assert_eq!(name(&tester, "more"), "a");
    tester
        .assert_attribute("next", "href", "/else")
        .assert_contains("<ul><li")
        .assert_contains(">cell</li>")
        .assert_not_contains("<b");

    tester.click("more").await;
    assert_eq!(name(&tester, "title"), "h3");
    tester
        .assert_text("title", "<3>")
        .assert_attribute("title", "class", "big")
        .assert_contains("</h3>")
        .assert_no_attribute("next", "href")
        .assert_no_attribute("next", "rel")
        .assert_attribute("next", "title", "Go");
    assert_eq!(name(&tester, "next"), "span");
    assert_eq!(name(&tester, "more"), "button");
    tester.assert_no_attribute("more", "href");
    tester.click("more").await;
    tester.assert_updated("title");
}

#[derive(Serialize, Deserialize)]
struct Case {
    case: String,
}

struct RefusedPage;

impl Page for RefusedPage {
    type Params = Case;
    type State = String;

    async fn init(params: Case, _cx: &PageContext<'_>) -> Result<String> {
        Ok(params.case)
    }

    fn build(_case: &String) -> Box<dyn Component<String>> {
        Box::new(RefusedView {
            plain: Container::empty().element_name(|case: &String| match case.as_str() {
                "script" => Some("script"),
                "void" => Some("BR"),
                "words" => Some("h2 onclick=x"),
                _ => None,
            }),
            marked: Container::empty()
                .with_markup_id()
                .body_only_when(|case: &String| case == "marked"),
            acting: Container::empty()
                .on("click", |_: &mut String, _| {})
                .body_only_when(|case: &String| case == "acting"),
            area: Container::empty().body_only_when(|case: &String| case == "area"),
            image: Container::empty().element_name(|case: &String| (case == "image").then_some("span")),
        })
    }
}

#[tokio::test]
async fn what_cannot_be_renamed_or_left_out_fails_the_render_and_is_named() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<RefusedPage>("/refused/{case}")
        .build();
    let mut tester = Tester::new(app);
    tester.get("/refused/none").await;
    tester.assert_status(StatusCode::OK);
    for (case, component) in [
        ("script", "plain"),
        ("void", "plain"),
        ("words", "plain"),
        ("marked", "marked"),
        ("acting", "acting"),
        ("area", "area"),
        ("image", "image"),
    ] {
        tester.get(&format!("/refused/{case}")).await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(&format!("the component `{component}` at "));
    }
}
