//! What a page's `init` and `load` know of the page (#1861): its key, the one its events, its resources and the
//! listeners of its connections have, and what an event left for the next page the browser shows.

use std::sync::{Arc, Mutex};

use bails::lifecycle::{ConnectionEnd, ConnectionListener, PageConnection};
use bails::push::{PageKey, TopicOf};
use bails::state::SESSION_COOKIE;
use bails::{
    Answer, App, Component, ComponentExt, Constant, Container, DataPage, Handle, Label, Link, ListView, Loaded, Markup,
    Mode, PageContext, RenderContext, Resource, ResourceContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde_json::json;

const ROOM: TopicOf<()> = TopicOf::new("room");
const CODES: Handle = Handle::new();

/// A place, and the page key it saw.
type Seen = (&'static str, Option<PageKey>);

/// The page keys each place saw, in order.
#[derive(Clone, Default)]
struct Keys(Arc<Mutex<Vec<Seen>>>);

impl Keys {
    fn saw(&self, place: &'static str, key: Option<PageKey>) {
        self.0.lock().unwrap().push((place, key));
    }

    fn take(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

fn saw(place: &'static str, cx: &PageContext<'_>) {
    let keys = cx.extension::<Keys>().expect("the tester adds them");
    keys.saw(place, cx.page_key());
}

impl ConnectionListener for Keys {
    fn opened(&self, page: &PageConnection) {
        self.saw("connection", Some(page.page_key().clone()));
    }

    fn ended(&self, _page: &PageConnection, _end: ConnectionEnd) {}
}

#[template("templates/page_contexts.html")]
struct PageContextsView;

type View = Loaded<(), Vec<String>>;

/// Says the page's key while it renders.
struct Own;

impl Component<View> for Own {
    fn render(&self, markup: &Markup, page: &View, cx: &mut RenderContext<'_>) -> Result<()> {
        saw("render", cx.page_context().expect("a page renders"));
        cx.set_attribute("data-url", &cx.resource_url("own"));
        cx.render_element(markup, &(), page)
    }
}

struct RoomPage;

impl DataPage for RoomPage {
    type Params = ();
    type State = ();
    type Data = Vec<String>;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<()> {
        saw("init", cx);
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Vec<String>> {
        saw("load", cx);
        let left = cx.left_for_next_page("codes");
        Ok(left
            .iter()
            .filter_map(|code| code.as_str().map(str::to_owned))
            .collect())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PageContextsView {
            room: Own
                .subscribe_to(ROOM)
                .with_resource("own", |_params, _page: &mut View, cx| {
                    saw("resource", &cx.page_context());
                    Ok(Answer::text("ok"))
                }),
            codes: Container::new(page_contexts_view::Codes {
                code: ListView::new(
                    |page: &View| page.data().clone(),
                    |code: String| page_contexts_view::codes::Code {
                        text: Label::new(Constant(code)),
                    },
                ),
            })
            .handle(CODES),
            none: Container::empty().visible_when(|page: &View| page.data().is_empty()),
            make: Link::new(|_: &mut View, cx| {
                cx.leave_for_next_page("codes", json!("a1"));
                cx.leave_for_next_page("codes", json!("b2"));
            }),
            show: Link::new(|_: &mut View, cx| {
                cx.leave_for_next_page("codes", json!("c3"));
                cx.add(&CODES);
            }),
            away: Link::new(|_: &mut View, cx| {
                cx.leave_for_next_page("codes", json!("d4"));
                assert_eq!(cx.page_context().left_for_next_page("codes"), [json!("d4")]);
                cx.redirect::<RoomPage>(()).expect("the page is mounted");
            }),
            own: Link::new(|_: &mut View, cx| {
                let key = cx.page_key();
                assert_eq!(cx.page_context().page_key(), Some(key.clone()));
                cx.extension::<Keys>()
                    .expect("the tester adds them")
                    .saw("event", Some(key));
            }),
        })
    }
}

/// What a mounted resource, which is of no page, sees.
struct Report;

impl Resource for Report {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        saw("mounted", &cx.page_context());
        Ok(Answer::text("ok"))
    }
}

fn app(keys: &Keys) -> App {
    App::builder()
        .mount::<RoomPage>("/room")
        .mount_resource::<Report>("/report")
        .connection_listener(keys.clone())
        .mode(Mode::Development)
        .build()
}

async fn opened(app: &App, keys: &Keys) -> Tester {
    let mut tester = Tester::new(app.clone()).with_extension(keys.clone());
    tester.start::<RoomPage>(()).await;
    tester
}

#[tokio::test]
async fn a_page_has_one_key_in_its_init_its_load_its_events_and_its_connection() {
    let keys = Keys::default();
    let app = app(&keys);
    let mut ana = opened(&app, &keys).await;
    ana.connect().await;
    ana.click("own").await;
    let url = ana.element("room").unwrap().attribute("data-url").unwrap().to_owned();
    assert_eq!(ana.fetch_url(url).await.status(), StatusCode::OK);

    let seen = keys.take();
    let own = seen[0].1.clone().expect("a page has a key");
    for place in ["init", "load", "render", "connection", "event", "resource"] {
        assert!(seen.iter().any(|(at, _)| *at == place), "nothing seen in {place}");
    }
    for (place, key) in seen {
        assert_eq!(key.as_ref(), Some(&own), "in {place}");
    }

    ana.fetch::<Report>(()).await;
    assert_eq!(keys.take(), [("mounted", None)]);

    // Another tab of the same browser is another page.
    let mut tab = Tester::new(app.clone()).with_extension(keys.clone());
    tab.set_cookie(SESSION_COOKIE, ana.cookie(SESSION_COOKIE).unwrap());
    tab.start::<RoomPage>(()).await;
    assert_ne!(keys.take()[0].1, Some(own));
}

#[tokio::test]
async fn a_page_loads_what_an_event_left_for_it_once() {
    for javascript in [true, false] {
        let keys = Keys::default();
        let mut tester = opened(&app(&keys), &keys).await;
        tester.set_javascript(javascript);
        tester.assert_text("codes", "").assert_visible("none");

        tester.click("make").await;
        tester
            .assert_text("codes:code:a1:text", "a1")
            .assert_text("codes:code:b2:text", "b2")
            .assert_invisible("none");
        tester.reload().await;
        tester.assert_text("codes", "").assert_visible("none");
    }
}

#[tokio::test]
async fn an_ajax_answer_that_updates_the_page_takes_what_its_load_read() {
    let keys = Keys::default();
    let mut tester = opened(&app(&keys), &keys).await;
    tester.click("show").await;
    tester.assert_updated(&CODES).assert_text("codes:code:c3:text", "c3");
    tester.reload().await;
    tester.assert_text("codes", "");
}

#[tokio::test]
async fn an_answer_that_goes_elsewhere_leaves_what_was_read_for_the_page_there() {
    let keys = Keys::default();
    let mut tester = opened(&app(&keys), &keys).await;
    tester.click("away").await;
    tester.assert_text("codes:code:d4:text", "d4");
    tester.reload().await;
    tester.assert_text("codes", "");
}
