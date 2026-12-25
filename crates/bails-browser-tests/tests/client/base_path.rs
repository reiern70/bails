//! Applications under base paths (#199) in a real browser, two of them on one host, `/shop` and `/blog`, as Axum serves
//! them with `route_service`: each page's links, events, form, pushes, socket and downloads go below its application's
//! base path, never to the site's root, and each application has a session cookie of its own, `__Host-` with the path
//! `/`, which the other's requests never change.

use axum::Router;
use axum::http::StatusCode;
use bails::push::{Push, TopicOf};
use bails::{
    Answer, App, Button, Component, ComponentExt, Container, Download, Form, Handle, Label, Link, Mode, Page,
    PageContext, Result, TextField, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, saved};
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const HEARD: Handle = Handle::new();
const SAVED: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");

#[template("base_path.html")]
struct BasePathView;

/// What the session keeps: who logged in.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Shop {
    user: String,
    count: u32,
    heard: u32,
    name: String,
    saves: u32,
}

struct ShopPage;

impl Page for ShopPage {
    type Params = ();
    type State = Shop;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Shop> {
        let user = cx.session::<Visit>()?.user.clone().unwrap_or_else(|| "guest".into());
        Ok(Shop {
            user,
            ..Shop::default()
        })
    }

    fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
        Box::new(BasePathView {
            user: Label::new(|shop: &Shop| shop.user.clone()).with_markup_id(),
            count: Label::new(|shop: &Shop| shop.count).handle(COUNT),
            heard: Label::new(|shop: &Shop| shop.heard)
                .on_topic(NEWS, |shop: &mut Shop, cx, ()| {
                    shop.heard += 1;
                    cx.add(&HEARD);
                })
                .handle(HEARD),
            post: Link::new(|shop: &mut Shop, cx| {
                shop.count += 1;
                cx.add(&COUNT);
                cx.push(NEWS, Push::new().fire_of(NEWS, &()).unwrap());
            })
            .with_markup_id(),
            again: Link::new(|_: &mut Shop, cx| cx.redirect::<ShopPage>(()).expect("the page is mounted"))
                .with_markup_id(),
            login: Link::new(|_: &mut Shop, cx| {
                cx.renew_session();
                if let Ok(mut visit) = cx.session::<Visit>() {
                    visit.user = Some("Ana".into());
                }
                cx.redirect::<ShopPage>(()).expect("the page is mounted");
            })
            .with_markup_id(),
            export: Link::new(|_: &mut Shop, cx| {
                cx.download(Download::resource("table", "csv"))
                    .expect("the table has a resource");
            })
            .with_markup_id(),
            table: Container::empty().with_resource("csv", |_params, shop: &mut Shop, _cx| {
                Ok(Answer::bytes("text/csv; charset=utf-8", format!("count,{}", shop.count)).download("shop.csv"))
            }),
            form: Form::new(base_path_view::Form {
                name: TextField::new(lens!(Shop => name)),
                save: Button::new(|shop: &mut Shop, _| shop.saves += 1).with_markup_id(),
            })
            .on("submit", |_: &mut Shop, cx| cx.add(&SAVED)),
            saved: Label::new(|shop: &Shop| format!("Saved {} times, as {:?}.", shop.saves, shop.name)).handle(SAVED),
        })
    }
}

/// The application under `base`, in production, with WebSockets when `sockets`.
fn app(base: &str, sockets: bool) -> App {
    let builder = App::builder()
        .base_path(base)
        .mount::<ShopPage>("/")
        .mode(Mode::Production)
        .session::<Visit>();
    match sockets {
        true => builder.websockets(),
        false => builder,
    }
    .build()
}

/// A site of `apps`, each under its base path, and the rest of the site.
fn site(apps: &[App]) -> Router {
    let mut router = Router::new();
    for app in apps {
        router = router.bails_at_base_path(app.clone());
    }
    router.fallback(|| async { (StatusCode::NOT_FOUND, "the rest of the site") })
}

async fn open(browser: &Browser, server: &Server, path: &str) -> Tab {
    let tab = browser.open(&server.url(path)).await;
    tab.wait_for("window.Bails !== undefined").await;
    tab
}

/// The value and the path of the cookie `name` the tab's URL has.
async fn cookie(tab: &Tab, name: &str) -> Option<(String, String)> {
    let cookies = tab.page().get_cookies().await.expect("the tab's cookies");
    cookies
        .into_iter()
        .find(|cookie| cookie.name == name)
        .map(|cookie| (cookie.value, cookie.path))
}

