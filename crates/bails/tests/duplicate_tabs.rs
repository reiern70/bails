//! A page opened in a second browser tab goes elsewhere (#180): each page tells the client its instance's public id, the
//! same over its versions and its own in its session, and where a second tab that shows it goes: the application's home
//! page by default, the page's bookmarkable URL, or nowhere, as the application and each page chose. The client does
//! the rest, which its own tests and the browser tests check.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use bails::access::{Access, AccessContext, AccessRule};
use bails::lifecycle::{MappedUrl, PageInfo, PageListener, PageStart};
use bails::{
    App, AppBuilder, Component, DataPage, DuplicateTabs, Error, ErrorKind, Label, Link, Loaded, Mode, Page,
    PageContext, Result, Texts, template,
};
use bails_test::Tester;
use bytes::Bytes;
use http::StatusCode;
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[template("templates/counter.html")]
struct CounterView;

/// What the counter's URL carries.
#[derive(Default, Serialize, Deserialize)]
struct From {
    from: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Count {
    count: u32,
    from: Option<String>,
}

/// A counter, whose URL keeps where its visitor came from.
struct CounterPage;

impl Page for CounterPage {
    type Params = From;
    type State = Count;

    async fn init(params: From, _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count {
            count: 0,
            from: params.from,
        })
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        Box::new(CounterView {
            count: Label::new(|count: &Count| count.count),
            increment: Link::new(|count: &mut Count, _cx| count.count += 1),
        })
    }

    fn params(count: &Count) -> Option<From> {
        Some(From {
            from: count.from.clone(),
        })
    }
}

/// Another counter, mounted at `/`, which the application may make its home page.
struct StartPage;

impl Page for StartPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        Box::new(CounterView {
            count: Label::new(|count: &Count| count.count),
            increment: Link::new(|count: &mut Count, _cx| count.count += 1),
        })
    }
}

/// A page that is not mounted.
struct NowherePage;

impl Page for NowherePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        unreachable!("never mounted")
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<CounterPage>("/counter")
        .mount::<StartPage>("/")
        .mode(Mode::Development)
}

/// The content of the page's `<meta name="{name}">`, as written: escaped.
fn meta<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let start = format!("<meta name=\"{name}\" content=\"");
    let at = html.find(&start)? + start.len();
    let end = html[at..].find('"')?;
    Some(&html[at..at + end])
}

fn page_id(tester: &Tester) -> String {
    meta(tester.html(), "bails-page")
        .unwrap_or_else(|| panic!("the page has its public id: {}", tester.html()))
        .to_owned()
}

fn away(tester: &Tester) -> String {
    meta(tester.html(), "bails-away")
        .unwrap_or_else(|| panic!("the page says where a second tab goes: {}", tester.html()))
        .to_owned()
}

#[tokio::test]
async fn by_default_a_second_tab_goes_to_the_home_page() {
    let mut tester = Tester::new(builder().build());

    tester.get("/counter?from=mail").await;

    assert_eq!(away(&tester), "/");
    let id = page_id(&tester);
    assert_eq!(id.len(), 22, "{id}");
    assert!(
        id.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "{id}"
    );
    // The client's script comes after the metas it reads.
    let script = tester.html().find("<script src=\"/_bails/client-").unwrap();
    assert!(tester.html().find("bails-away").unwrap() < script);
}

#[tokio::test]
async fn the_public_id_stays_over_the_versions_and_is_the_instance_s_own() {
    let app = builder().build();
    let mut tester = Tester::new(app.clone());

    tester.get("/counter").await;
    let first = page_id(&tester);
    // Its next versions, and the version shown again, as a reload does.
    tester.click("increment").await;
    tester.assert_text("count", "1");
    assert_eq!(page_id(&tester), first);
    let url = tester.url().to_owned();
    assert!(url.contains("s="), "{url}");
    tester.get(&url).await;
    assert_eq!(page_id(&tester), first);
    // It names no token of the page or the session.
    assert!(!tester.html().contains(&format!("content=\"{first}~")));
    assert_ne!(meta(tester.html(), "bails-state").unwrap(), first);
    assert_ne!(meta(tester.html(), "bails-token").unwrap(), first);

    // A fresh visit makes another instance, with another id.
    tester.get("/counter").await;
    assert_ne!(page_id(&tester), first);

    // Another session's instances have others.
    let mut other = Tester::new(app);
    other.get("/counter").await;
    assert_ne!(page_id(&other), first);
}

