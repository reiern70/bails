//! Loadable models (#769): a component loads its data for the request it renders in, once per key however many
//! components read it, and not at all when it does not render: hidden, in a lazy panel not loaded yet, or left out of
//! an Ajax answer.

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::lazy::LAZY_ATTRIBUTE;
use bails::load::{Load, Loader};
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, LazyPanel, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use http::header::HeaderName;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const PANEL: Handle = Handle::new();

#[template("templates/loadable/page.html")]
struct LoadableView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    customer: u64,
}

const ORDERS: usize = 0;
const SECRET: usize = 1;
const REPORT: usize = 2;
const OTHER: usize = 3;

/// How often each test's loaders ran, a page per test so tests running at once count apart.
static LOADS: [[AtomicUsize; 4]; 3] = [const { [const { AtomicUsize::new(0) }; 4] }; 3];

fn loads<const T: usize>(what: usize) -> usize {
    LOADS[T][what].load(Ordering::SeqCst)
}

/// Loads ten times the customer's id, counting as `W`.
#[derive(Clone)]
struct Counted<const T: usize, const W: usize>;

impl<const T: usize, const W: usize> Loader<Shown> for Counted<T, W> {
    type Key = u64;
    type Value = u64;

    fn key(&self, shown: &Shown) -> u64 {
        shown.customer
    }

    async fn load(&self, customer: &u64, _cx: &PageContext<'_>) -> Result<u64> {
        LOADS[T][W].fetch_add(1, Ordering::SeqCst);
        Ok(customer * 10)
    }
}

fn label<const T: usize, const W: usize>() -> impl Component<Shown> {
    Label::new(Load::new(Counted::<T, W>, |value: &u64| *value)).loads(Counted::<T, W>)
}

struct LoadablePage<const T: usize>;

impl<const T: usize> Page for LoadablePage<T> {
    type Params = ();
    type State = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown { customer: 1 })
    }

    fn build(_shown: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(LoadableView {
            panel: Container::new(loadable_view::Panel {
                total: label::<T, ORDERS>(),
                again: label::<T, ORDERS>(),
            })
            .handle(PANEL),
            hidden: label::<T, SECRET>().visible_when(|_: &Shown| false),
            report: LazyPanel::new(label::<T, REPORT>()),
            other: label::<T, OTHER>(),
            next: Link::new(|shown: &mut Shown, cx| {
                shown.customer += 1;
                cx.add(&PANEL);
            }),
        })
    }
}

async fn page<const T: usize>() -> Tester {
    let app = App::builder()
        .mount::<LoadablePage<T>>("/loadable")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<LoadablePage<T>>(()).await;
    tester
}

#[tokio::test]
async fn a_render_loads_once_per_key_for_the_components_it_renders_alone() {
    let tester = page::<0>().await;

    tester
        .assert_text("panel:total", "10")
        .assert_text("panel:again", "10")
        .assert_text("other", "10");
    assert_eq!(loads::<0>(ORDERS), 1, "two components, one key, one load");
    assert_eq!(loads::<0>(OTHER), 1);
    assert_eq!(loads::<0>(SECRET), 0, "a hidden component loads nothing");
    assert_eq!(loads::<0>(REPORT), 0, "a lazy panel's content loads with it");
}

#[tokio::test]
async fn an_ajax_answer_loads_for_what_it_updates_from_the_state_the_handler_made() {
    let mut tester = page::<1>().await;

    tester.click("next").await;

    tester.assert_updated("panel").assert_text("panel:total", "20");
    assert_eq!(loads::<1>(ORDERS), 2, "loaded again for the new key");
    assert_eq!(loads::<1>(OTHER), 1, "not updated, not loaded");
    assert_eq!(loads::<1>(REPORT), 0);
}

#[tokio::test]
async fn a_lazy_panel_loads_its_content_in_its_own_request() {
    let mut tester = page::<2>().await;
    let url = tester
        .element("report")
        .unwrap()
        .attribute(LAZY_ATTRIBUTE)
        .unwrap()
        .to_owned();

    tester.set_header(HeaderName::from_static("bails-ajax"), "1");
    let answer: Value = tester.fetch_url(url).await.json();

    let html = answer["updates"][0]["html"].as_str().unwrap();
    assert!(html.contains("10"), "{html}");
    assert_eq!(loads::<2>(REPORT), 1);
    assert_eq!(
        loads::<2>(ORDERS),
        1,
        "only the page's render loaded the panel's orders"
    );
}
