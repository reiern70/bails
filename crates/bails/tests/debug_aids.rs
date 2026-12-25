//! The development aids (#184): the client's log of the Ajax calls and the debug bar, which an application in
//! development mode asks for. Production never writes nor serves them, nor the components' paths, even when asked; the
//! bar shows sizes and the version only; and their script is a request as any other, which development answers only
//! from the machines near it (#272).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use bails::ajax::{AJAX_HEADER, DebugComponent, DebugRender};
use bails::app::PeerAddress;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();
const GROUP: Handle = Handle::new();

#[template("templates/debug_counter.html")]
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
        })
    }
}

fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<CounterPage>("/counter")
        .session::<Notes>()
        .mode(mode)
}

/// The `content` of the page's `<meta name="bails-debug">`, with the rest of its start tag; `None` without one.
fn debug_meta(html: &str) -> Option<&str> {
    let start = html.find("<meta name=\"bails-debug\"")?;
    let end = html[start..].find('>')?;
    Some(&html[start..start + end + 1])
}

/// The URL of the first `attribute` of the page that starts with `/_bails/debug-` and ends with `extension`.
fn debug_url(html: &str, attribute: &str, extension: &str) -> Option<String> {
    let prefix = format!("{attribute}=\"/_bails/debug-");
    let start = html.find(&prefix)? + attribute.len() + 2;
    let end = html[start..].find('"')?;
    let url = &html[start..start + end];
    url.ends_with(extension).then(|| url.to_owned())
}

/// The value of `name` in the start tag `tag`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!(" {name}=\"");
    let start = tag.find(&prefix)? + prefix.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

/// The URLs of the script and style sheet of the development aids, as a development application writes them.
async fn aids_urls() -> (String, String) {
    let mut tester = Tester::new(builder(Mode::Development).client_log(true).debug_bar(true).build());
    tester.start::<CounterPage>(()).await;
    let html = tester.html();
    (
        debug_url(html, "src", ".js").expect("the script of the aids"),
        debug_url(html, "href", ".css").expect("the style sheet of the bar"),
    )
}

#[tokio::test]
async fn development_writes_the_aids_it_asks_for_after_the_client() {
    let mut tester = Tester::new(builder(Mode::Development).client_log(true).debug_bar(true).build());

    tester.start::<CounterPage>(()).await;

    let html = tester.html().to_owned();
    let meta = debug_meta(&html).expect("the aids' meta");
    assert_eq!(attribute(meta, "content"), Some("log bar"), "{meta}");
    let state: usize = attribute(meta, "data-state").unwrap().parse().unwrap();
    assert!(state > 0, "{meta}");
    assert_eq!(attribute(meta, "data-session"), Some("0"), "{meta}");
    assert_eq!(attribute(meta, "data-version"), Some("0"), "{meta}");
    // The aids' script comes after the client's, which makes the `window.Bails` it listens to.
    let client = html.find(bails::ajax::client_url()).expect("the client's script");
    let script = debug_url(&html, "src", ".js").expect("the aids' script");
    assert!(client < html.find(&script).unwrap(), "{html}");
    let style = debug_url(&html, "href", ".css").expect("the bar's style sheet");
    assert!(
        html.contains(&format!("<link rel=\"stylesheet\" href=\"{style}\"")),
        "{html}"
    );

    let fetched = tester.fetch_url(script.clone()).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.content_type(), Some("text/javascript; charset=utf-8"));
    assert!(fetched.text().starts_with("/* Bails' development aids"));
    let fetched = tester.fetch_url(style).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.content_type(), Some("text/css; charset=utf-8"));
}

#[tokio::test]
async fn the_log_alone_writes_no_sizes_and_no_style_sheet() {
    let mut tester = Tester::new(builder(Mode::Development).client_log(true).build());

    tester.start::<CounterPage>(()).await;

    let html = tester.html().to_owned();
    assert_eq!(debug_meta(&html), Some("<meta name=\"bails-debug\" content=\"log\">"));
    assert!(debug_url(&html, "src", ".js").is_some(), "{html}");
    assert!(debug_url(&html, "href", ".css").is_none(), "{html}");
    let (_, style) = aids_urls().await;
    assert_eq!(tester.fetch_url(style).await.status(), StatusCode::NOT_FOUND);
    // Nor the sizes in an event's answer.
    tester.click("add").await;
    assert_eq!(tester.ajax_answer().expect("an Ajax answer").debug, None);
}

