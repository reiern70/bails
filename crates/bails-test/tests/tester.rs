//! The tester (#8) driving a small application: pages started by type, clicks followed through their redirects,
//! Ajax answers applied to the current page (#10), components found by path, and assertions that fail with the page.

use std::time::Duration;

use bails::{
    App, AppBuilder, Component, ComponentExt, Constant, Container, Error, ErrorKind, Handle, Label, Link, ListView,
    Mode, Page, PageContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use http::HeaderName;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const GONE_HANDLE: Handle = Handle::new();
const WARNING: Handle = Handle::new();

#[template("templates/shop.html")]
struct ShopView;

#[derive(Serialize, Deserialize)]
struct ShopParams {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Shop {
    id: u32,
    title: String,
    count: u32,
    items: Vec<String>,
}

/// Who owns the shops, put into the requests by the server.
#[derive(Clone)]
struct Owner(&'static str);

struct ShopPage;

impl Page for ShopPage {
    type Params = ShopParams;
    type State = Shop;

    async fn init(params: ShopParams, cx: &PageContext<'_>) -> Result<Shop> {
        if params.id == 0 {
            return Err(Error::new(ErrorKind::NotFound, "there is no shop 0"));
        }
        let owner = cx
            .extension::<Owner>()
            .map(|Owner(owner)| *owner)
            .or_else(|| cx.headers().get("x-owner").and_then(|value| value.to_str().ok()));
        let title = match owner {
            Some(owner) => format!("Shop {} of {owner}", params.id),
            None => format!("Shop {}", params.id),
        };
        Ok(Shop {
            id: params.id,
            title,
            count: 0,
            items: vec!["apple".into(), "pear".into()],
        })
    }

    fn build(_state: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ShopView {
            title: Label::new(|shop: &Shop| shop.title.clone()),
            count: Label::new(|shop: &Shop| shop.count)
                .on("dblclick", |shop: &mut Shop, cx| {
                    shop.count += 5;
                    cx.add(&COUNT);
                    cx.add(&WARNING);
                    cx.add(&GONE_HANDLE);
                    cx.focus_path("increment");
                })
                .handle(COUNT),
            increment: Link::new(|shop: &mut Shop, _| shop.count += 1).with_markup_id(),
            reset: Link::new(|shop: &mut Shop, _| shop.count = 0).enabled_when(|shop: &Shop| shop.count > 0),
            warning: Container::empty()
                .visible_when(|shop: &Shop| shop.count >= 2)
                .with_placeholder()
                .append_attribute("class", |shop: &Shop| (shop.count >= 3).then_some("loud"), " ")
                .handle(WARNING),
            secret: Container::empty().visible_when(Constant(false)),
            gone: Container::empty().visible_when(Constant(false)).handle(GONE_HANDLE),
            items: ListView::new(
                |shop: &Shop| shop.items.clone(),
                |key: String| shop_view::Items {
                    name: Label::new(Constant(key.clone())),
                    remove: Link::new(move |shop: &mut Shop, _| shop.items.retain(|item| *item != key)),
                },
            ),
            footer: Container::new(shop_view::Footer {
                next: Link::new(|shop: &mut Shop, cx| {
                    cx.redirect::<ShopPage>(ShopParams { id: shop.id + 1 })
                        .expect("the shop page is mounted");
                }),
            }),
        })
    }
}

/// A page that is not mounted.
struct ElsewherePage;

impl Page for ElsewherePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(Container::empty())
    }
}

fn builder() -> AppBuilder {
    App::builder().mount::<ShopPage>("/shops/{id}")
}

fn app() -> App {
    builder().mode(Mode::Development).build()
}

async fn shop(id: u32) -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ShopPage>(ShopParams { id }).await;
    tester
}