#[tokio::test]
async fn the_home_page_is_the_one_the_application_names() {
    let mut tester = Tester::new(builder().home::<CounterPage>().build());

    tester.get("/").await;

    assert_eq!(away(&tester), "/counter");
}

#[tokio::test]
async fn recreate_sends_a_second_tab_to_the_page_s_bookmarkable_url() {
    let mut tester = Tester::new(builder().duplicate_tabs(DuplicateTabs::Recreate).build());

    tester.get("/counter?from=mail").await;
    assert_eq!(away(&tester), "/counter?from=mail");
    // Its later versions too: their URL without `s`.
    tester.click("increment").await;
    assert_eq!(away(&tester), "/counter?from=mail");
}

#[tokio::test]
async fn without_a_home_page_a_second_tab_goes_to_the_page_s_bookmarkable_url() {
    let app = App::builder().mount::<CounterPage>("/counter").build();
    assert_eq!(app.home_url().unwrap(), None);
    let mut tester = Tester::new(app);

    tester.get("/counter?from=ad").await;

    assert_eq!(away(&tester), "/counter?from=ad");
}

#[tokio::test]
async fn allow_writes_nothing_and_a_page_may_choose_otherwise() {
    let app = builder()
        .duplicate_tabs(DuplicateTabs::Allow)
        .duplicate_tabs_of::<StartPage>(DuplicateTabs::Recreate)
        .build();
    let mut tester = Tester::new(app);

    tester.get("/counter").await;
    assert_eq!(meta(tester.html(), "bails-page"), None, "{}", tester.html());
    assert_eq!(meta(tester.html(), "bails-away"), None, "{}", tester.html());

    tester.get("/").await;
    assert_eq!(away(&tester), "/");
    page_id(&tester);
}

#[tokio::test]
async fn a_page_s_own_choice_counts_over_the_application_s_and_the_last_one_counts() {
    let app = builder()
        .duplicate_tabs_of::<CounterPage>(DuplicateTabs::Recreate)
        .duplicate_tabs_of::<CounterPage>(DuplicateTabs::Allow)
        .build();
    let mut tester = Tester::new(app);

    tester.get("/counter").await;
    assert_eq!(meta(tester.html(), "bails-page"), None, "{}", tester.html());

    tester.get("/").await;
    assert_eq!(away(&tester), "/");
}

#[tokio::test]
async fn the_url_is_mapped_and_escaped_as_every_url_bails_writes() {
    let app = builder()
        .home::<CounterPage>()
        .url_listener(|url: &mut MappedUrl<'_>| {
            if url.page().is_some() {
                url.set("tenant", "acme")?;
            }
            Ok(())
        })
        .build();
    let mut tester = Tester::new(app);

    tester.get("/?tenant=acme").await;

    assert_eq!(away(&tester), "/counter?tenant=acme");
    let mut tester = Tester::new(
        builder()
            .duplicate_tabs(DuplicateTabs::Recreate)
            .url_listener(|url: &mut MappedUrl<'_>| {
                if url.page().is_some() {
                    url.set("tenant", "a&b\"<")?;
                }
                Ok(())
            })
            .build(),
    );
    tester.get("/counter").await;
    let written = away(&tester);
    assert!(!written.contains(['"', '<']), "{written}");
    assert!(written.contains("&amp;") || written.contains("%26"), "{written}");
}

