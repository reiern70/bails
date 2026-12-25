//! The state of the page shown, its components' types and their paths (#1599).

use bails::push::TopicOf;
use bails::{
    App, Component, ComponentExt, Constant, Container, Handle, Label, Link, Mode, Page, PageContext, RepeatingView,
    Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const CORNER: Handle = Handle::new();

const SHELF: TopicOf<()> = TopicOf::new("shelf");

#[template("tests/templates/tree.html")]
struct TreeView;

static COUNT: Handle = Handle::new();

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Shelf {
    count: u32,
    shown: bool,
    rows: Vec<u32>,
    #[serde(skip)]
    skipped: u32,
}

struct ShelfPage;

impl Page for ShelfPage {
    type Params = ();
    type State = Shelf;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shelf> {
        Ok(Shelf {
            rows: vec![1, 2],
            skipped: 7,
            ..Shelf::default()
        })
    }

    fn build(shelf: &Shelf) -> Box<dyn Component<Shelf>> {
        Box::new(TreeView {
            // It changes what the page does not show.
            count: Link::new(|shelf: &mut Shelf, cx| {
                shelf.count += 1;
                cx.keep_page();
            })
            .handle(COUNT)
            .subscribe_to(SHELF),
            show: Link::new(|shelf: &mut Shelf, cx| {
                shelf.shown = !shelf.shown;
                cx.add(&CORNER);
            }),
            cut: Link::new(|shelf: &mut Shelf, cx| {
                shelf.rows.retain(|row| *row != 1);
                cx.remove_path("list:rows:1");
            }),
            off: Link::new(|_: &mut Shelf, _| {}).enabled_when(Constant(false)),
            leave: Link::new(|_: &mut Shelf, cx| cx.redirect::<OtherPage>(()).unwrap()),
            corner: Container::new(tree_view::Corner {
                secret: Container::new(tree_view::corner::Secret {
                    text: Label::new(|_: &Shelf| "Secret"),
                })
                .visible_when(|shelf: &Shelf| shelf.shown),
            })
            .handle(CORNER),
            list: Container::new(tree_view::List {
                rows: shelf.rows.iter().fold(RepeatingView::new(), |rows, row| {
                    let text = row.to_string();
                    rows.child(row.to_string(), Label::new(move |_: &Shelf| text.clone()))
                }),
            }),
        })
    }
}

struct OtherPage;

impl Page for OtherPage {
    type Params = ();
    type State = u8;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<u8> {
        Ok(3)
    }

    fn build(_state: &u8) -> Box<dyn Component<u8>> {
        Box::new(Container::<()>::empty())
    }
}

async fn opened() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<ShelfPage>("/")
        .mount::<OtherPage>("/other")
        .websockets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ShelfPage>(()).await;
    tester
}

/// The paths of the page's components, with what follows their types.
fn told(tester: &Tester) -> Vec<String> {
    let tree = tester.component_tree();
    tree.lines()
        .map(|line| {
            let mut parts = line.splitn(2, "  ");
            let path = parts.next().unwrap();
            let rest = parts.next().unwrap().trim_start();
            let state = rest.split_once(' ').map_or("", |(_, state)| state);
            format!("{path} {state}").trim_end().to_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_state_follows_the_events_the_page_does_not_show() {
    let mut tester = opened().await;
    let fresh = tester.state::<ShelfPage>();
    assert_eq!((fresh.count, fresh.skipped), (0, 0));

    tester.click(&COUNT).await;
    tester.click(&COUNT).await;
    assert_eq!(tester.state::<ShelfPage>(), Shelf { count: 2, ..fresh });

    tester.reload().await;
    assert_eq!(tester.state::<ShelfPage>().count, 2);
    tester.set_javascript(false).click(&COUNT).await;
    assert_eq!(tester.state::<ShelfPage>().count, 3);
    tester.click("leave").await;
    assert_eq!(tester.state::<OtherPage>(), 3);
}

#[tokio::test]
async fn the_state_follows_the_events_a_socket_brings() {
    let mut tester = opened().await;
    tester.connect().await;
    assert!(tester.events_by_socket());
    tester.click(&COUNT).await;
    assert_eq!(tester.state::<ShelfPage>().count, 1);
}

#[tokio::test]
async fn the_tree_follows_the_updates_and_the_removals() {
    let mut tester = opened().await;
    let mut expected = vec![
        "(root)",
        "count",
        "show",
        "cut",
        "off (disabled)",
        "leave",
        "corner",
        "corner:secret (hidden)",
        "list",
        "list:rows",
        "list:rows:1",
        "list:rows:2",
    ];
    assert_eq!(told(&tester), expected);

    tester.click("show").await;
    expected.splice(7..8, ["corner:secret", "corner:secret:text"]);
    assert_eq!(told(&tester), expected);
    tester.assert_component::<Label<()>>("corner:secret:text");

    tester.click("cut").await;
    expected.retain(|path| *path != "list:rows:1");
    assert_eq!(told(&tester), expected);
    // The page rendered whole has the components its updates left.
    tester.reload().await;
    assert_eq!(told(&tester), expected);

    tester.click("show").await;
    expected.splice(7..9, ["corner:secret (hidden)"]);
    assert_eq!(told(&tester), expected);
}

#[tokio::test]
async fn a_component_is_of_its_type_whatever_wraps_it() {
    let tester = opened().await;
    tester
        .assert_component::<Link<()>>(&COUNT)
        .assert_component::<Link<()>>("off")
        .assert_component::<Container>("corner:secret")
        .assert_component::<Label<()>>("list:rows:2")
        .assert_component::<TreeView>("");
}

#[tokio::test]
#[should_panic(expected = "expected `off` to be a bails::components::Label, but it is a bails::components::Link")]
async fn a_component_of_another_type_fails() {
    opened().await.assert_component::<Label<()>>("off");
}

#[tokio::test]
#[should_panic(expected = "list:rows:2    bails::components::Label\n")]
async fn a_type_asked_at_a_path_the_page_lacks_tells_its_paths() {
    opened().await.assert_component::<Label<()>>("list:rows:3");
}

#[tokio::test]
#[should_panic(expected = "the page shows no component at `of`; its components are:\n(root) ")]
async fn a_text_asked_at_a_path_the_page_lacks_tells_its_paths() {
    opened().await.assert_text("of", "Off");
}

#[tokio::test]
#[should_panic(expected = "the page shows no such component; its components are:\n(root) ")]
async fn a_click_at_a_path_the_page_lacks_tells_its_paths() {
    opened().await.click("of").await;
}

#[tokio::test]
#[should_panic(expected = "OtherPage, but it is ")]
async fn the_state_of_another_page_fails() {
    opened().await.state::<OtherPage>();
}

#[tokio::test]
#[should_panic(expected = "the current answer is not one of the application's pages")]
async fn an_answer_of_no_page_has_no_components() {
    let mut tester = opened().await;
    tester.get("/nowhere").await.component_tree();
}
