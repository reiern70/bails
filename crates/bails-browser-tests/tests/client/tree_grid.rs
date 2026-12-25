//! The tree grid (#416) in a browser: the keys of a WAI-ARIA tree grid, a branch's toggle and a row's selection by
//! Ajax, the focus kept on its row and the grid's height as the grid is written again, and the widths of its columns,
//! kept by the server.

use antilia_widgets::table::{Column, Resizing};
use antilia_widgets::tree_grid::update_node;
use antilia_widgets::{Icon, TreeGrid, TreeGridState, TreeProvider, WidgetTextsExt, WidgetsExt, fields};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();

#[template("tree_grid_page.html")]
struct TreeGridView;

#[derive(Clone, Serialize)]
struct Taxon {
    key: &'static str,
    parent: Option<&'static str>,
    name: &'static str,
    rank: &'static str,
}

const TAXA: [Taxon; 6] = [
    Taxon {
        key: "plants",
        parent: None,
        name: "Plants",
        rank: "kingdom",
    },
    Taxon {
        key: "flowers",
        parent: Some("plants"),
        name: "Flowering plants",
        rank: "clade",
    },
    Taxon {
        key: "rose",
        parent: Some("flowers"),
        name: "Rose",
        rank: "genus",
    },
    Taxon {
        key: "ferns",
        parent: Some("plants"),
        name: "Ferns",
        rank: "class",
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

struct Taxa;

impl TreeProvider<Garden> for Taxa {
    type Node = Taxon;

    fn roots(&self, _state: &Garden) -> Result<Vec<Taxon>> {
        Ok(children(None))
    }

    fn children(&self, state: &Garden, node: &Taxon) -> Result<Vec<Taxon>> {
        let mut taxa = children(Some(node.key));
        taxa.retain(|taxon| !state.gone.iter().any(|key| key == taxon.key));
        for taxon in taxa.iter_mut().filter(|taxon| taxon.key == "rose") {
            taxon.name = [taxon.name, "Dog rose", "Damask rose"][state.renamed];
        }
        Ok(taxa)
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

/// The icon of a taxon's own: a book, closed and open, of the flowers, and a rose's.
fn own_icon(_garden: &Garden, taxon: &Taxon, leaf: bool, expanded: bool) -> Option<Icon> {
    match (taxon.key, leaf, expanded) {
        ("flowers", false, false) => Some(Icon::font("book")),
        ("flowers", false, true) => Some(Icon::font("book-open")),
        ("rose", true, false) => Some(Icon::svg(
            r#"<svg viewBox="0 0 24 24" width="1em" height="1em"><a href="/away"><path d="M0 0h9"/></a><path class="petal" fill="currentColor" d="M3 3h9v9z"/></svg>"#,
        )),
        _ => None,
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Garden {
    taxa: TreeGridState,
    json: TreeGridState,
    chosen: String,
    renamed: usize,
    gone: Vec<String>,
}

struct GardenPage;

impl Page for GardenPage {
    type Params = ();
    type State = Garden;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Garden> {
        Ok(Garden {
            taxa: TreeGridState::expanded(["plants"]),
            json: TreeGridState::expanded(["plants"]),
            ..Garden::default()
        })
    }

    fn build(_garden: &Garden) -> Box<dyn Component<Garden>> {
        Box::new(TreeGridView {
            taxa: TreeGrid::new(lens!(Garden => taxa), Taxa)
                .columns(tree_grid_view::Taxa {
                    name: Column::new(fields!(Taxon: name)).header("name").sortable("name"),
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                })
                .sorted(|a, b, _| a.name.cmp(b.name))
                .label("taxa")
                .select_branches()
                .height(HEIGHT)
                .action("info", |garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = format!("info {}", taxon.rank);
                    cx.add(&CHOSEN);
                })
                .resizable(Some(Resizing::Fit))
                .on_not_found(|garden: &mut Garden, event, key, cx| {
                    garden.chosen = format!("{event} {key} is gone");
                    cx.add(&CHOSEN);
                })
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add(&CHOSEN);
                }),
            json: TreeGrid::new(lens!(Garden => json), Taxa)
                .columns(tree_grid_view::Json {
                    name: Column::new(fields!(Taxon: name)).header("name").sortable("name"),
                    rank: Column::new(fields!(Taxon: rank)).header("rank"),
                })
                .sorted(|a, b, _| a.name.cmp(b.name))
                .json()
                .node_icon(own_icon)
                .select_branches()
                .open_on_select()
                .action("info", |garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = format!("info {}", taxon.rank);
                    cx.add(&CHOSEN);
                })
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add(&CHOSEN);
                }),
            chosen: Label::new(|garden: &Garden| garden.chosen.clone())
                .on("rename", |garden: &mut Garden, cx| {
                    garden.renamed += 1;
                    update_node(cx, "taxa", "rose");
                    update_node(cx, "json", "rose");
                })
                .on("lose", |garden: &mut Garden, cx| {
                    garden.gone.push("rose".to_owned());
                    update_node(cx, "json", "rose");
                })
                .handle(CHOSEN),
        })
    }
}

