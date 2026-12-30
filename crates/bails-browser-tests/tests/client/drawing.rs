//! Components inside an `<svg>` and a `<math>` in a browser (#1812): an update and an insert are shapes that are drawn,
//! not HTML elements of the same names.

use axum::Router;
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Link, ListView, Mode, Page, PageContext, Result, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_id};
use serde::{Deserialize, Serialize};

const LAMP: Handle = Handle::new();
const DOTS: Handle = Handle::new();
const NUMBER: Handle = Handle::new();

#[template("drawing.html")]
struct DrawingView;

#[derive(Serialize, Deserialize)]
struct Drawing {
    dots: u32,
}

struct DrawingPage;

impl Page for DrawingPage {
    type Params = ();
    type State = Drawing;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Drawing> {
        Ok(Drawing { dots: 1 })
    }

    fn build(_drawing: &Drawing) -> Box<dyn Component<Drawing>> {
        Box::new(DrawingView {
            change: Link::new(|drawing: &mut Drawing, cx| {
                drawing.dots += 1;
                cx.add(&LAMP);
                cx.add(&NUMBER);
                match drawing.dots {
                    2 => cx.insert_inside(&DOTS, "dot:2", None, None),
                    _ => cx.add(&DOTS),
                }
            })
            .with_markup_id(),
            lamp: Container::empty()
                .set_attribute("fill", |drawing: &Drawing| match drawing.dots {
                    1 => "red",
                    _ => "green",
                })
                .handle(LAMP),
            dots: Container::new(drawing_view::Dots {
                dot: ListView::new(
                    |drawing: &Drawing| (1..=drawing.dots).collect::<Vec<u32>>(),
                    |number: u32| drawing_view::dots::Dot {
                        shape: Container::empty().set_attribute("cx", move |_: &Drawing| number * 20),
                    },
                ),
            })
            .handle(DOTS),
            number: Label::new(|drawing: &Drawing| drawing.dots).handle(NUMBER),
        })
    }
}

/// The shapes the browser draws, each its name, its fill and the width it takes.
const DRAWN: &str = "Array.from(document.querySelectorAll('svg circle, svg path')).map((shape) => \
                     `${shape.localName} ${shape.getAttribute('fill') ?? ''} ${shape.getBBox?.().width}`).join('|')";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn updates_and_inserts_inside_an_svg_and_a_math_are_drawn() {
    let app = App::builder()
        .mount::<DrawingPage>("/drawing")
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/drawing")).await;
    tab.wait_for("window.Bails !== undefined").await;
    assert_eq!(
        tab.eval::<String>(DRAWN).await,
        "circle red 20|circle  10|path  200",
        "as loaded"
    );

    // The lamp is updated, a dot inserted.
    tab.click(&by_id("bails-change")).await;
    server.wait_for_answers(1).await;
    tab.wait_for("document.querySelector('mn').textContent === '2'").await;
    assert_eq!(
        tab.eval::<String>(DRAWN).await,
        "circle green 20|circle  10|path  200|circle  10"
    );
    assert_eq!(
        tab.eval::<String>("document.querySelector('mn').namespaceURI").await,
        "http://www.w3.org/1998/Math/MathML"
    );

    // The whole group is updated, with a dot more.
    tab.click(&by_id("bails-change")).await;
    server.wait_for_answers(2).await;
    tab.wait_for("document.querySelector('mn').textContent === '3'").await;
    assert_eq!(
        tab.eval::<String>(DRAWN).await,
        "circle green 20|circle  10|circle  10|circle  10|path  200"
    );

    browser.close().await;
}
