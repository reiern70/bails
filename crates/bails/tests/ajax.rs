//! Ajax on the server side (#10): a handler that adds components is answered with just them, each rendered alone from
//! the changed state as it renders within the page; Ajax behaviors on any component; the focus and the calls; hidden
//! components and their placeholders; what cannot be updated; and the same events without JavaScript.
//!
//! What a user does is driven with the tester (#8), which sends the events by Ajax and applies the answers as the
//! JavaScript client does. The JSON of the protocol, and the fields that only the client sends, go through requests
//! built by hand.

use bails::ajax::{AJAX_HEADER, Call, Update};
use bails::{
    AjaxResponse, Answer, App, Children, Component, ComponentExt, Constant, Container, Handle, Label, Link, ListView,
    Markup, Mode, Page, PageContext, RenderContext, RepeatingView, Resource, ResourceContext, Result, template,
};
use bails_test::{StatusCode, Tester, without_answer_bytes, without_renders};
use bytes::Bytes;
use http::Request;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_service::Service;

const COUNT: Handle = Handle::new();
const FOUND: Handle = Handle::new();
const LIST: Handle = Handle::new();
const PANEL: Handle = Handle::new();
const PANEL_NOTE: Handle = Handle::new();
const PHOTO: Handle = Handle::new();
const WARNING: Handle = Handle::new();

// The page.

#[template("templates/ajax.html")]
struct AjaxView;

#[derive(Debug, Serialize, Deserialize)]
struct BoardParams {
    /// The path the link `broken` adds.
    broken: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Board {
    clicks: u32,
    count: u32,
    panel: bool,
    items: Vec<String>,
    query: String,
    books: Vec<String>,
    broken: String,
}

/// The photo of a number, a resource (#26).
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

/// A link to the photo of the count.
struct PhotoLink;

impl Component<Board> for PhotoLink {
    fn render(&self, markup: &Markup, board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.url_of_resource::<Photo>(&PhotoParams { number: board.count })?;
        cx.set_attribute("href", &url);
        cx.render_element(markup, &() as &dyn Children<Board>, board)
    }
}

struct BoardPage;

impl Page for BoardPage {
    type Params = BoardParams;
    type State = Board;

    async fn init(params: BoardParams, _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board {
            clicks: 0,
            count: 0,
            panel: true,
            items: vec!["apple".into(), "pear".into()],
            query: String::new(),
            books: vec!["alpha".into(), "gamma".into()],
            broken: params.broken.unwrap_or_default(),
        })
    }

