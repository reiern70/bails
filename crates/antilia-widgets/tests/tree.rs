//! The tree (#114): its nodes, a branch's children inside its item once open, the toggles, the selection and the
//! actions the browser sends by Ajax or follows as links, a JSON tree's children read from its resource, and what it
//! refuses.

use antilia_widgets::table::BodyHeight;
use antilia_widgets::tree::update_node;
use antilia_widgets::{Icon, Tree, TreeProvider, TreeState, WidgetTextsExt};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const CHOSEN: Handle = Handle::new();

#[template("templates/tree.html")]
struct TreesView;

/// The tree read as JSON, which a handler names by its handle (#1377).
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
    taxa: TreeState,
    json: TreeState,
    bare: TreeState,
    several: TreeState,
    chosen: String,
}

struct TreesPage;

impl Page for TreesPage {
    type Params = ();
    type State = Garden;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Garden> {
        Ok(Garden {
            taxa: TreeState::expanded(["plants"]),
            json: TreeState::expanded(["animals", "flowers"]),
            several: TreeState::expanded(["plants", "flowers", "animals"]),
            ..Garden::default()
        })
    }

    fn build(_garden: &Garden) -> Box<dyn Component<Garden>> {
        Box::new(TreesView {
            taxa: Tree::new(lens!(Garden => taxa), Taxa { empty: false })
                .label("taxa")
                .node_icon(own_icon)
                .select_branches()
                .open_on_select()
                .height(240)
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add(&CHOSEN);
                })
                .action("info", |garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = format!("info {}", taxon.rank);
                    cx.add(&CHOSEN);
                })
                .action("update", |_: &mut Garden, taxon: &Taxon, cx| {
                    update_node(cx, "taxa", taxon.key);
                    update_node(cx, &JSON, taxon.key);
                })
                .on_not_found(|garden: &mut Garden, action, key, cx| {
                    garden.chosen = format!("{action} {key} is gone");
                    cx.add(&CHOSEN);
                }),
            json: Tree::new(lens!(Garden => json), Taxa { empty: false })
                .json()
                .height_of(BodyHeight::Parent(100))
                .node_icon(own_icon)
                .handle(JSON),
            several: Tree::new(lens!(Garden => several), Taxa { empty: false })
                .multiple()
                .on_select(|garden: &mut Garden, _: &Taxon, cx| {
                    garden.chosen = garden.several.selection().collect::<Vec<_>>().join(" ");
                    cx.add(&CHOSEN);
                }),
            bare: Tree::new(lens!(Garden => bare), Taxa { empty: true }),
            chosen: Label::new(|garden: &Garden| garden.chosen.clone()).handle(CHOSEN),
        })
    }
}

const TEXTS: &str = "
taxa = The taxa
";

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<TreesPage>("/trees")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn page() -> Tester {
    let mut tester = tester();
    tester.start::<TreesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the tree is there").html().to_owned()
}

