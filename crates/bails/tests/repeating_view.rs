//! The RepeatingView (#31): children of different types, built in code, each repeating the same element with its own
//! id and path; an event sent to one child by its path; a panel as a child; one child rendered alone, as an Ajax
//! update would; and keys that are no path segment or come twice, refused.

mod common;

use bails::{
    App, Component, ComponentExt, Constant, Container, ErrorKind, Label, Link, Markup, Mode, Page, PageContext,
    RenderContext, RepeatingView, Result, template,
};
use bails_test::{StatusCode, Tester};
use common::{Urls, render, render_at};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Board {
    title: String,
    count: u32,
}

#[template("templates/toolbar.html")]
struct ToolbarView;

#[template("templates/badge.html")]
struct BadgePanel;

/// The tools: a label, a link, a panel and a container, each of its own type, and a second link the state asks for.
fn tools(board: &Board) -> RepeatingView<Board> {
    let mut tools = RepeatingView::new()
        .child("count", Label::new(|board: &Board| board.count))
        .child("add", Link::new(|board: &mut Board, _| board.count += 1))
        .child(
            "badge",
            BadgePanel {
                name: Label::new(|board: &Board| board.title.clone()),
                count: Label::new(|board: &Board| board.count),
            },
        )
        .child("spacer", Container::empty())
        .child("secret", Container::empty().visible_when(Constant(false)));
    if board.count >= 2 {
        tools.push("reset", Link::new(|board: &mut Board, _| board.count = 0));
    }
    tools
}

fn toolbar(board: &Board) -> impl Component<Board> + use<> {
    ToolbarView {
        title: Label::new(|board: &Board| board.title.clone()),
        tools: tools(board),
    }
}

/// A toolbar whose view holds the given keys, each a container.
fn toolbar_with_keys(keys: &[&str]) -> impl Component<Board> + use<> {
    let mut tools = RepeatingView::new();
    for key in keys {
        tools.push(*key, Container::empty());
    }
    ToolbarView {
        title: Label::new(Constant("Keys")),
        tools,
    }
}

fn board(count: u32) -> Board {
    Board {
        title: "Tools".into(),
        count,
    }
}

