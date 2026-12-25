//! The application's configure listeners (#1589): they hear each component's configure step and hide or disable it, for
//! its events and its resources too, and never show or enable what the page hid or disabled.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bails::lifecycle::{ComponentInfo, ConfigureListener, Configuring};
use bails::state::SESSION_COOKIE;
use bails::{
    Answer, App, Button, Component, ComponentExt, Constant, Container, Form, Handle, Label, Link, Mode, Page,
    PageContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN};
use http::{Request, StatusCode};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();

#[template("templates/configure/listened.html")]
struct ListenedView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    count: u32,
    name: String,
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(ListenedView {
            count: Label::new(|shop: &Shop| shop.count).handle(COUNT),
            secret: Label::new(Constant("Secret")).visible_when(Constant(false)),
            form: Form::new(listened_view::Form {
                name: TextField::new(lens!(Shop => name)),
                save: Button::new(|shop: &mut Shop, _| shop.count += 10),
            }),
            more: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.add(&COUNT);
            })
            .with_resource("report", |_, _: &mut Shop, _| Ok(Answer::text("report"))),
            off: Link::new(|_: &mut Shop, _| {}).enabled_when(Constant(false)),
            panel: Container::new(listened_view::Panel {
                inner: Link::new(|shop: &mut Shop, _| shop.count += 100),
            }),
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Does {
    Hide,
    Disable,
    Panic,
}

/// A component's path, its type, and whether it was visible and enabled.
type Heard = (String, &'static str, bool, bool);

/// What it does to the component at each path, and what it heard.
#[derive(Clone, Default)]
struct Switches {
    does: Arc<Mutex<HashMap<&'static str, Does>>>,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl Switches {
    fn set(&self, path: &'static str, does: Does) {
        self.does.lock().unwrap().insert(path, does);
    }

    fn heard(&self, path: &str) -> Vec<(&'static str, bool, bool)> {
        let heard = self.heard.lock().unwrap();
        heard
            .iter()
            .filter(|(at, ..)| at == path)
            .map(|(_, component, visible, enabled)| (*component, *visible, *enabled))
            .collect()
    }
}

impl ConfigureListener for Switches {
    fn configuring(&self, component: &ComponentInfo<'_>, step: &mut Configuring<'_>) {
        let path = component.path().as_str();
        let heard = (
            path.to_owned(),
            component.component(),
            step.is_visible(),
            step.is_enabled(),
        );
        self.heard.lock().unwrap().push(heard);
        let does = self.does.lock().unwrap().get(path).copied();
        match does {
            Some(Does::Hide) => step.hide(),
            Some(Does::Disable) => step.disable(),
            Some(Does::Panic) => panic!("the listener fails"),
            None => {}
        }
    }
}

async fn shop(switches: &Switches) -> Tester {
    let app = App::builder()
        .mount::<ShopPage>("/shop")
        .mode(Mode::Development)
        .configure_listener(switches.clone())
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ShopPage>(()).await;
    tester
}

/// The answer to `url`, posted by hand by Ajax with the tokens of the tester's page.
async fn post(tester: &Tester, url: &str) -> StatusCode {
    let token = tester
        .html()
        .split("name=\"bails-token\" content=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the request token");
    let state = tester
        .ajax_answer()
        .and_then(|answer| answer.state.clone())
        .expect("the state the Ajax answer gave");
    let cookie = tester.cookie(SESSION_COOKIE).expect("a session");
    let request = Request::post(url)
        .header(HOST, "app.test")
        .header(ORIGIN, "http://app.test")
        .header(COOKIE, format!("{SESSION_COOKIE}={cookie}"))
        .header("bails-ajax", "1")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Full::new(Bytes::from(format!(
            "bails-token={token}&bails-state={state}&name=Ana"
        ))))
        .unwrap();
    tester.app().clone().call(request).await.unwrap().status()
}

#[tokio::test]
async fn it_hears_each_component_once_a_render_with_its_type_and_what_the_page_says_of_it() {
    let switches = Switches::default();
    shop(&switches).await;

    for path in [
        "",
        "count",
        "form",
        "form:name",
        "form:save",
        "more",
        "panel",
        "panel:inner",
    ] {
        let heard = switches.heard(path);
        assert_eq!(heard.len(), 1, "{path:?}");
        assert!(heard[0].1 && heard[0].2, "{path:?}");
    }
    assert!(switches.heard("form")[0].0.starts_with("bails::form::"));
    assert!(!switches.heard("secret")[0].1, "hidden by the page");
    assert!(!switches.heard("off")[0].2, "disabled by the page");
}

#[tokio::test]
async fn what_it_hides_does_not_render_and_what_it_disables_renders_disabled() {
    let switches = Switches::default();
    switches.set("panel", Does::Hide);
    switches.set("more", Does::Disable);
    switches.set("form", Does::Disable);
    let tester = shop(&switches).await;

    tester
        .assert_invisible("panel")
        .assert_not_contains("Inner")
        .assert_attribute("more", "aria-disabled", "true")
        .assert_no_attribute("more", "data-bails-on-click")
        .assert_attribute("form:name", "disabled", "")
        .assert_attribute("form:save", "disabled", "");
    assert!(switches.heard("panel:inner").is_empty(), "inside a hidden component");
}

#[tokio::test]
async fn it_never_shows_or_enables_what_the_page_hid_or_disabled() {
    let switches = Switches::default();
    switches.set("secret", Does::Disable);
    switches.set("off", Does::Disable);
    let tester = shop(&switches).await;

    tester
        .assert_invisible("secret")
        .assert_not_contains("Secret")
        .assert_attribute("off", "aria-disabled", "true");
}

#[tokio::test]
async fn what_it_hides_or_disables_takes_no_events_and_no_resource_requests() {
    let switches = Switches::default();
    let mut tester = shop(&switches).await;
    let more = tester.event_url("more", "click");
    let inner = more.replace("more.click", "panel:inner.click");
    let submit = more.replace("more.click", "form.submit");
    let report = more.replace("e=more.click", "r=more.report");
    assert_ne!(report, more);
    tester.click("more").await;
    tester.assert_text("count", "1");
    for url in [&more, &inner, &submit, &report] {
        assert!(post(&tester, url).await.is_success(), "{url}");
    }

    for does in [Does::Hide, Does::Disable] {
        for path in ["more", "panel", "form"] {
            switches.set(path, does);
        }
        for url in [&more, &inner, &submit, &report] {
            assert_eq!(post(&tester, url).await, StatusCode::FORBIDDEN, "{url}");
        }
    }
}

#[tokio::test]
async fn a_disabled_root_disables_the_whole_page() {
    let switches = Switches::default();
    let mut tester = shop(&switches).await;
    let more = tester.event_url("more", "click");
    tester.click("more").await;
    switches.set("", Does::Disable);

    assert_eq!(post(&tester, &more).await, StatusCode::FORBIDDEN);
    tester.reload().await;
    tester
        .assert_attribute("more", "aria-disabled", "true")
        .assert_attribute("form:save", "disabled", "");
}

#[tokio::test]
async fn a_listener_that_panics_fails_the_request() {
    let switches = Switches::default();
    switches.set("panel", Does::Panic);
    let tester = shop(&switches).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
