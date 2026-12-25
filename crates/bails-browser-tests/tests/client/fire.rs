//! Events fired by scripts (#62) in a browser: a widget's script sends an event the browser does not have, with its
//! fields, with `Bails.fire`, to the URL of its element's attribute, through the client's queue; and the answer updates
//! the page as any event's does.

use axum::Router;
use bails::{
    App, BoxFuture, Children, Component, ComponentExt, Error, ErrorKind, Event, EventContext, Handle, Label, Markup,
    Mode, Page, PageContext, RenderContext, Result, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const GREETED: Handle = Handle::new();

#[template("fire.html")]
struct FireView;

#[derive(Default, Serialize, Deserialize)]
struct Greetings {
    greeted: Option<String>,
}

/// A component whose event `greet` greets the `name` it is sent; disabled, it takes none.
struct Board;

impl Component<Greetings> for Board {
    fn render(&self, markup: &Markup, greetings: &Greetings, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.is_enabled() {
            let url = cx.event_url("greet");
            cx.set_attribute("data-bails-on-greet", &url);
        }
        cx.render_element(markup, &() as &dyn Children<Greetings>, greetings)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        greetings: &'a mut Greetings,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = match event.form().get_all("name").collect::<Vec<_>>().as_slice() {
            [] => Err(Error::new(ErrorKind::BadRequest, "no name")),
            names => {
                greetings.greeted = Some(format!("Hello, {}", names.join(" and ")));
                cx.add(&GREETED);
                Ok(())
            }
        };
        Box::pin(std::future::ready(result))
    }
}

struct FirePage;

impl Page for FirePage {
    type Params = ();
    type State = Greetings;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Greetings> {
        Ok(Greetings::default())
    }

    fn build(_greetings: &Greetings) -> Box<dyn Component<Greetings>> {
        Box::new(FireView {
            board: Board.with_markup_id(),
            greeted: Label::new(lens!(Greetings => greeted?)).handle(GREETED),
            off: Board.enabled_when(|_: &Greetings| false).with_markup_id(),
        })
    }
}

async fn open() -> (Server, Browser, Tab) {
    let app = App::builder().mount::<FirePage>("/fire").mode(Mode::Production).build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/fire")).await;
    tab.wait_for("window.Bails !== undefined").await;
    (server, browser, tab)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_script_fires_an_event_with_its_fields_and_the_answer_updates_the_page() {
    let (_server, browser, tab) = open().await;

    let sent: bool = tab
        .eval("Bails.fire(document.getElementById('bails-board'), 'greet', { name: ['Ana', 'Luis'] })")
        .await;

    assert!(sent);
    tab.wait_for("document.getElementById('bails-greeted').textContent === 'Hello, Ana and Luis'")
        .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_disabled_component_takes_no_fired_event() {
    let (_server, browser, tab) = open().await;

    let sent: bool = tab
        .eval("Bails.fire(document.getElementById('bails-off'), 'greet', { name: 'Ana' })")
        .await;

    assert!(!sent);
    browser.close().await;
}