const HEIGHT: u32 = 120;

const TEXTS: &str = "
name = Name
rank = Rank
taxa = Taxa
";

async fn serve() -> Server {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<GardenPage>("/garden")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

const ROWS: &str = "[...document.querySelectorAll('#bails-taxa tr[data-key]')].map((row) => row.dataset.key).join()";

const FOCUSED: &str = "document.activeElement?.dataset?.key";

async fn ready(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         document.querySelector('#bails-taxa a.antilia-tree-content')?.tabIndex === -1",
    )
    .await;
}

async fn focused(tab: &Tab, key: &str) {
    tab.wait_for(&format!("{FOCUSED} === '{key}'")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_keys_move_the_focus_open_and_close_branches_and_select_keeping_the_focus_on_its_row() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    assert_eq!(tab.eval::<String>(ROWS).await, "plants,flowers,ferns,animals");
    assert_eq!(
        tab.eval::<String>(
            "[...document.querySelectorAll('#bails-taxa tr[data-key]')].map((row) => row.tabIndex).join()"
        )
        .await,
        "0,-1,-1,-1",
        "the rows are a single stop of the Tab key"
    );

    tab.run("document.querySelector('#bails-taxa tr[data-key=plants]').focus()")
        .await;
    tab.press("ArrowDown").await;
    focused(&tab, "flowers").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{ROWS} === 'plants,flowers,rose,ferns,animals'"))
        .await;
    focused(&tab, "flowers").await;
    let ajax = server.wait_for_answers(1).await;
    assert_eq!(ajax[0].event().as_deref(), Some("taxa.toggle"));
    assert_eq!(ajax[0].field("key"), Some("flowers"));

    tab.press("ArrowRight").await;
    focused(&tab, "rose").await;
    tab.press("ArrowLeft").await;
    focused(&tab, "flowers").await;
    tab.press("ArrowLeft").await;
    tab.wait_for(&format!("{ROWS} === 'plants,flowers,ferns,animals'"))
        .await;
    focused(&tab, "flowers").await;
    tab.press("ArrowLeft").await;
    focused(&tab, "plants").await;

    tab.press("End").await;
    focused(&tab, "animals").await;
    tab.press("ArrowUp").await;
    focused(&tab, "ferns").await;
    tab.press("Home").await;
    focused(&tab, "plants").await;

    tab.press("Enter").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'Plants'")
        .await;
    focused(&tab, "plants").await;
    assert_eq!(
        tab.eval::<String>("document.querySelector('#bails-taxa tr[data-key=plants]').getAttribute('aria-selected')")
            .await,
        "true"
    );
    tab.press("End").await;
    tab.press(" ").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'Animals'")
        .await;
    assert_eq!(server.wait_for_answers(4).await.len(), 4, "{:?}", server.ajax());
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_click_toggles_a_branch_by_its_arrow_and_selects_a_row() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;

    tab.run("window.kept = true").await;
    tab.click("#bails-taxa tr[data-key=animals] a.antilia-tree-toggle")
        .await;
    tab.wait_for(&format!("{ROWS} === 'plants,flowers,ferns,animals,cat'"))
        .await;
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-chosen').textContent")
            .await,
        "",
        "the arrow selects nothing"
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('#bails-taxa tr[data-key=animals]').getAttribute('aria-expanded')")
            .await,
        "true"
    );
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-taxa').style.height")
            .await,
        format!("{HEIGHT}px"),
        "the grid keeps its height once written again"
    );

    tab.click("#bails-taxa tr[data-key=cat] a.antilia-tree-content").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'Cat'")
        .await;
    tab.wait_for("document.querySelector('#bails-taxa tr[data-key=cat]').getAttribute('aria-selected') === 'true'")
        .await;
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax[1].event().as_deref(), Some("taxa.select"));
    assert_eq!(ajax[1].field("key"), Some("cat"));
    assert!(
        tab.eval::<bool>("window.kept === true").await,
        "the links were not followed"
    );

    tab.click("#bails-taxa tr[data-key=ferns] td:last-child").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'Ferns'")
        .await;
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_column_resized_keeps_its_width_on_the_server() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;

    let width = "document.querySelector(\"#bails-taxa th[data-dt-column-id='name']\").getBoundingClientRect().width";
    let before: f64 = tab.eval(width).await;
    tab.drag(
        "#bails-taxa th[data-dt-column-id='name'] > .antilia-col-resizer",
        60.0,
        0.0,
    )
    .await;
    tab.wait_for(&format!("Math.abs({width} - {before} - 60) < 3")).await;
    let ajax = server.wait_for_answers(1).await;
    assert_eq!(ajax[0].event().as_deref(), Some("taxa.action"));
    let value = ajax[0].field("value").unwrap_or_default().to_owned();
    assert!(value.starts_with("name:"), "{value}");
    let resized: f64 = tab.eval(width).await;

    tab.click("#bails-taxa tr[data-key=animals] a.antilia-tree-toggle")
        .await;
    tab.wait_for(&format!("{ROWS} === 'plants,flowers,ferns,animals,cat'"))
        .await;
    assert!(
        tab.eval::<bool>("document.querySelector('#bails-taxa col[data-dt-width]') !== null")
            .await,
        "the server writes the widths it keeps"
    );
    tab.wait_for(&format!("Math.abs({width} - {resized}) < 3")).await;

    tab.reload().await;
    ready(&tab).await;
    tab.wait_for(&format!("Math.abs({width} - {resized}) < 3")).await;
    assert!(browser.take_violations().is_empty());
}

