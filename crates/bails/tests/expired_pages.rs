//! A page whose version expired (#184): answered with the "page expired" error page by default, or started again from
//! its URL's own parameters, with or without a notice, when the application asks; its events never run, by Ajax or
//! without the client, and the page guards refuse the page started again as any fresh visit.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::access::{Access, AccessContext, AccessRule};
use bails::form::FeedbackPanel;
use bails::lifecycle::{PageListener, PageStart};
use bails::state::{
    InstanceId, MemoryStore, RenderKey, SessionId, Spend, StateKey, StateStore, StateToken, StoredState,
};
use bails::{
    App, AppBuilder, BoxFuture, Button, Component, Error, EventContext, ExpiredPages, Form, Label, Link, Mode, Page,
    PageContext, Result, Texts, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/expired_order.html")]
struct OrderView;

#[derive(Serialize, Deserialize)]
struct OrderId {
    id: u32,
    tab: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Order {
    id: u32,
    tab: String,
    count: u32,
}

/// How many times an event's handler ran.
#[derive(Clone, Default)]
struct Runs(Arc<AtomicUsize>);

impl Runs {
    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

fn ran(cx: &EventContext<'_>) {
    cx.extension::<Runs>()
        .expect("the application puts the runs into the extensions")
        .0
        .fetch_add(1, Ordering::SeqCst);
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = Order;

    async fn init(params: OrderId, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            id: params.id,
            tab: params.tab.unwrap_or_else(|| "-".to_owned()),
            count: 0,
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            messages: FeedbackPanel::new(),
            id: Label::new(|order: &Order| order.id),
            tab: Label::new(|order: &Order| order.tab.clone()),
            count: Label::new(|order: &Order| order.count),
            add: Link::new(|order: &mut Order, cx| {
                ran(cx);
                order.count += 1;
            }),
            form: Form::new(order_view::Form {
                save: Button::new(|order: &mut Order, cx| {
                    ran(cx);
                    order.count += 10;
                }),
            }),
        })
    }
}

/// Refuses order 13 to everyone, as an authorization rule would.
struct NoThirteen;

impl PageListener for NoThirteen {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        match page.params::<OrderPage>() {
            Some(order) if order.id == 13 => Err(Error::forbidden("order 13 is nobody's")),
            _ => Ok(()),
        }
    }
}

#[template("templates/expired_members.html")]
struct MembersView;

/// A page for members, which an anonymous visitor is sent to sign in for.
struct MembersPage;

impl Page for MembersPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(MembersView)
    }
}

/// Nobody is signed in, so the members' page sends everyone to sign in (#160).
struct MembersOnly;

impl AccessRule for MembersOnly {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        match cx.is::<MembersPage>() {
            true => Access::SignIn,
            false => Access::Allow,
        }
    }
}

const NOTICE: &str = "This page had expired, so it was started again.";

fn builder(runs: &Runs) -> AppBuilder {
    App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .extension(runs.clone())
        .page_listener(NoThirteen)
        .mode(Mode::Development)
}

fn recreating(runs: &Runs, notice: bool) -> App {
    builder(runs).expired_pages(ExpiredPages::Recreate { notice }).build()
}

/// A memory store whose versions expire when the test says, not by the clock (#1566).
#[derive(Clone, Default)]
struct Expiring(Arc<Mutex<Arc<MemoryStore>>>);

impl Expiring {
    fn store(&self) -> Arc<MemoryStore> {
        self.0.lock().unwrap().clone()
    }

    /// Forgets every version saved so far.
    fn expire(&self) {
        *self.0.lock().unwrap() = Arc::default();
    }
}

impl StateStore for Expiring {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move { self.store().save(key, state, ttl).await })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async move { self.store().load(session, token).await })
    }

    fn instance_of(&self, session: &SessionId, token: &StateToken) -> Option<InstanceId> {
        self.store().instance_of(session, token)
    }

    fn spends_renders(&self) -> bool {
        self.store().spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        Box::pin(async move { self.store().spend(render, ttl).await })
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        Box::pin(async move { self.store().keep(render, token, ttl).await })
    }
}