#[tokio::test]
async fn a_page_starts_by_its_type_and_shows_its_components() {
    let tester = shop(7).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_page::<ShopPage>()
        .assert_text("title", "Shop 7")
        .assert_text("count", "0")
        .assert_attribute("count", "class", "count");
    assert_eq!(tester.url(), "/shops/7");
    assert_eq!(tester.params::<ShopPage>().id, 7);
    assert!(tester.cookie("bails-session").is_some(), "the session's cookie is kept");

    let count = tester.element("count").unwrap();
    assert_eq!(count.name(), "span");
    assert_eq!(count.attribute("bails:path"), Some("count"));
    assert_eq!(
        count.html(),
        format!(
            r#"<span class="count" bails:id="count" data-bails-on-dblclick="/shops/7?e=count.dblclick" id="bails-count" bails:path="count" bails:handle="{}">0</span>"#,
            COUNT.name()
        )
    );
}

#[tokio::test]
async fn a_click_changes_the_state_and_the_redirect_is_followed() {
    let mut tester = shop(7).await;

    tester.click("increment").await;
    tester.click("increment").await;

    tester.assert_page::<ShopPage>().assert_text("count", "2");
    assert!(tester.url().starts_with("/shops/7?s="), "{}", tester.url());
    assert_eq!(tester.params::<ShopPage>().id, 7);
    let second = tester.url().to_owned();

    tester.reload().await.assert_text("count", "2");
    assert_eq!(tester.url(), second, "a reload shows the same version");
    tester.click("reset").await.assert_text("count", "0");
    tester.get(&second).await.assert_text("count", "2");
}

#[tokio::test]
async fn an_ajax_answer_updates_the_current_page_in_place() {
    let mut tester = shop(7).await;
    let before = tester.html().to_owned();
    let first = tester.url().to_owned();

    tester.fire("count", "dblclick").await;

    tester
        .assert_text("count", "5")
        .assert_visible("warning")
        .assert_updated("count")
        .assert_updated("warning")
        .assert_not_updated("title")
        .assert_focus("increment");
    let answer = tester.ajax_answer().expect("an Ajax answer").clone();
    let ids: Vec<&str> = answer.updates.iter().map(|update| update.id.as_str()).collect();
    assert_eq!(ids, ["bails-count", "bails-warning", "bails-gone"]);
    assert_eq!(tester.url(), answer.url.as_deref().unwrap());
    assert_ne!(tester.url(), first);

    // The rest of the page is as the application wrote it, with the new state, in the links too, and the two updates
    // in their places; the placeholder of `gone`, which the page did not have, is skipped.
    let old_state = before.split("<meta name=\"bails-state\" content=\"").nth(1).unwrap();
    let old_state = old_state.split('"').next().unwrap();
    let old_warning = r#"<template id="bails-warning" data-bails-placeholder bails:path="warning"></template>"#;
    let expected = before
        .replace(
            &format!("<meta name=\"bails-state\" content=\"{old_state}\">"),
            &format!("<meta name=\"bails-state\" content=\"{}\">", answer.state.as_deref().unwrap()),
        )
        .replace(
            &format!("s={old_state}&amp;e="),
            &format!("s={}&amp;e=", answer.state.as_deref().unwrap()),
        )
        .replace(
            &format!(r#"<span class="count" bails:id="count" data-bails-on-dblclick="/shops/7?e=count.dblclick" id="bails-count" bails:path="count" bails:handle="{}">0</span>"#, COUNT.name()),
            &answer.updates[0].html,
        )
        .replace(old_warning, &answer.updates[1].html);
    assert_eq!(tester.html(), expected);
    assert!(!tester.html().contains("bails-gone"));
}

#[tokio::test]
async fn without_javascript_an_event_loads_the_page_its_answer_sends_the_browser_to() {
    let mut tester = shop(7).await;

    tester.set_javascript(false).click("increment").await;
    tester.click("increment").await;

    tester.assert_text("count", "2").assert_visible("warning");
    assert!(tester.ajax_answer().is_none());
    assert!(tester.url().starts_with("/shops/7?s="), "{}", tester.url());
}

#[tokio::test]
#[should_panic(
    expected = "cannot send `dblclick` to `count` without JavaScript: only the JavaScript client sends it; a browser \
                without it follows links and submits forms"
)]
async fn without_javascript_only_links_and_forms_send_events() {
    shop(7).await.set_javascript(false).fire("count", "dblclick").await;
}

