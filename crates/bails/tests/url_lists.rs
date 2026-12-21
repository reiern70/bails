//! URL parameters with several values, `?color=red&color=blue`, in a field that is a list (#1384).

use bails::{
    App, Component, ComponentExt, Container, EventContext, Label, Link, Mode, Page, PageContext, PageLink, Result,
    UrlOf, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/url_lists.html")]
struct ProductsView;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Filter {
    color: Vec<String>,
    size: Vec<u32>,
}

fn filter(colors: &[&str], size: &[u32]) -> Filter {
    Filter {
        color: colors.iter().map(|&color| color.to_owned()).collect(),
        size: size.to_vec(),
    }
}

struct ProductsPage;

impl Page for ProductsPage {
    type Params = Filter;
    type State = Filter;

    async fn init(filter: Filter, _: &PageContext<'_>) -> Result<Filter> {
        Ok(filter)
    }

    fn params(filter: &Filter) -> Option<Filter> {
        Some(filter.clone())
    }

    fn build(_: &Filter) -> Box<dyn Component<Filter>> {
        Box::new(ProductsView {
            shown: Label::new(|filter: &Filter| format!("{:?} {:?}", filter.color, filter.size)),
            same: PageLink::to::<ProductsPage>(|filter: &Filter| filter.clone()),
            frame: Container::empty()
                .set_attribute("src", |filter: &Filter| UrlOf::page::<ProductsPage>(filter.clone())),
            add: Link::new(|filter: &mut Filter, _: &mut EventContext<'_>| filter.color.push("green".into())),
            go: Link::new(|_: &mut Filter, cx: &mut EventContext<'_>| {
                cx.redirect::<ProductsPage>(filter(&["a b", "c&d"], &[1, 2]))
                    .expect("the page is mounted");
            }),
        })
    }
}

fn tester() -> Tester {
    Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<ProductsPage>("/products")
            .build(),
    )
}

#[tokio::test]
async fn a_list_is_read_from_the_url_and_written_into_the_links_the_same() {
    let mut tester = tester();
    let url = "/products?color=red&color=blue&size=4";
    tester.get(url).await;
    assert_eq!(tester.params::<ProductsPage>(), filter(&["red", "blue"], &[4]));
    let html = tester.html();
    let written = url.replace('&', "&amp;");
    assert!(html.contains(&format!("href=\"{written}\"")), "{html}");
    assert!(html.contains(&format!("src=\"{written}\"")), "{html}");

    tester.get("/products").await;
    assert_eq!(tester.params::<ProductsPage>(), filter(&[], &[]));

    tester.get("/products?size=4&size=big").await;
    assert_eq!(tester.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_tester_the_page_and_a_redirect_write_every_value() {
    let mut tester = tester();
    tester.start::<ProductsPage>(filter(&["red", "blue"], &[])).await;
    assert_eq!(tester.params::<ProductsPage>(), filter(&["red", "blue"], &[]));

    tester.click("add").await;
    assert_eq!(tester.params::<ProductsPage>(), filter(&["red", "blue", "green"], &[]));
    let url = tester.url().to_owned();
    assert!(url.contains("color=red&color=blue&color=green"), "{url}");

    tester.click("go").await;
    tester.assert_redirect("/products?color=a+b&color=c%26d&size=1&size=2");
    assert_eq!(tester.params::<ProductsPage>(), filter(&["a b", "c&d"], &[1, 2]));
}
