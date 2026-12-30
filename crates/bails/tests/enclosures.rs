//! Enclosures (#158): markup around a component, a `<bails:enclosure child="…">` or an element with
//! `bails:enclosure="…"`, rendered only while the component is visible, and every component on the way to it when its
//! child is a path. An Ajax answer that updates the child alone shows or hides the enclosure with it, and what a hidden
//! enclosure holds takes no events, input, announcements nor resource requests, as what a hidden component holds.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bails::ajax::AJAX_HEADER;
use bails::{
    Answer, App, BoxFuture, Button, Component, ComponentExt, ComponentPath, Container, EventContext, Form, Handle,
    Label, Language, Link, Markup, Mode, Page, PageContext, Params, Reach, RenderContext, ResourceContext, Result,
    TextField, Texts, lens, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use http::{Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

const ADDRESS: Handle = Handle::new();
const PHONE: Handle = Handle::new();
const TITLE: Handle = Handle::new();

#[template("templates/enclosures/contact.html")]
struct ContactView;

#[derive(Default, Serialize, Deserialize)]
struct Contact {
    phone: Option<String>,
    mail: Option<String>,
    city: Option<String>,
    note: Option<String>,
    badge: bool,
    name: String,
    has_mobile: bool,
    mobile: String,
    extension: String,
    calls: u32,
    heard: u32,
}

/// What `ping` announces.
struct Ping;

/// An image whose `src` is its resource, which answers the phone number.
struct Photo;

impl Component<Contact> for Photo {
    fn render(&self, markup: &Markup, contact: &Contact, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("data");
        cx.set_attribute("src", &url);
        cx.render_element(markup, &(), contact)
    }

    fn on_resource<'a>(
        &'a self,
        _name: &'a str,
        _params: &'a Params,
        contact: &'a mut Contact,
        _cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move { Answer::json(&contact.phone) })
    }
}

fn view() -> impl Component<Contact> {
    ContactView {
        // What the page heard.
        title: Label::new(|contact: &Contact| contact.heard)
            .on_announce(|_: &Ping, contact: &mut Contact, _: &mut EventContext<'_>| contact.heard += 1)
            .handle(TITLE),
        // An id, to show the enclosure's after it.
        phone: Label::new(|contact: &Contact| contact.phone.clone().unwrap_or_default())
            .visible_when(|contact: &Contact| contact.phone.is_some())
            .handle(PHONE),
        // Visible itself: only the enclosure hides it.
        call: Link::new(|contact: &mut Contact, _: &mut EventContext<'_>| contact.calls += 1)
            .on_announce(|_: &Ping, contact: &mut Contact, _: &mut EventContext<'_>| contact.heard += 10),
        photo: Photo,
        mail: Label::new(|contact: &Contact| contact.mail.clone().unwrap_or_default())
            .visible_when(|contact: &Contact| contact.mail.is_some()),
        address: Container::new(contact_view::Address {
            city: Label::new(|contact: &Contact| contact.city.clone().unwrap_or_default())
                .visible_when(|contact: &Contact| contact.city.is_some()),
        })
        .handle(ADDRESS),
        card: Container::new(contact_view::Card {
            note: Label::new(|contact: &Contact| contact.note.clone().unwrap_or_default())
                .visible_when(|contact: &Contact| contact.note.is_some()),
        }),
        badge: Label::new(|_: &Contact| "Badge").visible_when(|contact: &Contact| contact.badge),
        form: Form::new(contact_view::Form {
            name: TextField::new(lens!(Contact => name)),
            mobile: TextField::new(lens!(Contact => mobile)).visible_when(|contact: &Contact| contact.has_mobile),
            extension: TextField::new(lens!(Contact => extension)),
            save: Button::new(|_: &mut Contact, _: &mut EventContext<'_>| {}),
        }),
        phone_on: Link::new(|contact: &mut Contact, cx: &mut EventContext<'_>| {
            contact.phone = Some("555 0100".into());
            cx.add(&PHONE);
        }),
        phone_off: Link::new(|contact: &mut Contact, cx: &mut EventContext<'_>| {
            contact.phone = None;
            cx.add(&PHONE);
        }),
        mail_off: Link::new(|contact: &mut Contact, cx: &mut EventContext<'_>| {
            contact.mail = None;
            // Without handles, as a handle has its component write its id: these write none.
            cx.add_beside("mail");
        }),
        city_on: Link::new(|contact: &mut Contact, cx: &mut EventContext<'_>| {
            contact.city = Some("Panama".into());
            cx.add_inside(&ADDRESS, "city");
        }),
        note_on: Link::new(|contact: &mut Contact, cx: &mut EventContext<'_>| {
            contact.note = Some("After six".into());
            // By its path, as a handle would have the card write an id too.
            cx.add_path("card:note");
        }),
        badge_on: Link::new(|contact: &mut Contact, cx: &mut EventContext<'_>| {
            contact.badge = true;
            cx.add_beside("badge");
        }),
        // The extension the form took.
        saved: Label::new(|contact: &Contact| contact.extension.clone()),
        ping: Link::new(|_: &mut Contact, cx: &mut EventContext<'_>| {
            cx.announce(Ping);
            cx.announce_to(Reach::Component("call".parse().unwrap()), Ping);
            cx.add(&TITLE);
        }),
    }
}

