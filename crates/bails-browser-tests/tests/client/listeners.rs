//! The listeners of Ajax calls and answers (#152) in a browser: the application's listener adds the feedback panel to
//! every answer that updates a page; a page's script subscribes to the client's topics, which tell the moments of every
//! call in order, the elements an update adds, and the page's connection for its pushes, over server-sent events or
//! its socket; a subscriber adds a field to every call before it is sent; and the Ajax call listener an element names
//! cancels its calls until the user confirms.

use axum::Router;
use bails::form::FeedbackPanel;
use bails::push::{Push, TopicOf};
use bails::{
    AjaxAnswerContext, Answer, App, AppBuilder, Children, Component, ComponentExt, Handle, Head, Label, Link, Markup,
    Mode, Page, PageContext, RenderContext, Resource, ResourceContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::json;

const COUNT: Handle = Handle::new();
const FEEDBACK: Handle = Handle::new();
const HEARD: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

#[template("listeners.html")]
struct ListenersView;

#[derive(Default, Serialize, Deserialize)]
struct Basket {
    count: u32,
    heard: u32,
}

/// The page's script, as an application writes one: it notes the topics it hears in `window.seen`, and the elements
/// added within the feedback panel in `window.added`; it adds the field `page` to every call; and it registers the Ajax
/// call listener `confirm-add`, which cancels a call until `window.confirmed` is set.
const WATCH_JS: &str = "
const { Topic } = Bails.Event;
const seen = (window.seen = []);
const added = (window.added = []);
Bails.Event.subscribe('*', (event, first) => {
    if (event.type.startsWith('/ajax/call/')) {
        seen.push(`${event.type} ${first.e} ${first.c}`);
    } else if (event.type === Topic.DOM_NODE_ADDED) {
        if (first.closest('#bails-feedback')) {
            added.push(first.textContent);
        }
    } else if (event.type !== Topic.DOM_NODE_REMOVING) {
        seen.push(event.type);
    }
});
Bails.Event.subscribe(Topic.AJAX_CALL_BEFORE, (event, attrs) => {
    attrs.ep.push({ name: 'page', value: 'listeners' });
});
Bails.ajaxCallListener('confirm-add', {
    precondition: () => window.confirmed === true,
    done: (attrs) => seen.push(`confirm-add done ${attrs.c}`)
});
";

/// The page's script, served as a module that the page's head asks for.
struct WatchJs;

impl Resource for WatchJs {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes(
            "text/javascript",
            Bytes::from_static(WATCH_JS.as_bytes()),
        ))
    }
}

/// Asks for the page's script.
struct Watch;

impl<S> Component<S> for Watch {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<S>, state)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        let url = head.url_of_resource::<WatchJs>(&())?;
        head.script(url);
        Ok(())
    }
}

struct BasketPage;

impl Page for BasketPage {
    type Params = ();
    type State = Basket;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Basket> {
        Ok(Basket::default())
    }

