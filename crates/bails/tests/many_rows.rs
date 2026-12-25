//! An Ajax answer that updates many rows goes over their list once (#1012), with the updates in the order the handler
//! added them; in production, many components without an id update the one around them once (#1113).

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::ajax::AJAX_HEADER;
use bails::{
    AjaxResponse, App, Component, ComponentExt, Constant, Container, Label, Link, ListView, Mode, Page, PageContext,
    RepeatingView, Result, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::Request;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/many_rows.html")]
struct ManyRowsView;

const ROWS: u32 = 50;

/// How many times the list gave its keys since the handler ran, for each test.
static READ: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

#[derive(Serialize, Deserialize)]
struct Board {
    changes: u32,
    /// The paths the handler adds.
    added: Vec<String>,
    counter: usize,
}

struct ManyRowsPage;

impl Page for ManyRowsPage {
    type Params = Vec<(String, String)>;
    type State = Board;

    async fn init(params: Self::Params, _cx: &PageContext<'_>) -> Result<Board> {
        let counter = usize::from(params.iter().any(|(name, _)| name == "production"));
        Ok(Board {
            changes: 0,
            added: params
                .into_iter()
                .filter(|(name, _)| name == "add")
                .map(|(_, path)| path)
                .collect(),
            counter,
        })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(ManyRowsView {
            change: Link::new(|board: &mut Board, cx| {
                board.changes += 1;
                for path in &board.added {
                    cx.add_path(path);
                }
                READ[board.counter].store(0, Ordering::SeqCst);
            }),
            board: Container::new(many_rows_view::Board {
                rows: ListView::new(
                    |board: &Board| {
                        READ[board.counter].fetch_add(1, Ordering::SeqCst);
                        (0..ROWS).collect()
                    },
                    |row: u32| many_rows_view::board::Rows {
                        name: Label::new(move |board: &Board| format!("{row} at {}", board.changes)).with_markup_id(),
                        note: Label::new(Constant(format!("note {row}"))).with_markup_id(),
                    },
                ),
                marks: (0..ROWS).fold(RepeatingView::new(), |marks, mark| {
                    marks.child(format!("m{mark}"), Label::new(Constant(mark)).with_markup_id())
                }),
                plain: (0..ROWS).fold(RepeatingView::new(), |plain, mark| {
                    plain.child(format!("p{mark}"), Label::new(Constant(format!("plain {mark}"))))
                }),
            })
            .with_markup_id(),
        })
    }
}

/// The ids and the HTML of the updates of the answer that adds `paths`.
async fn updates(paths: &[String]) -> Vec<(String, String)> {
    let app = App::builder()
        .mount::<ManyRowsPage>("/rows")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    let params = paths.iter().map(|path| ("add".to_owned(), path.clone())).collect();
    tester.start::<ManyRowsPage>(params).await;
    tester.click("change").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer
        .updates
        .iter()
        .map(|update| (update.id.clone(), update.html.clone()))
        .collect()
}

#[tokio::test]
async fn many_rows_update_in_one_pass_over_their_list_in_the_order_added() {
    let one = updates(&["board:rows:7:name".to_owned()]).await;
    let read_for_one = READ[0].load(Ordering::SeqCst);
    assert_eq!(one.len(), 1);
    assert!(one[0].1.contains("7 at 1"), "{}", one[0].1);

    let mut paths = Vec::new();
    for row in (0..ROWS).rev() {
        paths.push(format!("board:rows:{row}:name"));
        paths.push(format!("board:marks:m{row}"));
        paths.push(format!("board:rows:{row}:note"));
    }
    let many = updates(&paths).await;

    assert_eq!(READ[0].load(Ordering::SeqCst), read_for_one);
    let ids: Vec<&str> = many.iter().map(|(id, _)| id.as_str()).collect();
    let expected: Vec<String> = paths.iter().map(|path| format!("bails-{path}")).collect();
    assert_eq!(ids, expected);
    for (row, updates) in (0..ROWS).rev().zip(many.chunks(3)) {
        assert!(updates[0].1.contains(&format!(">{row} at 1<")), "{}", updates[0].1);
        assert!(updates[1].1.contains(&format!(">{row}<")), "{}", updates[1].1);
        assert!(updates[2].1.contains(&format!(">note {row}<")), "{}", updates[2].1);
    }
}

/// As [`updates`], in production, where the tester finds no components: the requests go as a browser sends them.
async fn updates_in_production(paths: &[String]) -> Vec<(String, String)> {
    let mut app = App::builder()
        .mount::<ManyRowsPage>("/rows")
        .mode(Mode::Production)
        .build();
    let mut query = form_urlencoded::Serializer::new(String::new());
    for path in paths {
        query.append_pair("add", path);
    }
    let query = query.append_pair("production", "").finish();
    let (cookie, page) = send(&mut app, Request::get(format!("/rows?{query}")), String::new()).await;
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let from = page.find(&start).expect("the meta") + start.len();
        page[from..].split('"').next().unwrap().replace("&amp;", "&")
    };
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("bails-state", &meta("bails-state"))
        .append_pair("bails-token", &meta("bails-token"))
        .finish();
    let mut request = Request::post("/rows?e=change.click")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(ORIGIN, "http://app.test")
        .header(AJAX_HEADER, "1");
    if let Some(cookie) = cookie {
        request = request.header(COOKIE, cookie);
    }
    let (_, answer) = send(&mut app, request, body).await;
    let answer: AjaxResponse = serde_json::from_str(&answer).expect("an Ajax answer");
    answer
        .updates
        .into_iter()
        .map(|update| (update.id, update.html))
        .collect()
}

/// Sends `request` with `body` to `app`: the cookie it sets and the body of its response.
async fn send(app: &mut App, request: http::request::Builder, body: String) -> (Option<String>, String) {
    let request = request
        .header(HOST, "app.test")
        .body(Full::new(Bytes::from(body)))
        .unwrap();
    let (parts, body) = app.call(request).await.unwrap().into_parts();
    let cookie = parts
        .headers
        .get(SET_COOKIE)
        .map(|cookie| cookie.to_str().unwrap().split(';').next().unwrap().to_owned());
    let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (cookie, body)
}

#[tokio::test]
async fn in_production_many_components_without_an_id_update_the_one_around_them_once() {
    let one = updates_in_production(&["board:plain:p7".to_owned()]).await;
    let read_for_one = READ[1].load(Ordering::SeqCst);
    assert_eq!(
        one.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["bails-board"]
    );

    let paths: Vec<String> = (0..ROWS).map(|mark| format!("board:plain:p{mark}")).collect();
    let many = updates_in_production(&paths).await;

    assert_eq!(READ[1].load(Ordering::SeqCst), read_for_one);
    assert_eq!(
        many.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["bails-board"]
    );
    for row in 0..ROWS {
        assert!(many[0].1.contains(&format!(">{row} at 1<")), "{}", many[0].1);
        assert!(many[0].1.contains(&format!("plain {row}")), "{}", many[0].1);
    }
}
