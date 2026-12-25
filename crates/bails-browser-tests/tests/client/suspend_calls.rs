//! An element that fades out before an Ajax answer replaces it, then fades in (#1604), in a browser: the client waits
//! for the promises of the functions the answer calls.

use axum::Router;
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_id};
use serde::{Deserialize, Serialize};
use serde_json::json;

const COUNT: Handle = Handle::new();

#[template("suspend_calls.html")]
struct FadesView;

#[derive(Default, Serialize, Deserialize)]
struct Count {
    count: u32,
}

struct FadesPage;

impl Page for FadesPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_count: &Count) -> Box<dyn Component<Count>> {
        Box::new(FadesView {
            count: Label::new(|count: &Count| count.count).handle(COUNT),
            increment: Link::new(|count: &mut Count, cx| {
                count.count += 1;
                cx.prepend_call("fade", vec![json!("out"), json!(1), json!(0)]);
                cx.add(&COUNT);
                cx.call("fade", vec![json!("in"), json!(0), json!(1)]);
            })
            .with_markup_id(),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_element_fades_out_before_it_is_replaced_and_the_next_request_waits_for_it_to_fade_in() {
    let app = App::builder()
        .mount::<FadesPage>("/fades")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/fades")).await;
    tab.wait_for("window.Bails !== undefined && document.readyState === 'complete'")
        .await;
    let _: bool = tab
        .eval(
            "window.seen = [];
            Bails.register('fade', async (name, from, to) => {
                const element = document.getElementById('bails-count');
                const note = (when) => window.seen.push(`${name} ${when} ${element.textContent}`);
                note('starts');
                await element.animate([{ opacity: from }, { opacity: to }], { duration: 300, fill: 'forwards' }).finished;
                note('ends');
            }), true",
        )
        .await;

    tab.click(&by_id("bails-increment")).await;
    tab.click(&by_id("bails-increment")).await;

    tab.wait_for("window.seen.length === 8").await;
    let seen: Vec<String> = tab.eval("window.seen").await;
    assert_eq!(
        seen,
        [
            "out starts 0",
            "out ends 0",
            "in starts 1",
            "in ends 1",
            "out starts 1",
            "out ends 1",
            "in starts 2",
            "in ends 2",
        ]
    );
    browser.close().await;
}
