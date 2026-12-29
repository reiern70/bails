//! The tree (#114) in a browser: the keys of a WAI-ARIA tree, a branch's toggle and a node's selection by Ajax on a
//! tree rendered on the server, and on a JSON tree a branch's children read from its resource the first time it
//! opens, built from its template as text, what opened kept by the server, and a node's action.

use antilia_widgets::tree::update_node;
use antilia_widgets::{Icon, Tree, TreeProvider, TreeState, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::headers::{Csp, SecurityHeaders};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, eventually};
use serde::{Deserialize, Serialize};

const CHOSEN_HANDLE: Handle = Handle::new();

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
    taxa: TreeState,
    json: TreeState,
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
                .on_not_found(|garden: &mut Garden, action, key, cx| {
                    garden.chosen = format!("{action} {key} is gone");
                    cx.add(&CHOSEN_HANDLE);
                })
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add(&CHOSEN_HANDLE);
                }),
            json: Tree::new(lens!(Garden => json), Taxa)
                .json()
                .node_icon(own_icon)
                .label("taxa")
                .on_select(|garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = taxon.name.to_owned();
                    cx.add(&CHOSEN_HANDLE);
                })
                .action("info", |garden: &mut Garden, taxon: &Taxon, cx| {
                    garden.chosen = format!("info {}", taxon.rank);
                    cx.add(&CHOSEN_HANDLE);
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
                .handle(CHOSEN_HANDLE),
        })
    }
}

#[template("tree_several_page.html")]
struct SeveralView;

/// The two trees, whose nodes are selected several at once (#1886).
struct SeveralPage;

impl Page for SeveralPage {
    type Params = ();
    type State = Garden;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Garden> {
        Ok(Garden {
            taxa: TreeState::expanded(["plants", "animals"]),
            json: TreeState::expanded(["plants", "animals"]),
            ..Garden::default()
        })
    }

    fn build(_garden: &Garden) -> Box<dyn Component<Garden>> {
        Box::new(SeveralView {
            taxa: Tree::new(lens!(Garden => taxa), Taxa)
                .select_branches()
                .multiple()
                .on_select(|garden: &mut Garden, _: &Taxon, cx| {
                    garden.chosen = garden.taxa.selection().collect::<Vec<_>>().join(" ");
                    cx.add(&CHOSEN_HANDLE);
                }),
            json: Tree::new(lens!(Garden => json), Taxa)
                .json()
                .select_branches()
                .multiple()
                .on_select(|garden: &mut Garden, _: &Taxon, cx| {
                    garden.chosen = garden.json.selection().collect::<Vec<_>>().join(" ");
                    cx.add(&CHOSEN_HANDLE);
                }),
            chosen: Label::new(|garden: &Garden| garden.chosen.clone()).handle(CHOSEN_HANDLE),
        })
    }
}

const HEIGHT: u32 = 160;

const TEXTS: &str = "
taxa = Taxa
";

async fn serve() -> Server {
    serve_under(SecurityHeaders::default()).await
}

