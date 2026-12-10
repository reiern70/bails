//! The tree grid (#416): its rows, a branch's children following it once open, the toggles and the selection the
//! browser sends by Ajax or follows as links, the widths of its columns, and what it refuses.

use antilia_widgets::table::{Column, RESIZE_COLUMNS_ACTION, Resizing};
use antilia_widgets::{TreeGrid, TreeGridState, TreeProvider, WidgetTextsExt, fields};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/tree_grid.html")]
struct TreeGridsView;

/// A taxon of the tree: its key, its parent's, its name and its rank.
#[derive(Clone, Serialize)]
struct Taxon {
    key: &'static str,
    parent: Option<&'static str>,
    name: &'static str,
    rank: &'static str,
}

const TAXA: &[Taxon] = &[
    Taxon {
        key: "plants",
        parent: None,
        name: "Plants <&>",
        rank: "kingdom",
    },
    Taxon {
        key: "flowers",
        parent: Some("plants"),
        name: "Flowering plants",
        rank: "phylum",
    },
    Taxon {
        key: "rose",
        parent: Some("flowers"),
        name: "Rose",
        rank: "species",
    },
    Taxon {
        key: "ferns",
        parent: Some("plants"),
        name: "Ferns",
        rank: "phylum",
    },
    Taxon {
        key: "animals",
        parent: None,
        name: "Animals",
        rank: "kingdom",
    },
    Taxon {
        key: "cat",
        parent: Some("animals"),
        name: "Cat",
        rank: "species",
    },
];

/// The tree of [`TAXA`], or none.
struct Taxa {
    empty: bool,
}

impl TreeProvider<Garden> for Taxa {
    type Node = Taxon;

    fn roots(&self, _state: &Garden) -> Result<Vec<Taxon>> {
        Ok(if self.empty { Vec::new() } else { children(None) })
    }

    fn children(&self, _state: &Garden, node: &Taxon) -> Result<Vec<Taxon>> {
        Ok(children(Some(node.key)))
    }

    fn has_children(&self, _state: &Garden, node: &Taxon) -> bool {
        TAXA.iter().any(|taxon| taxon.parent == Some(node.key))
    }

    fn key(&self, node: &Taxon) -> String {
        node.key.to_owned()
    }
}

fn children(parent: Option<&str>) -> Vec<Taxon> {
    TAXA.iter().filter(|taxon| taxon.parent == parent).cloned().collect()
}

#[derive(Default, Serialize, Deserialize)]
struct Garden {
    taxa: TreeGridState,
    leaves: TreeGridState,
    bare: TreeGridState,
    chosen: String,
}

struct TreeGridsPage;

impl Page for TreeGridsPage {
    type Params = ();
    type State = Garden;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Garden> {
        Ok(Garden {
            taxa: TreeGridState::expanded(["plants"]),
            leaves: TreeGridState::expanded(["animals"]),
            ..Garden::default()
        })
    }

    fn build(_garden: &Garden) -> Box<dyn Component<Garden>> {
        Box::new(TreeGridsView {
            taxa: TreeGrid::new(lens!(Garden => taxa), Taxa { empty: false })
                .columns(tree_grids_view::Taxa {
                    name: Column::new(fields!(Taxon: name)).header("name"),
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                })
                .label("taxa")
                .select_branches()
                .height(240)
                .resizable(Some(Resizing::Fit))
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add("chosen");
                }),
            leaves: TreeGrid::new(lens!(Garden => leaves), Taxa { empty: false })
                .columns(tree_grids_view::Leaves {
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                    name: Column::new(fields!(Taxon: name)).header("name"),
                })
                .tree_column("name"),
            bare: TreeGrid::new(lens!(Garden => bare), Taxa { empty: true }).columns(tree_grids_view::Bare {
                name: Column::new(fields!(Taxon: name)).header("name"),
            }),
            chosen: Label::new(|garden: &Garden| garden.chosen.clone()).with_markup_id(),
        })
    }
}