/// An application whose versions expire with `store`, recreating its pages with the notice.
fn forgetful(runs: &Runs, store: &Expiring) -> App {
    builder(runs)
        .expired_pages(ExpiredPages::Recreate { notice: true })
        .store(store.clone())
        .build()
}

/// As [`forgetful`], running the expired events of the orders' page.
fn late(runs: &Runs, store: &Expiring) -> App {
    builder(runs)
        .run_expired_events_of::<OrderPage>()
        .store(store.clone())
        .build()
}

#[tokio::test]
async fn by_default_an_expired_version_answers_with_the_error_page() {
    let mut tester = Tester::new(builder(&Runs::default()).build());

    tester
        .get("/orders/7?tab=lines&s=gone.1")
        .await
        .assert_status(StatusCode::GONE)
        .assert_contains("<a href=\"/orders/7?tab=lines\">Start the page again</a>");
}

#[tokio::test]
async fn an_expired_version_starts_again_from_its_url_with_the_notice() {
    let mut tester = Tester::new(recreating(&Runs::default(), true));

    tester.get("/orders/7?tab=lines&s=gone.1").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_page::<OrderPage>()
        .assert_text("id", "7")
        .assert_text("tab", "lines")
        .assert_text("count", "0")
        .assert_feedback("messages", &[NOTICE]);

    // The notice is not kept with the version: the page's next version shows none.
    tester.set_javascript(false);
    tester.click("add").await;
    tester.assert_text("count", "1").assert_feedback("messages", &[]);
}

#[tokio::test]
async fn a_page_started_again_without_the_notice_says_nothing() {
    let mut tester = Tester::new(recreating(&Runs::default(), false));

    tester.get("/orders/7?s=gone.1").await;

    tester
        .assert_status(StatusCode::OK)
        .assert_text("id", "7")
        .assert_feedback("messages", &[]);
}

#[tokio::test]
async fn the_notice_is_in_the_language_of_the_application_s_texts() {
    let texts = Texts::builder()
        .add(
            "es",
            "page-recreated = Esta página había caducado, así que se abrió de nuevo.",
        )
        .default_language("es")
        .build()
        .unwrap();
    let app = builder(&Runs::default())
        .texts(texts)
        .expired_pages(ExpiredPages::Recreate { notice: true })
        .build();
    let mut tester = Tester::new(app);

    tester.get("/orders/7?s=gone.1").await;

    tester.assert_feedback("messages", &["Esta página había caducado, así que se abrió de nuevo."]);
}

#[tokio::test]
async fn a_link_of_an_expired_page_without_the_client_never_runs_and_starts_the_page_again() {
    let (runs, versions) = (Runs::default(), Expiring::default());
    let mut tester = Tester::new(forgetful(&runs, &versions));
    tester.set_javascript(false);
    tester.get("/orders/7?tab=lines").await;
    versions.expire();

    tester.click("add").await;

    assert_eq!(runs.count(), 0, "the handler of an expired page never runs");
    tester
        .assert_page::<OrderPage>()
        .assert_text("count", "0")
        .assert_text("tab", "lines")
        .assert_feedback("messages", &[NOTICE]);
    let url = tester.url();
    assert!(url.starts_with("/orders/7?tab=lines&s="), "{url}");
    assert!(
        !url.contains("e=") && !url.contains('~'),
        "neither the event nor the render: {url}"
    );
}

#[tokio::test]
async fn a_form_of_an_expired_page_without_the_client_never_runs_and_starts_the_page_again() {
    let (runs, versions) = (Runs::default(), Expiring::default());
    let mut tester = Tester::new(forgetful(&runs, &versions));
    tester.set_javascript(false);
    tester.get("/orders/7").await;
    versions.expire();

    tester.form("form").submit_with("save").await;

    assert_eq!(runs.count(), 0);
    tester
        .assert_page::<OrderPage>()
        .assert_text("count", "0")
        .assert_feedback("messages", &[NOTICE]);
    assert!(tester.url().starts_with("/orders/7?s="), "{}", tester.url());
}

