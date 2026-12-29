//! Trees whose nodes are loaded for the request (#1887): the roots and the children of the open branches alone, before
//! the render, before an event and for a JSON tree's branch; and nodes named in the user's language.

use std::sync::{Arc, Mutex};

use antilia_widgets::table::Column;
use antilia_widgets::tree::update_node;
use antilia_widgets::{
    LoadedTree, Tree, TreeGrid, TreeGridState, TreeProvider, TreeSource, TreeState, WidgetTextsExt, fields,
};
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Error, ErrorKind, Handle, Label, Mode, Page, PageContext, Result, current, lens,
    template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const CHOSEN: Handle = Handle::new();

#[template("templates/tree_source.html")]
struct FoldersView;

#[derive(Clone, Serialize)]
struct Folder {
    id: &'static str,
    name: String,
    folders: usize,
}

const FOLDERS: &[(&str, &str)] = &[
    ("", "mine"),
    ("mine", "work"),
    ("work", "bills"),
    ("work", "letters"),
    ("mine", "home"),
    ("home", "garden"),
    ("", "shared"),
    ("shared", "photos"),
];

/// What was read of the database.
#[derive(Clone, Default)]
struct Reads(Arc<Mutex<Vec<String>>>);

impl Reads {
    /// The folders whose children were read since the last time, `/` for the roots.
    fn take(&self) -> Vec<String> {
        let mut reads = std::mem::take(&mut *self.0.lock().unwrap());
        reads.sort();
        reads
    }
}

/// The folders of the user `owner`.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Folders {
    owner: u64,
}

impl Folders {
    async fn read(&self, parent: &str, cx: &PageContext<'_>) -> Result<Vec<Folder>> {
        tokio::task::yield_now().await;
        let reads = cx.extension::<Reads>().expect("the application has its reads");
        reads.0.lock().unwrap().push(format!("{}/{parent}", self.owner));
        if self.owner == 0 {
            return Err(Error::new(ErrorKind::Internal, "the database is away"));
        }
        FOLDERS
            .iter()
            .filter(|(of, _)| *of == parent)
            .map(|(_, id)| {
                Ok(Folder {
                    id,
                    name: if *id == "mine" {
                        cx.text("root-mine")?
                    } else {
                        (*id).to_owned()
                    },
                    folders: FOLDERS.iter().filter(|(of, _)| of == id).count(),
                })
            })
            .collect()
    }
}

impl TreeSource for Folders {
    type Node = Folder;

    async fn roots(&self, cx: &PageContext<'_>) -> Result<Vec<Folder>> {
        self.read("", cx).await
    }

    async fn children(&self, folder: &Folder, cx: &PageContext<'_>) -> Result<Vec<Folder>> {
        self.read(folder.id, cx).await
    }

    fn has_children(folder: &Folder) -> bool {
        folder.folders > 0
    }

    fn key(folder: &Folder) -> String {
        folder.id.to_owned()
    }
}

/// A node at hand, which asks the request for its name.
struct AtHand;

impl TreeProvider<Desk> for AtHand {
    type Node = Folder;

    fn roots(&self, _desk: &Desk) -> Result<Vec<Folder>> {
        let request = current::request().expect("a request is answered");
        Ok(vec![Folder {
            id: "mine",
            name: request.text("root-mine")?,
            folders: 0,
        }])
    }

    fn children(&self, _desk: &Desk, _folder: &Folder) -> Result<Vec<Folder>> {
        Ok(Vec::new())
    }

    fn has_children(&self, _desk: &Desk, _folder: &Folder) -> bool {
        false
    }

    fn key(&self, folder: &Folder) -> String {
        folder.id.to_owned()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    owner: u64,
    tree: TreeState,
    json: TreeState,
    grid: TreeGridState,
    hand: TreeState,
    chosen: String,
}

struct DeskPage;

impl Page for DeskPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk {
            owner: 7,
            // `garden` is in a closed branch, and `gone` in none.
            tree: TreeState::expanded(["mine", "garden", "gone"]),
            json: TreeState::expanded(["work"]),
            ..Desk::default()
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        let folders = || LoadedTree::new(|desk: &Desk| Folders { owner: desk.owner });
        Box::new(FoldersView {
            tree: Tree::new(lens!(Desk => tree), folders())
                .on_select(|desk: &mut Desk, folder: &Folder, cx| {
                    desk.chosen.clone_from(&folder.name);
                    cx.add(&CHOSEN);
                })
                .action("again", |_: &mut Desk, folder: &Folder, cx| {
                    update_node(cx, "tree", folder.id);
                })
                .action("lose", |desk: &mut Desk, _: &Folder, cx| {
                    desk.owner = 0;
                    cx.add_path("tree");
                }),
            json: Tree::new(lens!(Desk => json), folders()).json(),
            grid: TreeGrid::new(lens!(Desk => grid), folders()).columns(folders_view::Grid {
                name: Column::new(fields!(Folder: name)),
            }),
            hand: Tree::new(lens!(Desk => hand), AtHand),
            chosen: Label::new(|desk: &Desk| desk.chosen.clone()).handle(CHOSEN),
        })
    }
}