#[tokio::test]
async fn the_aids_are_off_by_default() {
    let mut tester = Tester::new(builder(Mode::Development).build());

    tester.start::<CounterPage>(()).await;

    tester
        .assert_not_contains("bails-debug")
        .assert_not_contains("/_bails/debug-");
    let (script, _) = aids_urls().await;
    assert_eq!(tester.fetch_url(script).await.status(), StatusCode::NOT_FOUND);
    tester.click("add").await;
    assert_eq!(tester.ajax_answer().expect("an Ajax answer").debug, None);
}

#[tokio::test]
async fn production_never_writes_nor_serves_the_aids_nor_the_paths_even_when_asked() {
    let (script, style) = aids_urls().await;
    let mut tester = Tester::new(builder(Mode::Production).client_log(true).debug_bar(true).build());

    tester.start::<CounterPage>(()).await;

    tester
        .assert_not_contains("bails-debug")
        .assert_not_contains("/_bails/debug-")
        .assert_not_contains("bails:path")
        .assert_not_contains("bails:");
    for url in [script, style] {
        assert_eq!(
            tester.fetch_url(url.clone()).await.status(),
            StatusCode::NOT_FOUND,
            "{url}"
        );
    }
    // The tester finds components by their paths, which production does not write: the event goes by hand.
    let answer = ajax_by_hand(
        builder(Mode::Production).client_log(true).debug_bar(true).build(),
        "add.click",
    )
    .await;
    assert!(answer.contains("\"updates\""), "{answer}");
    assert!(!answer.contains("\"debug\"") && !answer.contains("bails:"), "{answer}");
}

/// The JSON answer of `app` to `event`, sent by Ajax from its counter page, with the page's tokens, as the client does.
async fn ajax_by_hand(app: App, event: &str) -> String {
    let send = |request: http::request::Builder, body: String| {
        let mut app = app.clone();
        async move {
            let request = request
                .header(HOST, "app.test")
                .body(Full::new(Bytes::from(body)))
                .unwrap();
            let response = app.call(request).await.unwrap();
            let cookie = response
                .headers()
                .get(SET_COOKIE)
                .map(|cookie| cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
            let body = response.into_body().collect().await.unwrap().to_bytes();
            (cookie, String::from_utf8(body.to_vec()).unwrap())
        }
    };
    let (cookie, html) = send(Request::get("/counter"), String::new()).await;
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = html.find(&start).unwrap() + start.len();
        html[from..].split('"').next().unwrap().replace("&amp;", "&")
    };
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("bails-state", &meta("bails-state"))
        .append_pair("bails-token", &meta("bails-token"))
        .finish();
    let request = Request::post(format!("/counter?e={event}"))
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(ORIGIN, "http://app.test")
        .header(AJAX_HEADER, "1")
        .header(COOKIE, cookie.expect("the session's cookie"));
    send(request, body).await.1
}

#[tokio::test]
async fn development_writes_the_components_paths() {
    let mut tester = Tester::new(builder(Mode::Development).build());

    tester.start::<CounterPage>(()).await;
    tester.assert_contains("bails:path=\"count\"");
    tester.click("add").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(
        answer
            .updates
            .iter()
            .any(|update| update.html.contains("bails:path=\"count\"")),
        "{answer:?}"
    );
}