struct ContactPage;

impl Page for ContactPage {
    type Params = ();
    type State = Contact;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Contact> {
        Ok(Contact {
            phone: Some("555 0100".into()),
            mail: Some("ana@example.com".into()),
            ..Contact::default()
        })
    }

    fn build(_contact: &Contact) -> Box<dyn Component<Contact>> {
        Box::new(view())
    }
}

fn texts() -> Texts {
    Texts::builder()
        .add_template("contact", "en", "phone = Telephone")
        .default_language("en")
        .build()
        .unwrap()
}

fn app(mode: Mode) -> App {
    App::builder()
        .mount::<ContactPage>("/contact")
        .texts(texts())
        .mode(mode)
        .build()
}

async fn contact() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<ContactPage>(()).await;
    tester
}

/// The page's `<body>` for `contact`, rendered in production, as the template's lines.
fn rendered(contact: &Contact) -> Vec<String> {
    let texts = texts();
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &common::Urls)
        .with_texts(&texts, Language::parse("en").unwrap());
    view().render(Markup::empty(), contact, &mut cx).unwrap();
    let html = cx.finish();
    let body = &html[html.find("<body>").unwrap() + "<body>\n".len()..html.find("</body>").unwrap()];
    body.lines().map(str::to_owned).collect()
}

#[test]
fn an_enclosure_renders_while_its_child_is_visible_and_the_ids_inside_it_are_of_the_level_around_it() {
    let shown = Contact {
        phone: Some("555 0100".into()),
        mail: Some("ana@example.com".into()),
        city: Some("Panama".into()),
        note: Some("After six".into()),
        badge: true,
        has_mobile: true,
        ..Contact::default()
    };

    let lines = rendered(&shown);

    assert_eq!(
        lines[1],
        "<dl class=\"phone\" id=\"bails-phone~enclosure\"><dt>Telephone</dt><dd id=\"bails-phone\">555 0100</dd> \
         <a href=\"/e/call/click\" data-bails-on-click=\"/e/call/click\">Call</a> \
         <img src=\"?r=photo.data\"></dl>",
        "an element with bails:enclosure, its own id after its child's"
    );
    assert_eq!(
        lines[2], "<p>Mail: <span>ana@example.com</span></p>",
        "a <bails:enclosure> writes no element"
    );
    assert_eq!(
        lines[3],
        "<div id=\"bails-address\"><p>City: <span>Panama</span></p></div>"
    );
    assert_eq!(
        lines[4],
        "<section id=\"bails-card:note~enclosure\"><div><i>After six</i></div>\
         <span id=\"bails-badge~enclosure\"><b>Badge</b></span></section>",
        "a path's child, and an enclosure inside another"
    );
    assert!(
        lines[5].contains(
            "<p id=\"bails-form:mobile~enclosure\"><input name=\"mobile\" value=\"\" maxlength=\"4096\" \
             id=\"bails-form:mobile\"> <input name=\"extension\" value=\"\" maxlength=\"4096\" \
             id=\"bails-form:extension\"></p>"
        ),
        "the ids below a component: {}",
        lines[5]
    );
}

#[test]
fn a_hidden_enclosure_writes_nothing_or_its_element_s_placeholder() {
    let lines = rendered(&Contact::default());

    assert_eq!(
        lines[1], "<template id=\"bails-phone~enclosure\" data-bails-placeholder></template>",
        "what it holds is hidden, the link that is visible itself too"
    );
    assert_eq!(lines[2], "");
    assert_eq!(lines[3], "<div id=\"bails-address\"></div>");
    assert_eq!(
        lines[4], "<template id=\"bails-card:note~enclosure\" data-bails-placeholder></template>",
        "hidden with the last component of its path, the card being visible"
    );
    assert!(
        lines[5].contains(
            "<input name=\"name\" value=\"\" maxlength=\"4096\" id=\"bails-form:name\">\
             <template id=\"bails-form:mobile~enclosure\" data-bails-placeholder></template><button"
        ),
        "{}",
        lines[5]
    );
}

#[template("templates/enclosures/once.html")]
struct Once;

