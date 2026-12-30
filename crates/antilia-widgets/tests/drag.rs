//! Drag and drop (#1859): the attributes the module reads, the handlers of what is dropped, on an element, beside it and
//! on the branch of a tree, and what they refuse.

use antilia_widgets::drag::Side;
use antilia_widgets::{DragExt, Tree, TreeProvider, TreeState, WidgetTextsExt, WidgetsExt};
use bails::{
    App, Component, ComponentExt, Container, Label, ListView, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/drag.html")]
struct DragView;

/// A file or a folder: its key, and the folder it is in.
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    key: String,
    within: Option<String>,
    folder: bool,
}

#[derive(Serialize, Deserialize)]
struct Board {
    cards: Vec<u32>,
    said: String,
    entries: Vec<Entry>,
    files: TreeState,
}

struct Files;

impl TreeProvider<Board> for Files {
    type Node = Entry;

    fn roots(&self, board: &Board) -> Result<Vec<Entry>> {
        Ok(within(board, None))
    }

    fn children(&self, board: &Board, node: &Entry) -> Result<Vec<Entry>> {
        Ok(within(board, Some(&node.key)))
    }

    fn has_children(&self, _board: &Board, node: &Entry) -> bool {
        node.folder
    }

    fn key(&self, node: &Entry) -> String {
        node.key.clone()
    }
}

fn within(board: &Board, folder: Option<&str>) -> Vec<Entry> {
    let entries = board.entries.iter();
    entries
        .filter(|entry| entry.within.as_deref() == folder)
        .cloned()
        .collect()
}