    fn build(_basket: &Basket) -> Box<dyn Component<Basket>> {
        Box::new(ListenersView {
            watch: Watch,
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            count: Label::new(|basket: &Basket| basket.count).handle(COUNT),
            heard: Label::new(|basket: &Basket| basket.heard)
                .on_topic(NEWS, |basket: &mut Basket, cx, ()| {
                    basket.heard += 1;
                    cx.add(&HEARD);
                })
                .handle(HEARD),
            add: Link::new(|basket: &mut Basket, cx| {
                basket.count += 1;
                cx.success(format!("Added {}.", basket.count));
                cx.add(&COUNT);
            })
            .ajax_call_listener("confirm-add")
            .with_markup_id(),
            keep: Link::new(|_: &mut Basket, cx| {
                cx.info("Kept.");
                cx.keep_page();
            })
            .with_markup_id(),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<BasketPage>("/basket")
        .mount_resource::<WatchJs>("/watch.js")
        .mode(Mode::Production)
        // Every answer that updates a page updates its feedback panel too.
        .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| cx.add(&FEEDBACK))
}

async fn open(app: App) -> (Server, Browser, Tab) {
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/basket")).await;
    tab.wait_for("window.seen !== undefined && document.readyState === 'complete'")
        .await;
    (server, browser, tab)
}

/// The topics the page's script heard, and forgets them.
async fn seen(tab: &Tab) -> Vec<String> {
    tab.eval("window.seen.splice(0)").await
}

/// The topics of the Ajax call of `event` to the element `id`, in order, once it is done.
fn moments(event: &str, id: &str) -> Vec<String> {
    let names = [
        "init",
        "before",
        "precondition",
        "beforeSend",
        "after",
        "success",
        "complete",
    ];
    let mut moments: Vec<String> = names
        .iter()
        .map(|name| format!("/ajax/call/{name} {event} {id}"))
        .collect();
    moments.push(format!("/ajax/call/done {event} {id}"));
    moments
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_s_script_hears_every_moment_of_a_call_and_the_application_s_listener_updates_the_feedback() {
    let (server, browser, tab) = open(builder().build()).await;
    tab.wait_for("window.seen.includes('/push/open')").await;
    assert_eq!(seen(&tab).await, ["/push/open"]);

    tab.click(&by_id("bails-keep")).await;

    tab.wait_for("window.seen.includes('/ajax/call/done click bails-keep')")
        .await;
    assert_eq!(seen(&tab).await, moments("click", "bails-keep"));
    assert_eq!(tab.text(&by_id("bails-feedback")).await.trim(), "Kept.");
    assert_eq!(tab.eval::<Vec<String>>("window.added").await, ["Kept."]);
    let sent = server.wait_for_ajax(1).await;
    assert_eq!(sent[0].field("page"), Some("listeners"), "the subscriber's field");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_ajax_call_listener_an_element_names_cancels_its_calls_until_the_user_confirms() {
    let (server, browser, tab) = open(builder().build()).await;
    tab.wait_for("window.seen.includes('/push/open')").await;
    seen(&tab).await;

    tab.click(&by_id("bails-add")).await;

    tab.wait_for("window.seen.includes('/ajax/call/done click bails-add')")
        .await;
    assert_eq!(
        seen(&tab).await,
        [
            "/ajax/call/init click bails-add",
            "/ajax/call/before click bails-add",
            "confirm-add done bails-add",
            "/ajax/call/done click bails-add",
        ],
        "cancelled by the call listener's precondition, before the topic's"
    );
    assert!(server.ajax().is_empty(), "nothing sent: {:#?}", server.ajax());
    assert_eq!(tab.text(&by_id("bails-count")).await, "0");

    tab.run("window.confirmed = true").await;
    tab.click(&by_id("bails-add")).await;

    tab.wait_for("window.seen.includes('/ajax/call/done click bails-add')")
        .await;
    let mut confirmed = moments("click", "bails-add");
    confirmed.insert(confirmed.len() - 1, "confirm-add done bails-add".into());
    assert_eq!(seen(&tab).await, confirmed);
    assert_eq!(tab.text(&by_id("bails-count")).await, "1");
    assert_eq!(tab.text(&by_id("bails-feedback")).await.trim(), "Added 1.");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_s_script_hears_its_connection_and_the_messages_pushed_by_server_sent_events() {
    let app = builder().build();
    let (server, browser, tab) = open(app.clone()).await;
    tab.wait_for("window.seen.includes('/push/open')").await;
    server.wait_for_connections(1).await;

    app.pusher().send(NEWS, Push::new().message(json!({ "hi": "there" })));

    tab.wait_for("window.seen.includes('/push/message')").await;
    assert_eq!(seen(&tab).await, ["/push/open", "/push/message"]);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_page_s_script_hears_its_socket_its_messages_and_the_calls_sent_over_it() {
    let app = builder().websockets().build();
    let (server, browser, tab) = open(app.clone()).await;
    tab.wait_for("window.seen.includes('/websocket/open')").await;
    server.wait_for_sockets(1).await;

    app.pusher().send(NEWS, Push::new().message(json!({ "hi": "there" })));
    tab.wait_for("window.seen.includes('/websocket/message')").await;
    tab.click(&by_id("bails-keep")).await;

    tab.wait_for("window.seen.includes('/ajax/call/done click bails-keep')")
        .await;
    let mut heard = vec!["/websocket/open".to_owned(), "/websocket/message".to_owned()];
    heard.extend(moments("click", "bails-keep"));
    assert_eq!(seen(&tab).await, heard);
    assert_eq!(tab.text(&by_id("bails-feedback")).await.trim(), "Kept.");
    assert!(server.ajax().is_empty(), "the call went over the socket");
    browser.close().await;
}
