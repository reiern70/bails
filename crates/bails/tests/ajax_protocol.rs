//! The answers of the Ajax protocol, read from the fixtures in `docs/ajax/` that `docs/ajax-protocol.md` describes.

use bails::ajax::{
    AjaxResponse, Call, DOWNLOAD_PATH, DownloadMode, DownloadOrder, HeadItem, KEY_PARAM, PROTOCOL_VERSION,
    TICKET_PARAM, Update,
};
use serde_json::{Value, json};

const UPDATE: &str = include_str!("../../../docs/ajax/update.json");
const REDIRECT: &str = include_str!("../../../docs/ajax/redirect.json");
const RELOAD: &str = include_str!("../../../docs/ajax/reload.json");
const REMOVE: &str = include_str!("../../../docs/ajax/remove.json");
const HEAD: &str = include_str!("../../../docs/ajax/head.json");
const PUSH: &str = include_str!("../../../docs/ajax/push.json");
const DOWNLOAD: &str = include_str!("../../../docs/ajax/download.json");
const LINK_EVENT_URLS: &str = include_str!("../../../docs/ajax/link-event-urls.json");

fn read(fixture: &str) -> AjaxResponse {
    serde_json::from_str(fixture).expect("the fixture is an answer of the protocol")
}

/// Writing an answer back gives the fixture again, key for key, so the server writes what the document says.
fn assert_round_trip(fixture: &str) {
    let written = serde_json::to_value(read(fixture)).unwrap();
    let expected: Value = serde_json::from_str(fixture).unwrap();
    assert_eq!(written, expected);
}

#[test]
fn an_answer_with_updates_focus_and_calls() {
    let answer = read(UPDATE);

    assert_eq!(answer.version, PROTOCOL_VERSION);
    assert_eq!(answer.state.as_deref(), Some("7f3a.4"));
    assert_eq!(answer.url.as_deref(), Some("/counter?s=7f3a.4"));
    assert_eq!(
        answer.updates[0],
        Update {
            id: "bails-count".into(),
            html: r#"<span id="bails-count">5</span>"#.into(),
            place: None,
        }
    );
    assert_eq!(answer.updates.len(), 2);
    assert_eq!(answer.focus.as_deref(), Some("bails-form:name"));
    assert_eq!(
        answer.append,
        [
            Call {
                name: "scrollToTop".into(),
                args: vec![]
            },
            Call {
                name: "highlight".into(),
                args: vec![json!("bails-count"), json!(300)]
            },
        ]
    );
    assert!(answer.head.is_empty());
    assert!(!answer.reload);
    assert_eq!(answer.redirect, None);
    assert_round_trip(UPDATE);
}

#[test]
fn an_answer_with_the_scripts_and_style_sheets_of_what_it_updates() {
    let answer = read(HEAD);

    assert_eq!(
        answer.head,
        [
            HeadItem::style("/assets/table-5d41402a.css"),
            HeadItem::script("/assets/table-9e107d9d.js")
        ]
    );
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-orders");
    assert_eq!(answer.append.len(), 1);
    assert_round_trip(HEAD);
}

#[test]
fn an_answer_that_redirects() {
    let answer = read(REDIRECT);

    assert_eq!(answer.redirect.as_deref(), Some("/customers/42"));
    assert!(answer.updates.is_empty());
    assert_round_trip(REDIRECT);
}

#[test]
fn an_answer_that_reloads() {
    assert!(read(RELOAD).reload);
    assert_round_trip(RELOAD);
}

#[test]
fn an_answer_that_orders_a_download() {
    let answer = read(DOWNLOAD);

    let download = answer.download.as_ref().expect("the answer orders a download");
    let query = download
        .url
        .strip_prefix(&format!("{DOWNLOAD_PATH}?"))
        .expect("the download's URL is Bails' own");
    let params: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    assert_eq!(params.len(), 2, "{params:?}");
    assert_eq!(params[0].0, TICKET_PARAM);
    assert!(!params[0].1.is_empty());
    assert_eq!(
        params[1],
        (KEY_PARAM.to_owned(), "3f1a9c0d5e7b2468".to_owned()),
        "a frame's names its cookie's key"
    );
    assert_eq!(download.mode, DownloadMode::Frame);
    assert_eq!(download.id.as_deref(), Some("bails-export"));
    assert_eq!(download.key.as_deref(), Some("3f1a9c0d5e7b2468"));
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.redirect, None);
    assert_round_trip(DOWNLOAD);
}