#[tokio::test]
async fn the_url_keeps_the_language_the_request_s_path_began_with() {
    let texts = || {
        Texts::builder()
            .add("en", "greeting = Hello")
            .add("es", "greeting = Hola")
            .default_language("en")
            .build()
            .expect("the texts read")
    };
    let mut tester = Tester::new(builder().texts(texts()).language_prefix(true).build());

    tester.get("/es/counter?from=mail").await;
    assert_eq!(away(&tester), "/es/");
    // Its next versions keep it.
    tester.click("increment").await;
    assert!(tester.url().starts_with("/es/counter?"), "{}", tester.url());
    assert_eq!(away(&tester), "/es/");
    // It is the home page in that language, whose own URL keeps it too.
    tester.get("/es/").await;
    tester.assert_page::<StartPage>();
    assert_eq!(away(&tester), "/es/");
    // A path without one gets none.
    tester.get("/counter").await;
    assert_eq!(away(&tester), "/");

    let mut tester = Tester::new(
        builder()
            .texts(texts())
            .language_prefix(true)
            .duplicate_tabs(DuplicateTabs::Recreate)
            .build(),
    );
    tester.get("/es/counter?from=mail").await;
    assert_eq!(away(&tester), "/es/counter?from=mail");
    tester.click("increment").await;
    assert_eq!(away(&tester), "/es/counter?from=mail");
}

#[tokio::test]
async fn a_home_url_that_cannot_be_written_sends_a_second_tab_to_the_page_s_bookmarkable_url() {
    let app = builder()
        .home::<StartPage>()
        .url_listener(|url: &mut MappedUrl<'_>| match url.path() {
            "/" => Err(Error::new(ErrorKind::Internal, "no tenant")),
            _ => Ok(()),
        })
        .build();
    let mut tester = Tester::new(app);

    tester.get("/counter?from=mail").await;

    tester.assert_page::<CounterPage>();
    assert_eq!(away(&tester), "/counter?from=mail");
}

#[test]
#[should_panic(expected = "duplicate_tabs_of names")]
fn a_page_that_is_not_mounted_is_a_mistake_found_at_startup() {
    let _ = builder().duplicate_tabs_of::<NowherePage>(DuplicateTabs::Allow).build();
}

// A copy of the page for the second tab (#318).

/// The runs of [`StockPage`]'s `init` and `load`.
static MADE: AtomicU32 = AtomicU32::new(0);
static LOADED: AtomicU32 = AtomicU32::new(0);

#[template("templates/counter.html")]
struct StockView;

/// A page that loads data for its state.
struct StockPage;

impl DataPage for StockPage {
    type Params = ();
    type State = Count;
    type Data = u32;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        MADE.fetch_add(1, Ordering::SeqCst);
        Ok(Count::default())
    }

    async fn load(state: &Count, _cx: &PageContext<'_>) -> Result<u32> {
        LOADED.fetch_add(1, Ordering::SeqCst);
        Ok(state.count * 10)
    }

    fn build(_page: &Loaded<Count, u32>) -> Box<dyn Component<Loaded<Count, u32>>> {
        Box::new(StockView {
            count: Label::new(|page: &Loaded<Count, u32>| *page.data()),
            increment: Link::new(|page: &mut Loaded<Count, u32>, _cx| page.count += 1),
        })
    }
}

/// A second tab's request for a copy of the page the tester shows, with the client's fields as `change` leaves them.
async fn fork(tester: &Tester, app: &App, change: impl FnOnce(&mut Vec<(String, String)>)) -> (StatusCode, String) {
    let token = |name: &str| meta(tester.html(), name).expect("the page's token").to_owned();
    let mut fields = vec![
        ("bails-state".to_owned(), token("bails-state")),
        ("bails-token".to_owned(), token("bails-token")),
        ("bails-fork".to_owned(), "1".to_owned()),
    ];
    change(&mut fields);
    send(tester, app, &away(tester), &fields, "same-origin").await
}