    fn build(state: &Board) -> Box<dyn Component<Board>> {
        Box::new(AjaxView {
            title: Label::new(|board: &Board| format!("Clicked the title {} times", board.clicks))
                .on("click", |board: &mut Board, _| board.clicks += 1),
            count: Label::new(|board: &Board| board.count).handle(COUNT),
            photo: PhotoLink.handle(PHOTO),
            increment: Link::new(|board: &mut Board, cx| {
                board.count += 1;
                for component in [&COUNT, &PHOTO, &WARNING, &PANEL_NOTE] {
                    cx.add(component);
                }
                cx.add_inside(&PANEL, "more");
            }),
            reload: Link::new(|board: &mut Board, _| board.count += 10),
            reset: Container::empty().on("dblclick", |board: &mut Board, cx| {
                board.count = 0;
                cx.add(&COUNT);
                cx.add(&PHOTO);
                cx.add(&WARNING);
                cx.focus_path("search");
                cx.call("highlight", vec![json!("bails-count"), json!(300)]);
                cx.call("scrollToTop", Vec::new());
            }),
            warning: Container::empty()
                .visible_when(|board: &Board| board.count >= 2)
                .with_placeholder()
                .handle(WARNING),
            toggle: Link::new(|board: &mut Board, cx| {
                board.panel = !board.panel;
                cx.add(&PANEL_NOTE);
                cx.add(&PANEL);
                cx.add(&PANEL);
            }),
            panel: Container::new(ajax_view::Panel {
                note: Label::new(|board: &Board| format!("Note {}", board.count)).handle(PANEL_NOTE),
                more: Link::new(|board: &mut Board, cx| {
                    board.count += 1;
                    cx.add(&COUNT);
                })
                .with_markup_id(),
            })
            .visible_when(|board: &Board| board.panel)
            .enabled_when(|board: &Board| board.count < 3)
            .handle(PANEL),
            list: Container::new(ajax_view::List {
                items: ListView::new(
                    |board: &Board| board.items.clone(),
                    |key: String| ajax_view::list::Items {
                        name: Label::new(Constant(key.clone())),
                        remove: Link::new(move |board: &mut Board, cx| {
                            board.items.retain(|item| *item != key);
                            cx.add(&LIST);
                        }),
                    },
                ),
            })
            .handle(LIST),
            shelf: Container::new(ajax_view::Shelf {
                books: state.books.iter().fold(RepeatingView::new(), |books, book| {
                    books.child(book.clone(), Label::new(Constant(book.clone())).with_markup_id())
                }),
            })
            .with_markup_id(),
            shelve: Link::new(|board: &mut Board, cx| {
                board.books.insert(1, "beta".into());
                cx.insert_path("shelf:books:beta", "shelf", Some("shelf:books:gamma"));
            }),
            append: Link::new(|board: &mut Board, cx| {
                board.books.push("omega".into());
                cx.insert_path("shelf:books:omega", "shelf", None);
            }),
            search: Container::empty().on("input", |board: &mut Board, cx| {
                board.query = cx.params().get("q").unwrap_or_default().to_owned();
                cx.add(&FOUND);
            }),
            found: Label::new(|board: &Board| format!("Looking for {:?}", board.query)).handle(FOUND),
            broken: Link::new(|board: &mut Board, cx| cx.add_path(&board.broken)),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Photo>("/photos/{number}")
        .mode(Mode::Development)
        .build()
}

async fn board(broken: Option<&str>) -> Tester {
    let mut tester = Tester::new(app());
    tester
        .start::<BoardPage>(BoardParams {
            broken: broken.map(str::to_owned),
        })
        .await;
    tester
}

/// The ids of the elements the last Ajax answer updates.
fn updated(tester: &Tester) -> Vec<String> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.updates.iter().map(|update| update.id.clone()).collect()
}

/// The state token of the page's URL, `/board?s=<token>`.
fn token(url: &str) -> &str {
    url.strip_prefix("/board?s=")
        .unwrap_or_else(|| panic!("{url} names no version"))
}

// The tests.

#[tokio::test]
async fn a_click_that_adds_components_updates_just_them() {
    let mut tester = board(None).await;
    let first = tester.url().to_owned();

    tester.click("increment").await;

    tester
        .assert_text("count", "1")
        .assert_text("panel:note", "Note 1")
        .assert_invisible("warning")
        .assert_updated("count")
        .assert_attribute("photo", "href", "/photos/1")
        .assert_updated("warning")
        .assert_updated("panel:note")
        .assert_updated("panel:more")
        .assert_not_updated("increment")
        .assert_not_updated("title");
    assert_eq!(
        updated(&tester),
        [
            "bails-count",
            "bails-photo",
            "bails-warning",
            "bails-panel:note",
            "bails-panel:more"
        ]
    );
    let answer = tester.ajax_answer().unwrap().clone();
    let url = tester.url().to_owned();
    assert_ne!(url, first, "the page is at its new version");
    assert_eq!(answer.url.as_deref(), Some(url.as_str()));
    // The events bring the new version's token with the render's id (#176), which the address bar does not show.
    assert_eq!(
        answer.state.as_deref().map(without_renders),
        Some(token(&url).to_owned())
    );
    assert_eq!((answer.focus, answer.append, answer.redirect), (None, vec![], None));
    tester.assert_contains(&format!("<meta name=\"bails-state\" content=\"{}~", token(&url)));

    // The next event goes with the new version's state, and a component shown by an update can be updated again.
    tester.click("increment").await;
    tester.assert_text("count", "2").assert_visible("warning");

    // The page with its updates is the page of the version, as its full render shows it, but for its render's id (#176).
    let applied = without_answer_bytes(tester.html());
    tester.reload().await;
    assert_eq!(without_answer_bytes(tester.html()), applied);

    tester.get(&first).await.assert_text("count", "0");
}

#[tokio::test]
async fn the_same_click_without_javascript_loads_the_new_version() {
    let mut tester = board(None).await;
    let first = tester.url().to_owned();

    tester.set_javascript(false).click("increment").await;

    tester.assert_text("count", "1").assert_text("panel:note", "Note 1");
    assert!(tester.ajax_answer().is_none());
    assert_ne!(tester.url(), first);
    token(tester.url());
}

#[tokio::test]
async fn a_handler_that_adds_nothing_sends_the_browser_to_the_new_version() {
    let mut tester = board(None).await;

    tester.click("reload").await;

    tester.assert_status(StatusCode::OK).assert_text("count", "10");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.redirect.as_deref(), Some(tester.url()));
    assert!(answer.updates.is_empty() && answer.state.is_none());
    token(tester.url());
}

#[tokio::test]
#[should_panic(expected = "the last step's Ajax answer loaded the page whole")]
async fn an_answer_that_loads_the_page_whole_updates_no_component() {
    let mut tester = board(None).await;

    tester.click("reload").await;

    tester.assert_updated("count");
}

#[tokio::test]
async fn an_ajax_behavior_keeps_the_page_and_updates_what_it_adds() {
    let mut tester = board(None).await;
    tester
        .assert_attribute("title", "data-bails-on-click", "/board?e=title.click")
        .assert_no_attribute("title", "href")
        .assert_attribute("reset", "data-bails-on-dblclick", "/board?e=reset.dblclick")
        .assert_attribute("search", "data-bails-on-input", "/board?e=search.input");

    tester.click("title").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.updates.is_empty() && answer.redirect.is_none());
    assert_eq!(answer.url.as_deref(), Some(tester.url()));
    tester.assert_text("title", "Clicked the title 0 times");
    tester.reload().await.assert_text("title", "Clicked the title 1 times");