/// The element the child `key` of the view renders, without the body: its attributes as the template wrote them,
/// and its path.
fn tool(key: &str) -> String {
    format!(r#"<li class="tool" bails:id="tools" id="bails-tools:{key}" bails:path="tools:{key}""#)
}

#[test]
fn children_of_different_types_repeat_one_element_in_the_order_they_were_added() {
    let html = render(&toolbar(&board(1)), &board(1), Mode::Development);

    let label = format!("{}>1</li>", tool("count"));
    let link = concat!(
        r#"<li class="tool" bails:id="tools" data-bails-on-click="/e/tools:add/click" id="bails-tools:add""#,
        r#" bails:path="tools:add">Tool</li>"#
    )
    .to_owned();
    let badge = format!("{}><b ", tool("badge"));
    let container = format!("{}>Tool</li>", tool("spacer"));
    let mut at = 0;
    for expected in [&label, &link, &badge, &container] {
        let found = html[at..]
            .find(expected.as_str())
            .unwrap_or_else(|| panic!("{expected} in {html}"));
        at += found + expected.len();
    }
    assert_eq!(
        html.matches(r#"bails:id="tools""#).count(),
        4,
        "one element per visible child: {html}"
    );
    assert!(
        !html.contains("tools:secret"),
        "an invisible child leaves no trace: {html}"
    );
    assert!(
        !html.contains("tools:reset"),
        "the state does not ask for the reset yet: {html}"
    );

    let more = render(&toolbar(&board(2)), &board(2), Mode::Development);
    assert!(
        more.contains(r#"data-bails-on-click="/e/tools:reset/click""#),
        "the state asks for the reset: {more}"
    );
}

#[test]
fn each_child_writes_its_markup_id_whose_last_segment_is_its_key() {
    let html = render(&toolbar(&board(1)), &board(1), Mode::Production);

    for key in ["count", "add", "badge", "spacer"] {
        assert_eq!(html.matches(&format!(r#"id="bails-tools:{key}""#)).count(), 1, "{html}");
    }
}

#[test]
fn a_panel_is_a_child_with_its_own_template_inside_the_element() {
    let html = render(&toolbar(&board(3)), &board(3), Mode::Development);

    assert!(
        html.contains(&format!(
            "{}>{}: {}</li>",
            tool("badge"),
            r#"<b bails:id="name" bails:path="tools:badge:name">Tools</b>"#,
            r#"<i bails:id="count" bails:path="tools:badge:count">3</i>"#
        )),
        "{html}"
    );
}

#[test]
fn the_children_are_found_by_key_and_visited_in_order() {
    let board = board(2);
    let page = toolbar(&board);
    let view = page.child(Markup::empty(), &board, "tools").expect("the view");

    let mut keys = Vec::new();
    view.component()
        .for_each_child(view.markup(), &board, &mut |key, _| {
            keys.push(key.to_owned());
            Ok(())
        })
        .unwrap();
    assert_eq!(keys, ["count", "add", "badge", "spacer", "secret", "reset"]);

    assert!(view.component().child(view.markup(), &board, "badge").is_some());
    assert!(view.component().child(view.markup(), &board, "nothing").is_none());
}

#[test]
fn one_child_renders_alone_as_an_ajax_update_would() {
    let board = board(4);
    let page = toolbar(&board);

    assert_eq!(
        render_at(&page, "tools:count", &board).as_deref(),
        Some(r#"<li class="tool" id="bails-tools:count">4</li>"#)
    );
    assert_eq!(
        render_at(&page, "tools:add", &board).as_deref(),
        Some(r#"<li class="tool" data-bails-on-click="/e/tools:add/click" id="bails-tools:add">Tool</li>"#)
    );
    assert_eq!(
        render_at(&page, "tools:badge:name", &board).as_deref(),
        Some(r#"<b id="bails-tools:badge:name">Tools</b>"#)
    );
    assert_eq!(render_at(&page, "tools:secret", &board), None, "an invisible child");
    assert_eq!(render_at(&page, "tools:nothing", &board), None, "no such key");
}

fn render_error(page: &dyn Component<Board>) -> bails::Error {
    let mut cx = RenderContext::new(bails::ComponentPath::root(), Mode::Production, &Urls);
    page.render(Markup::empty(), &board(0), &mut cx).unwrap_err()
}

fn walk_error(page: &dyn Component<Board>) -> bails::Error {
    let view = page.child(Markup::empty(), &board(0), "tools").expect("the view");
    view.component()
        .for_each_child(view.markup(), &board(0), &mut |_, _| Ok(()))
        .unwrap_err()
}

#[test]
fn a_key_that_is_no_path_segment_is_an_internal_error() {
    for key in ["two words", "a:b", ""] {
        let page = toolbar_with_keys(&["first", key]);
        for error in [render_error(&page), walk_error(&page)] {
            assert_eq!(error.kind(), ErrorKind::Internal, "{error}");
            assert!(error.message().contains(&format!("`{key}`")), "{error}");
            assert!(error.message().contains("no path segment"), "{error}");
        }
    }
}

#[test]
fn a_key_that_comes_twice_is_an_internal_error() {
    let page = toolbar_with_keys(&["edit", "view", "edit"]);
    for error in [render_error(&page), walk_error(&page)] {
        assert_eq!(error.kind(), ErrorKind::Internal, "{error}");
        assert!(error.message().contains("`edit`"), "{error}");
        assert!(error.message().contains("comes twice"), "{error}");
    }
}

// Driven with the tester (#8).

struct ToolbarPage;

impl Page for ToolbarPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(board(0))
    }

    fn build(state: &Board) -> Box<dyn Component<Board>> {
        Box::new(toolbar(state))
    }
}

#[tokio::test]
async fn an_event_reaches_one_child_by_its_path() {
    let app = App::builder()
        .mount::<ToolbarPage>("/toolbar")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ToolbarPage>(()).await;
    tester
        .assert_status(StatusCode::OK)
        .assert_text("tools:count", "0")
        .assert_text("tools:badge:count", "0");
    assert_eq!(tester.element("tools:reset"), None);

    tester.click("tools:add").await;
    tester.click("tools:add").await;
    tester
        .assert_text("tools:count", "2")
        .assert_text("tools:badge:count", "2")
        .assert_visible("tools:reset");

    tester.click("tools:reset").await;
    tester.assert_text("tools:count", "0");
    assert_eq!(tester.element("tools:reset"), None, "the state no longer asks for it");
}
