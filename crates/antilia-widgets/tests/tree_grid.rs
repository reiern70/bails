//! The tree grid (#416): its rows, a branch's children following it once open, the toggles and the selection the
//! browser sends by Ajax or follows as links, the widths of its columns, and what it refuses.

use std::cmp::Ordering;

use antilia_widgets::table::{Column, RESIZE_COLUMNS_ACTION};
use antilia_widgets::tree_grid::update_node;
use antilia_widgets::{Icon, TreeGrid, TreeGridState, TreeProvider, WidgetTextsExt, fields};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const CHOSEN: Handle = Handle::new();

#[template("templates/tree_grid.html")]
struct TreeGridsView;

/// The grid read as JSON, which a handler names by its handle (#1377).
const JSON: Handle = Handle::new();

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

fn by(a: &Taxon, b: &Taxon, key: &str) -> Ordering {
    assert_eq!(key, "by-name");
    a.name.cmp(b.name)
}

/// The icon of a taxon's own: a book, closed and open, of the flowers, and a cat's.
fn own_icon(_garden: &Garden, taxon: &Taxon, leaf: bool, expanded: bool) -> Option<Icon> {
    match (taxon.key, leaf, expanded) {
        ("flowers", false, false) => Some(Icon::font("book")),
        ("flowers", false, true) => Some(Icon::font("book-open")),
        ("cat", true, false) => Some(Icon::font("paw")),
        _ => None,
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Garden {
    taxa: TreeGridState,
    leaves: TreeGridState,
    bare: TreeGridState,
    json: TreeGridState,
    sorted: TreeGridState,
    sorted_json: TreeGridState,
    acted: TreeGridState,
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
            json: TreeGridState::expanded(["animals", "flowers"]),
            sorted: TreeGridState::expanded(["plants"]),
            acted: TreeGridState::expanded(["animals"]),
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
                .node_icon(own_icon)
                .select_branches()
                .height(240)
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add(&CHOSEN);
                })
                .on_not_found(|garden: &mut Garden, event, key, cx| {
                    garden.chosen = format!("{event} {key} is gone");
                    cx.add(&CHOSEN);
                }),
            leaves: TreeGrid::new(lens!(Garden => leaves), Taxa { empty: false })
                .columns(tree_grids_view::Leaves {
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                    name: Column::new(fields!(Taxon: name)).header("name"),
                })
                .tree_column("name")
                .resizable(None),
            bare: TreeGrid::new(lens!(Garden => bare), Taxa { empty: true }).columns(tree_grids_view::Bare {
                name: Column::new(fields!(Taxon: name)).header("name"),
            }),
            json: TreeGrid::new(lens!(Garden => json), Taxa { empty: false })
                .columns(tree_grids_view::Json {
                    name: Column::new(fields!(Taxon: name)).header("name"),
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                })
                .json()
                .node_icon(own_icon)
                .select_branches()
                .open_on_select()
                .handle(JSON),
            sorted: TreeGrid::new(lens!(Garden => sorted), Taxa { empty: false })
                .columns(tree_grids_view::Sorted {
                    name: Column::new(fields!(Taxon: name)).header("name").sortable("by-name"),
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                })
                .sorted(by),
            sorted_json: TreeGrid::new(lens!(Garden => sorted_json), Taxa { empty: false })
                .columns(tree_grids_view::SortedJson {
                    name: Column::new(fields!(Taxon: name)).header("name").sortable("by-name"),
                })
                .json()
                .sorted(by),
            acted: TreeGrid::new(lens!(Garden => acted), Taxa { empty: false })
                .columns(tree_grids_view::Acted {
                    name: Column::new(fields!(Taxon: name)).header("name"),
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                })
                .resizable(None)
                .action("info", |_: &mut Garden, _: &Taxon, _| {
                    panic!("a later action of its name replaces it")
                })
                .action("info", |garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = format!("info {}", taxon.rank);
                    cx.add(&CHOSEN);
                })
                .on_not_found(|garden: &mut Garden, action, key, cx| {
                    garden.chosen = format!("{action} {key} is gone");
                    cx.add(&CHOSEN);
                }),
            chosen: Label::new(|garden: &Garden| garden.chosen.clone())
                .on("update", |_: &mut Garden, cx| update_node(cx, &JSON, "cat"))
                .handle(CHOSEN),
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
        .mount::<UnsortedPage>("/unsorted")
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
        r#"data-antilia-height="240px""#,
        r#"data-antilia-scrollbar="" data-antilia-scrollbar-header=":scope &gt; table &gt; thead""#,
        r#"data-bails-on-toggle="/trees?e=taxa.toggle""#,
        r#"<table class="antilia-tree-grid-grid antilia-resizable-columns" role="treegrid" aria-label="The taxa""#,
        r#"data-dt-resize="fit""#,
        r#"<th scope="col" class="antilia-tree-grid-tree-cell" data-dt-column-id="name">Name<span class="antilia-col-resizer""#,
        r#"<th scope="col" class="rank" data-dt-column-id="rank">Rank</th>"#,
        r#"<tr class="antilia-tree-item antilia-tree-grid-row" role="row" data-key="plants" aria-level="1" aria-expanded="true" aria-selected="false" tabindex="0" id="bails-taxa:nodes:706c616e7473">"#,
        r#"data-key="flowers" aria-level="2" aria-expanded="false" aria-selected="false" tabindex="-1" id="bails-taxa:nodes:666c6f77657273">"#,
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
        leaves.contains(r#"data-key="animals" aria-level="1" aria-expanded="true" tabindex="-1" id="bails-leaves:nodes:616e696d616c73">"#),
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
async fn a_node_the_grid_no_longer_shows_runs_the_handler_and_renders_the_grid_again() {
    for (event, key, told) in [
        ("toggle", "nowhere", "toggle nowhere is gone"),
        ("toggle", "rose", "toggle rose is gone"),
        ("select", "cat", "select cat is gone"),
    ] {
        let mut tester = page().await;
        tester.fire_with("taxa", event, &[("key", key)]).await;
        tester
            .assert_status(StatusCode::OK)
            .assert_updated("taxa")
            .assert_text("chosen", told);
        assert_eq!(keys(&tester, "taxa"), ["plants", "flowers", "ferns", "animals"]);
    }
    let mut tester = page().await;
    tester.fire_with("json", "select", &[("key", "nowhere")]).await;
    tester.assert_status(StatusCode::OK).assert_updated("json");
}

#[tokio::test]
async fn a_row_is_rendered_again_alone() {
    let mut tester = page().await;
    tester.fire("chosen", "update").await;
    tester
        .assert_status(StatusCode::OK)
        .assert_not_updated("json")
        .assert_updated("json:nodes:636174");
    let html = written(&tester, "json:nodes:636174");
    for part in [
        r#"class="antilia-tree-item antilia-tree-grid-row antilia-tree-item--leaf""#,
        r#"data-key="cat" aria-level="2" aria-selected="false" tabindex="-1""#,
        "e=json.select-636174~",
        "species</td></tr>",
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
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
        ("taxa", "toggle", "ferns"),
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
async fn an_action_runs_its_handler_with_the_node_and_renders_nothing_else() {
    let mut tester = page().await;
    let html = written(&tester, "acted");
    assert!(
        html.contains(r#"data-bails-on-action="/trees?e=acted.action""#),
        "{html}"
    );
    assert!(
        html.contains(r#"species <button type="button" data-antilia-tree-action="info">i</button></td>"#),
        "{html}"
    );
    tester
        .fire_with("acted", "action", &[("key", "cat"), ("action", "info")])
        .await;
    tester.assert_updated("chosen").assert_text("chosen", "info species");
    tester.assert_not_updated("acted");
}

#[tokio::test]
async fn an_action_on_a_node_that_is_gone_is_told_and_renders_the_grid_again() {
    let mut tester = page().await;
    tester
        .fire_with("acted", "action", &[("key", "rose"), ("action", "info")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("acted")
        .assert_text("chosen", "info rose is gone");
}

#[tokio::test]
async fn an_action_the_grid_does_not_take_is_refused() {
    let long = "x".repeat(201);
    for (path, fields) in [
        ("taxa", vec![("key", "ferns"), ("action", "info")]),
        ("acted", vec![("key", "cat")]),
        ("acted", vec![("key", "cat"), ("action", "delete")]),
        ("acted", vec![("key", "cat"), ("action", long.as_str())]),
        ("acted", vec![("key", long.as_str()), ("action", "info")]),
        ("acted", vec![("action", "info")]),
        ("acted", vec![("action", RESIZE_COLUMNS_ACTION), ("value", "name:320")]),
    ] {
        let mut tester = page().await;
        tester.fire_with(path, "action", &fields).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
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

/// The children of the JSON grid's branch whose lineage is `keys`, as its resource answers them.
async fn fetch_children(tester: &mut Tester, grid: &str, keys: &[&str]) -> (StatusCode, Value) {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    let query: String = keys.iter().map(|key| format!("&key={key}")).collect();
    let url = format!("/trees?r={grid}.children{query}&s={}", &html[start..end]);
    let fetched = tester.fetch_url(url).await;
    let status = fetched.status();
    let value = if status == StatusCode::OK {
        fetched.json()
    } else {
        Value::Null
    };
    (status, value)
}

#[tokio::test]
async fn a_json_grid_writes_its_rows_its_templates_and_where_its_children_are() {
    let tester = page().await;
    assert_eq!(keys(&tester, "json"), ["plants", "animals", "cat"]);
    let html = written(&tester, "json");
    for part in [
        r#"data-antilia-tree-expand="Expand" data-antilia-tree-collapse="Collapse" data-antilia-tree-open-on-select="" data-antilia-tree-select-branches="""#,
        r#"data-antilia-tree-children="/trees?r=json.children""#,
        r#"<template class="antilia-tree-template" data-antilia-tree-part="row"><tr><td role="gridcell" class="antilia-tree-grid-tree-cell"><div class="antilia-tree-row">"#,
        r#"<span class="antilia-tree-content">{{name}}</span></div></td><td role="gridcell" class="rank">{{rank}}</td></tr></template>"#,
        r#"<template class="antilia-tree-template" data-antilia-tree-part="folder-open"><svg"#,
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    let server = written(&tester, "taxa");
    assert!(
        !server.contains("<template") && !server.contains("data-antilia-tree-children"),
        "{server}"
    );
}

#[tokio::test]
async fn a_json_grid_keeps_what_opened_and_is_selected_and_renders_nothing() {
    let mut tester = page().await;
    tester
        .fire_with("json", "toggle", &[("key", "animals"), ("expanded", "false")])
        .await;
    tester.assert_status(StatusCode::OK).assert_not_updated("json");
    tester.fire_with("json", "select", &[("key", "plants")]).await;
    tester.assert_status(StatusCode::OK).assert_not_updated("json");
    tester.reload().await;
    assert_eq!(
        keys(&tester, "json"),
        ["plants", "flowers", "rose", "ferns", "animals"],
        "the selection opened its branch"
    );
    assert!(written(&tester, "json").contains(r#"data-antilia-tree-selected="plants""#));
    tester
        .fire_with("json", "toggle", &[("key", "plants"), ("expanded", "maybe")])
        .await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_json_grids_resource_gives_a_branchs_children_alone() {
    let mut tester = page().await;
    let (status, answer) = fetch_children(&mut tester, "json", &["plants"]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        answer,
        json!({ "nodes": [
            {
                "key": "flowers",
                "leaf": false,
                "data": { "key": "flowers", "parent": "plants", "name": "Flowering plants", "rank": "phylum" },
                "icon": r#"<i class="book" aria-hidden="true"></i>"#,
                "iconOpen": r#"<i class="book-open" aria-hidden="true"></i>"#,
                "children": [
                    { "key": "rose", "leaf": true, "data": { "key": "rose", "parent": "flowers", "name": "Rose", "rank": "species" } }
                ]
            },
            { "key": "ferns", "leaf": true, "data": { "key": "ferns", "parent": "plants", "name": "Ferns", "rank": "phylum" } }
        ] })
    );
    for lineage in [&[][..], &["flowers"][..], &["plants", "ferns"][..], &["nowhere"][..]] {
        let (status, _) = fetch_children(&mut tester, "json", lineage).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{lineage:?}");
    }
    let (status, _) = fetch_children(&mut tester, "taxa", &["plants"]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_sortable_header_sorts_the_nodes_of_each_level_up_and_down() {
    let mut tester = page().await;
    assert_eq!(keys(&tester, "sorted"), ["plants", "flowers", "ferns", "animals"]);
    let html = written(&tester, "sorted");
    assert!(
        html.contains(r#"data-dt-column-id="name" aria-sort="none"><a class="antilia-tree-grid-sort""#),
        "{html}"
    );
    assert_eq!(
        html.matches("aria-sort").count(),
        1,
        "the other column does not sort: {html}"
    );
    tester.fire_with("sorted", "sort", &[("key", "by-name")]).await;
    tester.assert_updated("sorted");
    assert_eq!(keys(&tester, "sorted"), ["animals", "plants", "ferns", "flowers"]);
    assert!(written(&tester, "sorted").contains(r#"aria-sort="ascending""#));
    tester.fire_with("sorted", "sort", &[("key", "by-name")]).await;
    assert_eq!(keys(&tester, "sorted"), ["plants", "flowers", "ferns", "animals"]);
    assert!(written(&tester, "sorted").contains(r#"aria-sort="descending""#));
    tester.fire_with("sorted", "toggle", &[("key", "animals")]).await;
    assert_eq!(
        keys(&tester, "sorted"),
        ["plants", "flowers", "ferns", "animals", "cat"]
    );
}

#[tokio::test]
async fn a_header_sorts_without_javascript() {
    let mut tester = page().await;
    let url = link(&tester, "sorted", "sort", "by-name");
    tester.get(&url).await;
    tester.reload().await;
    assert_eq!(keys(&tester, "sorted"), ["animals", "plants", "ferns", "flowers"]);
}

#[tokio::test]
async fn a_sort_by_no_columns_key_is_refused() {
    for key in ["name", "", "rank"] {
        let mut tester = page().await;
        tester.fire_with("sorted", "sort", &[("key", key)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_json_grid_renders_again_sorted_and_gives_the_children_in_its_order() {
    let mut tester = page().await;
    tester.fire_with("sorted_json", "sort", &[("key", "by-name")]).await;
    tester.assert_updated("sorted_json");
    assert_eq!(keys(&tester, "sorted_json"), ["animals", "plants"]);
    let (status, answer) = fetch_children(&mut tester, "sorted_json", &["plants"]).await;
    assert_eq!(status, StatusCode::OK);
    let children: Vec<_> = answer["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| &node["key"])
        .collect();
    assert_eq!(children, ["ferns", "flowers"]);
}

#[template("templates/tree_grid_unsorted.html")]
struct UnsortedView;

struct UnsortedPage;

impl Page for UnsortedPage {
    type Params = ();
    type State = Garden;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Garden> {
        Ok(Garden::default())
    }

    fn build(_garden: &Garden) -> Box<dyn Component<Garden>> {
        Box::new(UnsortedView {
            taxa: TreeGrid::new(lens!(Garden => taxa), Taxa { empty: false }).columns(unsorted_view::Taxa {
                name: Column::new(fields!(Taxon: name)).header("name").sortable("by-name"),
            }),
        })
    }
}

#[tokio::test]
async fn a_sortable_column_of_a_grid_without_an_order_tells_the_developer() {
    let mut tester = tester();
    tester.start::<UnsortedPage>(()).await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("TreeGrid::sorted");
}

#[tokio::test]
async fn a_node_has_an_icon_of_its_own() {
    let mut tester = page().await;
    let icon = |classes: &str| format!(r#"<span class="antilia-tree-icon" aria-hidden="true"><i class="{classes}""#);
    assert!(written(&tester, "taxa").contains(&icon("book")));
    tester.fire_with("taxa", "toggle", &[("key", "flowers")]).await;
    let html = written(&tester, "taxa");
    assert!(
        html.contains(&icon("book-open")) && !html.contains(&icon("book")),
        "{html}"
    );
    assert!(!html.contains("data-antilia-tree-icon"), "{html}");

    let html = written(&tester, "json");
    assert!(html.contains(&icon("paw")), "{html}");
    tester
        .fire_with("json", "toggle", &[("key", "plants"), ("expanded", "true")])
        .await;
    tester.reload().await;
    let html = written(&tester, "json");
    let both =
        r#"<span class="antilia-tree-icon" aria-hidden="true" data-antilia-tree-icon="&lt;i class=&quot;book&quot;"#;
    assert!(html.contains(both), "{html}");
    assert!(
        html.contains(r#"data-antilia-tree-icon-open="&lt;i class=&quot;book-open&quot;"#),
        "{html}"
    );
}
