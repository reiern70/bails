//! The tree (#114) in a browser: the keys of a WAI-ARIA tree, a branch's toggle and a node's selection by Ajax on a
//! tree rendered on the server, and on a JSON tree a branch's children read from its resource the first time it
//! opens, built from its template as text, what opened kept by the server, and a node's action.

use antilia_widgets::{Tree, TreeProvider, TreeState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

#[template("tree_page.html")]
struct TreeView;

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
        name: "Rose <b>",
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
    taxa: TreeState,
    json: TreeState,
    chosen: String,
}

struct GardenPage;

impl Page for GardenPage {
    type Params = ();
    type State = Garden;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Garden> {
        Ok(Garden {
            taxa: TreeState::expanded(["plants"]),
            json: TreeState::expanded(["plants"]),
            ..Garden::default()
        })
    }

    fn build(_garden: &Garden) -> Box<dyn Component<Garden>> {
        Box::new(TreeView {
            taxa: Tree::new(lens!(Garden => taxa), Taxa)
                .label("taxa")
                .select_branches()
                .height(HEIGHT)
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add("chosen");
                }),
            json: Tree::new(lens!(Garden => json), Taxa)
                .json()
                .label("taxa")
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add("chosen");
                })
                .action("info", |garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = format!("info {}", taxon.rank);
                    cx.add("chosen");
                }),
            chosen: Label::new(|garden: &Garden| garden.chosen.clone()).with_markup_id(),
        })
    }
}

const HEIGHT: u32 = 160;

const TEXTS: &str = "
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

/// The keys of the nodes of the tree `id` the user sees, every ancestor open.
fn shown(id: &str) -> String {
    format!(
        "[...document.querySelectorAll('#bails-{id} li[data-key]')]\
         .filter((item) => !item.closest('ul[hidden]') && item.getClientRects().length > 0)\
         .map((item) => item.dataset.key).join()"
    )
}

const FOCUSED: &str = "document.activeElement?.dataset?.key";

const CHOSEN: &str = "document.getElementById('bails-chosen').textContent";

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
async fn the_keys_move_the_focus_open_and_close_branches_and_select_on_a_tree_rendered_on_the_server() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    assert_eq!(tab.eval::<String>(&shown("taxa")).await, "plants,flowers,ferns,animals");
    assert_eq!(
        tab.eval::<String>("document.getElementById('bails-taxa').style.height")
            .await,
        format!("{HEIGHT}px")
    );

    tab.run("document.querySelector('#bails-taxa li[data-key=plants]').focus()")
        .await;
    tab.press("ArrowDown").await;
    focused(&tab, "flowers").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{} === 'plants,flowers,rose,ferns,animals'", shown("taxa")))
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
    tab.wait_for(&format!("{} === 'plants,flowers,ferns,animals'", shown("taxa")))
        .await;
    tab.press("End").await;
    focused(&tab, "animals").await;
    tab.press("Home").await;
    focused(&tab, "plants").await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{CHOSEN} === 'Plants'")).await;
    focused(&tab, "plants").await;

    tab.click("#bails-taxa li[data-key=animals] > .antilia-tree-row > a.antilia-tree-toggle")
        .await;
    tab.wait_for(&format!("{} === 'plants,flowers,ferns,animals,cat'", shown("taxa")))
        .await;
    tab.click("#bails-taxa li[data-key=cat] a.antilia-tree-content").await;
    tab.wait_for(&format!("{CHOSEN} === 'Cat'")).await;
    tab.wait_for("document.querySelector('#bails-taxa li[data-key=cat]').getAttribute('aria-selected') === 'true'")
        .await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_json_tree_loads_a_branchs_children_once_builds_them_as_text_and_the_server_keeps_what_opened() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    assert_eq!(tab.eval::<String>(&shown("json")).await, "plants,flowers,ferns,animals");

    tab.run("window.kept = true; document.querySelector('#bails-json li[data-key=plants]').focus()")
        .await;
    tab.press("ArrowDown").await;
    focused(&tab, "flowers").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{} === 'plants,flowers,rose,ferns,animals'", shown("json")))
        .await;
    let rose = "document.querySelector('#bails-json li[data-key=rose]')";
    assert_eq!(
        tab.eval::<String>(&format!("{rose}.querySelector('.antilia-tree-content').textContent"))
            .await,
        "Rose <b> genus i"
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "[{rose}.querySelector('b') === null, {rose}.querySelector('small').className, \
             {rose}.querySelector('small').hasAttribute('lang'), {rose}.getAttribute('aria-level'), \
             {rose}.querySelector('.antilia-tree-icon svg') !== null].join()"
        ))
        .await,
        "true,rank-genus,false,3,true",
        "the fields are filled as text, never as markup or an attribute it may not fill"
    );
    let ajax = server.wait_for_answers(1).await;
    assert_eq!(ajax[0].event().as_deref(), Some("json.toggle"));
    assert_eq!(ajax[0].field("key"), Some("flowers"));
    assert_eq!(ajax[0].field("expanded"), Some("true"));

    tab.press("ArrowRight").await;
    focused(&tab, "rose").await;
    tab.press("Enter").await;
    tab.wait_for(&format!("{CHOSEN} === 'Rose <b>'")).await;
    assert_eq!(
        tab.eval::<String>(&format!("{rose}.getAttribute('aria-selected')"))
            .await,
        "true"
    );
    tab.press("ArrowLeft").await;
    focused(&tab, "flowers").await;
    tab.press("ArrowLeft").await;
    tab.wait_for(&format!("{} === 'plants,flowers,ferns,animals'", shown("json")))
        .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&format!("{} === 'plants,flowers,rose,ferns,animals'", shown("json")))
        .await;

    tab.click("#bails-json li[data-key=ferns] button[data-antilia-tree-action]")
        .await;
    tab.wait_for(&format!("{CHOSEN} === 'info class'")).await;
    tab.click("#bails-json li[data-key=animals] > .antilia-tree-row > .antilia-tree-toggle")
        .await;
    tab.wait_for(&format!(
        "{} === 'plants,flowers,rose,ferns,animals,cat'",
        shown("json")
    ))
    .await;
    let answers = server.wait_for_answers(6).await;
    assert!(
        answers.iter().all(|answer| {
            answer.event().as_deref() != Some("json.toggle")
                || !answer
                    .answer
                    .as_ref()
                    .is_some_and(|json| json.to_string().contains("bails-json"))
        }),
        "the toggles of a JSON tree render nothing"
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

    tab.run("window.before = true; location.reload()").await;
    tab.wait_for("window.before === undefined").await;
    ready(&tab).await;
    assert_eq!(
        tab.eval::<String>(&shown("json")).await,
        "plants,flowers,rose,ferns,animals,cat",
        "the server renders what opened"
    );
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}
