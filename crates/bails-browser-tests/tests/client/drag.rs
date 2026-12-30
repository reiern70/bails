//! Drag and drop (#1859) in a browser, with its own drag and drop: a card dropped above another and into the empty list
//! beside it, and a node of a tree, rendered on the server or built from JSON, dropped on a folder.

use std::time::Duration;

use antilia_widgets::drag::Side;
use antilia_widgets::{DragExt, Tree, TreeProvider, TreeState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Component, ComponentExt, Container, Label, ListView, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_path};
use serde::{Deserialize, Serialize};

#[template("drag_page.html")]
struct DragView;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    key: String,
    within: Option<String>,
    folder: bool,
}

#[derive(Serialize, Deserialize)]
struct Board {
    todo: Vec<u32>,
    done: Vec<u32>,
    entries: Vec<Entry>,
    files: TreeState,
    json: TreeState,
}

impl Board {
    fn take(&mut self, moved: &str) -> Option<u32> {
        let moved = moved.parse().ok()?;
        let known = self.todo.contains(&moved) || self.done.contains(&moved);
        self.todo.retain(|card| *card != moved);
        self.done.retain(|card| *card != moved);
        known.then_some(moved)
    }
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

fn put(board: &mut Board, moved: &Entry, onto: &Entry) {
    for entry in board.entries.iter_mut().filter(|entry| entry.key == moved.key) {
        entry.within = Some(onto.key.clone());
    }
}

struct DragPage;

impl Page for DragPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        let entry = |key: &str, within: Option<&str>, folder| Entry {
            key: key.into(),
            within: within.map(str::to_owned),
            folder,
        };
        Ok(Board {
            todo: vec![1, 2, 3],
            done: vec![],
            entries: vec![
                entry("docs", None, true),
                entry("letter", Some("docs"), false),
                entry("old", None, true),
                entry("note", None, false),
            ],
            files: TreeState::expanded(["docs"]),
            json: TreeState::default(),
        })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(DragView {
            todo: Container::new(drag_view::Todo {
                rows: ListView::new(
                    |board: &Board| board.todo.clone(),
                    |id: u32| drag_view::todo::Rows {
                        card: Label::new(move |_: &Board| format!("Card {id}"))
                            .draggable(id)
                            .on_drop_beside(move |board: &mut Board, moved, side, cx| {
                                if let Some(moved) = board.take(moved) {
                                    let to = board.todo.iter().position(|card| *card == id).unwrap_or(0);
                                    board.todo.insert(to + usize::from(side == Side::After), moved);
                                }
                                cx.add_path("todo");
                            }),
                    },
                ),
            })
            .with_markup_id(),
            done: Label::new(|board: &Board| format!("Done {:?}", board.done))
                .on_drop(|board: &mut Board, moved, cx| {
                    if let Some(moved) = board.take(moved) {
                        board.done.push(moved);
                    }
                    cx.add_path("todo");
                    cx.add_path("done");
                })
                .with_markup_id(),
            files: Tree::new(lens!(Board => files), Files).on_move(|board: &mut Board, moved, onto, _| {
                put(board, moved, onto);
            }),
            json: Tree::new(lens!(Board => json), Files)
                .json()
                .on_move(|board: &mut Board, moved, onto, _| put(board, moved, onto)),
        })
    }
}

async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DragPage>("/drag")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/drag")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

/// Holds the element `from` over the one `to`, `down` pixels under its middle, until the page shows it at `shown`, a
/// selector, and drops it.
async fn drag(tab: &Tab, from: &str, to: &str, down: f64, shown: &str) {
    let way: Vec<f64> = tab
        .eval(&format!(
            "(() => {{ const middle = (selector) => {{ const box = document.querySelector(selector).getBoundingClientRect(); \
             return [box.left + box.width / 2, box.top + box.height / 2]; }}; \
             const [from, to] = [middle({from:?}), middle({to:?})]; return [to[0] - from[0], to[1] - from[1]]; }})()"
        ))
        .await;
    let at = tab.drag_and_hold(from, way[0], way[1] + down).await;
    let shown =
        format!("document.querySelector({shown:?}) !== null && document.querySelector('.antilia-dragged') !== null");
    for _ in 0..100 {
        tab.hold_at(at).await;
        if tab.eval::<bool>(&shown).await {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(tab.eval::<bool>(&shown).await, "the page shows {from} over {to}");
    tab.drop_at(at).await;
    tab.wait_for("document.querySelector('.antilia-dragged, [class*=\"antilia-drop-\"]') === null")
        .await;
}

const TODO: &str =
    "[...document.querySelectorAll('#bails-todo [draggable]')].map((card) => card.textContent).join(' ')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_card_goes_before_or_after_another_and_onto_another_list() {
    let (_server, browser, tab) = page().await;
    let [one, two, three] = ["1", "2", "3"].map(|id| by_path(&format!("todo:rows:{id}:card")));

    // Over the upper half of the first card, it goes above it.
    let above = format!("{one}.antilia-drop-before");
    drag(&tab, &three, &one, -8.0, &above).await;
    tab.wait_for(&format!("{TODO} === 'Card 3 Card 1 Card 2'")).await;

    let below = format!("{two}.antilia-drop-after");
    drag(&tab, &three, &two, 8.0, &below).await;
    tab.wait_for(&format!("{TODO} === 'Card 1 Card 2 Card 3'")).await;

    let done = by_path("done");
    drag(&tab, &two, &done, 0.0, &format!("{done}.antilia-drop-on")).await;
    tab.wait_for(&format!("{TODO} === 'Card 1 Card 3'")).await;
    assert_eq!(tab.text(&by_path("done")).await, "Done [2]");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_node_of_a_tree_goes_onto_a_folder() {
    let (_server, browser, tab) = page().await;
    let row = |tree: &str, key: &str| format!("{} [data-key=\"{key}\"] > .antilia-tree-row", by_path(tree));
    let folder = |tree: &str, key: &str| format!("{} [data-key=\"{key}\"].antilia-drop-on", by_path(tree));
    let inside = |tree: &str, folder: &str, key: &str| {
        format!("byPath('{tree}').querySelector('[data-key=\"{folder}\"] [data-key=\"{key}\"]') !== null")
    };

    drag(
        &tab,
        &row("files", "note"),
        &row("files", "docs"),
        0.0,
        &folder("files", "docs"),
    )
    .await;
    tab.wait_for(&inside("files", "docs", "note")).await;
    // Dropped on a leaf, it goes into the leaf's folder; here it is there already, and nothing changes.
    drag(
        &tab,
        &row("files", "note"),
        &row("files", "letter"),
        0.0,
        &folder("files", "docs"),
    )
    .await;
    tab.wait_for(&inside("files", "docs", "note")).await;

    // The nodes the browser built move too.
    tab.click(&format!("{} [data-key=\"docs\"] .antilia-tree-toggle", by_path("json")))
        .await;
    tab.wait_for(&inside("json", "docs", "letter")).await;
    drag(
        &tab,
        &row("json", "letter"),
        &row("json", "old"),
        0.0,
        &folder("json", "old"),
    )
    .await;
    tab.wait_for(&format!("!({})", inside("json", "docs", "letter"))).await;
    browser.close().await;
}
