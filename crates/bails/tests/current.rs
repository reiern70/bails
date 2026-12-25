//! The current request from anywhere in its code (#187): what code that is given no context reads of the request, the
//! page, route, component and event it reached, its language, its session and the application's values, in a page's
//! `init`, `load` and `build`, while rendering, in a handler by Ajax, without JavaScript and over the socket, in an
//! `on_topic` handler, in a mounted resource and a component's, at a download's URL and in the error pages; never in a
//! task the request spawns unless it carries it on purpose, and never outside a request.

use std::sync::{Arc, Mutex};

use bails::push::{Push, TopicOf};
use bails::{
    Answer, App, ComponentExt, DataPage, Download, ErrorPage, Handle, Label, Link, Loaded, Markup, Mode, PageContext,
    RenderContext, Resource, ResourceContext, Result, current, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const GREETING: Handle = Handle::new();
const PUSHED: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

/// What the code of the requests saw, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

/// Notes what code without a context sees of the current request, at `place`.
fn note(place: &str) {
    let seen = current::extension::<Seen>().expect("the application's values");
    let line = match current::request() {
        Some(request) => format!(
            "{place}: page {} route {} component {} event {} resource {} ajax {} language {}",
            request.page().map_or("-", |page| page.rsplit("::").next().unwrap()),
            request.route().unwrap_or("-"),
            request.component().map_or("-".to_owned(), ToString::to_string),
            request.event().unwrap_or("-"),
            request.resource().unwrap_or("-"),
            request.is_ajax(),
            request.language(),
        ),
        None => format!("{place}: none"),
    };
    seen.0.lock().unwrap().push(line);
}

/// What the session keeps.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

/// A service deep in the application, which takes no context: the application's greeting in the request's language,
/// with the user's name once they logged in.
fn greeting() -> String {
    let request = current::request().expect("a current request");
    let hello = request.text("hello").unwrap_or_else(|_| "Hello".to_owned());
    match request.session::<Visit>().expect("the session").user.as_deref() {
        Some(user) => format!("{hello} {user}"),
        None => hello,
    }
}

#[template("templates/current.html")]
struct ShopView;

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    pushed: u32,
}

type View = Loaded<Shop, ()>;

/// A component whose element gets the URL of its resource `list`.
struct Files;

impl<S> bails::Component<S> for Files {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("list");
        cx.set_attribute("data-url", &url);
        cx.render_element(markup, &(), state)
    }
}

struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        note("init");
        // A task the request spawns is not the request's, unless it carries it.
        let spawned = tokio::spawn(async { current::request().is_none() }).await.unwrap();
        let carried = tokio::spawn(current::scope(async {
            tokio::task::yield_now().await;
            current::request().and_then(|request| request.route().map(str::to_owned))
        }))
        .await
        .unwrap();
        let seen = current::extension::<Seen>().unwrap();
        seen.0.lock().unwrap().push(format!(
            "spawned: none {spawned}, carried {}",
            carried.as_deref().unwrap_or("-")
        ));
        Ok(Shop::default())
    }

    async fn load(_state: &Shop, _cx: &PageContext<'_>) -> Result<()> {
        note("load");
        Ok(())
    }

    fn build(_page: &View) -> Box<dyn bails::Component<View>> {
        note("build");
        Box::new(ShopView {
            greeting: Label::new(|_: &View| {
                note("render");
                greeting()
            })
            .handle(GREETING),
            buy: Link::new(|_: &mut View, cx| {
                note("buy");
                // A context's guard of the session holds it: the current request cannot read it meanwhile.
                let guard = cx.session::<Visit>().expect("the session");
                let refused = current::request().unwrap().session::<Visit>().is_err();
                drop(guard);
                let seen = current::extension::<Seen>().unwrap();
                seen.0
                    .lock()
                    .unwrap()
                    .push(format!("buy: refused while held {refused}"));
                cx.add(&GREETING);
            }),
            login: Link::new(|_: &mut View, cx| {
                cx.session::<Visit>().expect("the session").user = Some("ana".into());
                cx.add(&GREETING);
            }),
            files: Files.with_resource("list", |_params, _: &mut View, _cx| {
                note("list");
                Ok(Answer::text("a.txt"))
            }),
            export: Link::new(|_: &mut View, cx| {
                cx.download(Download::resource("files", "list"))
                    .expect("the files have a resource");
            }),
            pushed: Label::new(|page: &View| page.pushed)
                .on_topic(NEWS, |page: &mut View, cx, ()| {
                    note("push");
                    page.pushed += 1;
                    cx.add(&PUSHED);
                })
                .handle(PUSHED),
        })
    }
}

/// The sales of a year.
struct Report;

#[derive(Serialize, Deserialize)]
struct Year {
    year: u16,
}

impl Resource for Report {
    type Params = Year;

    async fn respond(params: Year, _cx: &ResourceContext<'_>) -> Result<Answer> {
        note("report");
        Ok(Answer::text(format!("{}", params.year)))
    }
}

fn builder(seen: &Seen) -> bails::AppBuilder {
    App::builder()
        .mount::<ShopPage>("/shop")
        .mount_resource::<Report>("/reports/{year}")
        .session::<Visit>()
        .mode(Mode::Development)
        .extension(seen.clone())
        .error_pages(|page: &ErrorPage<'_>| {
            note("error page");
            format!("<!DOCTYPE html><title>{}</title>", page.status())
        })
}