#[tokio::test]
#[should_panic(
    expected = "cannot send `click` to `title` without JavaScript: its element, <h1>, is no link with an href, so a \
                click on it sends nothing"
)]
async fn without_javascript_a_click_on_what_is_no_link_sends_nothing() {
    let mut tester = Tester::new(app());
    tester
        .set_javascript(false)
        .start::<ShopPage>(ShopParams { id: 7 })
        .await;
    tester.click("title").await;
}

#[tokio::test]
#[should_panic(
    expected = "expected the Ajax answer to update `title`, but it updates [\"bails-count\", \"bails-warning\", \"bails-gone\"]"
)]
async fn a_component_that_was_not_updated_fails() {
    let mut tester = shop(7).await;
    tester.fire("count", "dblclick").await;

    tester.assert_updated("title");
}

#[tokio::test]
#[should_panic(expected = "expected the Ajax answer not to update `count`, but its update of `bails-count` holds it")]
async fn a_component_that_was_updated_fails() {
    let mut tester = shop(7).await;
    tester.fire("count", "dblclick").await;

    tester.assert_not_updated("count");
}

#[tokio::test]
#[should_panic(
    expected = "expected the Ajax answer to focus `title`, whose element has the id None, but it focuses \
                Some(\"bails-increment\")"
)]
async fn a_wrong_focus_fails() {
    let mut tester = shop(7).await;
    tester.fire("count", "dblclick").await;

    tester.assert_focus("title");
}

#[tokio::test]
#[should_panic(expected = "the last step got no Ajax answer")]
async fn without_javascript_nothing_is_updated() {
    let mut tester = shop(7).await;
    tester.set_javascript(false).click("increment").await;

    tester.assert_updated("count");
}

#[tokio::test]
async fn hidden_components_are_invisible_with_or_without_a_placeholder() {
    let mut tester = shop(7).await;
    tester.assert_invisible("warning").assert_invisible("secret");
    assert!(tester.html().contains("data-bails-placeholder"), "{}", tester.html());
    assert_eq!(tester.element("warning"), None);

    tester.click("increment").await;
    tester.click("increment").await;
    tester
        .assert_visible("warning")
        .assert_text("warning", "That is a lot.")
        .assert_attribute("warning", "class", "note")
        .assert_invisible("secret");

    tester.click("increment").await;
    tester.assert_attribute("warning", "class", "note loud");
}

#[tokio::test]
async fn a_disabled_link_shows_it() {
    let mut tester = shop(7).await;

    tester
        .assert_attribute("reset", "aria-disabled", "true")
        .assert_no_attribute("reset", "data-bails-on-click");
    tester.click("increment").await;
    tester.assert_no_attribute("reset", "aria-disabled").assert_attribute(
        "reset",
        "data-bails-on-click",
        "/shops/7?e=reset.click",
    );
}

#[tokio::test]
async fn list_rows_are_found_by_their_keys() {
    let mut tester = shop(7).await;
    tester
        .assert_text("items:apple:name", "apple")
        .assert_text("items:pear", "pear Remove");

    tester.click("items:apple:remove").await;

    tester.assert_invisible("items:apple").assert_visible("items:pear");
}

#[tokio::test]
async fn a_handler_sends_the_browser_to_another_page() {
    let mut tester = shop(7).await;

    tester.click("footer:next").await;

    tester.assert_page::<ShopPage>().assert_text("title", "Shop 8");
    assert_eq!(tester.url(), "/shops/8");
}

#[tokio::test]
async fn an_error_page_becomes_the_current_page() {
    let mut tester = Tester::new(app());

    tester.get("/shops/0").await.assert_status(StatusCode::NOT_FOUND);
    tester.get("/nowhere").await.assert_status(StatusCode::NOT_FOUND);
    tester
        .get("/shops/x")
        .await
        .assert_status(StatusCode::BAD_REQUEST)
        .assert_contains("<h1>Bad request</h1>");
}