/// Whether every request for Bails' own paths that `server` got was below one of the applications' base paths.
fn own_paths_below(server: &Server, bases: &[&str]) -> Vec<String> {
    server
        .exchanges()
        .into_iter()
        .map(|exchange| exchange.uri)
        .filter(|uri| uri.contains("/_bails/") && !bases.iter().any(|base| uri.starts_with(&format!("{base}/_bails/"))))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_page_under_a_base_path_works_below_it_and_keeps_a_session_of_its_own() {
    let shop = app("/shop", false);
    let server = Server::start(site(&[shop, app("/blog", false)])).await;
    let browser = Browser::launch().await;
    let folder = browser.allow_downloads().await;
    let tab = open(&browser, &server, "/shop/").await;
    assert_eq!(tab.eval::<String>("Bails.base").await, "/shop");

    // Its pushes' connection, below the base path.
    let connections = server.wait_for_connections(1).await;
    assert!(connections[0].uri.starts_with("/shop/_bails/push?"), "{connections:#?}");

    // An event, by Ajax to the page's URL, and the push it sends back over the connection.
    tab.click(&by_id("bails-post")).await;
    tab.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;
    tab.wait_for("document.getElementById('bails-heard').textContent === '1'")
        .await;
    let ajax = server.ajax();
    assert!(
        ajax.iter().all(|exchange| exchange.uri.starts_with("/shop/?")),
        "{ajax:#?}"
    );

    // A form.
    tab.type_into("form input[type=text]", "Ana").await;
    tab.click(&by_id("bails-form:save")).await;
    tab.wait_for("document.getElementById('bails-saved').textContent === 'Saved 1 times, as \"Ana\".'")
        .await;

    // A download.
    tab.click(&by_id("bails-export")).await;
    assert_eq!(saved(&folder, "shop.csv").await, b"count,1");
    assert!(
        server
            .exchanges()
            .iter()
            .any(|exchange| exchange.uri.starts_with("/shop/_bails/download?t=")
                && exchange.status == Some(StatusCode::OK)),
        "{:#?}",
        server.exchanges()
    );

    // A redirect, which the client follows below the base path.
    tab.run("window.kept = true").await;
    tab.click(&by_id("bails-again")).await;
    tab.wait_for("window.kept === undefined && window.Bails !== undefined")
        .await;
    assert_eq!(tab.eval::<String>("location.pathname").await, "/shop/");
    assert_eq!(tab.text(&by_id("bails-count")).await, "0");

    // The session's cookie, `__Host-` with the path `/`, named for the base path.
    let (session, path) = cookie(&tab, "__Host-bails-session.shop")
        .await
        .expect("the shop's session");
    assert_eq!(path, "/");
    assert_eq!(cookie(&tab, "__Host-bails-session").await, None);

    // The other application of the host has its own, and leaves the shop's as it was.
    let blog = open(&browser, &server, "/blog/").await;
    assert_eq!(blog.eval::<String>("Bails.base").await, "/blog");
    let (blogs, _) = cookie(&blog, "__Host-bails-session.blog")
        .await
        .expect("the blog's session");
    assert_ne!(blogs, session);
    assert_eq!(
        cookie(&tab, "__Host-bails-session.shop").await.map(|(value, _)| value),
        Some(session)
    );
    blog.click(&by_id("bails-post")).await;
    blog.wait_for("document.getElementById('bails-count').textContent === '1'")
        .await;

    assert_eq!(own_paths_below(&server, &["/shop", "/blog"]), Vec::<String>::new());
    // Nothing the pages asked for was missing; the browser's own icon is the site's.
    assert!(
        !server
            .exchanges()
            .iter()
            .any(|exchange| exchange.status == Some(StatusCode::NOT_FOUND) && exchange.uri != "/favicon.ico"),
        "{:#?}",
        server.exchanges()
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_socket_and_its_cookies_go_below_the_base_path() {
    let server = Server::start(site(&[app("/shop", true), app("/blog", true)])).await;
    let browser = Browser::launch().await;
    let tab = open(&browser, &server, "/shop/").await;
    let sockets = server.wait_for_sockets(1).await;
    assert!(sockets[0].uri.starts_with("/shop/_bails/socket?"), "{sockets:#?}");
    let (before, _) = cookie(&tab, "__Host-bails-session.shop").await.expect("a session");

    // A login over the socket: its cookies come through the socket's cookie path, then the page starts again.
    tab.click(&by_id("bails-login")).await;
    tab.wait_for("document.getElementById('bails-user')?.textContent === 'Ana'")
        .await;
    let set: Vec<_> = server
        .exchanges()
        .into_iter()
        .filter(|exchange| exchange.uri.ends_with("/_bails/cookie"))
        .collect();
    assert_eq!(set.len(), 1, "{set:#?}");
    assert_eq!(set[0].uri, "/shop/_bails/cookie");
    assert_eq!(set[0].status, Some(StatusCode::NO_CONTENT));
    let (after, path) = cookie(&tab, "__Host-bails-session.shop").await.expect("a session");
    assert_ne!(after, before, "the session's new id");
    assert_eq!(path, "/");
    assert!(
        server.ajax().is_empty(),
        "the login went over the socket: {:#?}",
        server.ajax()
    );

    // The blog's socket, and the shop's user is not the blog's.
    let blog = open(&browser, &server, "/blog/").await;
    let sockets = server.wait_for_sockets(3).await;
    assert!(
        sockets
            .iter()
            .any(|exchange| exchange.uri.starts_with("/blog/_bails/socket?")),
        "{sockets:#?}"
    );
    assert_eq!(blog.text(&by_id("bails-user")).await, "guest");

    assert_eq!(own_paths_below(&server, &["/shop", "/blog"]), Vec::<String>::new());
    browser.close().await;
}
