//! Attributes whose value is the URL of a page, a resource or an asset (#1125).

use bails::asset::Asset;
use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, Container, Mode, Page, PageContext, Resource, ResourceContext,
    Result, SrcSet, UrlOf, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

static LOGO: Asset = Asset::new("tests/logo.svg", "image/svg+xml", b"<svg/>");

#[template("templates/url_attributes.html")]
struct PicturesView;

#[derive(Serialize, Deserialize)]
struct PhotoId {
    name: String,
}

fn photo(name: &str) -> PhotoId {
    PhotoId { name: name.into() }
}

struct Photo;

impl Resource for Photo {
    type Params = PhotoId;

    async fn respond(params: PhotoId, _: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text(params.name))
    }
}

struct Pictures;

impl Page for Pictures {
    type Params = PhotoId;
    type State = String;

    async fn init(params: PhotoId, _: &PageContext<'_>) -> Result<String> {
        Ok(params.name)
    }

    fn build(_: &String) -> Box<dyn Component<String>> {
        Box::new(PicturesView {
            photo: Container::empty().set_attribute("src", |name: &String| UrlOf::resource::<Photo>(photo(name))),
            logo: Container::empty().set_attribute("src", |_: &String| UrlOf::asset(&LOGO)),
            chart: Container::empty()
                .with_resource("chart", |_, name: &mut String, _| {
                    Ok(Answer::text(format!("chart of {name}")))
                })
                .set_attribute("src", |_: &String| UrlOf::own("chart")),
            cover: Container::empty().set_attribute("srcset", |name: &String| {
                SrcSet::widths([
                    (UrlOf::resource::<Photo>(photo(name)), 480),
                    (UrlOf::path("/wide,.jpg"), 960),
                ])
            }),
            sharp: Container::empty().set_attribute("srcset", |_: &String| {
                SrcSet::densities([(UrlOf::path("/a.png"), 1.0), (UrlOf::path("/b.png"), 1.5)])
            }),
            none: Container::empty().set_attribute("srcset", |_: &String| SrcSet::widths([])),
            frame: Container::empty().set_attribute("src", |_: &String| UrlOf::page::<Pictures>(photo("inner"))),
        })
    }
}

fn app() -> AppBuilder {
    App::builder()
        .mode(Mode::Production)
        .base_path("/shop")
        .asset(&LOGO)
        .mount::<Pictures>("/pictures/{name}")
}

#[tokio::test]
async fn an_attribute_shows_the_url_of_a_resource_an_asset_and_a_page() {
    let mut tester = Tester::new(app().mount_resource::<Photo>("/photos/{name}").build());
    tester.get("/shop/pictures/a%20b").await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html().to_owned();

    assert!(html.contains("src=\"/shop/photos/a%20b\""), "{html}");
    assert!(html.contains(&format!("src=\"/shop{}\"", LOGO.url())), "{html}");
    assert!(html.contains("src=\"/shop/pictures/inner\""), "{html}");
    assert!(
        html.contains("srcset=\"/shop/photos/a%20b 480w, /shop/wide%2C.jpg 960w\""),
        "{html}"
    );
    assert!(html.contains("srcset=\"/shop/a.png 1x, /shop/b.png 1.5x\""), "{html}");
    assert!(!html.contains("preview.png"), "{html}");

    let chart = html
        .split("src=\"")
        .filter_map(|rest| rest.split('"').next())
        .find(|url| url.contains("chart"))
        .expect("the chart has its URL")
        .replace("&amp;", "&");
    tester.get(&chart).await;
    assert_eq!(tester.html(), "chart of a b");
}

#[tokio::test]
async fn a_resource_that_is_not_mounted_fails_with_the_components_path() {
    let mut tester = Tester::new(app().mode(Mode::Development).build());
    tester.get("/shop/pictures/a").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        tester.html().contains("a URL of the component `photo`"),
        "{}",
        tester.html()
    );
}
