//! A link that opens a popup window (#1143): of the size asked, which the next click shows again.

use axum::Router;
use bails::popup::Popup;
use bails::{App, Component, ComponentExt, Constant, Mode, Page, PageContext, PageLink, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};

#[template("popup.html")]
struct LinkView;

struct LinkPage;

impl Page for LinkPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LinkView {
            link: PageLink::to::<LinkPage>(Constant(())).opens_popup(Popup::new("help").size(500, 400)),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_link_opens_its_window_once_with_its_size() {
    let app = App::builder()
        .mount::<LinkPage>("/links")
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch_unsized().await;
    let tab = browser.open(&server.url("/links")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    // Each window the page opens, as the browser gives it.
    tab.run("window.opened = []; const open = window.open; window.open = (...how) => { const one = open.apply(window, how); window.opened.push(one); return one; };")
        .await;
    tab.click(&by_path("link")).await;
    tab.wait_for("window.opened.length === 1 && window.opened[0].location.pathname === '/links'")
        .await;
    // The window's frame comes on top of the height, and the bar of a driven browser takes some of it.
    tab.wait_for("window.opened[0].outerWidth === 500 && window.opened[0].outerHeight >= 400 && window.opened[0].outerHeight < 480")
        .await;
    assert_eq!(tab.eval::<String>("window.opened[0].name").await, "help");
    tab.run(&format!("document.querySelector({:?}).click()", by_path("link")))
        .await;
    tab.wait_for("window.opened.length === 2 && window.opened[0] === window.opened[1]")
        .await;
    browser.close().await;
}