#[test]
fn the_visibility_of_an_enclosure_s_child_is_asked_once_per_render() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = |visible: bool| {
        let asked = asked.clone();
        move |_: &()| {
            asked.fetch_add(1, Ordering::Relaxed);
            visible
        }
    };
    let once = Once {
        a: Label::new(|_: &()| "a").visible_when(counted(true)),
        b: Label::new(|_: &()| "b").visible_when(counted(false)),
    };

    let html = common::render(&once, &(), Mode::Production);

    assert_eq!(html, "<p id=\"bails-a~enclosure\"><b>a</b></p>\n");
    assert_eq!(asked.load(Ordering::Relaxed), 2, "once for each child");
}

#[test]
fn an_enclosure_in_a_fragment_renders_with_the_fragment() {
    let tag = |visible: bool| contact_view::Tag {
        tag: Label::new(|_: &()| "Tag").visible_when(move |_: &()| visible),
    };

    assert_eq!(
        common::render(&tag(true), &(), Mode::Production),
        "<p class=\"tag\" id=\"bails-tag~enclosure\"><b>Tag</b></p>"
    );
    assert_eq!(
        common::render(&tag(false), &(), Mode::Production),
        "<template id=\"bails-tag~enclosure\" data-bails-placeholder></template>"
    );
}

#[tokio::test]
async fn the_tester_sees_what_a_hidden_enclosure_holds_as_hidden() {
    let mut tester = contact().await;
    tester
        .assert_visible("phone")
        .assert_visible("call")
        .assert_visible("photo");

    tester.click("phone_off").await;

    tester
        .assert_invisible("phone")
        .assert_invisible("call")
        .assert_invisible("photo");
}

#[tokio::test]
async fn an_ajax_update_of_the_child_alone_shows_and_hides_its_enclosure() {
    let mut tester = contact().await;

    tester.click("phone_off").await;
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-phone~enclosure");
    assert_eq!(
        answer.updates[0].html,
        "<template id=\"bails-phone~enclosure\" data-bails-placeholder></template>"
    );
    tester.assert_not_contains("Telephone");

    tester.click("phone_on").await;
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates[0].id, "bails-phone~enclosure");
    let html = &answer.updates[0].html;
    assert!(
        html.starts_with(
            "<dl class=\"phone\" bails:enclosure=\"phone\" id=\"bails-phone~enclosure\"><dt>Telephone</dt>"
        ),
        "{html}"
    );
    tester
        .assert_text("phone", "555 0100")
        .assert_visible("call")
        .assert_contains("<dt>Telephone</dt>");
    tester.click("call").await;
}

#[tokio::test]
async fn an_update_of_a_component_on_the_way_to_the_child_renders_the_enclosure() {
    let mut tester = contact().await;
    tester.assert_invisible("card");

    tester.click("note_on").await;

    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-card:note~enclosure");
    tester.assert_text("card:note", "After six").assert_invisible("badge");

    // An enclosure inside another one that shows: its child's update renders it alone.
    tester.click("badge_on").await;
    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-badge~enclosure");
    tester.assert_text("badge", "Badge");
}

#[tokio::test]
async fn an_update_inside_a_hidden_enclosure_updates_nothing() {
    let mut tester = contact().await;

    tester.click("badge_on").await;

    assert!(
        tester.ajax_answer().unwrap().updates.is_empty(),
        "the card's enclosure is hidden"
    );
    tester.assert_invisible("badge");
}

#[tokio::test]
async fn an_enclosure_without_an_element_has_the_component_that_holds_it_updated() {
    let mut tester = contact().await;
    tester.assert_invisible("address:city").assert_not_contains("City:");

    tester.click("city_on").await;

    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-address");
    tester
        .assert_text("address:city", "Panama")
        .assert_contains("<p>City: ");
}

#[tokio::test]
async fn an_enclosure_without_an_element_at_the_page_s_level_cannot_be_updated_alone_in_development() {
    let mut tester = contact().await;

    tester.click("mail_off").await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR).assert_contains(
        "the Ajax answer updates `mail`, which the <bails:enclosure> at templates/enclosures/contact.html:7:1 shows \
             with, but the enclosure is at the page's own level, with no element around it to update: put \
             bails:enclosure=\"…\" on an element around what it holds instead",
    );
}

#[tokio::test]
async fn an_enclosure_without_an_element_at_the_page_s_level_has_the_page_render_anew_in_production() {
    let mut browser = Browser::new(app(Mode::Production));
    let page = browser.get("/contact").await.1;
    assert!(page.contains("<p>Mail: "));

    let (status, answer) = browser.ajax(&page, "mail_off.click", &[]).await;

    assert_eq!(status, StatusCode::OK);
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
    let to = answer["redirect"].as_str().expect("the page's new version");
    let (_, page) = browser.get(to).await;
    assert!(!page.contains("<p>Mail: "), "{page}");
}