/// The keys of the rows of the JSON grid the user sees.
const JSON_ROWS: &str = "[...document.querySelectorAll('#bails-json tr[data-key]')].filter((row) => row.offsetParent) \
                         .map((row) => row.dataset.key).join()";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_json_grid_loads_a_branchs_children_once_builds_their_rows_as_text_and_the_server_keeps_what_opened() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    assert_eq!(tab.eval::<String>(JSON_ROWS).await, "plants,flowers,ferns,animals");

    tab.run("window.kept = true; document.querySelector('#bails-json tr[data-key=flowers]').focus()")
        .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'plants,flowers,rose,ferns,animals'"))
        .await;
    assert_eq!(
        tab.eval::<String>(
            "(() => { const row = document.querySelector('#bails-json tr[data-key=rose]'); \
             const mark = row.querySelector('i'); \
             return [row.cells[0].querySelector('.antilia-tree-content').textContent, row.cells[1].textContent, \
             row.cells[1].className, row.getAttribute('aria-level'), mark.title, mark.hasAttribute('lang'), \
             row.querySelector('.antilia-tree-icon svg') !== null].join(); })()"
        )
        .await,
        "Rose i i,genus,rank,3,genus,false,true",
        "every column is filled, as text"
    );
    let ajax = server.wait_for_answers(1).await;
    assert_eq!(ajax[0].event().as_deref(), Some("json.toggle"));
    assert_eq!(ajax[0].field("key"), Some("flowers"));
    assert_eq!(ajax[0].field("expanded"), Some("true"));

    tab.press("ArrowRight").await;
    focused(&tab, "rose").await;
    tab.press("Enter").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'Rose'")
        .await;
    // Closing an ancestor hides the rows below it, and the focus goes to it.
    tab.click("#bails-json tr[data-key=plants] .antilia-tree-toggle").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'plants,animals'")).await;
    focused(&tab, "plants").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'plants,flowers,rose,ferns,animals'"))
        .await;

    // Selecting a branch opens it.
    tab.click("#bails-json tr[data-key=animals] td:last-child").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'plants,flowers,rose,ferns,animals,cat'"))
        .await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'Animals'")
        .await;
    assert_eq!(
        tab.eval::<String>(
            "[...document.querySelectorAll('#bails-json tr[aria-selected=true]')].map((row) => row.dataset.key).join()"
        )
        .await,
        "animals"
    );
    assert_eq!(
        server
            .exchanges()
            .iter()
            .filter(|exchange| exchange.uri.to_string().contains("r=json.children"))
            .count(),
        2,
        "a branch's children are read once: the flowers', the animals'"
    );
    assert!(tab.eval::<bool>("window.kept === true").await, "no link was followed");

    tab.reload().await;
    ready(&tab).await;
    assert_eq!(
        tab.eval::<String>(JSON_ROWS).await,
        "plants,flowers,rose,ferns,animals,cat",
        "the server renders what opened"
    );
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_header_sorts_the_rows_by_ajax_and_keeps_the_focus() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;

    tab.run("window.kept = true; document.querySelector('#bails-taxa a.antilia-tree-grid-sort').focus()")
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{ROWS} === 'animals,plants,ferns,flowers'"))
        .await;
    tab.wait_for("document.activeElement?.matches('#bails-taxa th[aria-sort=ascending] a')")
        .await;
    tab.click("#bails-taxa a.antilia-tree-grid-sort").await;
    tab.wait_for(&format!("{ROWS} === 'plants,flowers,ferns,animals'"))
        .await;
    let ajax = server.wait_for_answers(2).await;
    assert_eq!(ajax[0].event().as_deref(), Some("taxa.sort"));
    assert_eq!(ajax[0].field("key"), Some("name"));

    tab.click("#bails-json a.antilia-tree-grid-sort").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'animals,plants,ferns,flowers'"))
        .await;
    tab.click("#bails-json tr[data-key=animals] .antilia-tree-toggle").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'animals,cat,plants,ferns,flowers'"))
        .await;
    assert!(tab.eval::<bool>("window.kept === true").await, "no link was followed");
    assert!(browser.take_violations().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_node_rendered_again_alone_keeps_its_focus_and_one_that_is_gone_leaves() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    let name =
        |id: &str| format!("document.querySelector('#bails-{id} tr[data-key=rose] .antilia-tree-content').textContent");
    let fire = |event: &str| format!("Bails.fire(document.getElementById('bails-chosen'), '{event}')");
    let stops =
        "[...document.querySelectorAll('#bails-json tr[tabindex=\"0\"]')].map((item) => item.dataset.key).join()";
    let (taxa, json) = (ROWS, JSON_ROWS);

    for id in ["taxa", "json"] {
        tab.run(&format!(
            "document.querySelector('#bails-{id} tr[data-key=flowers]').focus()"
        ))
        .await;
        tab.press("ArrowRight").await;
        tab.wait_for(&format!(
            "document.querySelector('#bails-{id} tr[data-key=rose]') !== null"
        ))
        .await;
    }
    tab.press("ArrowRight").await;
    focused(&tab, "rose").await;
    tab.run("window.kept = document.querySelector('#bails-json tr[data-key=flowers]')")
        .await;
    tab.run(&fire("rename")).await;
    for id in ["taxa", "json"] {
        tab.wait_for(&format!("{}.startsWith('Dog rose')", name(id))).await;
    }
    focused(&tab, "rose").await;
    assert_eq!(tab.eval::<String>(stops).await, "rose", "one stop of the Tab key");
    tab.wait_for(
        "document.querySelector('#bails-json tr[data-key=rose] .antilia-tree-row').style\
         .getPropertyValue('--antilia-tree-level') === '3'",
    )
    .await;
    assert!(
        tab.eval::<bool>("window.kept === document.querySelector('#bails-json tr[data-key=flowers]')")
            .await,
        "the other nodes are left alone"
    );

    // A node in a branch closed: the branch reads its children again as it opens.
    tab.press("ArrowLeft").await;
    focused(&tab, "flowers").await;
    tab.press("ArrowLeft").await;
    tab.wait_for(&format!("{json} === 'plants,flowers,ferns,animals'"))
        .await;
    tab.run(&fire("rename")).await;
    tab.wait_for(&format!("{}.startsWith('Damask rose')", name("taxa")))
        .await;
    tab.wait_for("document.querySelector('#bails-json tr[data-key=rose]') === null")
        .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{json} === 'plants,flowers,rose,ferns,animals'"))
        .await;
    assert!(tab.eval::<String>(&name("json")).await.starts_with("Damask rose"));

    // A node that is gone leaves a tree that updates it, and another tells so once the user selects it.
    tab.press("ArrowRight").await;
    focused(&tab, "rose").await;
    tab.run(&fire("lose")).await;
    tab.wait_for(&format!("{json} === 'plants,flowers,ferns,animals'"))
        .await;
    focused(&tab, "ferns").await;
    assert_eq!(tab.eval::<String>(taxa).await, "plants,flowers,rose,ferns,animals");
    tab.click("#bails-taxa tr[data-key=rose] a.antilia-tree-content").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'select rose is gone'")
        .await;
    tab.wait_for(&format!("{taxa} === 'plants,flowers,ferns,animals'"))
        .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_node_built_from_json_has_an_icon_of_its_own_that_changes_as_it_opens() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    tab.run("document.querySelector('#bails-json tr[data-key=plants]').focus()")
        .await;
    tab.run("window.before = document.querySelector('meta[name=bails-state]').content")
        .await;
    tab.press("ArrowLeft").await;
    tab.wait_for("document.querySelector('meta[name=bails-state]').content !== window.before")
        .await;
    tab.reload().await;
    ready(&tab).await;
    assert_eq!(tab.eval::<String>(JSON_ROWS).await, "plants,animals");

    let drawn = |classes: &str| {
        format!(
            "[...(document.querySelector('#bails-json tr[data-key=flowers] .antilia-tree-icon')?.children ?? [])]\
             .map((each) => each.localName + '.' + each.className).join() === 'i.{classes}'"
        )
    };
    tab.run("document.querySelector('#bails-json tr[data-key=plants]').focus()")
        .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&drawn("book")).await;
    tab.press("ArrowDown").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&drawn("book-open")).await;
    tab.wait_for("document.querySelector('#bails-json tr[data-key=rose]') !== null")
        .await;
    assert_eq!(
        tab.eval::<String>(
            "(() => { const svg = document.querySelector('#bails-json tr[data-key=rose] .antilia-tree-icon > svg'); \
             return [svg instanceof SVGSVGElement, svg.getAttribute('viewBox'), svg.children.length, \
             svg.firstElementChild instanceof SVGPathElement, svg.firstElementChild.getAttribute('class'), \
             svg.getBoundingClientRect().width > 0].join(); })()"
        )
        .await,
        "true,0 0 24 24,1,true,petal,true",
        "the shapes are built, and nothing else"
    );
    tab.press("ArrowLeft").await;
    tab.wait_for(&drawn("book")).await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_click_on_an_action_sends_it_for_its_row_and_selects_nothing() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;

    tab.click("#bails-taxa tr[data-key=ferns] button").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'info class'")
        .await;
    // A row the browser built, and a click within the action's element.
    tab.click("#bails-json tr[data-key=animals] .antilia-tree-toggle").await;
    tab.wait_for(&format!("{JSON_ROWS} === 'plants,flowers,ferns,animals,cat'"))
        .await;
    tab.click("#bails-json tr[data-key=cat] button b").await;
    tab.wait_for("document.getElementById('bails-chosen').textContent === 'info species'")
        .await;
    let ajax = server.wait_for_answers(3).await;
    assert_eq!(ajax[0].event().as_deref(), Some("taxa.action"));
    assert_eq!(ajax[0].field("key"), Some("ferns"));
    assert_eq!(ajax[0].field("action"), Some("info"));
    assert_eq!(ajax[2].event().as_deref(), Some("json.action"));
    assert_eq!(ajax.len(), 3, "{:?}", server.ajax());
    assert_eq!(
        tab.eval::<u32>("document.querySelectorAll('tr[aria-selected=true]').length")
            .await,
        0
    );
    assert!(browser.take_violations().is_empty());
}
