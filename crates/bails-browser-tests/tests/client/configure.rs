//! The configure step (#765) in a real browser: a click by Ajax configures the link once for the state it arrives
//! with, and the panel it updates once for the state the handler made, which shows the note its `on_configure` hid.

use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use bails::configure::Configure;
use bails::{App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

const PANEL: Handle = Handle::new();

#[template("configure.html")]
struct ConfigureView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    count: u32,
}

static NOTE: AtomicUsize = AtomicUsize::new(0);
static MORE: AtomicUsize = AtomicUsize::new(0);

struct ConfigurePage;

impl Page for ConfigurePage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ConfigureView {
            panel: Container::new(configure_view::Panel {
                note: Label::new(|shop: &Shop| shop.count).on_configure(|shop: &Shop, configure: &mut Configure| {
                    NOTE.fetch_add(1, Ordering::SeqCst);
                    configure.set_visible(shop.count > 0);
                }),
            })
            .handle(PANEL),
            more: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.add(&PANEL);
            })
            .on_configure(|_: &Shop, _: &mut Configure| {
                MORE.fetch_add(1, Ordering::SeqCst);
            }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_ajax_click_shows_what_on_configure_hid_configuring_each_component_once_per_tree() {
    let app = App::builder()
        .mount::<ConfigurePage>("/configure")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/configure")).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab.run("window.loaded = 'once'").await;
    assert!(!tab.has("p").await, "the note's enclosure is hidden");
    assert_eq!((NOTE.load(Ordering::SeqCst), MORE.load(Ordering::SeqCst)), (1, 1));

    tab.click("a").await;
    tab.wait_for("document.querySelector('p span')?.textContent === '1'")
        .await;
    server.wait_for_answers(1).await;

    assert_eq!(
        MORE.load(Ordering::SeqCst),
        2,
        "the walk to the link and its dispatch share one answer"
    );
    assert_eq!(
        NOTE.load(Ordering::SeqCst),
        2,
        "configured anew for the state the handler made"
    );
    assert_eq!(tab.eval::<String>("window.loaded").await, "once");
    browser.close().await;
}