async fn serve_under(headers: SecurityHeaders) -> Server {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<GardenPage>("/garden")
        .mount::<SeveralPage>("/several")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .security_headers(headers)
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
    tab.run("window.before = document.querySelector('meta[name=bails-state]').content")
        .await;
    tab.click("#bails-json li[data-key=animals] > .antilia-tree-row > .antilia-tree-toggle")
        .await;
    tab.wait_for(&format!(
        "{} === 'plants,flowers,rose,ferns,animals,cat'",
        shown("json")
    ))
    .await;
    tab.wait_for("document.querySelector('meta[name=bails-state]').content !== window.before")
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

    tab.reload().await;
    ready(&tab).await;
    assert_eq!(
        tab.eval::<String>(&shown("json")).await,
        "plants,flowers,rose,ferns,animals,cat",
        "the server renders what opened"
    );
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_node_rendered_again_alone_keeps_its_focus_and_one_that_is_gone_leaves() {
    let server = serve().await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    let name =
        |id: &str| format!("document.querySelector('#bails-{id} li[data-key=rose] .antilia-tree-content').textContent");
    let fire = |event: &str| format!("Bails.fire(document.getElementById('bails-chosen'), '{event}')");
    let stops =
        "[...document.querySelectorAll('#bails-json li[tabindex=\"0\"]')].map((item) => item.dataset.key).join()";
    let (taxa, json) = (shown("taxa"), shown("json"));

    for id in ["taxa", "json"] {
        tab.run(&format!(
            "document.querySelector('#bails-{id} li[data-key=flowers]').focus()"
        ))
        .await;
        tab.press("ArrowRight").await;
        tab.wait_for(&format!(
            "document.querySelector('#bails-{id} li[data-key=rose]') !== null"
        ))
        .await;
    }
    tab.press("ArrowRight").await;
    focused(&tab, "rose").await;
    tab.run("window.kept = document.querySelector('#bails-json li[data-key=flowers]')")
        .await;
    tab.run(&fire("rename")).await;
    for id in ["taxa", "json"] {
        tab.wait_for(&format!("{}.startsWith('Dog rose')", name(id))).await;
    }
    focused(&tab, "rose").await;
    assert_eq!(tab.eval::<String>(stops).await, "rose", "one stop of the Tab key");
    tab.wait_for(
        "document.querySelector('#bails-json li[data-key=rose] .antilia-tree-row').style\
         .getPropertyValue('--antilia-tree-level') === '3'",
    )
    .await;
    assert!(
        tab.eval::<bool>("window.kept === document.querySelector('#bails-json li[data-key=flowers]')")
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
    tab.wait_for("document.querySelector('#bails-json li[data-key=rose]') === null")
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
    assert_eq!(tab.eval::<String>(&taxa).await, "plants,flowers,rose,ferns,animals");
    tab.click("#bails-taxa li[data-key=rose] a.antilia-tree-content").await;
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
    let (_server, browser, _tab) = own_icons_drawn(serve().await).await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_node_s_own_icon_is_drawn_on_a_page_that_requires_trusted_types() {
    let headers = SecurityHeaders::default().csp(Csp::strict().trusted_types());
    let (_server, browser, tab) = own_icons_drawn(serve_under(headers).await).await;
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
    assert_eq!(
        tab.eval::<String>(
            "(() => { try { new DOMParser().parseFromString('<i></i>', 'text/html'); return 'parsed'; } \
             catch (error) { return error.name; } })()"
        )
        .await,
        "TypeError",
        "the page refuses the HTML parser a string"
    );
    let browser = &browser;
    let refused = eventually(
        "the parser's violation",
        || async move {
            let violations = browser.take_violations();
            (!violations.is_empty()).then_some(violations)
        },
        || "there was none".to_owned(),
    )
    .await;
    assert!(
        refused
            .iter()
            .all(|each| each.contains("DOMParser parseFromString|<i></i>")),
        "{refused:?}"
    );
}

/// Opens a branch of the JSON tree whose nodes have icons of their own and its branch, and sees them drawn.
async fn own_icons_drawn(server: Server) -> (Server, Browser, Tab) {
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/garden")).await;
    ready(&tab).await;
    tab.run("document.querySelector('#bails-json li[data-key=plants]').focus()")
        .await;
    tab.run("window.before = document.querySelector('meta[name=bails-state]').content")
        .await;
    tab.press("ArrowLeft").await;
    tab.wait_for("document.querySelector('meta[name=bails-state]').content !== window.before")
        .await;
    tab.reload().await;
    ready(&tab).await;
    assert_eq!(tab.eval::<String>(&shown("json")).await, "plants,animals");

    let drawn = |classes: &str| {
        format!(
            "[...(document.querySelector('#bails-json li[data-key=flowers] .antilia-tree-icon')?.children ?? [])]\
             .map((each) => each.localName + '.' + each.className).join() === 'i.{classes}'"
        )
    };
    tab.run("document.querySelector('#bails-json li[data-key=plants]').focus()")
        .await;
    tab.press("ArrowRight").await;
    tab.wait_for(&drawn("book")).await;
    tab.press("ArrowDown").await;
    tab.press("ArrowRight").await;
    tab.wait_for(&drawn("book-open")).await;
    tab.wait_for("document.querySelector('#bails-json li[data-key=rose]') !== null")
        .await;
    assert_eq!(
        tab.eval::<String>(
            "(() => { const svg = document.querySelector('#bails-json li[data-key=rose] .antilia-tree-icon > svg'); \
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
    (server, browser, tab)
}

/// Waits until the tree `id` shows the nodes `keys` selected, and the server kept them.
async fn selected(tab: &Tab, id: &str, keys: &str) {
    let mut kept: Vec<&str> = keys.split(' ').collect();
    kept.sort_unstable();
    tab.wait_for(&format!(
        "[...document.querySelectorAll('#bails-{id} li[aria-selected=true]')].map((item) => item.dataset.key).join(' ') \
         === '{keys}' && {CHOSEN} === '{}'",
        kept.join(" ")
    ))
    .await;
}

/// Clicks the node `key` of the tree `id` with the key `with` down.
async fn click_with(tab: &Tab, id: &str, key: &str, with: &str) {
    tab.run(&format!(
        "document.querySelector('#bails-{id} li[data-key={key}] > .antilia-tree-row .antilia-tree-content')\
         .dispatchEvent(new MouseEvent('click', {{ bubbles: true, cancelable: true, {with}: true }}))"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn several_nodes_are_selected_with_ctrl_and_shift_and_the_keys() {
    let server = serve().await;
    let browser = Browser::launch().await;
    for id in ["taxa", "json"] {
        let tab = browser.open(&server.url("/several")).await;
        ready(&tab).await;
        tab.click(&format!("#bails-{id} li[data-key=flowers] .antilia-tree-content"))
            .await;
        selected(&tab, id, "flowers").await;
        click_with(&tab, id, "cat", "ctrlKey").await;
        selected(&tab, id, "flowers cat").await;
        click_with(&tab, id, "ferns", "shiftKey").await;
        selected(&tab, id, "ferns animals cat").await;
        click_with(&tab, id, "animals", "metaKey").await;
        selected(&tab, id, "ferns cat").await;
        focused(&tab, "animals").await;

        tab.press("Enter").await;
        selected(&tab, id, "animals").await;
        tab.press_shifted("ArrowUp").await;
        selected(&tab, id, "ferns animals").await;
        focused(&tab, "ferns").await;
        tab.press(" ").await;
        selected(&tab, id, "animals").await;

        // A branch opened later has its nodes in the range, and in a JSON tree is marked by what the tree keeps.
        tab.press("Home").await;
        focused(&tab, "plants").await;
        tab.press("ArrowDown").await;
        tab.press("ArrowRight").await;
        tab.wait_for(&format!("{} === 'plants,flowers,rose,ferns,animals,cat'", shown(id)))
            .await;
        click_with(&tab, id, "rose", "ctrlKey").await;
        selected(&tab, id, "rose animals").await;
        click_with(&tab, id, "plants", "shiftKey").await;
        selected(&tab, id, "plants flowers rose").await;
    }
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
}
