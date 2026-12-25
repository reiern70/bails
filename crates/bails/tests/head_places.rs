//! Where a page writes its head items (#1579): at the `<bails:head-items/>` of its `<head>`, and at the places its
//! template or its layout names.

use bails::ajax::client_url;
use bails::head::{HeadContext, HeadItems, ImportMap};
use bails::{
    App, AppBuilder, Children, Component, ComponentExt, Container, Handle, Head, HeadItem, Link, Markup, Mode, Page,
    PageContext, RenderContext, Result, template,
};
use bails_test::{StatusCode, Tester};

const CHART_HANDLE: Handle = Handle::new();

#[template("templates/head_places/layout.html")]
struct Marked;

#[template("templates/head_places/page.html")]
struct Extending;

#[template("templates/head_places/part.html")]
struct Part;

/// A chart, whose script goes to the place `P`.
struct Chart(&'static str);

impl<S> Component<S> for Chart {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<S>, state)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style("/chart.css");
        head.add(HeadItem::script("/chart.js").at_place(self.0));
        head.add(HeadItem::script("/chart.js").at_place(self.0));
        Ok(())
    }
}

/// Defines the page `$name`, without state, which `$build` builds.
macro_rules! page {
    ($name:ident, $build:expr) => {
        struct $name;

        impl Page for $name {
            type Params = ();
            type State = ();

            async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
                Ok(())
            }

            fn build(_state: &()) -> Box<dyn Component<()>> {
                Box::new($build)
            }
        }
    };
}

page!(
    MarkedPage,
    Marked {
        page: Container::new(marked::Page { chart: Chart("top") }),
    }
);
page!(
    ExtendingPage,
    Extending {
        chart: Chart("scripts").handle(CHART_HANDLE),
        again: Link::new(|_: &mut (), cx| cx.add(&CHART_HANDLE)),
    }
);
page!(
    LostPage,
    Extending {
        chart: Chart("nowhere").handle(CHART_HANDLE),
        again: Link::new(|_: &mut (), cx| cx.add(&CHART_HANDLE)),
    }
);
page!(
    PartPage,
    Extending {
        chart: Part.handle(CHART_HANDLE),
        again: Link::new(|_: &mut (), cx| cx.add(&CHART_HANDLE)),
    }
);

fn app(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<MarkedPage>("/marked")
        .mount::<ExtendingPage>("/extending")
        .mount::<LostPage>("/lost")
        .mount::<PartPage>("/part")
        .mode(mode)
}

/// The page at `path`: its status and its HTML.
async fn get(app: AppBuilder, path: &str) -> (StatusCode, String) {
    let mut tester = Tester::new(app.build());
    tester.get(path).await;
    (tester.status(), tester.html().to_owned())
}

/// Checks that `html` holds each of `texts` once, in this order.
#[track_caller]
fn in_order(html: &str, texts: &[&str]) {
    let mut last = 0;
    for text in texts {
        assert_eq!(html.matches(text).count(), 1, "{text} in {html}");
        let at = html.find(text).unwrap();
        assert!(last <= at, "{text} comes too early in {html}");
        last = at;
    }
}

const CHART: &str = "<script type=\"module\" src=\"/chart.js\"";

#[tokio::test]
async fn the_items_go_where_the_page_marks_it() {
    for mode in [Mode::Development, Mode::Production] {
        let app = app(mode).head(HeadItem::script("/last.js").at_body_end());
        let (status, html) = get(app, "/marked").await;

        assert_eq!(status, StatusCode::OK, "{html}");
        in_order(
            &html,
            &[
                "<meta charset=\"utf-8\">",
                client_url(),
                "href=\"/chart.css\"",
                "<style",
                "</head>",
                "<body",
                CHART,
                ">Chart</p>",
                "src=\"/last.js\"",
                "</body>",
            ],
        );
        assert!(!html.contains("<!--bails-"), "{html}");
        assert!(!html.contains("head-items"), "{html}");
    }
}

#[tokio::test]
async fn a_decorator_sends_items_to_a_place_of_the_layout() {
    let app = app(Mode::Development).head_decorator(|_: &HeadContext<'_>, head: &mut HeadItems| {
        for item in head.iter_mut().filter(|item| item.key() == "/chart.css") {
            item.set_place(Some("styles".to_owned()));
        }
    });
    let (status, html) = get(app, "/extending").await;

    assert_eq!(status, StatusCode::OK, "{html}");
    in_order(
        &html,
        &[
            "<title>Base</title>",
            "href=\"/chart.css\"",
            client_url(),
            "</head>",
            ">Chart</p>",
            CHART,
            "<footer>",
        ],
    );
}

#[tokio::test]
async fn the_import_map_goes_before_the_modules_of_every_place() {
    let app = app(Mode::Development)
        .head(HeadItem::script("/early.js").at_place("styles"))
        .head(HeadItem::import_map(&ImportMap::new().import("chart", "/chart.js")).at_place("scripts"));
    let (status, html) = get(app, "/extending").await;

    assert_eq!(status, StatusCode::OK, "{html}");
    in_order(
        &html,
        &[
            "type=\"importmap\"",
            "src=\"/early.js\"",
            client_url(),
            "</head>",
            CHART,
        ],
    );
}

#[tokio::test]
async fn an_ajax_answer_brings_the_items_without_their_places() {
    let mut tester = Tester::new(app(Mode::Development).build());
    tester.start::<ExtendingPage>(()).await;
    tester.click("again").await;

    let head = &tester.ajax_answer().expect("an Ajax answer").head;
    assert_eq!(*head, [HeadItem::style("/chart.css"), HeadItem::script("/chart.js")]);
    in_order(tester.html(), &["href=\"/chart.css\"", CHART, "<footer>"]);
}

#[tokio::test]
async fn a_place_the_page_has_not_fails_in_development_only() {
    let (status, html) = get(app(Mode::Development), "/lost").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(html.contains("goes to the place `nowhere`"), "{html}");

    let (status, html) = get(app(Mode::Production), "/lost").await;
    assert_eq!(status, StatusCode::OK);
    in_order(&html, &[client_url(), "href=\"/chart.css\"", CHART, "</head>"]);
}

#[tokio::test]
async fn a_place_in_a_components_template_fails_in_development_only() {
    let (status, html) = get(app(Mode::Development), "/part").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(html.contains("is in the template of the component `chart`"), "{html}");

    let (status, html) = get(app(Mode::Production), "/part").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!html.contains("<!--bails-"), "{html}");
}

#[test]
#[should_panic(expected = "the place's name `a b`")]
fn a_malformed_place_is_refused_at_startup() {
    let _ = App::builder().head(HeadItem::style("/a.css").at_place("a b"));
}
