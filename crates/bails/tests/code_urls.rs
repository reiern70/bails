//! A URL that runs code is written into no attribute, whatever a component is given (#1673).

use bails::{App, Component, ComponentExt, Container, Mode, Page, PageContext, Result, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/code_urls.html")]
struct SiteView;

struct Site;

/// Which attribute gets a URL, as one a user typed, and the URL.
#[derive(Clone, Serialize, Deserialize)]
struct Given {
    at: String,
    url: String,
}

/// The URL when it is for `at`.
fn at(at: &'static str) -> impl Fn(&Given) -> Option<String> + Send + Sync + 'static {
    move |given| (given.at == at).then(|| given.url.clone())
}

impl Page for Site {
    type Params = Given;
    type State = Given;

    async fn init(given: Given, _: &PageContext<'_>) -> Result<Given> {
        Ok(given)
    }

    fn build(_: &Given) -> Box<dyn Component<Given>> {
        Box::new(SiteView {
            site: Container::empty()
                .set_attribute("href", at("site"))
                .set_attribute("title", |given: &Given| given.url.clone()),
            more: Container::empty().append_attribute("href", at("more"), ""),
            drawn: Container::empty().set_attribute("xlink:href", at("drawn")),
            send: Container::empty().set_attribute("FormAction", at("send")),
            frame: Container::empty().set_attribute("src", at("frame")),
        })
    }
}

async fn shown(mode: Mode, at: &str, url: &str) -> Tester {
    let app = App::builder().mode(mode).mount::<Site>("/site").build();
    let mut tester = Tester::new(app);
    let query = serde_urlencoded::to_string([("at", at), ("url", url)]).unwrap();
    tester.get(&format!("/site?{query}")).await;
    tester
}

const REFUSED: [(&str, &str); 9] = [
    ("site", "javascript:alert(1)"),
    ("site", " JavaScript:alert(1)"),
    ("site", "\u{1}java\tscr\nipt:alert(1)"),
    ("site", "vbscript:x"),
    ("more", "script:alert(1)"),
    ("drawn", "javascript:alert(1)"),
    ("send", "javascript:alert(1)"),
    ("frame", "javascript:alert(1)"),
    ("frame", "data:text/html,<script>alert(1)</script>"),
];

#[tokio::test]
async fn a_url_that_runs_code_fails_the_render_while_developing() {
    for (at, url) in REFUSED {
        let tester = shown(Mode::Development, at, url).await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR, "{at}: {url:?}");
        assert!(
            tester.html().contains(&format!("the component `{at}` writes a URL")),
            "{at}: {url:?} in {}",
            tester.html()
        );
    }
}

#[tokio::test]
async fn a_url_that_runs_code_is_left_out_in_production() {
    for (at, url) in REFUSED {
        let tester = shown(Mode::Production, at, url).await;
        assert_eq!(tester.status(), StatusCode::OK, "{at}: {url:?}");
        for name in ["href", "xlink:href", "FormAction", "src"] {
            // The attributes no one gave a URL stay as the template wrote them.
            let html = tester.html();
            let start = html.find("<a").expect("the page's panel");
            let end = html.find("</iframe>").expect("the page's panel");
            for value in html[start..end].split(&format!(" {name}=\"")).skip(1) {
                assert!(
                    matches!(value.split('"').next(), Some("/start" | "java")),
                    "{at}: {url:?} in {html}"
                );
            }
        }
    }
}

#[tokio::test]
async fn other_urls_are_written_as_given() {
    for (at, url) in [
        ("site", "/people?q=javascript:x"),
        ("site", "https://example.com/javascript:x"),
        ("site", "javascript"),
        ("site", "#javascript:x"),
        ("site", "ftp://example.com/a"),
        ("site", "myapp:open"),
        ("site", "data:text/csv,a;b"),
        ("site", ""),
        ("more", "/x"),
        ("send", "/save"),
        ("frame", "blob:https://example.com/1"),
        ("frame", "data:application/pdf;base64,JVBERi0="),
    ] {
        let tester = shown(Mode::Development, at, url).await;
        let written = if at == "more" {
            format!("java{url}")
        } else {
            url.to_owned()
        };
        assert_eq!(tester.status(), StatusCode::OK, "{at}: {url:?} in {}", tester.html());
        assert!(
            tester.html().contains(&format!("=\"{written}\"")),
            "{at}: {url:?} in {}",
            tester.html()
        );
    }
}
