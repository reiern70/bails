//! The full URL of a page or a resource (#475): the application's public origin when it has one, else the scheme of the
//! request, HTTPS as the application judges it, with the host and port a trusted proxy forwarded or the request's own
//! `Host`; written by the render's, the page's, the event's and the resource's contexts, and the current request.

use std::net::{IpAddr, Ipv4Addr};

use bails::app::PeerAddress;
use bails::https::{Https, Tls};
use bails::{
    Answer, App, AppBuilder, Component, Label, Markup, Page, PageContext, RenderContext, Resource, ResourceContext,
    Result, current, template,
};
use bytes::Bytes;
use http::{Request, Response};
use http_body_util::{BodyExt, Full};
use tower_service::Service;

#[template("templates/https_page.html")]
struct PageView;

/// The file whose full URL the page shows.
struct Countries;

impl Resource for Countries {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let url = cx.full_url(&cx.url_of_resource::<Self>(&())?);
        let current = current::request()
            .map(|request| request.full_url("/x"))
            .unwrap_or_default();
        Ok(Answer::text(format!("{url} {current}")))
    }
}

struct SharePage;

impl Page for SharePage {
    type Params = ();
    type State = String;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<String> {
        Ok(cx.full_url("/share"))
    }

    fn build(_state: &String) -> Box<dyn Component<String>> {
        Box::new(PageView { text: Shown })
    }
}

/// The page's own full URL, from its `init`, then the file's, from its render.
struct Shown;

impl Component<String> for Shown {
    fn render(&self, markup: &Markup, own: &String, cx: &mut RenderContext<'_>) -> Result<()> {
        let file = cx.full_url(&cx.url_of_resource::<Countries>(&())?);
        let shown = format!("{own} {file}");
        Label::new(move |_: &String| shown.clone()).render(markup, own, cx)
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<SharePage>("/share")
        .mount_resource::<Countries>("/files/countries.json")
}

/// What `app` answers to a `GET` of `url` from `peer`, with `headers`, over TLS when `tls`.
async fn get(app: &App, url: &str, peer: &str, headers: &[(&str, &str)], tls: bool) -> String {
    let mut request = Request::get(url).extension(PeerAddress(peer.parse().unwrap()));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    if tls {
        request = request.extension(Tls);
    }
    let response: Response<_> = app
        .clone()
        .call(request.body(Full::new(Bytes::new())).unwrap())
        .await
        .unwrap();
    String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

const BROWSER: &str = "203.0.113.9:5000";
const PROXY: &str = "127.0.0.1:5000";

#[tokio::test]
async fn the_contexts_write_the_full_urls_of_the_request_s_origin() {
    let app = builder().build();
    let page = get(&app, "/share", BROWSER, &[("host", "127.0.0.1:9080")], false).await;
    assert!(
        page.contains(">http://127.0.0.1:9080/share http://127.0.0.1:9080/files/countries.json<"),
        "{page}"
    );
    let file = get(
        &app,
        "/files/countries.json",
        BROWSER,
        &[("host", "Shop.Example")],
        true,
    )
    .await;
    assert_eq!(file, "https://shop.example/files/countries.json https://shop.example/x");
}

#[tokio::test]
async fn the_public_origin_wins_over_the_request_s_host() {
    let app = builder().public_origin("https://shop.example:8443").build();
    let file = get(
        &app,
        "/files/countries.json",
        BROWSER,
        &[("host", "evil.example")],
        false,
    )
    .await;
    assert_eq!(
        file,
        "https://shop.example:8443/files/countries.json https://shop.example:8443/x"
    );
}

#[tokio::test]
async fn the_forwarded_host_and_protocol_come_from_trusted_proxies_only() {
    let https = Https::host("shop.example").behind_proxy([IpAddr::V4(Ipv4Addr::LOCALHOST)]);
    let app = builder().https(https).build();
    let forwarded = [
        ("host", "10.0.0.5:8080"),
        ("x-forwarded-host", "shop.example"),
        ("x-forwarded-proto", "https"),
    ];
    let trusted = get(&app, "/files/countries.json", PROXY, &forwarded, false).await;
    assert!(
        trusted.starts_with("https://shop.example/files/countries.json "),
        "{trusted}"
    );
    let stranger = get(&app, "/files/countries.json", BROWSER, &forwarded, false).await;
    assert!(
        stranger.starts_with("http://10.0.0.5:8080/files/countries.json "),
        "{stranger}"
    );
}

#[tokio::test]
async fn a_request_without_a_host_keeps_the_path() {
    let app = builder().build();
    let file = get(&app, "/files/countries.json", BROWSER, &[], false).await;
    assert_eq!(file, "/files/countries.json /x");
}