/// The keys of the nodes of the tree at `path`, in their order.
fn keys(tester: &Tester, path: &str) -> Vec<String> {
    written(tester, path)
        .split("data-key=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("the key ends")].to_owned())
        .collect()
}

/// The URL of the tree's link that sends `event` for the node `key`, as the browser follows it.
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

/// The version of the page's state, as the client reads it.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// The children of the JSON tree's branch whose lineage is `keys`, as its resource answers them.
async fn fetch_children(tester: &mut Tester, keys: &[&str]) -> (StatusCode, Value) {
    let query: String = keys.iter().map(|key| format!("&key={key}")).collect();
    let fetched = tester
        .fetch_url(format!("/trees?r=json.children{query}&s={}", state(tester)))
        .await;
    let status = fetched.status();
    let value = if status == StatusCode::OK {
        fetched.json()
    } else {
        Value::Null
    };
    (status, value)
}

#[tokio::test]
async fn the_tree_writes_its_nodes_a_branch_open_holding_its_children() {
    let tester = page().await;
    assert_eq!(keys(&tester, "taxa"), ["plants", "flowers", "ferns", "animals"]);
    let html = written(&tester, "taxa");
    for part in [
        r#"class="antilia-tree antilia-tree--scrolling""#,
        r#"data-antilia-height="240px""#,
        r#"data-antilia-tree-open-on-select="" data-antilia-tree-select-branches="""#,
        r#"data-bails-on-toggle="/trees?e=taxa.toggle""#,
        r#"data-bails-on-action="/trees?e=taxa.action""#,
        r#"<ul class="antilia-tree-group" role="tree" aria-label="The taxa">"#,
        r#"<li class="antilia-tree-item" role="treeitem" data-key="plants" aria-level="1" aria-expanded="true" aria-selected="false" tabindex="0"><div class="antilia-tree-row" id="bails-taxa:nodes:706c616e7473"><a class="antilia-tree-toggle""#,
        r#"aria-label="Collapse"><svg"#,
        r#"Plants &lt;&amp;&gt; <small class="rank-kingdom">kingdom</small> <button type="button" data-antilia-tree-action="info">i</button></a></div><ul class="antilia-tree-group" role="group"><li class="antilia-tree-item" role="treeitem" data-key="flowers" aria-level="2" aria-expanded="false""#,
        r#"Ferns <small class="rank-phylum">phylum</small> <button type="button" data-antilia-tree-action="info">i</button></a></div></li></ul></li><li class="antilia-tree-item" role="treeitem" data-key="animals" aria-level="1" aria-expanded="false""#,
        r#"</li></ul><p class="antilia-tree-status" data-antilia-tree-empty="Nothing to show" data-antilia-tree-loading="Loading…" hidden="">Nothing to show</p>"#,
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    assert!(!html.contains("<template"), "{html}");
    assert!(!html.contains("data-antilia-tree-children"), "{html}");
    let page = tester.html();
    assert!(
        page.contains("/_bails/widgets/modules/tree-"),
        "the module is in the head"
    );
    assert!(page.contains("/_bails/widgets/tree-"), "its style sheet is in the head");
    assert!(page.contains("/widgets/modules/scrollbar-"), "the scroll bars' module");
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
    tester
        .fire_with("taxa", "toggle", &[("key", "plants"), ("expanded", "true")])
        .await;
    tester
        .fire_with("taxa", "toggle", &[("key", "plants"), ("expanded", "true")])
        .await;
    assert_eq!(
        keys(&tester, "taxa"),
        ["plants", "flowers", "rose", "ferns", "animals"],
        "its branches stay open"
    );
}

#[tokio::test]
async fn a_selection_runs_the_handler_marks_its_node_and_opens_a_branch() {
    let mut tester = page().await;
    tester.fire_with("taxa", "select", &[("key", "animals")]).await;
    tester
        .assert_updated("taxa")
        .assert_updated("chosen")
        .assert_text("chosen", "Animals");
    let html = written(&tester, "taxa");
    assert!(
        html.contains(r#"<li class="antilia-tree-item antilia-tree-item--selected" role="treeitem" data-key="animals" aria-level="1" aria-expanded="true" aria-selected="true" tabindex="0">"#),
        "{html}"
    );
    assert_eq!(keys(&tester, "taxa"), ["plants", "flowers", "ferns", "animals", "cat"]);
}

#[tokio::test]
async fn an_action_runs_its_handler_with_the_node() {
    let mut tester = page().await;
    tester
        .fire_with("taxa", "action", &[("key", "ferns"), ("action", "info")])
        .await;
    tester.assert_updated("chosen").assert_text("chosen", "info phylum");
    tester.assert_not_updated("taxa");
}

#[tokio::test]
async fn a_node_the_tree_no_longer_shows_runs_the_handler_and_renders_the_tree_again() {
    for (event, fields, told) in [
        ("toggle", vec![("key", "nowhere")], "toggle nowhere is gone"),
        ("select", vec![("key", "cat")], "select cat is gone"),
        ("action", vec![("key", "rose"), ("action", "info")], "info rose is gone"),
    ] {
        let mut tester = page().await;
        tester.fire_with("taxa", event, &fields).await;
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
async fn a_node_is_rendered_again_alone() {
    let mut tester = page().await;
    tester
        .fire_with("taxa", "action", &[("key", "plants"), ("action", "update")])
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .assert_not_updated("taxa")
        .assert_updated("taxa:nodes:706c616e7473")
        .assert_updated("json:nodes:706c616e7473");
    let html = written(&tester, "taxa:nodes:706c616e7473");
    assert!(html.contains("Plants &lt;&amp;&gt;"), "{html}");
    assert!(html.contains("e=taxa.toggle-706c616e7473~"), "{html}");
    assert!(!html.contains("Ferns") && !html.contains("<li"), "{html}");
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
async fn what_the_tree_does_not_show_or_take_is_refused() {
    for (path, event, fields) in [
        ("taxa", "toggle", vec![("key", "ferns")]),
        ("taxa", "toggle", vec![("key", "")]),
        ("taxa", "toggle", vec![("key", "plants"), ("expanded", "maybe")]),
        ("taxa", "action", vec![("key", "ferns"), ("action", "delete")]),
        ("taxa", "action", vec![("key", "nowhere"), ("action", "delete")]),
        ("taxa", "toggle", vec![("key", "nowhere"), ("expanded", "maybe")]),
        ("taxa", "action", vec![("key", "ferns")]),
        ("json", "select", vec![("key", "animals")]),
    ] {
        let mut tester = page().await;
        tester.fire_with(path, event, &fields).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
    let mut tester = page().await;
    tester.fire("taxa", "toggle").await;
    tester.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_json_tree_writes_its_templates_and_where_its_children_are() {
    let tester = page().await;
    assert_eq!(keys(&tester, "json"), ["plants", "animals", "cat"]);
    let html = written(&tester, "json");
    for part in [
        r#"data-antilia-tree-expand="Expand" data-antilia-tree-collapse="Collapse""#,
        r#"data-antilia-tree-children="/trees?r=json.children""#,
        r#"data-antilia-height="100%""#,
        r#"Cat (2)</a>"#,
        r#"<template class="antilia-tree-template" data-antilia-tree-part="node">{{name}} ({{@level}})</template>"#,
        r#"<template class="antilia-tree-template" data-antilia-tree-part="folder-open"><svg"#,
    ] {
        assert!(html.contains(part), "{part} in {html}");
    }
    assert!(!html.contains("data-antilia-tree-select-branches"), "{html}");
}

#[tokio::test]
async fn a_json_trees_toggle_keeps_what_opened_and_renders_nothing() {
    let mut tester = page().await;
    tester
        .fire_with("json", "toggle", &[("key", "plants"), ("expanded", "true")])
        .await;
    tester.assert_status(StatusCode::OK).assert_not_updated("json");
    tester
        .fire_with("json", "toggle", &[("key", "animals"), ("expanded", "false")])
        .await;
    tester.assert_not_updated("json");
    tester.reload().await;
    assert_eq!(keys(&tester, "json"), ["plants", "flowers", "rose", "ferns", "animals"]);
}

#[tokio::test]
async fn a_json_trees_resource_gives_a_branchs_children_with_those_open() {
    let mut tester = page().await;
    let (status, answer) = fetch_children(&mut tester, &["plants"]).await;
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
    let (status, answer) = fetch_children(&mut tester, &["plants", "flowers"]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["nodes"][0]["key"], "rose");
}

#[tokio::test]
async fn a_json_trees_resource_refuses_what_is_not_a_branch_of_the_tree() {
    let mut tester = page().await;
    for lineage in [
        &[][..],
        &["flowers"][..],
        &["plants", "rose"][..],
        &["plants", "flowers", "rose"][..],
        &["animals", "flowers"][..],
        &["nowhere"][..],
    ] {
        let (status, _) = fetch_children(&mut tester, lineage).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{lineage:?}");
    }
    let url = format!("/trees?r=taxa.children&key=plants&s={}", state(&tester));
    let fetched = tester.fetch_url(url).await;
    assert_eq!(fetched.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_tree_of_no_nodes_says_so() {
    let tester = page().await;
    let html = written(&tester, "bare");
    assert!(
        html.contains(r#"<ul class="antilia-tree-group" role="tree"></ul><p class="antilia-tree-status" data-antilia-tree-empty="Nothing to show" data-antilia-tree-loading="Loading…">Nothing to show</p>"#),
        "{html}"
    );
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

/// Selects the node `key` of the tree of several in the mode `mode`, and has the keys then selected.
async fn selected(tester: &mut Tester, key: &str, mode: Option<&str>) -> String {
    let mut fields = vec![("key", key)];
    fields.extend(mode.map(|mode| ("mode", mode)));
    tester.fire_with("several", "select", &fields).await;
    tester.assert_status(StatusCode::OK);
    let marked: String = written(tester, "several")
        .split("<li")
        .filter(|item| item.contains("aria-selected=\"true\""))
        .filter_map(|item| item.split("data-key=\"").nth(1)?.split('"').next())
        .collect::<Vec<_>>()
        .join(" ");
    let mut kept: Vec<&str> = marked.split(' ').collect();
    kept.sort_unstable();
    tester.assert_text("chosen", &kept.join(" "));
    marked
}

#[tokio::test]
async fn several_nodes_are_selected_one_more_or_a_range() {
    let mut tester = page().await;
    assert!(written(&tester, "several").contains("role=\"tree\" aria-multiselectable=\"true\""));
    assert!(!written(&tester, "taxa").contains("aria-multiselectable"));
    assert_eq!(selected(&mut tester, "cat", None).await, "cat");
    assert_eq!(selected(&mut tester, "rose", Some("toggle")).await, "rose cat");
    assert_eq!(selected(&mut tester, "cat", Some("toggle")).await, "rose");
    // From the last clicked, the cat, up, the branches between left out.
    assert_eq!(selected(&mut tester, "ferns", Some("range")).await, "ferns cat");
    assert_eq!(selected(&mut tester, "rose", Some("range")).await, "rose ferns cat");
    assert_eq!(selected(&mut tester, "ferns", None).await, "ferns");
    assert_eq!(selected(&mut tester, "cat", Some("range")).await, "ferns cat");
}

#[tokio::test]
async fn a_link_without_javascript_selects_one_more_or_leaves_it_out() {
    let mut tester = page().await;
    for (key, kept) in [("rose", "rose"), ("cat", "cat rose"), ("rose", "cat")] {
        let url = link(&tester, "several", "select", key);
        tester.get(&url).await;
        tester.assert_text("chosen", kept);
    }
}

#[tokio::test]
async fn a_tree_of_one_refuses_to_select_several_and_one_of_several_an_unknown_mode() {
    for (tree, key, mode) in [
        ("taxa", "ferns", "toggle"),
        ("taxa", "ferns", "range"),
        ("several", "ferns", "all"),
        ("several", "plants", "toggle"),
    ] {
        let mut tester = page().await;
        tester.fire_with(tree, "select", &[("key", key), ("mode", mode)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}
