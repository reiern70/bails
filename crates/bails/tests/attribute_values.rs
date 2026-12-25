//! Attributes with an integer or a `bool` as their value, and classes the state adds and takes out (#1139).

use bails::{App, Component, ComponentExt, Container, Handle, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;

const BARE: Handle = Handle::new();
const CELL: Handle = Handle::new();
const LONE: Handle = Handle::new();

#[template("templates/attribute_values.html")]
struct CellsView;

struct Cells;

impl Page for Cells {
    type Params = ();
    type State = bool;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<bool> {
        Ok(true)
    }

    fn build(_on: &bool) -> Box<dyn Component<bool>> {
        Box::new(CellsView {
            cell: Link::new(|on: &mut bool, cx| {
                *on = !*on;
                cx.add(&CELL);
                cx.add(&LONE);
                cx.add(&BARE);
            })
            .set_attribute("data-span", |on: &bool| if *on { 2_u32 } else { 3 })
            .set_attribute("data-shift", |_: &bool| -1_i64)
            .set_attribute("data-size", |on: &bool| on.then_some(7_usize))
            .set_attribute("inert", |on: &bool| !*on)
            .class_when("due", |on: &bool| *on)
            .class_when("a&b paid", |on: &bool| !*on)
            .handle(CELL),
            lone: Container::empty()
                .set_attribute("hidden", |on: &bool| *on)
                .class_when("due", |on: &bool| *on)
                .handle(LONE),
            bare: Container::empty()
                .class_when("new", |on: &bool| !*on)
                .append_attribute("class", |_: &bool| "last", " ")
                .handle(BARE),
        })
    }
}

#[tokio::test]
async fn integers_flags_and_classes_follow_the_state() {
    let app = App::builder().mode(Mode::Development).mount::<Cells>("/cells").build();
    let mut tester = Tester::new(app);
    tester.start::<Cells>(()).await;
    tester
        .assert_attribute("cell", "data-span", "2")
        .assert_attribute("cell", "data-shift", "-1")
        .assert_attribute("cell", "data-size", "7")
        .assert_no_attribute("cell", "inert")
        .assert_attribute("cell", "class", "due wide due")
        .assert_attribute("lone", "hidden", "")
        .assert_not_contains("hidden=")
        .assert_attribute("lone", "class", "due")
        .assert_attribute("bare", "class", "last");

    tester.click("cell").await;
    tester
        .assert_attribute("cell", "data-span", "3")
        .assert_no_attribute("cell", "data-size")
        .assert_attribute("cell", "inert", "")
        .assert_attribute("cell", "class", "wide a&b paid")
        .assert_no_attribute("lone", "hidden")
        .assert_no_attribute("lone", "class")
        .assert_attribute("bare", "class", "new last");
}

#[test]
#[should_panic(expected = "its value is a word")]
fn a_bool_is_no_value_of_an_aria_attribute() {
    let _ = Container::empty().set_attribute("aria-expanded", |on: &bool| *on);
}