async fn page() -> (Tester, Reads) {
    let texts = Texts::builder()
        .add("en", "root-mine = My files\nname = Name")
        .add("es", "root-mine = Mis archivos\nname = Nombre")
        .widget_texts(&["en", "es"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DeskPage>("/desk")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let reads = Reads::default();
    let mut tester = Tester::new(app).with_extension(reads.clone());
    tester.start::<DeskPage>(()).await;
    tester.assert_status(StatusCode::OK);
    (tester, reads)
}

/// The keys of the nodes of the tree at `path`, in their order.
fn keys(tester: &Tester, path: &str) -> Vec<String> {
    let element = tester.element(path).expect("the tree is there");
    element
        .html()
        .split("data-key=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').expect("the key ends")].to_owned())
        .collect()
}

#[tokio::test]
async fn a_tree_loads_its_roots_and_the_children_of_its_open_branches_alone() {
    let (tester, reads) = page().await;
    assert_eq!(keys(&tester, "tree"), ["mine", "work", "home", "shared"]);
    assert_eq!(keys(&tester, "json"), ["mine", "shared"]);
    assert_eq!(keys(&tester, "grid"), ["mine", "shared"]);
    // Each of the three trees has other branches open, so loads its own.
    assert_eq!(reads.take(), ["7/", "7/", "7/", "7/mine"]);
}

#[tokio::test]
async fn an_event_loads_the_nodes_of_its_tree_alone() {
    let (mut tester, reads) = page().await;
    reads.take();
    tester.fire_with("tree", "toggle", &[("key", "home")]).await;
    tester.assert_updated("tree");
    assert_eq!(keys(&tester, "tree"), ["mine", "work", "home", "garden", "shared"]);
    // What it showed, to find the node, then what it shows.
    assert_eq!(reads.take(), ["7/", "7/", "7/home", "7/mine", "7/mine"]);

    tester.fire_with("tree", "select", &[("key", "garden")]).await;
    tester.assert_text("chosen", "garden");
    reads.take();

    tester.fire_with("grid", "toggle", &[("key", "shared")]).await;
    assert_eq!(keys(&tester, "grid"), ["mine", "shared", "photos"]);
    assert_eq!(reads.take(), ["7/", "7/", "7/shared"]);
}

#[tokio::test]
async fn a_node_rendered_again_alone_loads_its_tree() {
    let (mut tester, _) = page().await;
    tester
        .fire_with("tree", "action", &[("key", "work"), ("action", "again")])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("tree:nodes:776f726b");
}

#[tokio::test]
async fn a_json_tree_loads_the_branch_its_resource_names_and_those_open_in_it() {
    let (mut tester, reads) = page().await;
    reads.take();
    let html = tester.html().to_owned();
    let state = html
        .split("<meta name=\"bails-state\" content=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the page has its state");
    let answer = tester
        .fetch_url(format!("/desk?r=json.children&key=mine&s={state}"))
        .await;
    assert_eq!(answer.status(), StatusCode::OK);
    let nodes: serde_json::Value = answer.json();
    assert_eq!(nodes["nodes"][0]["key"], "work");
    assert_eq!(nodes["nodes"][0]["children"][1]["key"], "letters");
    assert_eq!(nodes["nodes"][1]["key"], "home");
    assert!(nodes["nodes"][1].get("children").is_none(), "{nodes}");
    // What the tree shows, as before any request to it, then the branch.
    assert_eq!(reads.take(), ["7/", "7/", "7/mine", "7/work"]);

    for lineage in ["key=work", "key=mine&key=photos", "key=mine&key=work&key=bills"] {
        let answer = tester
            .fetch_url(format!("/desk?r=json.children&{lineage}&s={state}"))
            .await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "{lineage}");
    }
}

#[tokio::test]
async fn a_source_that_fails_fails_the_request() {
    let (mut tester, _) = page().await;
    tester
        .fire_with("tree", "action", &[("key", "work"), ("action", "lose")])
        .await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn a_node_is_named_in_the_users_language_loaded_or_at_hand() {
    for (language, name) in [("en", "My files"), ("es", "Mis archivos")] {
        let (mut tester, _) = page().await;
        tester.set_header(http::header::ACCEPT_LANGUAGE, language);
        tester.get("/desk").await;
        for tree in ["tree", "hand"] {
            let html = tester.element(tree).expect("the tree is there").html().to_owned();
            assert!(html.contains(name), "{tree}: {html}");
        }
    }
}