#[tokio::test]
async fn an_ajax_event_of_an_expired_page_reloads_it_and_it_starts_again() {
    let (runs, versions) = (Runs::default(), Expiring::default());
    let mut tester = Tester::new(forgetful(&runs, &versions));
    tester.get("/orders/7?tab=lines").await;
    tester.click("add").await;
    assert_eq!(runs.count(), 1);
    assert!(tester.url().contains("s="), "{}", tester.url());
    versions.expire();

    tester.click("add").await;

    assert!(tester.ajax_answer().is_some_and(|answer| answer.reload));
    assert_eq!(runs.count(), 1, "the handler of an expired page never runs");
    tester
        .assert_page::<OrderPage>()
        .assert_text("count", "0")
        .assert_feedback("messages", &[NOTICE]);
}

#[tokio::test]
async fn the_page_guards_refuse_a_page_started_again_as_any_fresh_visit() {
    let mut tester = Tester::new(recreating(&Runs::default(), true));

    tester
        .get("/orders/13?s=gone.1")
        .await
        .assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_component_s_resource_of_an_expired_version_stays_gone() {
    let mut tester = Tester::new(recreating(&Runs::default(), true));
    tester.get("/orders/7").await;

    let fetched = tester.fetch_url("/orders/7?s=gone.1&r=count.csv").await;

    assert_eq!(fetched.status(), StatusCode::GONE);
}

#[tokio::test]
async fn the_access_rules_send_a_page_started_again_to_sign_in_as_any_fresh_visit() {
    let app = builder(&Runs::default())
        .mount::<MembersPage>("/members")
        .access_rule(MembersOnly)
        .sign_in_page::<OrderPage>(OrderId { id: 1, tab: None })
        .expired_pages(ExpiredPages::Recreate { notice: true })
        .build();
    let mut tester = Tester::new(app);

    tester.get("/members?s=gone.1").await;

    tester.assert_page::<OrderPage>().assert_text("id", "1");
}

#[tokio::test]
async fn an_expired_event_runs_on_the_state_of_its_url_s_parameters() {
    for javascript in [false, true] {
        for link in [false, true] {
            let (runs, versions) = (Runs::default(), Expiring::default());
            let mut tester = Tester::new(late(&runs, &versions));
            tester.set_javascript(javascript);
            tester.get("/orders/7?tab=lines").await;
            versions.expire();

            let count = if link {
                tester.click("add").await;
                "1"
            } else {
                tester.form("form").submit_with("save").await;
                "10"
            };

            assert_eq!(runs.count(), 1);
            tester
                .assert_page::<OrderPage>()
                .assert_text("id", "7")
                .assert_text("tab", "lines")
                .assert_text("count", count);
        }
    }
}

/// Refuses every page once it is closed.
#[derive(Clone, Default)]
struct Closed(Arc<std::sync::atomic::AtomicBool>);

impl PageListener for Closed {
    fn making(&self, _page: &PageStart<'_>) -> Result<()> {
        match self.0.load(Ordering::SeqCst) {
            true => Err(Error::forbidden("closed")),
            false => Ok(()),
        }
    }
}

#[tokio::test]
async fn the_page_guards_refuse_the_page_an_expired_event_starts_again() {
    let (runs, closed, versions) = (Runs::default(), Closed::default(), Expiring::default());
    let app = builder(&runs)
        .run_expired_events_of::<OrderPage>()
        .page_listener(closed.clone())
        .store(versions.clone())
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(false);
    tester.get("/orders/7").await;
    versions.expire();
    closed.0.store(true, Ordering::SeqCst);

    tester.click("add").await;

    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(runs.count(), 0);
}

#[test]
#[should_panic(expected = "which is not mounted as a page")]
fn the_expired_events_of_a_page_not_mounted_are_a_mistake_found_at_startup() {
    App::builder().run_expired_events_of::<OrderPage>().build();
}