#[tokio::test]
async fn each_event_s_answer_tells_the_bar_the_page_s_sizes_and_version() {
    let mut tester = Tester::new(builder(Mode::Development).debug_bar(true).build());
    tester.start::<CounterPage>(()).await;

    tester.click("add").await;

    let sizes = tester.ajax_answer().and_then(|answer| answer.debug).expect("the sizes");
    assert!(sizes.state > 0, "{sizes:?}");
    assert_eq!((sizes.session, sizes.version), (0, 1));

    tester.click("remember").await;

    let after = tester.ajax_answer().and_then(|answer| answer.debug).expect("the sizes");
    // The note is the session's: the page's state is as it was, so its version is kept, not made anew (#218).
    assert_eq!(after.version, 1);
    // The note and its length, as the store keeps them: their size, never what they are.
    assert_eq!(after.session, "a note the session keeps".len() + 1);
    let json = serde_json::to_string(tester.ajax_answer().unwrap()).unwrap();
    assert!(!json.contains("a note"), "{json}");

    // The page's meta shows the same, when the page renders again.
    let url = tester.url().to_owned();
    tester.get(&url).await;
    let html = tester.html().to_owned();
    let meta = debug_meta(&html).expect("the aids' meta");
    assert_eq!(attribute(meta, "content"), Some("bar"));
    assert_eq!(attribute(meta, "data-version"), Some("1"), "{meta}");
    assert_eq!(
        attribute(meta, "data-session"),
        Some(after.session.to_string().as_str()),
        "{meta}"
    );
}

#[tokio::test]
async fn the_bar_shows_the_application_s_own_figures_renewed_with_each_event() {
    let asked = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&asked);
    let figures = move |mode| {
        let counted = Arc::clone(&counted);
        builder(mode)
            .debug_figure("queries", |_| "replaced")
            .debug_figure("<b>path</b>", |_| format!("\"{}\"", "é".repeat(300)))
            .debug_figure("queries", move |_| counted.fetch_add(1, Ordering::Relaxed) + 1)
    };
    let mut tester = Tester::new(figures(Mode::Development).debug_bar(true).build());
    tester.start::<CounterPage>(()).await;
    let html = tester.html().to_owned();
    let meta = debug_meta(&html).expect("the aids' meta");
    assert!(
        meta.contains("[{&quot;name&quot;:&quot;queries&quot;,&quot;value&quot;:&quot;1&quot;}"),
        "{meta}"
    );
    assert!(!html.contains("<b>path"), "{html}");

    tester.click("add").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.figures.len(), 2);
    assert_eq!(
        (answer.figures[0].name.as_str(), answer.figures[0].value.as_str()),
        ("queries", "2")
    );
    assert_eq!(answer.figures[1].value.chars().count(), 200);

    // Neither without the bar nor in production.
    let mut without = Tester::new(figures(Mode::Development).client_log(true).build());
    without.start::<CounterPage>(()).await;
    assert!(!without.html().contains("data-figures"));
    without.click("add").await;
    assert!(without.ajax_answer().expect("an Ajax answer").figures.is_empty());
    let mut production = Tester::new(figures(Mode::Production).debug_bar(true).build());
    production.start::<CounterPage>(()).await;
    assert!(!production.html().contains("queries"));
    assert_eq!(asked.load(Ordering::Relaxed), 2);
}

#[test]
#[should_panic(expected = "cannot name a figure of the debug bar")]
fn a_figure_has_a_name() {
    let _ = App::builder().debug_figure("", |_| 1);
}

/// The status of `app`'s answer to a `GET` of `url` from `peer`.
async fn from_peer(app: &App, url: &str, peer: &str) -> StatusCode {
    let request = Request::get(url)
        .extension(PeerAddress(peer.parse().unwrap()))
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = app.clone().call(request).await.unwrap();
    let status = response.status();
    response.into_body().collect().await.unwrap();
    status
}

#[tokio::test]
async fn development_serves_the_aids_only_to_the_machines_near_it() {
    let (script, style) = aids_urls().await;
    let app = builder(Mode::Development).client_log(true).debug_bar(true).build();

    for url in [&script, &style] {
        assert_eq!(from_peer(&app, url, "127.0.0.1:50000").await, StatusCode::OK, "{url}");
        assert_eq!(
            from_peer(&app, url, "192.168.1.20:50000").await,
            StatusCode::OK,
            "{url}"
        );
        for far in ["203.0.113.9:50000", "[2001:db8::7]:50000"] {
            assert_eq!(
                from_peer(&app, url, far).await,
                StatusCode::FORBIDDEN,
                "{url} from {far}"
            );
        }
    }
}

#[template("templates/debug_panel.html")]
struct PanelView;