#[tokio::test]
async fn an_event_on_an_expired_page_reloads_it() {
    let mut tester = Tester::new(builder().mode(Mode::Development).state_ttl(Duration::ZERO).build());
    tester.start::<ShopPage>(ShopParams { id: 7 }).await;

    tester.click("increment").await;

    // The client reloads the page's URL, its bookmarkable one here: a fresh visit.
    assert!(tester.ajax_answer().expect("an Ajax answer").reload);
    tester.assert_status(StatusCode::OK).assert_text("count", "0");
    assert_eq!(tester.url(), "/shops/7");
}

#[tokio::test]
async fn without_javascript_an_event_on_an_expired_page_shows_the_expired_page() {
    let mut tester = Tester::new(builder().mode(Mode::Development).state_ttl(Duration::ZERO).build());
    tester.start::<ShopPage>(ShopParams { id: 7 }).await;

    tester.set_javascript(false).click("increment").await;

    tester
        .assert_status(StatusCode::GONE)
        .assert_contains("Page expired")
        .assert_contains("<a href=\"/shops/7\">");
}

#[tokio::test]
async fn extensions_reach_the_pages() {
    let mut tester = Tester::new(app()).with_extension(Owner("Ana"));

    tester.start::<ShopPage>(ShopParams { id: 7 }).await;
    tester.click("footer:next").await;

    tester.assert_text("title", "Shop 8 of Ana");
}

#[tokio::test]
async fn headers_go_with_every_request() {
    let owner = HeaderName::from_static("x-owner");
    let mut tester = Tester::new(app());
    tester.set_header(owner.clone(), "Eva");

    tester.start::<ShopPage>(ShopParams { id: 7 }).await;
    tester.assert_text("title", "Shop 7 of Eva");

    tester.set_header(owner, "Ana").click("footer:next").await;
    tester.assert_text("title", "Shop 8 of Ana");
}

#[tokio::test]
async fn a_production_application_is_tested_by_its_html() {
    let mut tester = Tester::new(builder().build());

    tester
        .start::<ShopPage>(ShopParams { id: 7 })
        .await
        .assert_page::<ShopPage>()
        .assert_contains(">Shop 7</h1>")
        .assert_not_contains("bails:");
}

// The assertions fail with what they found.

#[tokio::test]
#[should_panic(
    expected = "expected `count` to show \"5\", but it shows \"0\"\n\nThe current page, `/shops/7`, answered \
                           200 OK:\n<!DOCTYPE html>"
)]
async fn a_wrong_text_fails_with_the_page() {
    shop(7).await.assert_text("count", "5");
}

#[tokio::test]
#[should_panic(expected = "the page shows no component at `nothing`")]
async fn a_missing_component_fails() {
    shop(7).await.assert_visible("nothing");
}

#[tokio::test]
#[should_panic(expected = "expected `warning` to be shown, but it is hidden: the page has only its placeholder")]
async fn a_hidden_component_is_not_visible() {
    shop(7).await.assert_text("warning", "That is a lot.");
}

#[tokio::test]
#[should_panic(expected = "expected `items:apple` to be hidden, but the page shows it")]
async fn a_shown_component_is_not_invisible() {
    shop(7).await.assert_invisible("items:apple");
}

#[tokio::test]
#[should_panic(expected = "the page cannot have it: the page has no `secrets`, only `count`, `footer`, `gone`")]
async fn a_component_the_page_cannot_have_is_not_invisible() {
    shop(7).await.assert_invisible("secrets");
}

#[tokio::test]
#[should_panic(expected = "the page cannot have it: `footer` has no `previous`, only `next`")]
async fn a_component_its_container_cannot_have_is_not_invisible() {
    shop(7).await.assert_invisible("footer:previous");
}

#[tokio::test]
#[should_panic(expected = "the page cannot have it: `items:apple` has no `nmae`, only `name`, `remove`")]
async fn a_component_its_row_cannot_have_is_not_invisible() {
    shop(7).await.assert_invisible("items:apple:nmae");
}

