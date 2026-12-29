//! The statistics of the requests (#184): what each route's requests of each kind took, the requests of the last
//! minute, the slowest requests, the largest states and the live sessions, counted on this server, read as a copy, and
//! naming routes as they are mounted and kinds of requests, never a URL, a query, a session's id or a token.

use bails::state::SESSION_COOKIE;
use bails::stats::{RequestKind, RequestStats, StatsSnapshot};
use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Resource,
    ResourceContext, Result, template,
};
use bails_test::{Tester, without_renders};
use bytes::Bytes;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("templates/stats_counter.html")]
struct CounterView;

#[derive(Serialize, Deserialize)]
struct Count(u32);

/// What the session keeps: a note the page writes.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Notes(String);

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count(0))
    }

    fn build(_count: &Count) -> Box<dyn Component<Count>> {
        Box::new(CounterView {
            count: Label::new(|count: &Count| count.0).handle(COUNT),
            add: Link::new(|count: &mut Count, cx| {
                count.0 += 1;
                cx.add(&COUNT);
            }),
            remember: Link::new(|_count: &mut Count, cx| {
                let noted = cx
                    .session::<Notes>()
                    .map(|mut notes| notes.0 = "a note the session keeps".to_owned());
                if let Err(error) = noted {
                    cx.fail(error);
                }
                cx.add(&COUNT);
            }),
            leave: Link::new(|_count: &mut Count, cx| cx.end_session()),
        })
    }
}

/// The photo of a number.
struct Photo;

#[derive(Serialize, Deserialize)]
struct PhotoParams {
    number: u32,
}

impl Resource for Photo {
    type Params = PhotoParams;

    async fn respond(params: PhotoParams, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::bytes("image/png", Bytes::from(params.number.to_string())))
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount_resource::<Photo>("/photos/{number}")
        .session::<Notes>()
        .mode(Mode::Development)
}

/// What `snapshot` counted of the requests of `kind` of `route`: how many, and how many failed on the server.
fn counted(snapshot: &StatsSnapshot, kind: RequestKind, route: Option<&str>) -> Option<(u64, u64)> {
    snapshot
        .routes()
        .iter()
        .find(|stats| stats.kind() == kind && stats.route() == route)
        .map(|stats| (stats.count(), stats.server_errors()))
}

#[tokio::test]
async fn an_application_counts_its_requests_only_when_asked() {
    let app = builder().build();
    let mut tester = Tester::new(app.clone());

    tester.start::<CounterPage>(()).await;

    assert!(app.request_stats().is_none());
}

#[tokio::test]
async fn each_route_and_kind_of_request_is_counted_with_the_largest_states() {
    let stats = RequestStats::new();
    let app = builder().request_stats(stats.clone()).build();
    let mut tester = Tester::new(app.clone());

    tester.start::<CounterPage>(()).await;
    tester.click("add").await;
    tester.click("add").await;
    let fetched = tester.fetch_url(bails::ajax::client_url()).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    let fetched = tester.fetch_url("/photos/7").await;
    assert_eq!(fetched.status(), StatusCode::OK);
    tester.get("/nowhere").await.assert_status(StatusCode::NOT_FOUND);

    let snapshot = app.request_stats().expect("the application counts its requests");
    assert_eq!(counted(&snapshot, RequestKind::Page, Some("/counter")), Some((1, 0)));
    assert_eq!(counted(&snapshot, RequestKind::Event, Some("/counter")), Some((2, 0)));
    assert_eq!(counted(&snapshot, RequestKind::Asset, None), Some((1, 0)));
    assert_eq!(
        counted(&snapshot, RequestKind::Resource, Some("/photos/{number}")),
        Some((1, 0))
    );
    assert_eq!(counted(&snapshot, RequestKind::NotFound, None), Some((1, 0)));
    assert_eq!(snapshot.requests(), 6);
    assert_eq!(
        snapshot.per_second().iter().map(|&count| u64::from(count)).sum::<u64>(),
        6
    );
    assert_eq!(snapshot.slowest().len(), 6);
    assert!(
        snapshot
            .slowest()
            .windows(2)
            .all(|two| two[0].duration() >= two[1].duration())
    );
    let largest = snapshot.largest_states();
    assert_eq!(largest.len(), 1, "{largest:?}");
    assert_eq!(largest[0].route(), "/counter");
    assert!(largest[0].bytes() > 0);
    // A clone of the statistics reads the same.
    assert_eq!(stats.snapshot().requests(), 6);
}

#[tokio::test]
async fn the_live_sessions_are_those_started_that_have_not_ended() {
    let app = builder().request_stats(RequestStats::new()).build();
    let live = |app: &App| app.request_stats().unwrap().live_sessions();
    let mut first = Tester::new(app.clone());
    let mut second = Tester::new(app.clone());

    first.start::<CounterPage>(()).await;
    assert_eq!(live(&app), 0, "a visit that keeps nothing starts no session");
    first.click("remember").await;
    second.start::<CounterPage>(()).await;
    second.click("remember").await;
    assert_eq!(live(&app), 2);

    first.click("leave").await;

    assert_eq!(live(&app), 1);
}

#[tokio::test]
async fn the_statistics_name_no_url_query_session_or_token() {
    let app = builder().request_stats(RequestStats::new()).build();
    let mut tester = Tester::new(app.clone());
    tester.start::<CounterPage>(()).await;
    tester.click("remember").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let url = format!("/counter?s={}", without_renders(answer.state.as_deref().unwrap()));
    tester.get(&url).await;
    tester.get("/nowhere/hunter2?token=hunter3").await;
    tester.fetch_url("/photos/7?secret=hunter4").await;

    let written = format!("{:?}", app.request_stats().unwrap());

    let state = url.split("s=").nth(1).expect("the version's token");
    for secret in ["hunter2", "hunter3", "hunter4", "nowhere", "?", "s=", state, "a note"] {
        assert!(!written.contains(secret), "{secret} in {written}");
    }
    let session = tester.session_id().expect("the session's id");
    assert!(!written.contains(session.as_str()), "the session's id in {written}");
    let cookie = tester.cookie(SESSION_COOKIE).expect("the session's cookie");
    assert!(!written.contains(cookie), "the session's cookie in {written}");
}
