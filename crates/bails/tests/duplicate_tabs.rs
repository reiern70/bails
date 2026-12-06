//! A page opened in a second browser tab goes elsewhere (#180): each page tells the client its instance's public id, the
//! same over its versions and its own in its session, and where a second tab that shows it goes: the application's home
//! page by default, the page's bookmarkable URL, or nowhere, as the application and each page chose. The client does
//! the rest, which its own tests and the browser tests check.

use bails::lifecycle::MappedUrl;
use bails::{
    App, AppBuilder, Component, DuplicateTabs, Error, ErrorKind, Label, Link, Mode, Page, PageContext, Result, Texts,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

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