#[tokio::test]
async fn a_page_s_code_reads_the_current_request_without_a_context() {
    let seen = Seen::default();
    let mut tester = Tester::new(builder(&seen).build());
    tester.start::<ShopPage>(()).await;
    tester.assert_text("greeting", "Hello");
    assert_eq!(
        seen.take(),
        [
            "init: page ShopPage route /shop component - event - resource - ajax false language und",
            "spawned: none true, carried /shop",
            "load: page ShopPage route /shop component - event - resource - ajax false language und",
            // Once to initialize the page's components (#766), once to render them.
            "build: page ShopPage route /shop component - event - resource - ajax false language und",
            "build: page ShopPage route /shop component - event - resource - ajax false language und",
            "render: page ShopPage route /shop component - event - resource - ajax false language und",
        ]
    );

    // An event by Ajax, whose handler and the render of its answer see it, and the session a handler changed.
    tester.click("login").await;
    tester.assert_text("greeting", "Hello ana");
    seen.take();
    tester.click("buy").await;
    let lines = seen.take();
    assert!(
        lines.contains(
            &"buy: page ShopPage route /shop component buy event click resource - ajax true language und".to_owned()
        ),
        "{lines:#?}"
    );
    assert!(lines.contains(&"buy: refused while held true".to_owned()), "{lines:#?}");
    assert!(
        lines.contains(
            &"render: page ShopPage route /shop component buy event click resource - ajax true language und".to_owned()
        ),
        "{lines:#?}"
    );

    // Without JavaScript: a post, then the page it goes to.
    tester.set_javascript(false);
    tester.click("buy").await;
    let lines = seen.take();
    assert!(
        lines.contains(
            &"buy: page ShopPage route /shop component buy event click resource - ajax false language und".to_owned()
        ),
        "{lines:#?}"
    );
    assert!(current::request().is_none(), "none outside a request");
}

#[tokio::test]
async fn the_request_s_language_is_the_one_it_is_answered_in() {
    let seen = Seen::default();
    let texts = bails::Texts::builder()
        .default_language("en")
        .add("en", "hello = Hello")
        .add("es", "hello = Hola")
        .build()
        .unwrap();
    let mut tester = Tester::new(builder(&seen).texts(texts).build());
    tester.set_header(http::header::ACCEPT_LANGUAGE, "es-PA, es;q=0.9");
    tester.start::<ShopPage>(()).await;
    tester.assert_text("greeting", "Hola");
    let lines = seen.take();
    assert!(lines[0].ends_with("language es"), "{lines:#?}");
    assert_eq!(current::language(), None, "none outside a request");
}

#[tokio::test]
async fn resources_and_error_pages_read_the_current_request() {
    let seen = Seen::default();
    let mut tester = Tester::new(builder(&seen).build());

    let report = tester.fetch::<Report>(Year { year: 2026 }).await;
    assert_eq!(report.text(), "2026");
    assert_eq!(
        seen.take(),
        ["report: page - route /reports/{year} component - event - resource Report ajax false language und"].map(
            |line| line.replace(
                "resource Report",
                &format!("resource {}", std::any::type_name::<Report>())
            )
        )
    );

    tester.start::<ShopPage>(()).await;
    seen.take();
    let url = tester
        .element("files")
        .expect("the files")
        .attribute("data-url")
        .expect("its URL")
        .to_owned();
    let list = tester.fetch_url(url).await;
    assert_eq!(list.text(), "a.txt");
    let reached = "page ShopPage route /shop component files event - resource list ajax false language und";
    assert_eq!(
        seen.take(),
        [
            format!("load: {reached}"),
            format!("build: {reached}"),
            format!("list: {reached}")
        ]
    );

    // A download's URL reads as the resource it serves.
    tester.click("export").await;
    let file = tester.downloaded().expect("downloaded").clone();
    assert_eq!(file.status(), StatusCode::OK, "{}", file.text());
    let lines = seen.take();
    assert!(
        lines.contains(
            &"list: page ShopPage route /shop component files event - resource list ajax false language und".to_owned()
        ),
        "{lines:#?}"
    );

    tester.get("/nowhere").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(
        seen.take(),
        ["error page: page - route - component - event - resource - ajax false language und"]
    );
}

#[tokio::test]
async fn events_over_the_socket_and_pushes_read_the_current_request() {
    let seen = Seen::default();
    let app = builder(&seen).websockets().build();
    let mut tester = Tester::new(app.clone());
    tester.start::<ShopPage>(()).await.connect().await;
    assert!(tester.events_by_socket());
    seen.take();

    tester.click("buy").await;
    let lines = seen.take();
    assert!(
        lines.contains(
            &"buy: page ShopPage route /shop component buy event click resource - ajax true language und".to_owned()
        ),
        "{lines:#?}"
    );

    app.pusher().send(NEWS, Push::new().fire_of(NEWS, &()).unwrap());
    tester.receive().await;
    tester.assert_text("pushed", "1");
    let lines = seen.take();
    assert!(
        lines.contains(
            &"push: page ShopPage route /shop component pushed event push resource - ajax true language und".to_owned()
        ),
        "{lines:#?}"
    );
}