#[test]
fn a_download_goes_as_a_blob_unless_it_says_otherwise() {
    let download: DownloadOrder = serde_json::from_str(r#"{ "url": "/_bails/download?t=x" }"#).unwrap();

    assert_eq!(download.mode, DownloadMode::Blob);
    assert_eq!(download.id, None);
    assert_eq!(download.key, None);
    let modes = [
        DownloadMode::Blob,
        DownloadMode::Frame,
        DownloadMode::NewWindow,
        DownloadMode::SameWindow,
    ]
    .map(|mode| serde_json::to_value(mode).unwrap());
    assert_eq!(
        modes,
        [json!("blob"), json!("frame"), json!("new-window"), json!("same-window")]
    );
    assert_eq!(
        serde_json::to_value(&download).unwrap(),
        json!({ "url": "/_bails/download?t=x", "mode": "blob" })
    );
}

#[test]
fn an_empty_answer_holds_only_the_version() {
    let written = serde_json::to_value(AjaxResponse::default()).unwrap();

    assert_eq!(written, json!({ "v": 1 }));
}

#[test]
fn an_answer_without_a_version_is_refused() {
    assert!(serde_json::from_str::<AjaxResponse>(r#"{ "reload": true }"#).is_err());
}

#[test]
fn a_push_is_an_answer_with_messages_and_topics_to_fire() {
    let push: bails::push::Push = serde_json::from_str(PUSH).expect("the fixture is a push of the protocol");

    assert_eq!(push.answer.version, PROTOCOL_VERSION);
    assert_eq!(push.answer.append[0].name, "widgets.notify");
    assert_eq!(
        push.messages,
        [json!({ "tableId": "bails-people", "typeId": "reload" })]
    );
    assert_eq!(push.fire[0].topic.as_str(), "people");
    assert_eq!(push.fire[0].data, json!({ "added": "Bob" }));
    assert!(!push.end);
    let expected: Value = serde_json::from_str(PUSH).unwrap();
    assert_eq!(serde_json::to_value(&push).unwrap(), expected);
}

#[test]
fn an_answer_that_takes_elements_out() {
    assert_eq!(read(REMOVE).removals, ["bails-list:2", "bails-list:9"]);
    assert_round_trip(REMOVE);
}

#[test]
fn a_push_takes_a_components_element_out() {
    let path = bails::ComponentPath::parse("list:42").unwrap();
    let push = serde_json::to_value(bails::push::Push::new().remove(&path)).unwrap();

    assert_eq!(push, json!({ "v": 1, "removals": ["bails-list:42"] }));
}

#[test]
fn a_push_orders_no_download() {
    let answer = AjaxResponse {
        download: Some(DownloadOrder {
            url: "/_bails/download?t=x".into(),
            mode: DownloadMode::Blob,
            id: None,
            key: None,
        }),
        ..AjaxResponse::default()
    };

    assert_eq!(bails::push::Push::answer(answer).answer.download, None);
}

/// The event's URL of each link's `href` in the fixture (#140), which the client's tests read too, so both sides take
/// the same URL from a link.
#[test]
fn the_event_url_of_a_link_is_the_one_its_href_holds() {
    let cases: Vec<Value> = serde_json::from_str(LINK_EVENT_URLS).unwrap();
    assert!(cases.len() >= 10);
    for case in cases {
        let href = case["href"].as_str().unwrap();
        assert_eq!(
            bails::ajax::link_event_url(href).as_deref(),
            case["url"].as_str(),
            "{href}"
        );
    }
}