    tester.click("increment").await;
    tester.click("increment").await;
    tester.fire("reset", "dblclick").await;

    tester
        .assert_text("count", "0")
        .assert_invisible("warning")
        .assert_updated("warning")
        .assert_focus("search");
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.focus.as_deref(), Some("search"), "the template's own id");
    assert_eq!(
        answer.append,
        [
            Call {
                name: "highlight".into(),
                args: vec![json!("bails-count"), json!(300)],
            },
            Call {
                name: "scrollToTop".into(),
                args: vec![],
            },
        ]
    );
}

#[tokio::test]
async fn hiding_a_component_leaves_its_placeholder_to_show_it_again() {
    let mut tester = board(None).await;

    tester.click("toggle").await;

    tester.assert_invisible("panel").assert_updated("panel");
    assert_eq!(updated(&tester), ["bails-panel"], "the panel once, its note within it");
    tester.assert_contains("<template id=\"bails-panel\" data-bails-placeholder bails:path=\"panel\"></template>");

    tester.click("increment").await;
    assert_eq!(
        updated(&tester),
        ["bails-count", "bails-photo", "bails-warning"],
        "the hidden panel's note and link are left out"
    );

    tester.click("toggle").await;
    tester
        .assert_visible("panel")
        .assert_text("panel:note", "Note 1")
        .assert_event_url("panel:more", "click", "/board?e=panel:more.click");
    let href = tester
        .element("panel:more")
        .unwrap()
        .attribute("href")
        .unwrap()
        .to_owned();
    let version = format!("/board?s={}&e=panel:more.click~", token(tester.url()));
    assert!(without_renders(&href).starts_with(&version), "{href}");
}

#[tokio::test]
async fn a_component_renders_alone_as_within_the_page() {
    let mut tester = board(None).await;
    for _ in 0..3 {
        tester.click("increment").await;
    }

    // The panel is disabled now, and its link, rendered alone, shows it.
    tester
        .assert_attribute("panel:more", "aria-disabled", "true")
        .assert_no_attribute("panel:more", "href")
        .assert_no_attribute("panel:more", "data-bails-on-click");
    // Each render has an id of its own (#176), which the page's events bring.
    let applied = without_answer_bytes(tester.html());
    tester.reload().await;
    assert_eq!(without_answer_bytes(tester.html()), applied);
}

#[tokio::test]
async fn a_list_is_updated_through_a_component_around_it() {
    let mut tester = board(None).await;

    tester.click("list:items:apple:remove").await;

    tester
        .assert_updated("list")
        .assert_updated("list:items:pear:name")
        .assert_invisible("list:items:apple")
        .assert_text("list:items:pear:name", "pear");
    assert_eq!(updated(&tester), ["bails-list"]);
}

#[tokio::test]
async fn a_component_the_page_lacks_goes_where_its_handler_places_it() {
    let mut tester = board(None).await;

    tester.click("shelve").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    let place = answer.updates[0].place.as_ref().expect("a place");
    assert_eq!(answer.updates[0].id, "bails-shelf:books:beta");
    assert_eq!(place.into, "bails-shelf");
    assert_eq!(place.before.as_deref(), Some("bails-shelf:books:gamma"));
    assert!(
        serde_json::to_string(answer)
            .expect("JSON")
            .contains(r#""place":{"into":"bails-shelf","before":"bails-shelf:books:gamma"}"#)
    );
    tester.assert_text("shelf:books:beta", "beta");
    let body = tester.html();
    let order = ["alpha", "beta", "gamma"].map(|book| body.find(&format!(">{book}</li>")).expect(book));
    assert!(order.is_sorted(), "{body}");

    tester.click("append").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    let place = answer.updates[0].place.as_ref().expect("a place");
    assert_eq!((place.into.as_str(), place.before.as_deref()), ("bails-shelf", None));
    let body = tester.html();
    let order = ["gamma", "omega", "</ol>"].map(|end| body.find(end).expect(end));
    assert!(order.is_sorted(), "{body}");

    tester.click("increment").await;

    assert!(
        tester
            .ajax_answer()
            .expect("an Ajax answer")
            .updates
            .iter()
            .all(|update| update.place.is_none()),
        "an update the page has goes in place"
    );
}

#[tokio::test]
async fn what_cannot_be_updated_is_an_error_that_names_it() {
    let cases = [
        (
            "list:items",
            "the component at `list:items` writes no element of its own, so Ajax cannot update it",
        ),
        (
            "nowhere",
            "the Ajax answer names `nowhere`, but there is no component there",
        ),
        ("list::items", "invalid component path `list::items`"),
    ];
    for (path, message) in cases {
        let mut tester = board(Some(path)).await;

        tester.click("broken").await;

        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(message);
        assert!(tester.ajax_answer().is_none());
    }
}

#[tokio::test]
async fn adding_the_page_itself_loads_it_whole() {
    let mut tester = board(Some("")).await;

    tester.click("broken").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.redirect.as_deref(), Some(tester.url()));
    assert!(answer.updates.is_empty());
    assert!(tester.url().starts_with("/board?broken=&s="), "{}", tester.url());
}

