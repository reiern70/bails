//! The configure step (#765): a component's visible and enabled are worked out once per tree a request builds, with
//! what its `on_configure` sets, and every later check of that tree reads them.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::configure::Configure;
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const LESS: Handle = Handle::new();
const PANEL: Handle = Handle::new();

#[template("templates/configure/page.html")]
struct ConfigureView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    count: u32,
}

const NOTE: usize = 0;
const MORE: usize = 1;
const ITEM: usize = 2;

/// How often each test's components were configured, a page per test so tests running at once count apart.
static CONFIGURED: [[AtomicUsize; 3]; 3] = [const { [const { AtomicUsize::new(0) }; 3] }; 3];

fn configured<const T: usize>(what: usize) -> usize {
    CONFIGURED[T][what].load(Ordering::SeqCst)
}

fn counted<const T: usize>(what: usize) {
    CONFIGURED[T][what].fetch_add(1, Ordering::SeqCst);
}

struct ShopPage<const T: usize>;

impl<const T: usize> Page for ShopPage<T> {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ConfigureView {
            panel: Container::new(configure_view::Panel {
                note: Label::new(|shop: &Shop| shop.count).on_configure(|shop: &Shop, configure: &mut Configure| {
                    counted::<T>(NOTE);
                    configure.set_visible(shop.count > 0);
                }),
            })
            .handle(PANEL),
            more: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.add(&PANEL);
                cx.add(&LESS);
            })
            .on_configure(|_: &Shop, _: &mut Configure| counted::<T>(MORE)),
            less: Link::new(|shop: &mut Shop, cx| {
                shop.count -= 1;
                cx.add(&PANEL);
            })
            .handle(LESS)
            .on_configure(|shop: &Shop, configure: &mut Configure| configure.set_enabled(shop.count > 0)),
            rows: ListView::new(
                |_: &Shop| vec![1_u32, 2, 3],
                |_: u32| configure_view::Rows {
                    item: Label::new(|shop: &Shop| shop.count)
                        .on_configure(|_: &Shop, _: &mut Configure| counted::<T>(ITEM)),
                },
            ),
        })
    }
}

async fn shop<const T: usize>() -> Tester {
    let app = App::builder()
        .mount::<ShopPage<T>>("/shop")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ShopPage<T>>(()).await;
    tester
}

#[tokio::test]
async fn a_render_configures_each_component_once_however_often_it_is_asked() {
    let tester = shop::<0>().await;

    // The note is asked by its enclosure and by its render.
    assert_eq!(configured::<0>(NOTE), 1);
    assert_eq!(configured::<0>(MORE), 1);
    assert_eq!(configured::<0>(ITEM), 3, "once for each row's item");
    tester.assert_invisible("panel:note").assert_not_contains("Count:");
}

#[tokio::test]
async fn an_ajax_event_configures_for_the_state_it_arrives_with_and_for_the_state_it_renders() {
    let mut tester = shop::<1>().await;

    tester.click("more").await;

    tester.assert_updated("panel").assert_text("panel:note", "1");
    // The walk to the link and the refusal check of its dispatch share one answer; the render updates only the panel.
    assert_eq!(configured::<1>(MORE), 2);
    // Configured anew for the state the handler made: the note shows.
    assert_eq!(configured::<1>(NOTE), 2);
    assert_eq!(configured::<1>(ITEM), 3, "the rows were not rendered again");
}

#[tokio::test]
async fn what_on_configure_disables_renders_disabled_and_takes_events_once_enabled() {
    let mut tester = shop::<2>().await;
    tester
        .assert_attribute("less", "aria-disabled", "true")
        .assert_no_attribute("less", "data-bails-on-click");

    tester.click("more").await;
    tester.assert_no_attribute("less", "aria-disabled");
    tester.click("less").await;

    tester.assert_invisible("panel:note");
}
