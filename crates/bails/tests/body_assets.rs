//! The files next to a template that its markup names with `bails:asset="…"` (#1814): compiled into the binary, served by
//! every application with a hash in their URLs, under its base path and in the language of the page.

use bails::{App, Component, ComponentExt, Container, Label, Mode, Page, PageContext, Result, Texts, template};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[template("templates/body_assets/pages/home.html")]
struct HomeView;

#[template("templates/body_assets/pages/about.html")]
struct AboutView;

#[derive(Serialize, Deserialize)]
struct Visit;

struct Home;

impl Page for Home {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(HomeView {
            terms: Container::new(()).set_attribute("title", |_: &Visit| "PDF"),
            name: Label::new(|_: &Visit| "Ana"),
        })
    }
}

struct About;

impl Page for About {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(AboutView)
    }
}

/// The values of the attributes `name` in `html`.
fn values<'h>(html: &'h str, name: &str) -> Vec<&'h str> {
    html.split(&format!(" {name}=\""))
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect()
}

fn app(mode: Mode) -> App {
    App::builder()
        .mount::<Home>("/")
        .mount::<About>("/about")
        .texts(
            Texts::builder()
                .add("en", "greeting = Hello")
                .add("es", "greeting = Hola")
                .default_language("en")
                .build()
                .unwrap(),
        )
        .mode(mode)
        .base_path("/shop")
        .build()
}

#[tokio::test]
async fn the_markup_names_the_files_next_to_its_template() {
    for mode in [Mode::Development, Mode::Production] {
        let mut tester = Tester::new(app(mode));
        tester.start::<Home>(()).await;
        let html = tester.html().to_owned();

        let images = values(&html, "src");
        let images: Vec<&str> = images.into_iter().filter(|url| url.ends_with(".svg")).collect();
        let [logo, sun, again] = images[..] else {
            panic!("{html}");
        };
        assert!(
            logo.starts_with("/shop/_bails/bails/tests/templates/body_assets/img/logo-"),
            "{logo}"
        );
        assert_eq!(sun, again);
        assert_eq!(values(&html, "srcset"), [sun]);
        let hrefs = values(&html, "href");
        assert!(hrefs.contains(&logo), "the icon: {html}");
        let terms = *hrefs.iter().find(|url| url.ends_with(".pdf")).expect("the PDF");
        assert!(html.contains("title=\"PDF\""), "{html}");

        for (url, content) in [(logo, "<!-- logo -->"), (sun, "<!-- sun -->"), (terms, "%PDF")] {
            let fetched = tester.fetch_url(url.to_owned()).await;
            assert_eq!(fetched.status(), StatusCode::OK, "{url}");
            assert!(String::from_utf8_lossy(fetched.bytes()).contains(content), "{url}");
        }

        // Another page of the layout has its picture at the same URL.
        tester.start::<About>(()).await;
        assert!(values(tester.html(), "src").contains(&logo), "{}", tester.html());
    }
}

#[tokio::test]
async fn a_picture_has_the_form_of_the_pages_language() {
    let mut tester = Tester::new(app(Mode::Production));
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<Home>(()).await;
    let sun = values(tester.html(), "srcset")[0].to_owned();
    assert!(sun.contains("/sun.es-"), "{sun}");
    let fetched = tester.fetch_url(sun).await;
    assert!(String::from_utf8_lossy(fetched.bytes()).contains("<!-- sol -->"));
}