fn tree(json: bool) -> Tree<Board, Files, impl bails::Lens<Board, Target = TreeState>> {
    let state = lens!(Board => files);
    let tree = Tree::new(state, Files).on_move(|board: &mut Board, moved: &Entry, onto: &Entry, cx| {
        for entry in board.entries.iter_mut().filter(|entry| entry.key == moved.key) {
            entry.within = Some(onto.key.clone());
        }
        board.said = format!("{} to {}", moved.key, onto.key);
        cx.add_path("said");
    });
    if json { tree.json() } else { tree }
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        let entry = |key: &str, within: Option<&str>, folder| Entry {
            key: key.into(),
            within: within.map(str::to_owned),
            folder,
        };
        Ok(Board {
            cards: vec![1, 2, 3],
            said: String::new(),
            entries: vec![
                entry("home", None, true),
                entry("docs", Some("home"), true),
                entry("old", Some("docs"), true),
                entry("letter", Some("docs"), false),
                entry("note", Some("home"), false),
            ],
            files: TreeState::expanded(["home", "docs"]),
        })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(DragView {
            said: Label::new(|board: &Board| board.said.clone()).with_markup_id(),
            cards: Container::new(drag_view::Cards {
                rows: ListView::new(
                    |board: &Board| board.cards.clone(),
                    |id: u32| drag_view::cards::Rows {
                        card: Label::new(move |_: &Board| id).draggable(id).on_drop_beside(
                            move |board: &mut Board, moved, side, cx| {
                                board.said = format!("{moved} {side:?} {id}");
                                if let Some(at) = board.cards.iter().position(|card| card.to_string() == moved) {
                                    let moved = board.cards.remove(at);
                                    let to = board.cards.iter().position(|card| *card == id).unwrap_or(0);
                                    board.cards.insert(to + usize::from(side == Side::After), moved);
                                }
                                cx.add_path("said");
                                cx.add_path("cards");
                            },
                        ),
                    },
                ),
            })
            .with_markup_id(),
            bin: Container::empty().on_drop(|board: &mut Board, moved, cx| {
                board.said = format!("{moved} thrown away");
                board.cards.retain(|card| card.to_string() != moved);
                cx.add_path("said");
                cx.add_path("cards");
            }),
            off: Container::empty()
                .draggable("off")
                .on_drop(|_: &mut Board, _, _| {})
                .enabled_when(|_: &Board| false),
            files: tree(false),
            json: tree(true),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BoardPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

const DROP: &str = "antilia-drop";

fn cards(tester: &Tester) -> Vec<String> {
    let html = tester.html();
    html.split("data-antilia-drag=\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"'))
        .map(|(id, _)| id.to_owned())
        .filter(|id| id.parse::<u32>().is_ok())
        .collect()
}

#[tokio::test]
async fn an_element_is_dragged_and_takes_others_beside_it_or_on_it() {
    let mut tester = page().await;
    tester
        .assert_contains("/modules/drag-")
        .assert_attribute("cards:rows:1:card", "data-antilia-drag", "1")
        .assert_attribute("cards:rows:1:card", "draggable", "true")
        .assert_attribute("cards:rows:1:card", "data-antilia-drop", "beside")
        .assert_attribute("bin", "data-antilia-drop", "on")
        .assert_no_attribute("off", "data-antilia-drag")
        .assert_no_attribute("off", "draggable")
        .assert_no_attribute("off", "data-antilia-drop");

    let beside = |id: &'static str, side: &'static str| [("id", id), ("side", side)];
    tester
        .fire_with("cards:rows:1:card", DROP, &beside("3", "before"))
        .await;
    tester.assert_text("said", "3 Before 1");
    assert_eq!(cards(&tester), ["3", "1", "2"]);
    tester.fire_with("cards:rows:2:card", DROP, &beside("3", "after")).await;
    tester.assert_text("said", "3 After 2");
    assert_eq!(cards(&tester), ["1", "2", "3"]);

    // What the module never sends runs nothing: another side, none, no id, one too long.
    let long = "9".repeat(201);
    for fields in [
        &[("id", "3"), ("side", "above")][..],
        &[("id", "3")][..],
        &[("side", "after")][..],
        &[("id", ""), ("side", "after")][..],
        &[("id", long.as_str()), ("side", "after")][..],
    ] {
        tester.fire_with("cards:rows:1:card", DROP, fields).await;
        tester.assert_text("said", "3 After 2");
    }

    tester.fire_with("bin", DROP, &[("id", "2")]).await;
    tester.assert_text("said", "2 thrown away");
    assert_eq!(cards(&tester), ["1", "3"]);
}

#[tokio::test]
async fn a_node_of_a_tree_moves_onto_a_branch() {
    for path in ["files", "json"] {
        let mut tester = page().await;
        let html = tester.html().to_owned();
        assert!(
            html.contains(
                r#" data-antilia-drag="docs" draggable="true" data-antilia-drop="on" data-antilia-onto="docs""#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#" data-antilia-drag="letter" draggable="true"><"#),
            "{html}"
        );
        tester.assert_attribute(path, "data-antilia-drag-area", "");

        let moved = |id: &'static str, onto: &'static str| [("id", id), ("onto", onto)];
        tester.fire_with(path, DROP, &moved("note", "docs")).await;
        tester.assert_status(StatusCode::OK).assert_text("said", "note to docs");
        tester.fire_with(path, DROP, &moved("docs", "home")).await;
        // Where it is already.
        tester.assert_status(StatusCode::OK).assert_text("said", "note to docs");
        tester.fire_with(path, DROP, &moved("letter", "old")).await;
        tester
            .assert_status(StatusCode::OK)
            .assert_text("said", "letter to old");
    }
}

#[tokio::test]
async fn a_tree_refuses_a_move_into_a_leaf_or_into_the_node_itself() {
    for (id, onto) in [
        ("note", "letter"),
        ("docs", "docs"),
        ("docs", "old"),
        ("home", "docs"),
        ("note", ""),
    ] {
        let mut tester = page().await;
        tester.fire_with("files", DROP, &[("id", id), ("onto", onto)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    // A node the tree no longer shows: it is rendered as it is now.
    let mut tester = page().await;
    tester
        .fire_with("files", DROP, &[("id", "gone"), ("onto", "docs")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("files")
        .assert_text("said", "");
}