#[tokio::test]
async fn an_event_to_a_component_in_a_hidden_enclosure_runs_nothing_and_brings_the_page_as_it_is() {
    let mut browser = Browser::new(app(Mode::Production));
    let (_, page) = browser.get("/contact").await;
    let (_, answer) = browser.ajax(&page, "phone_off.click", &[]).await;
    let (_, page) = browser.get(&location(&answer)).await;
    assert!(page.contains("data-bails-placeholder"), "{page}");

    let (status, answer) = browser.ajax(&page, "call.click", &[]).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
    let (_, again) = browser.get(answer["redirect"].as_str().expect("the page")).await;
    assert!(again.contains("data-bails-placeholder"), "{again}");
}

#[tokio::test]
async fn a_field_in_a_hidden_enclosure_takes_no_input() {
    let mut browser = Browser::new(app(Mode::Production));
    let (_, page) = browser.get("/contact").await;

    let (status, answer) = browser
        .ajax(
            &page,
            "form.submit",
            &[("name", "Ana"), ("extension", "99"), ("save", "")],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let (_, page) = browser.get(&location(&answer)).await;
    assert!(page.contains("value=\"Ana\""), "{page}");
    assert!(page.contains("<output></output>"), "{page}");
}

#[tokio::test]
async fn an_announcement_is_not_heard_in_a_hidden_enclosure() {
    let mut tester = contact().await;

    // The title, and the call twice: by the page's reach and by its own.
    tester.click("ping").await.assert_text("title", "21");

    tester.click("phone_off").await;
    // Only the title.
    tester.click("ping").await.assert_text("title", "22");
}

#[tokio::test]
async fn a_resource_of_a_component_in_a_hidden_enclosure_is_refused() {
    let mut tester = contact().await;
    let src = tester.element("photo").unwrap().attribute("src").unwrap().to_owned();
    let fetched = tester.fetch_url(src.replace("&amp;", "&")).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.json::<String>(), "555 0100");

    tester.click("phone_off").await;
    let crafted = format!("{}&r=photo.data", tester.url());
    let refused = tester.fetch_url(crafted).await;

    assert_eq!(refused.status(), StatusCode::FORBIDDEN, "{}", refused.text());
}

#[test]
fn the_check_finds_the_texts_an_enclosure_uses() {
    texts().check().unwrap();

    let without = Texts::builder()
        .add_template("contact", "en", "other = Other")
        .default_language("en")
        .build()
        .unwrap();
    let report = without.check().unwrap_err().to_string();

    assert!(
        report.contains("templates/enclosures/contact.html:6:47 uses the text `phone`, missing in en"),
        "{report}"
    );
}

/// The URL an Ajax answer sends the browser to.
fn location(answer: &str) -> String {
    let answer: serde_json::Value = serde_json::from_str(answer).unwrap();
    answer["url"]
        .as_str()
        .or_else(|| answer["redirect"].as_str())
        .unwrap()
        .to_owned()
}

/// A browser that keeps its session cookie, and sends what a page does not offer.
struct Browser {
    app: App,
    cookie: Option<String>,
}

impl Browser {
    fn new(app: App) -> Self {
        Self { app, cookie: None }
    }

    async fn send(&mut self, request: http::request::Builder, body: String) -> (StatusCode, String) {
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
        let body = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
        (parts.status, body)
    }

    async fn get(&mut self, url: &str) -> (StatusCode, String) {
        self.send(Request::get(url), String::new()).await
    }

    /// Sends `event`, `call.click`, by Ajax from the page `html`, with its tokens and `fields`, as the client does.
    async fn ajax(&mut self, html: &str, event: &str, fields: &[(&str, &str)]) -> (StatusCode, String) {
        let meta = |name: &str| {
            let start = format!("<meta name=\"{name}\" content=\"");
            let from = html.find(&start).unwrap_or_else(|| panic!("no {name} in {html}")) + start.len();
            html[from..].split('"').next().unwrap().replace("&amp;", "&")
        };
        let body = form_urlencoded::Serializer::new(String::new())
            .append_pair("bails-state", &meta("bails-state"))
            .append_pair("bails-token", &meta("bails-token"))
            .extend_pairs(fields)
            .finish();
        let request = Request::post(format!("/contact?e={event}"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ORIGIN, "http://app.test")
            .header(AJAX_HEADER, "1");
        self.send(request, body).await
    }
}

#[template("templates/enclosures/slot.html")]
struct Slot;

#[test]
fn a_path_below_a_slot_the_code_fills_is_checked_as_the_enclosure_renders() {
    let slot = Slot {
        slot: Label::new(|_: &()| "no children"),
    };
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &common::Urls);

    let error = slot.render(Markup::empty(), &(), &mut cx).unwrap_err();

    assert_eq!(
        error.message(),
        "the enclosure at templates/enclosures/slot.html:1:1 shows with `slot:missing`, but there is no component there"
    );
}