const TEXTS: &str = "
name = Name
rank = Rank
taxa = The taxa
";

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<TreeGridsPage>("/trees")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn page() -> Tester {
    let mut tester = tester();
    tester.start::<TreeGridsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the grid is there").html().to_owned()
}

/// The keys of the rows of the grid at `path`, in their order.
fn keys(tester: &Tester, path: &str) -> Vec<String> {
    written(tester, path)
        .split("data-key=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("the key ends")].to_owned())
        .collect()
}

/// The URL of the grid's link that sends `event` for the node `key`, as the browser follows it.
fn link(tester: &Tester, path: &str, event: &str, key: &str) -> String {
    let hex: String = key.bytes().map(|byte| format!("{byte:02x}")).collect();
    let target = format!("e={path}.{event}-{hex}~");
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {event} {key} in {path}"))
}

#[tokio::test]
async fn the_grid_writes_its_rows_a_branch_open_followed_by_its_children() {
    let tester = page().await;
    assert_eq!(keys(&tester, "taxa"), ["plants", "flowers", "ferns", "animals"]);
    let html = written(&tester, "taxa");
    for part in [
        r#"class="antilia-tree-grid antilia-tree--scrolling""#,
        r#"data-antilia-height="240""#,
        r#"data-antilia-scrollbar="" data-antilia-scrollbar-header=":scope &gt; table &gt; thead""#,
        r#"data-bails-on-toggle="/trees?e=taxa.toggle""#,
        r#"<table class="antilia-tree-grid-grid antilia-resizable-columns" role="treegrid" aria-label="The taxa""#,
        r#"data-dt-resize="fit""#,
        r#"<th scope="col" class="antilia-tree-grid-tree-cell" data-dt-column-id="name">Name<span class="antilia-col-resizer""#,
        r#"<th scope="col" class="rank" data-dt-column-id="rank">Rank</th>"#,
        r#"<tr class="antilia-tree-item antilia-tree-grid-row" role="row" data-key="plants" aria-level="1" aria-expanded="true" aria-selected="false" tabindex="0">"#,
        r#"data-key="flowers" aria-level="2" aria-expanded="false" aria-selected="false" tabindex="-1">"#,
        r#"<td role="gridcell" class="antilia-tree-grid-tree-cell"><div class="antilia-tree-row"><a class="antilia-tree-toggle""#,
        r#"aria-label="Collapse"><svg"#,
        r#"aria-label="Expand"><svg"#,
        r#"Plants &lt;&amp;&gt;</a></div></td><td role="gridcell" class="rank">kingdom</td></tr>"#,
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    assert!(
        tester.html().contains("/widgets/modules/scrollbar-"),
        "the scroll bars' module"
    );
    let leaves = written(&tester, "leaves");
    assert!(!leaves.contains("data-antilia-scrollbar"), "{leaves}");
    assert_eq!(keys(&tester, "leaves"), ["plants", "animals", "cat"]);
    assert!(
        leaves.contains(r#"<td role="gridcell">species</td><td role="gridcell" class="antilia-tree-grid-tree-cell">"#),
        "{leaves}"
    );
    assert!(
        leaves.contains(r#"data-key="cat" aria-level="2" aria-selected="false""#),
        "{leaves}"
    );
    assert!(
        leaves.contains(r#"data-key="animals" aria-level="1" aria-expanded="true" tabindex="-1">"#),
        "{leaves}"
    );
    assert!(leaves.contains("Cat (2)"), "{leaves}");
    assert!(
        !leaves.contains("antilia-col-resizer") && !leaves.contains("data-bails-on-action"),
        "{leaves}"
    );
    assert!(
        tester.html().contains("/_bails/widgets/modules/tree-grid-"),
        "the module is in the head"
    );
}

#[tokio::test]
async fn a_toggle_opens_a_branch_and_closes_it() {
    let mut tester = page().await;
    tester.fire_with("taxa", "toggle", &[("key", "flowers")]).await;
    tester.assert_updated("taxa");
    assert_eq!(keys(&tester, "taxa"), ["plants", "flowers", "rose", "ferns", "animals"]);
    tester.fire_with("taxa", "toggle", &[("key", "plants")]).await;
    assert_eq!(keys(&tester, "taxa"), ["plants", "animals"]);
    tester.reload().await;
    assert_eq!(keys(&tester, "taxa"), ["plants", "animals"]);
    tester.fire_with("taxa", "toggle", &[("key", "plants")]).await;
    assert_eq!(
        keys(&tester, "taxa"),
        ["plants", "flowers", "rose", "ferns", "animals"],
        "its branches stay open"
    );
}

#[tokio::test]
async fn a_selection_runs_the_handler_and_marks_its_row() {
    let mut tester = page().await;
    tester.fire_with("taxa", "select", &[("key", "plants")]).await;
    tester
        .assert_updated("taxa")
        .assert_updated("chosen")
        .assert_text("chosen", "Plants <&>");
    let html = written(&tester, "taxa");
    assert!(
        html.contains(r#"class="antilia-tree-item antilia-tree-grid-row antilia-tree-item--selected" role="row" data-key="plants" aria-level="1" aria-expanded="true" aria-selected="true" tabindex="0""#),
        "{html}"
    );
    tester.fire_with("leaves", "select", &[("key", "cat")]).await;
    assert!(written(&tester, "leaves").contains(r#"data-key="cat" aria-level="2" aria-selected="true" tabindex="0""#));
}

#[tokio::test]
async fn the_links_toggle_and_select_without_javascript() {
    let mut tester = page().await;
    let url = link(&tester, "taxa", "toggle", "animals");
    tester.get(&url).await;
    tester.reload().await;
    assert_eq!(keys(&tester, "taxa"), ["plants", "flowers", "ferns", "animals", "cat"]);
    let url = link(&tester, "taxa", "select", "cat");
    tester.get(&url).await;
    tester.reload().await;
    tester.assert_text("chosen", "Cat");
}

#[tokio::test]
async fn what_the_grid_does_not_show_or_take_is_refused() {
    for (path, event, key) in [
        ("taxa", "toggle", "rose"),
        ("taxa", "toggle", "ferns"),
        ("taxa", "toggle", "nowhere"),
        ("taxa", "select", "cat"),
        ("leaves", "select", "animals"),
        ("taxa", "toggle", ""),
    ] {
        let mut tester = page().await;
        tester.fire_with(path, event, &[("key", key)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    let mut tester = page().await;
    tester.fire("taxa", "toggle").await;
    tester.assert_status(StatusCode::BAD_REQUEST);
    let mut tester = page().await;
    let url = link(&tester, "taxa", "toggle", "plants").replace("toggle-706c616e7473", "toggle-616e696d616c73");
    tester.get(&url).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_widths_of_the_columns_are_kept_and_others_refused() {
    let mut tester = page().await;
    tester
        .fire_with(
            "taxa",
            "action",
            &[("action", RESIZE_COLUMNS_ACTION), ("value", "name:320,rank:140")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    let html = written(&tester, "taxa");
    assert!(
        html.contains(
            r#"<colgroup class="ant-data-table-colgroup"><col data-dt-width="320px"><col data-dt-width="140px"></colgroup>"#
        ),
        "{html}"
    );
    for (path, value) in [
        ("taxa", "kingdom:100"),
        ("taxa", "name:0"),
        ("taxa", "name:99999"),
        ("taxa", "name"),
    ] {
        let mut tester = page().await;
        tester
            .fire_with(path, "action", &[("action", RESIZE_COLUMNS_ACTION), ("value", value)])
            .await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    let mut tester = page().await;
    tester
        .fire_with(
            "taxa",
            "action",
            &[("action", "_antilia-move-column"), ("value", "0,1")],
        )
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_grid_of_no_rows_says_so() {
    let tester = page().await;
    let html = written(&tester, "bare");
    assert!(
        html.contains(
            r#"<tbody><tr class="antilia-tree-grid-empty"><td colspan="1">Nothing to show</td></tr></tbody>"#
        ),
        "{html}"
    );
}
