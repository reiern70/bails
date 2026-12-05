//! What an event logs on its own task (#176) is in the request's span: a test of its own, in a process of its own, as
//! `tracing` keeps whether a place logs at all for the whole process, which tests running beside it would race with.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use axum::http::{Request, StatusCode};
use bails::{App, Component, Label, Link, Page, PageContext, Result, template};
use bails_axum::RouterExt;
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use tower_http::trace::TraceLayer;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};
use tracing_core::span::Current;

#[template("axum/counter.html")]
struct ClickView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks;

/// A page whose click logs.
struct ClickPage;

impl Page for ClickPage {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks)
    }

    fn build(_state: &Clicks) -> Box<dyn Component<Clicks>> {
        Box::new(ClickView {
            count: Label::new(|_: &Clicks| 0),
            increment: Link::new(|_: &mut Clicks, _| tracing::info!("handled")),
        })
    }
}

/// An event logged: its message, and the name of the span it was logged in.
type Logged = (String, Option<&'static str>);

/// Notes each event logged.
#[derive(Clone, Default)]
struct Spans {
    spans: Arc<Mutex<Vec<&'static Metadata<'static>>>>,
    entered: Arc<Mutex<Vec<u64>>>,
    logged: Arc<Mutex<Vec<Logged>>>,
}

impl Spans {
    /// What the span `id` is.
    fn metadata(&self, id: u64) -> &'static Metadata<'static> {
        self.spans.lock().unwrap()[usize::try_from(id).unwrap() - 1]
    }
}

impl Subscriber for Spans {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &Attributes<'_>) -> Id {
        let mut spans = self.spans.lock().unwrap();
        spans.push(span.metadata());
        Id::from_u64(u64::try_from(spans.len()).unwrap())
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        let entered = self.entered.lock().unwrap().last().copied();
        let span = entered.map(|id| self.metadata(id).name());
        self.logged.lock().unwrap().push((message.0, span));
    }

    fn enter(&self, span: &Id) {
        self.entered.lock().unwrap().push(span.into_u64());
    }

    fn exit(&self, _span: &Id) {
        self.entered.lock().unwrap().pop();
    }

    fn current_span(&self) -> Current {
        let entered = self.entered.lock().unwrap().last().copied();
        match entered {
            Some(id) => Current::new(Id::from_u64(id), self.metadata(id)),
            None => Current::none(),
        }
    }
}

#[tokio::test]
async fn what_an_event_logs_on_its_task_is_in_the_requests_span() {
    let spans = Spans::default();
    let _guard = tracing::subscriber::set_default(spans.clone());
    let app = App::builder().mount::<ClickPage>("/click").build();
    let router = Router::new().bails(app).layer(TraceLayer::new_for_http());
    let page = router
        .clone()
        .oneshot(
            Request::get("/click")
                .header(HOST, "app.test")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let cookie = page.headers()[SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let page = String::from_utf8(page.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = page.find(&start).unwrap() + start.len();
        page[from..].split('"').next().unwrap().to_owned()
    };
    let form = form_urlencoded::Serializer::new(String::new())
        .extend_pairs([
            ("bails-state", meta("bails-state")),
            ("bails-token", meta("bails-token")),
        ])
        .finish();

    let answer = router
        .oneshot(
            Request::post("/click?e=increment.click")
                .header(HOST, "app.test")
                .header(ORIGIN, "http://app.test")
                .header(COOKIE, cookie)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    let logged = spans.logged.lock().unwrap().clone();
    assert!(logged.contains(&("handled".to_owned(), Some("request"))), "{logged:?}");
}
