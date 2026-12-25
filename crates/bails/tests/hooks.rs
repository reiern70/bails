//! Per-component lifecycle hooks (#766): a component is initialized when it is first in the page, removed when an
//! event takes it out, readded when one brings it back, and hears its renders start and end.

mod common;

use std::sync::Mutex;

use bails::hooks::HookContext;
use bails::{
    App, Component, ComponentExt, Constant, Container, Handle, Label, Link, ListView, Mode, Page, PageContext,
    RenderContext, RepeatingView, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const LIST: Handle = Handle::new();
const NOTE: Handle = Handle::new();
const PANEL: Handle = Handle::new();

#[template("templates/hooks/page.html")]
struct HooksView;

#[derive(Default, Serialize, Deserialize)]
struct Swap {
    /// Whether the panel shows its second child, `b2`, instead of its first, `b1`.
    second: bool,
    hidden: bool,
}

/// What each test's hooks heard, a page per test so tests running at once hear apart.
static HEARD: [Mutex<Vec<String>>; 4] = [const { Mutex::new(Vec::new()) }; 4];

fn heard<const T: usize>(what: String) {
    HEARD[T].lock().unwrap().push(what);
}

fn take<const T: usize>() -> Vec<String> {
    std::mem::take(&mut *HEARD[T].lock().unwrap())
}

/// The child `id`, which tells its hooks, the state each hook ran with, and calls `chart.destroy` when removed.
fn child<const T: usize>(id: &'static str) -> impl Component<Swap> {
    let told = move |what: &'static str| {
        move |swap: &Swap, cx: &mut HookContext<'_>| heard::<T>(format!("{what} {} second={}", cx.path(), swap.second))
    };
    Label::new(move |_: &Swap| id)
        .on_initialize(told("initialized"))
        .on_readded(told("readded"))
        .on_remove(told("removed"))
        .on_remove(|_: &Swap, cx: &mut HookContext<'_>| {
            if cx.is_ajax() {
                let id = cx.path().markup_id();
                cx.call("chart.destroy", vec![id.into()]);
            }
        })
        .on_before_render(move |_: &Swap, _: &mut RenderContext<'_>| heard::<T>(format!("before {id}")))
        .on_after_render(move |_: &Swap, _: &mut RenderContext<'_>| heard::<T>(format!("after {id}")))
}

struct SwapPage<const T: usize>;

impl<const T: usize> Page for SwapPage<T> {
    type Params = ();
    type State = Swap;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Swap> {
        Ok(Swap::default())
    }

    fn build(swap: &Swap) -> Box<dyn Component<Swap>> {
        let (id, shown): (&str, Box<dyn Component<Swap>>) = if swap.second {
            ("b2", Box::new(child::<T>("b2")))
        } else {
            ("b1", Box::new(child::<T>("b1")))
        };
        Box::new(HooksView {
            panel: Container::new(hooks_view::Panel {
                slot: RepeatingView::new().child(id, shown),
            })
            .handle(PANEL),
            swap: Link::new(|swap: &mut Swap, cx| {
                swap.second = !swap.second;
                cx.add(&PANEL);
            }),
            hide: Link::new(|swap: &mut Swap, cx| {
                swap.hidden = !swap.hidden;
                cx.add(&NOTE);
            }),
            note: Label::new(|_: &Swap| "note")
                .visible_when(|swap: &Swap| !swap.hidden)
                .with_placeholder()
                .handle(NOTE)
                .on_initialize(|_: &Swap, cx: &mut HookContext<'_>| heard::<T>(format!("initialized {}", cx.path())))
                .on_remove(|_: &Swap, cx: &mut HookContext<'_>| heard::<T>(format!("removed {}", cx.path()))),
        })
    }
}

async fn swap<const T: usize>() -> Tester {
    let app = App::builder()
        .mount::<SwapPage<T>>("/swap")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SwapPage<T>>(()).await;
    tester
}

#[tokio::test]
async fn a_page_made_initializes_each_of_its_components_once() {
    let tester = swap::<0>().await;

    let heard = take::<0>();
    assert!(
        heard.contains(&"initialized panel:slot:b1 second=false".to_owned()),
        "{heard:?}"
    );
    assert!(heard.contains(&"initialized note".to_owned()), "{heard:?}");
    assert_eq!(heard.iter().filter(|what| what.starts_with("initialized")).count(), 2);
    tester.assert_text("panel:slot:b1", "b1");
}

#[tokio::test]
async fn a_child_swapped_out_is_removed_and_swapped_back_is_readded_not_initialized() {
    let mut tester = swap::<1>().await;
    take::<1>();

    tester.click("swap").await;
    let heard = take::<1>();
    // Removed with the state before the event, which built it.
    assert!(
        heard.contains(&"removed panel:slot:b1 second=false".to_owned()),
        "{heard:?}"
    );
    assert!(
        heard.contains(&"initialized panel:slot:b2 second=true".to_owned()),
        "{heard:?}"
    );
    tester.assert_updated("panel").assert_text("panel:slot:b2", "b2");

    tester.click("swap").await;
    let heard = take::<1>();
    assert!(
        heard.contains(&"removed panel:slot:b2 second=true".to_owned()),
        "{heard:?}"
    );
    assert!(
        heard.contains(&"readded panel:slot:b1 second=false".to_owned()),
        "{heard:?}"
    );
    assert!(!heard.iter().any(|what| what.starts_with("initialized")), "{heard:?}");

    tester.click("swap").await;
    assert!(take::<1>().contains(&"readded panel:slot:b2 second=true".to_owned()));
}

#[tokio::test]
async fn a_component_removed_by_ajax_tells_the_client_in_the_answer() {
    let mut tester = swap::<2>().await;

    tester.click("swap").await;

    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, "chart.destroy");
    assert_eq!(calls[0].args, vec![serde_json::json!("bails-panel:slot:b1")]);
}

#[tokio::test]
async fn a_hidden_component_is_not_removed_and_hears_only_the_renders_it_shows_in() {
    let mut tester = swap::<3>().await;
    let heard = take::<3>();
    let before = heard.iter().position(|what| what == "before b1").expect("before b1");
    let after = heard.iter().position(|what| what == "after b1").expect("after b1");
    assert!(before < after, "{heard:?}");

    tester.click("hide").await;
    let heard = take::<3>();
    assert!(!heard.iter().any(|what| what.starts_with("removed")), "{heard:?}");
    assert!(
        !heard.iter().any(|what| what.ends_with("b1")),
        "the panel was not rendered: {heard:?}"
    );
    tester.assert_invisible("note");
}

#[template("templates/hooks/turned.html")]
struct TurnedView;

#[derive(Default, Serialize, Deserialize)]
struct Turned {
    page: u32,
}

/// The rows a page of [`TurnedPage`] shows at a time.
const TURNED_ROWS: u32 = 100;

/// What the rows of [`TurnedPage`] heard.
static TURNED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A list turned page by page, whose rows hear their presence.
struct TurnedPage;

impl Page for TurnedPage {
    type Params = ();
    type State = Turned;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Turned> {
        Ok(Turned::default())
    }

    fn build(turned: &Turned) -> Box<dyn Component<Turned>> {
        let first = turned.page * TURNED_ROWS;
        let told = |what: &'static str| {
            move |_: &Turned, cx: &mut HookContext<'_>| TURNED.lock().unwrap().push(format!("{what} {}", cx.path()))
        };
        Box::new(TurnedView {
            list: Container::new(turned_view::List {
                rows: ListView::new(
                    Constant((first..first + TURNED_ROWS).collect::<Vec<_>>()),
                    move |key: u32| turned_view::list::Rows {
                        name: Label::new(Constant(key))
                            .on_initialize(told("initialized"))
                            .on_readded(told("readded")),
                    },
                ),
            })
            .handle(LIST),
            next: Link::new(|turned: &mut Turned, cx| {
                turned.page += 1;
                cx.add(&LIST);
            }),
            back: Link::new(|turned: &mut Turned, cx| {
                turned.page -= 1;
                cx.add(&LIST);
            }),
            start: Link::new(|turned: &mut Turned, cx| {
                turned.page = 0;
                cx.add(&LIST);
            }),
        })
    }
}

/// #1011: the paths that left the page stay within a bound, whatever the rows it showed.
#[tokio::test]
async fn a_list_turned_for_long_keeps_its_state_small_and_forgets_the_first_rows() {
    let app = App::builder()
        .mount::<TurnedPage>("/turned")
        .mode(Mode::Development)
        .state_limit(9 * 1024)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TurnedPage>(()).await;
    let all_heard = |what: &str| {
        let heard = std::mem::take(&mut *TURNED.lock().unwrap());
        assert_eq!(heard.len(), TURNED_ROWS as usize, "{heard:?}");
        assert!(heard.iter().all(|one| one.starts_with(what)), "{heard:?}");
    };
    all_heard("initialized");

    for _ in 0..20 {
        tester.click("next").await;
        tester.assert_updated("list");
        all_heard("initialized");
    }
    tester.click("back").await;
    all_heard("readded");
    tester.click("start").await;
    all_heard("initialized");
}