struct PanelPage;

impl Page for PanelPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count(0))
    }

    fn build(_count: &Count) -> Box<dyn Component<Count>> {
        Box::new(PanelView {
            group: Container::new(panel_view::Group {
                secret: Label::new(|_: &Count| {
                    std::thread::sleep(Duration::from_millis(5));
                    "what the page shows"
                }),
                off: Link::new(|_: &mut Count, _| {}).enabled_when(|_: &Count| false),
            })
            .handle(GROUP),
            hidden: Label::new(|_: &Count| "x").visible_when(|_: &Count| false),
            reason: Label::new(|_: &Count| "x").visible_when(|_: &Count| false),
            beside: Label::new(|_: &Count| "x"),
            renew: Link::new(|_: &mut Count, cx| cx.add(&GROUP)),
        })
    }
}

fn panel_builder(mode: Mode) -> AppBuilder {
    App::builder().mount::<PanelPage>("/panel").mode(mode)
}

fn paths(render: &DebugRender) -> Vec<&str> {
    render
        .components
        .iter()
        .map(|component| component.path.as_str())
        .collect()
}

fn at<'a>(render: &'a DebugRender, path: &str) -> &'a DebugComponent {
    render
        .components
        .iter()
        .find(|component| component.path == path)
        .unwrap_or_else(|| panic!("no `{path}` in {render:?}"))
}

#[tokio::test]
async fn the_panel_tells_the_components_rendered_and_what_each_took() {
    let mut tester = Tester::new(panel_builder(Mode::Development).debug_bar(true).build());
    tester.start::<PanelPage>(()).await;
    let html = tester.html().to_owned();
    let json = attribute(debug_meta(&html).expect("the aids' meta"), "data-rendered")
        .expect("the components")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    assert!(!json.contains("what the page shows"), "{json}");
    let page: DebugRender = serde_json::from_str(&json).unwrap();

    assert_eq!(
        paths(&page),
        [
            "",
            "group",
            "group:secret",
            "group:off",
            "hidden",
            "reason",
            "beside",
            "renew"
        ]
    );
    assert_eq!(page.left_out, 0);
    assert!(
        at(&page, "").type_name.starts_with("debug_aids::PanelView<"),
        "{page:?}"
    );
    assert!(at(&page, "").location.ends_with("debug_panel.html"), "{page:?}");
    let secret = at(&page, "group:secret");
    assert!(secret.type_name.contains("Label"), "{secret:?}");
    assert!(secret.location.ends_with("debug_panel.html:5:23"), "{secret:?}");
    assert!(secret.visible && secret.enabled && secret.own >= 5000, "{secret:?}");
    let group = at(&page, "group");
    assert!(group.time >= secret.time && group.own < group.time, "{group:?}");
    assert!(at(&page, "").time >= group.time, "{page:?}");
    let off = at(&page, "group:off");
    assert!(off.visible && !off.enabled, "{off:?}");
    // Those of a hidden enclosure are not rendered, whatever their own rules say.
    for path in ["hidden", "reason", "beside"] {
        assert!(!at(&page, path).visible, "{path}: {page:?}");
    }

    // An event's answer tells those it rendered alone.
    tester.click("renew").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let rendered = answer.rendered.as_ref().expect("the components");
    assert_eq!(paths(rendered), ["group", "group:secret", "group:off"]);
    assert!(at(rendered, "group").time >= 5000, "{rendered:?}");
}

#[tokio::test]
async fn the_components_are_told_with_the_bar_alone_and_never_in_production() {
    for app in [
        panel_builder(Mode::Development).client_log(true).build(),
        panel_builder(Mode::Production).debug_bar(true).build(),
    ] {
        let mut tester = Tester::new(app);
        tester.start::<PanelPage>(()).await;
        tester
            .assert_not_contains("data-rendered")
            .assert_not_contains("debug_panel.html");
    }
    let mut tester = Tester::new(panel_builder(Mode::Development).client_log(true).build());
    tester.start::<PanelPage>(()).await;
    tester.click("renew").await;
    assert_eq!(tester.ajax_answer().expect("an Ajax answer").rendered, None);
}