async fn send(tester: &Tester, app: &App, url: &str, fields: &[(String, String)], site: &str) -> (StatusCode, String) {
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish();
    let mut request = http::Request::post(url)
        .header("host", "app.test")
        .header("sec-fetch-site", site)
        .header("bails-ajax", "1")
        .header("content-type", "application/x-www-form-urlencoded");
    if let Some(session) = tester.cookie("bails-session") {
        request = request.header("cookie", format!("bails-session={session}"));
    }
    let response = app
        .clone()
        .call(request.body(Full::new(Bytes::from(body))).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// The Ajax answer of a page whose state is gone, which names no copy.
const EXPIRED: (StatusCode, &str) = (StatusCode::OK, r#"{"v":1,"reload":true}"#);

/// Where the answer sends the browser.
fn redirect((status, body): (StatusCode, String)) -> String {
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: serde_json::Value = serde_json::from_str(&body).unwrap();
    answer["redirect"].as_str().expect("the copy's URL").to_owned()
}

fn forking() -> App {
    builder().duplicate_tabs(DuplicateTabs::Fork).build()
}

#[tokio::test]
async fn a_fork_is_a_new_instance_with_the_state_the_tab_shows_that_goes_its_own_way() {
    let app = forking();
    let mut tester = Tester::new(app.clone());
    tester.get("/counter?from=mail").await;
    tester.click("increment").await;
    assert_eq!(meta(tester.html(), "bails-fork"), Some("1"));
    assert_eq!(away(&tester), "/counter?from=mail");
    let (first, first_id) = (tester.url().to_owned(), page_id(&tester));

    let copy = redirect(fork(&tester, &app, |_| ()).await);

    assert!(copy.starts_with("/counter?from=mail&s="), "{copy}");
    assert_ne!(copy, first);
    tester.get(&copy).await;
    tester.assert_text("count", "1");
    assert_ne!(page_id(&tester), first_id);
    tester.click("increment").await;
    tester.click("increment").await;
    tester.assert_text("count", "3");
    // The first tab's page is as it was, and its events go on: the copy spent none of its renders.
    tester.get(&first).await;
    tester.assert_text("count", "1");
    assert_eq!(page_id(&tester), first_id);
    tester.click("increment").await;
    tester.assert_text("count", "2");
    tester.get(&copy).await;
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_fork_copies_the_version_the_tab_shows_not_the_last() {
    let app = forking();
    let mut tester = Tester::new(app.clone());
    tester.get("/counter").await;
    tester.click("increment").await;
    let shown = tester.url().to_owned();
    tester.click("increment").await;
    tester.get(&shown).await;
    tester.assert_text("count", "1");

    let copy = redirect(fork(&tester, &app, |_| ()).await);

    tester.get(&copy).await;
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_fork_of_a_data_page_loads_its_data_again_and_runs_no_init() {
    let app = builder()
        .mount::<StockPage>("/stock")
        .duplicate_tabs_of::<StockPage>(DuplicateTabs::Fork)
        .build();
    let mut tester = Tester::new(app.clone());
    tester.get("/stock").await;
    tester.click("increment").await;
    tester.assert_text("count", "10");
    let (made, loaded) = (MADE.load(Ordering::SeqCst), LOADED.load(Ordering::SeqCst));

    let copy = redirect(fork(&tester, &app, |_| ()).await);
    tester.get(&copy).await;

    tester.assert_text("count", "10");
    assert_eq!(MADE.load(Ordering::SeqCst), made);
    assert_eq!(LOADED.load(Ordering::SeqCst), loaded + 1);
    // The application's other pages keep its choice.
    tester.get("/counter").await;
    assert_eq!(meta(tester.html(), "bails-fork"), None);
}

#[tokio::test]
async fn a_fork_is_guarded_as_an_event() {
    let app = forking();
    let mut tester = Tester::new(app.clone());
    tester.get("/counter").await;
    let without = |name: &'static str| move |fields: &mut Vec<(String, String)>| fields.retain(|(n, _)| n != name);

    let (status, _) = fork(&tester, &app, without("bails-token")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = fork(&tester, &app, without("bails-state")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A `POST` that asks for no copy is refused as on any page.
    let (status, _) = fork(&tester, &app, without("bails-fork")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let (status, body) = fork(&tester, &app, |fields| fields[0].1 = "forged~render".into()).await;
    assert_eq!((status, body.as_str()), EXPIRED);

    let fields = [
        ("bails-state", "bails-state"),
        ("bails-token", "bails-token"),
        ("bails-fork", ""),
    ]
    .map(|(name, from)| (name.to_owned(), meta(tester.html(), from).unwrap_or("1").to_owned()));
    let (status, _) = send(&tester, &app, "/counter", &fields, "cross-site").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Another session's page cannot be copied.
    let mut other = Tester::new(app.clone());
    other.get("/counter").await;
    let state = meta(tester.html(), "bails-state").unwrap().to_owned();
    let (status, body) = fork(&other, &app, |fields| fields[0].1 = state).await;
    assert_eq!((status, body.as_str()), EXPIRED);
    // A page whose second tab goes elsewhere makes none.
    let plain = builder().build();
    let mut tester = Tester::new(plain.clone());
    tester.get("/counter").await;
    let (status, _) = send(&tester, &plain, "/counter", &fields, "same-origin").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

/// Hears the pages made, and refuses those its switches say.
#[derive(Default)]
struct Guard {
    heard: Mutex<Vec<&'static str>>,
    refuse_making: AtomicBool,
    refuse_reopening: AtomicBool,
    deny: AtomicBool,
}

/// The guard, as the application holds it.
struct Guarded(Arc<Guard>);

impl PageListener for Guarded {
    fn making(&self, _page: &PageStart<'_>) -> Result<()> {
        self.0.heard.lock().unwrap().push("making");
        match self.0.refuse_making.load(Ordering::SeqCst) {
            true => Err(Error::forbidden("not here")),
            false => Ok(()),
        }
    }

    fn reopening(&self, _page: &PageInfo<'_>) -> Result<()> {
        self.0.heard.lock().unwrap().push("reopening");
        match self.0.refuse_reopening.load(Ordering::SeqCst) {
            true => Err(Error::forbidden("not here")),
            false => Ok(()),
        }
    }

    fn made(&self, _page: &PageInfo<'_>) {
        self.0.heard.lock().unwrap().push("made");
    }

    fn saved(&self, _page: &PageInfo<'_>) {
        self.0.heard.lock().unwrap().push("saved");
    }
}

impl AccessRule for Guarded {
    type Need = ();

    fn page(&self, _cx: &AccessContext<'_>) -> Access {
        match self.0.deny.load(Ordering::SeqCst) {
            true => Access::Deny,
            false => Access::Allow,
        }
    }
}

#[tokio::test]
async fn the_access_rule_and_the_page_listeners_may_refuse_a_fork() {
    let guard = Arc::new(Guard::default());
    let app = builder()
        .duplicate_tabs(DuplicateTabs::Fork)
        .page_listener(Guarded(Arc::clone(&guard)))
        .access_rule(Guarded(Arc::clone(&guard)))
        .build();
    let mut tester = Tester::new(app.clone());
    tester.get("/counter").await;
    let heard = || std::mem::take(&mut *guard.heard.lock().unwrap());
    heard();

    redirect(fork(&tester, &app, |_| ()).await);
    assert_eq!(heard(), ["reopening", "making", "made", "saved"]);

    for refuse in [&guard.refuse_making, &guard.refuse_reopening, &guard.deny] {
        refuse.store(true, Ordering::SeqCst);
        let (status, body) = fork(&tester, &app, |_| ()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert!(!heard().contains(&"saved"));
        refuse.store(false, Ordering::SeqCst);
    }
}