#[tokio::test]
#[should_panic(expected = "the page cannot have it: `count` has no components inside it")]
async fn a_label_has_no_component_to_hide() {
    shop(7).await.assert_invisible("count:unit");
}

#[tokio::test]
async fn a_component_of_a_row_that_is_not_there_is_invisible() {
    shop(7)
        .await
        .assert_invisible("items:plum")
        .assert_invisible("items:plum:name");
}

#[tokio::test]
#[should_panic(expected = "expected `warning` to have class=\"note loud\", but it has class=\"note\"")]
async fn a_wrong_attribute_fails() {
    let mut tester = shop(7).await;
    tester.click("increment").await;
    tester.click("increment").await;
    tester.assert_attribute("warning", "class", "note loud");
}

#[tokio::test]
#[should_panic(expected = "expected `count` to have id=\"x\", but it has id=\"bails-count\"")]
async fn a_wrong_id_fails() {
    shop(7).await.assert_attribute("count", "id", "x");
}

#[tokio::test]
#[should_panic(expected = "cannot send `click` to `reset`: it is disabled")]
async fn a_disabled_link_cannot_be_clicked() {
    shop(7).await.click("reset").await;
}

#[tokio::test]
#[should_panic(expected = "cannot send `click` to `warning`: it is hidden")]
async fn a_hidden_component_cannot_be_clicked() {
    shop(7).await.click("warning").await;
}

#[tokio::test]
#[should_panic(expected = "cannot send `click` to `nothing`: the page shows no such component")]
async fn a_missing_component_cannot_be_clicked() {
    shop(7).await.click("nothing").await;
}

#[tokio::test]
#[should_panic(
    expected = "cannot send `submit` to `increment`: it takes no such events: its element has no \
                           data-bails-on-submit"
)]
async fn a_component_takes_only_its_own_events() {
    shop(7).await.fire("increment", "submit").await;
}

#[tokio::test]
#[should_panic(
    expected = "cannot send `click` to `increment`: the current page has no <meta name=\"bails-state\">, so it \
                           is no page of the application"
)]
async fn events_go_only_from_the_applications_pages() {
    let mut tester = Tester::new(builder().mode(Mode::Development).state_ttl(Duration::ZERO).build());
    tester.start::<ShopPage>(ShopParams { id: 7 }).await;
    tester
        .set_javascript(false)
        .click("increment")
        .await
        .assert_status(StatusCode::GONE);

    tester.click("increment").await;
}

#[tokio::test]
#[should_panic(expected = "but the answer is a 404 Not Found")]
async fn an_error_page_is_no_page() {
    Tester::new(app()).get("/shops/0").await.assert_page::<ShopPage>();
}

#[tokio::test]
#[should_panic(expected = "expected the page tester::ElsewherePage: `/shops/7` is not a URL of tester::ElsewherePage")]
async fn another_page_fails() {
    shop(7).await.assert_page::<ElsewherePage>();
}

#[tokio::test]
#[should_panic(expected = "cannot start tester::ElsewherePage: tester::ElsewherePage is not mounted")]
async fn a_page_that_is_not_mounted_cannot_start() {
    Tester::new(app()).start::<ElsewherePage>(()).await;
}

#[tokio::test]
#[should_panic(expected = "only Mode::Development writes")]
async fn production_has_no_component_paths() {
    let mut tester = Tester::new(builder().build());
    tester.start::<ShopPage>(ShopParams { id: 7 }).await;

    tester.assert_invisible("secret");
}

#[test]
#[should_panic(expected = "there is no current page yet: open one with `start` or `get`")]
fn there_is_no_page_before_the_first_step() {
    Tester::new(app()).assert_status(StatusCode::OK);
}

#[tokio::test]
#[should_panic(expected = "`a::b` is not a component's path")]
async fn a_malformed_path_fails() {
    shop(7).await.element("a::b");
}
