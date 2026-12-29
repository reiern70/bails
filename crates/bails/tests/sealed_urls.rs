//! The URLs of pages sealed (#1145): `/orders/~<sealed>` for `/orders/7?tab=lines`, the same for the same parameters;
//! what is in the clear, changed or another page's is not found.

use bails::access::{Access, AccessContext};
use bails::lifecycle::Mapped;
use bails::push::TopicOf;
use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, Container, Download, ErrorKind, Handle, HtmlWriter, Label, Link,
    Markup, Mode, Page, PageContext, PageLink, RenderContext, Resource, ResourceContext, Result, Texts, template,
};
use bails_test::{StatusCode, Tester, without_renders};
use serde::{Deserialize, Serialize};

const ORDER: Handle = Handle::new();

const ORDERS: TopicOf<()> = TopicOf::new("orders");

#[template("templates/sealed_urls.html")]
struct OrderView;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Order {
    id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tab: Option<String>,
}

fn order(id: u32, tab: &str) -> Order {
    Order {
        id,
        tab: (!tab.is_empty()).then(|| tab.to_owned()),
    }
}

/// What the page's context says of URLs, written as text.
struct Written(fn(&RenderContext<'_>) -> String);

impl Component<Order> for Written {
    fn render(&self, markup: &Markup, _state: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = (self.0)(cx);
        cx.open_tag(markup);
        let out: &mut HtmlWriter = cx.out();
        out.text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

struct OrderPage;

impl Page for OrderPage {
    type Params = Order;
    type State = Order;

    async fn init(params: Order, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(params)
    }

    fn params(order: &Order) -> Option<Order> {
        Some(order.clone())
    }

    fn access(_params: Option<&Order>, cx: &AccessContext<'_>) -> Access {
        match cx.header("x-anonymous") {
            Some(_) => Access::SignIn,
            None => Access::Allow,
        }
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            order: Label::new(|order: &Order| format!("{} {}", order.id, order.tab.as_deref().unwrap_or("-")))
                .on_topic(ORDERS, |_: &mut Order, cx, ()| cx.add(&ORDER))
                .handle(ORDER),
            next: PageLink::to::<OrderPage>(|order: &Order| self::order(order.id + 1, "")),
            here: PageLink::to::<OrderPage>(|order: &Order| self::order(order.id, "")),
            again: Link::new(|_: &mut Order, cx| cx.add(&ORDER)),
            following: Link::new(|order: &mut Order, cx| {
                cx.redirect::<OrderPage>(self::order(order.id + 1, "lines"))
                    .expect("the page is mounted");
            }),
            export: Link::new(|_: &mut Order, cx| {
                cx.download(Download::resource("rows", "csv"))
                    .expect("the component has a resource");
            }),
            with: Written(|cx| cx.page_url_with("tab", "notes")),
            path: Written(|cx| {
                let url = |id, tab| cx.url_of::<OrderPage>(&order(id, tab)).expect("the page is mounted");
                format!("{} {}", cx.is_page_path(&url(7, "other")), cx.is_page_path(&url(8, "")))
            }),
            rows: Container::empty().with_resource("csv", |params, order: &mut Order, _cx| {
                Ok(Answer::text(format!(
                    "{} {}",
                    order.id,
                    params.get("q").unwrap_or_default()
                )))
            }),
        })
    }
}

/// A page of one text: what its parameters are.
#[template("templates/base_path_members.html")]
struct TextView;

macro_rules! text_page {
    ($page:ident) => {
        struct $page;

        impl Page for $page {
            type Params = Filter;
            type State = Filter;

            async fn init(params: Filter, _cx: &PageContext<'_>) -> Result<Filter> {
                Ok(params)
            }

            fn build(_: &Filter) -> Box<dyn Component<Filter>> {
                Box::new(TextView {
                    title: Label::new(|filter: &Filter| {
                        format!("{} {}", stringify!($page), filter.q.as_deref().unwrap_or("-"))
                    }),
                })
            }
        }
    };
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Filter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    q: Option<String>,
}

text_page!(SearchPage);
text_page!(HomePage);

fn filter(q: &str) -> Filter {
    Filter { q: Some(q.to_owned()) }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<OrderPage>("/orders/{id}")
        .mount::<SearchPage>("/search")
        .mount::<HomePage>("/")
        .secret([1; 32])
        .mode(Mode::Development)
}

fn sealed() -> AppBuilder {
    builder().seal_urls(true)
}

async fn status_of(app: &App, url: &str) -> StatusCode {
    let mut tester = Tester::new(app.clone());
    tester.get(url).await;
    tester.status()
}

#[tokio::test]
async fn a_page_s_url_hides_its_parameters_and_opens_it() {
    let app = sealed().build();
    let url = app.url_of::<OrderPage>(&order(7, "lines")).unwrap();
    assert!(url.starts_with("/orders/~"), "{url}");
    assert!(
        !url.contains("lines") && !url.contains('?') && !url[9..].contains('/'),
        "{url}"
    );
    assert_eq!(
        url,
        app.url_of::<OrderPage>(&order(7, "lines")).unwrap(),
        "one page, one URL"
    );
    assert_ne!(url, app.url_of::<OrderPage>(&order(8, "lines")).unwrap());
    let params = app.params_of::<OrderPage>(&url).unwrap();
    assert_eq!((params.id, params.tab.as_deref()), (7, Some("lines")));

    let mut tester = Tester::new(app);
    tester.get(&url).await;
    tester.assert_text("order", "7 lines");
}

#[tokio::test]
async fn parameters_in_the_clear_are_not_found() {
    let app = sealed().build();
    for url in [
        "/orders/7",
        "/orders/7?tab=lines",
        "/search?q=a",
        "/?q=a",
        "/search?x=1",
        "/search?%71=a",
    ] {
        assert_eq!(status_of(&app, url).await, StatusCode::NOT_FOUND, "{url}");
    }
    // Without any parameter nothing is hidden.
    assert_eq!(app.url_of::<SearchPage>(&Filter::default()).unwrap(), "/search");
    assert_eq!(app.url_of::<HomePage>(&Filter::default()).unwrap(), "/");
    for url in ["/search", "/"] {
        assert_eq!(status_of(&app, url).await, StatusCode::OK, "{url}");
    }
    // Beside a sealed URL too.
    let url = app.url_of::<OrderPage>(&order(7, "")).unwrap();
    assert_eq!(
        status_of(&app, &format!("{url}?tab=lines")).await,
        StatusCode::NOT_FOUND
    );
    assert!(app.params_of::<OrderPage>("/orders/7").is_err());
}

#[tokio::test]
async fn a_url_changed_or_of_another_page_does_not_open() {
    // The fallback does not answer for it.
    let app = sealed()
        .fallback(|_| async { Some(Mapped::Redirect("/".into())) })
        .build();
    let search = app.url_of::<SearchPage>(&filter("a")).unwrap();
    let home = app.url_of::<HomePage>(&filter("a")).unwrap();
    assert!(
        search.starts_with("/search/~") && home.starts_with("/~"),
        "{search} {home}"
    );
    for (url, title) in [(&search, "SearchPage a"), (&home, "HomePage a")] {
        let mut tester = Tester::new(app.clone());
        tester.get(url).await;
        tester.assert_text("title", title);
    }
    let token = search.strip_prefix("/search/").unwrap();
    let mut changed = token.to_owned();
    changed.replace_range(5..6, if &token[5..6] == "A" { "B" } else { "A" });
    for url in [
        format!("/search/{changed}"),
        format!("/orders/{token}"),
        format!("/{token}"),
        format!("/search/{token}/x"),
        "/search/~".to_owned(),
        "/orders/~7".to_owned(),
    ] {
        let mut tester = Tester::new(app.clone());
        tester.get(&url).await;
        // The path no sealed page begins is the fallback's, as any other.
        match url.ends_with("/x") {
            true => tester.assert_text("title", "HomePage -"),
            false => tester.assert_status(StatusCode::NOT_FOUND),
        };
    }
}

#[tokio::test]
async fn events_links_and_redirects_write_sealed_urls() {
    for (javascript, websocket) in [(true, false), (true, true), (false, false)] {
        let app = sealed().websockets().build();
        let first = app.url_of::<OrderPage>(&order(7, "lines")).unwrap();
        let next = app.url_of::<OrderPage>(&order(8, "lines")).unwrap();
        let mut tester = Tester::new(app.clone());
        tester.set_javascript(javascript).set_websocket(websocket);
        tester.start::<OrderPage>(order(7, "lines")).await;
        tester.assert_not_contains("/orders/7").assert_not_contains("/orders/8");
        // The current link is told though its URL has no `tab`.
        tester.assert_attribute("here", "aria-current", "page");
        tester.assert_no_attribute("next", "aria-current");
        tester.assert_text("with", &app.url_of::<OrderPage>(&order(7, "notes")).unwrap());
        tester.assert_text("path", "true false");
        tester.click("again").await;
        tester.assert_text("order", "7 lines");
        assert!(tester.url().starts_with(&first), "{}", tester.url());
        tester.click("following").await;
        tester.assert_text("order", "8 lines");
        assert!(tester.url().starts_with(&next), "{}", tester.url());
        assert_eq!(tester.params::<OrderPage>().id, 8);
    }
}

#[tokio::test]
async fn a_push_token_does_not_show_the_parameters() {
    // `id=7`, as a token of a page in the clear writes it.
    let shown = "~paWQ9N";
    let mut tester = Tester::new(builder().build());
    tester.start::<OrderPage>(order(7, "")).await;
    tester.assert_contains(shown);
    let mut tester = Tester::new(sealed().build());
    tester.start::<OrderPage>(order(7, "")).await;
    tester.assert_contains("data-bails-push").assert_not_contains(shown);
}

#[tokio::test]
async fn a_component_s_resource_answers_at_a_sealed_url_and_is_downloaded() {
    let mut tester = Tester::new(sealed().build());
    tester.start::<OrderPage>(order(7, "lines")).await;
    let own = tester.url().to_owned();
    tester.click("again").await;
    assert_eq!(tester.url(), own, "the event changed nothing (#1862)");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let state = without_renders(answer.state.as_deref().expect("its state"));
    let url = format!("{own}?s={state}&r=rows.csv&q=x");
    // What its script asks for is its own, in the clear.
    assert_eq!(tester.fetch_url(url).await.text(), "7 x");
    tester.click("export").await;
    assert_eq!(tester.downloaded().expect("a download").text(), "7 ");
}

#[tokio::test]
async fn the_language_and_the_base_path_stay_in_front() {
    let texts = Texts::builder()
        .add("en", "hi = Hello")
        .add("es", "hi = Hola")
        .default_language("en")
        .build()
        .unwrap();
    let app = sealed().texts(texts).language_prefix(true).base_path("/shop").build();
    let url = app.url_of::<OrderPage>(&order(7, "lines")).unwrap();
    let spanish = url.replace("/shop/", "/shop/es/");
    let mut tester = Tester::new(app.clone());
    for (url, notes) in [(&url, "/shop/orders/~"), (&spanish, "/shop/es/orders/~")] {
        tester.get(url).await;
        tester.assert_text("order", "7 lines");
        tester.assert_text("path", "true false");
        tester.assert_attribute("here", "aria-current", "page");
        let with = tester.element("with").unwrap().text().to_owned();
        assert!(with.starts_with(notes), "{with}");
        tester.get(&with).await;
        tester.assert_text("order", "7 notes");
        tester.click("following").await;
        assert!(tester.url().starts_with(notes), "{}", tester.url());
        tester.assert_text("order", "8 lines");
    }
    assert_eq!(status_of(&app, "/shop/es/orders/7").await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_page_alone_is_sealed() {
    let app = builder().seal_urls_of::<OrderPage>().build();
    assert!(app.url_of::<OrderPage>(&order(7, "")).unwrap().starts_with("/orders/~"));
    assert_eq!(app.url_of::<SearchPage>(&filter("a")).unwrap(), "/search?q=a");
    assert_eq!(status_of(&app, "/search?q=a").await, StatusCode::OK);
    assert_eq!(status_of(&app, "/orders/7").await, StatusCode::NOT_FOUND);
    // By default none is.
    let app = builder().build();
    assert_eq!(app.url_of::<OrderPage>(&order(7, "")).unwrap(), "/orders/7");
    assert_eq!(status_of(&app, "/orders/7").await, StatusCode::OK);
}

#[test]
#[should_panic(expected = "which is not mounted as a page")]
fn a_page_sealed_is_mounted() {
    App::builder().seal_urls_of::<OrderPage>().build();
}

#[tokio::test]
async fn a_previous_secret_opens_the_bookmarks() {
    let url = sealed().build().url_of::<OrderPage>(&order(7, "lines")).unwrap();
    let rotated = sealed().secret([2; 32]).previous_secrets([[1; 32]]).build();
    assert_eq!(status_of(&rotated, &url).await, StatusCode::OK);
    assert_ne!(rotated.url_of::<OrderPage>(&order(7, "lines")).unwrap(), url);
    let other = sealed().secret([2; 32]).build();
    assert_eq!(status_of(&other, &url).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_sign_in_page_s_url_is_sealed() {
    let app = sealed().sign_in_page::<SearchPage>(filter("login")).build();
    let sign_in = app.url_of::<SearchPage>(&filter("login")).unwrap();
    let mut tester = Tester::new(app);
    tester.set_header(http::HeaderName::from_static("x-anonymous"), "1");
    tester.start::<OrderPage>(order(7, "")).await;
    tester.assert_text("title", "SearchPage login");
    assert_eq!(tester.url(), sign_in);
}

#[tokio::test]
async fn a_mounted_error_page_s_events_go_to_its_sealed_url() {
    let app = sealed()
        .error_page::<OrderPage>(ErrorKind::NotFound, order(404, "gone"))
        .build();
    let sealed = app.url_of::<OrderPage>(&order(404, "gone")).unwrap();
    let mut tester = Tester::new(app);
    tester.get("/orders/7").await;
    tester.assert_status(StatusCode::NOT_FOUND);
    tester.assert_text("order", "404 gone");
    tester.assert_contains(&sealed);
    tester.click("again").await;
    assert!(tester.ajax_answer().is_some());
    tester.assert_updated("order").assert_text("order", "404 gone");
}

#[tokio::test]
async fn a_page_at_two_paths_keeps_the_one_it_is_shown_at() {
    let app = sealed().mount_also::<OrderPage>("/old/{id}").build();
    assert_eq!(status_of(&app, "/old/7").await, StatusCode::NOT_FOUND);
    let url = app.url_of::<OrderPage>(&order(7, "")).unwrap();
    assert!(url.starts_with("/orders/~"), "{url}");
    assert_eq!(
        status_of(&app, &url.replace("/orders/", "/old/")).await,
        StatusCode::NOT_FOUND
    );
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Photo {
    id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<u32>,
}

fn photo(id: u32) -> Photo {
    Photo { id, ..Photo::default() }
}

/// A resource that says its parameters, whose `page` a script may add in the clear.
struct Photos;

impl Resource for Photos {
    type Params = Photo;

    const CLEAR_QUERY: &'static [&'static str] = &["page"];

    async fn respond(photo: Photo, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let size = photo.size.as_deref().unwrap_or("-");
        Ok(Answer::text(format!("{} {size} {}", photo.id, photo.page.unwrap_or(0))))
    }
}

/// A resource whose only parameter is of its query.
struct Found;

impl Resource for Found {
    type Params = Filter;

    async fn respond(filter: Filter, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(filter.q.unwrap_or_default()))
    }
}

/// A resource whose URLs stay in the clear.
struct Open;

impl Resource for Open {
    type Params = Filter;

    const SEALABLE: bool = false;

    async fn respond(filter: Filter, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(filter.q.unwrap_or_default()))
    }
}

fn with_resources(builder: AppBuilder) -> AppBuilder {
    builder
        .mount_resource::<Photos>("/photos/{id}")
        .mount_resource::<Found>("/found")
        .mount_resource::<Open>("/open")
}

async fn fetched(app: &App, url: &str) -> (StatusCode, String) {
    let answer = Tester::new(app.clone()).fetch_url(url).await;
    (answer.status(), answer.text().to_owned())
}

#[tokio::test]
async fn a_resource_s_url_hides_its_parameters_and_opens_it() {
    let app = with_resources(builder()).seal_resource_urls(true).build();
    let large = Photo {
        size: Some("large".to_owned()),
        ..photo(42)
    };
    let url = app.url_of_resource::<Photos>(&large).unwrap();
    assert!(url.starts_with("/photos/~") && !url.contains('?'), "{url}");
    assert_eq!(url, app.url_of_resource::<Photos>(&large).unwrap());
    assert_eq!(fetched(&app, &url).await, (StatusCode::OK, "42 large 0".to_owned()));
    let found = app.url_of_resource::<Found>(&filter("a")).unwrap();
    assert!(found.starts_with("/found/~"), "{found}");
    assert_eq!(fetched(&app, &found).await, (StatusCode::OK, "a".to_owned()));
    // Another resource's, or changed.
    for url in [url.replace("/photos/", "/found/"), format!("{url}A")] {
        assert_eq!(fetched(&app, &url).await.0, StatusCode::NOT_FOUND, "{url}");
    }
    // Without any parameter nothing is hidden, and the pages are not sealed.
    assert_eq!(app.url_of_resource::<Found>(&Filter::default()).unwrap(), "/found");
    assert_eq!(fetched(&app, "/found").await.0, StatusCode::OK);
    assert_eq!(app.url_of::<OrderPage>(&order(7, "")).unwrap(), "/orders/7");
}

#[tokio::test]
async fn a_resource_takes_in_the_clear_the_query_it_names_alone() {
    let app = with_resources(builder()).seal_resource_urls(true).build();
    let url = app.url_of_resource::<Photos>(&photo(42)).unwrap();
    // The page's state, which a script adds, is Bails' own.
    for query in ["page=3", "s=1.2&page=3"] {
        assert_eq!(fetched(&app, &format!("{url}?{query}")).await.1, "42 - 3", "{query}");
    }
    let paged = app
        .url_of_resource::<Photos>(&Photo {
            page: Some(2),
            ..photo(42)
        })
        .unwrap();
    for url in [
        "/photos/42".to_owned(),
        "/photos/42?page=3".to_owned(),
        "/photos/42?r=rows.csv".to_owned(),
        "/found?q=a".to_owned(),
        "/found?%71=a".to_owned(),
        // A component's resource is a page's alone.
        "/found?r=rows.csv&q=a".to_owned(),
        format!("{url}?size=large"),
        format!("{url}?id=43"),
        format!("{url}?r=rows.csv&size=large"),
        // What is sealed is not changed.
        format!("{paged}?page=3"),
        format!("{paged}?p%61ge=3"),
    ] {
        assert_eq!(fetched(&app, &url).await.0, StatusCode::NOT_FOUND, "{url}");
    }
}

#[tokio::test]
async fn a_resource_alone_is_sealed_and_one_may_refuse_it() {
    let app = with_resources(builder()).seal_resource_urls_of::<Photos>().build();
    assert!(
        app.url_of_resource::<Photos>(&photo(42))
            .unwrap()
            .starts_with("/photos/~")
    );
    assert_eq!(app.url_of_resource::<Found>(&filter("a")).unwrap(), "/found?q=a");
    assert_eq!(fetched(&app, "/found?q=a").await.1, "a");
    for app in [
        with_resources(sealed()).build(),
        with_resources(builder()).seal_resource_urls(true).build(),
    ] {
        assert_eq!(app.url_of_resource::<Open>(&filter("a")).unwrap(), "/open?q=a");
        assert_eq!(fetched(&app, "/open?q=a").await.1, "a");
    }
    // The pages' seal leaves the resources in the clear.
    let app = with_resources(sealed()).build();
    assert_eq!(app.url_of_resource::<Photos>(&photo(42)).unwrap(), "/photos/42");
}

#[tokio::test]
async fn a_resource_s_sealed_url_keeps_the_base_path_and_opens_with_a_previous_secret() {
    let app = with_resources(builder())
        .seal_resource_urls(true)
        .base_path("/shop")
        .build();
    let url = app.url_of_resource::<Photos>(&photo(42)).unwrap();
    assert!(url.starts_with("/shop/photos/~"), "{url}");
    let rotated = with_resources(builder())
        .seal_resource_urls(true)
        .base_path("/shop")
        .secret([2; 32])
        .previous_secrets([[1; 32]])
        .build();
    assert_eq!(fetched(&rotated, &url).await.1, "42 - 0");
}

#[test]
#[should_panic(expected = "which is not mounted as a resource")]
fn a_resource_sealed_is_mounted() {
    App::builder().seal_resource_urls_of::<Photos>().build();
}

#[test]
#[should_panic(expected = "whose URLs may not be sealed")]
fn a_resource_that_refuses_it_is_not_sealed() {
    with_resources(App::builder()).seal_resource_urls_of::<Open>().build();
}
