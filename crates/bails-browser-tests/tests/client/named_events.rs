//! Events the client does not always listen for (#1605) in a browser: the `toggle` of a `<details>`, the `scroll` of an
//! element, held by its throttle, and one a script dispatches, each heard by the name its element gives.

use axum::Router;
use bails::{
    App, Component, ComponentExt, Container, EventContext, Handle, Label, Mode, Page, PageContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use serde::{Deserialize, Serialize};

const HEARD: Handle = Handle::new();

#[template("named_events.html")]
struct NamedView;

#[derive(Default, Serialize, Deserialize)]
struct Heard {
    names: Vec<String>,
}

fn hear(heard: &mut Heard, cx: &mut EventContext<'_>) {
    heard.names.push(cx.event().to_owned());
    cx.add(&HEARD);
}

struct NamedPage;

impl Page for NamedPage {
    type Params = ();
    type State = Heard;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Heard> {
        Ok(Heard::default())
    }

    fn build(_heard: &Heard) -> Box<dyn Component<Heard>> {
        Box::new(NamedView {
            heard: Label::new(|heard: &Heard| heard.names.join(" ")).handle(HEARD),
            more: Container::empty().on("toggle", hear),
            r#box: Container::empty().on("scroll", hear).with_markup_id(),
            own: Container::empty().on("itemMoved shown.bs.modal item:moved_on", hear),
        })
    }
}

async fn heard(tab: &Tab, names: &str) {
    tab.wait_for(&format!(
        "document.getElementById('bails-heard').textContent === '{names}'"
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_element_sends_the_events_it_names() {
    let app = App::builder()
        .mount::<NamedPage>("/named")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/named")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;

    tab.click(&by_id("open")).await;
    heard(&tab, "toggle").await;

    tab.run(
        "const box = document.getElementById('bails-box'); box.style.height = '50px'; box.style.overflow = 'auto'; \
         document.getElementById('tall').style.height = '2000px'; let steps = 0; \
         const step = () => { box.scrollTop += 10; if (++steps < 5) requestAnimationFrame(step); }; step()",
    )
    .await;
    heard(&tab, "toggle scroll").await;

    tab.run("document.getElementById('inner').dispatchEvent(new Event('itemMoved', { bubbles: true }))")
        .await;
    heard(&tab, "toggle scroll itemMoved").await;
    assert_eq!(server.ajax().len(), 3, "each once, the scrolls together");

    tab.run("document.getElementById('inner').dispatchEvent(new Event('shown.bs.modal', { bubbles: true }))")
        .await;
    heard(&tab, "toggle scroll itemMoved shown.bs.modal").await;
    tab.run("document.getElementById('inner').dispatchEvent(new Event('item:moved_on', { bubbles: true }))")
        .await;
    heard(&tab, "toggle scroll itemMoved shown.bs.modal item:moved_on").await;
    browser.close().await;
}