// The protocol, by hand.

/// A browser that keeps its session cookie.
struct Browser {
    app: App,
    cookie: Option<String>,
}

impl Browser {
    async fn send(&mut self, request: http::request::Builder, body: String) -> (StatusCode, String, String) {
        let mut request = request.header(HOST, "app.test");
        if let Some(cookie) = &self.cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = self
            .app
            .call(request.body(Full::new(Bytes::from(body))).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        if let Some(cookie) = parts.headers.get(SET_COOKIE) {
            self.cookie = Some(cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let kind = parts
            .headers
            .get(CONTENT_TYPE)
            .map(|value| value.to_str().unwrap().to_owned())
            .unwrap_or_default();
        let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
        (parts.status, kind, body)
    }

    /// Sends `event` by Ajax from the page `html`, with its tokens and `fields`, as the client does.
    async fn ajax(&mut self, html: &str, event: &str, fields: &[(&str, &str)]) -> (StatusCode, String, String) {
        let meta = |name: &str| {
            let start = format!("<meta name=\"{name}\" content=\"");
            let from = html.find(&start).unwrap() + start.len();
            html[from..].split('"').next().unwrap().replace("&amp;", "&")
        };
        let (state, token) = (meta("bails-state"), meta("bails-token"));
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &state)
            .append_pair("bails-token", &token)
            .extend_pairs(fields)
            .finish();
        let request = Request::post(format!("/board?e={event}"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test")
            .header(AJAX_HEADER, "1");
        self.send(request, body).await
    }
}

#[tokio::test]
async fn an_input_brings_the_controls_value_and_its_answer_is_json() {
    let mut browser = Browser {
        app: app(),
        cookie: None,
    };
    let (_, _, page) = browser.send(Request::get("/board"), String::new()).await;

    let (status, kind, body) = browser.ajax(&page, "search.input", &[("q", "pears & plums")]).await;

    assert_eq!((status, kind.as_str()), (StatusCode::OK, "application/json"));
    let answer: AjaxResponse = serde_json::from_str(&body).unwrap();
    let state = answer.state.clone().expect("the new version's state");
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        json!({
            "v": 1,
            "state": state,
            "url": format!("/board?s={}", without_renders(&state)),
            "updates": [{
                "id": "bails-found",
                "html": format!("<p bails:id=\"found\" id=\"bails-found\" bails:path=\"found\" bails:handle=\"{}\">Looking for &quot;pears &amp; plums&quot;</p>", FOUND.name()),
            }],
        })
    );
    assert_eq!(
        answer.updates,
        [Update {
            id: "bails-found".into(),
            html: format!(
                "<p bails:id=\"found\" id=\"bails-found\" bails:path=\"found\" bails:handle=\"{}\">Looking for &quot;pears &amp; plums&quot;</p>",
                FOUND.name()
            ),
            place: None,
        }]
    );
}

#[tokio::test]
async fn in_production_the_updates_have_no_bails_attributes() {
    let app = App::builder()
        .mount::<BoardPage>("/board")
        .mount_resource::<Photo>("/photos/{number}")
        .build();
    let mut browser = Browser { app, cookie: None };
    let (_, _, page) = browser.send(Request::get("/board"), String::new()).await;

    let (_, _, body) = browser.ajax(&page, "increment.click", &[]).await;

    let answer: AjaxResponse = serde_json::from_str(&body).unwrap();
    assert_eq!(
        answer.updates[0],
        Update {
            id: "bails-count".into(),
            html: "<span class=\"count\" id=\"bails-count\">1</span>".into(),
            place: None,
        }
    );
    assert_eq!(
        answer.updates[2].html,
        "<template id=\"bails-warning\" data-bails-placeholder></template>"
    );
}
