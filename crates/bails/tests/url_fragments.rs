//! The place within a page a URL goes to, `/orders/7#payment`, in links, attributes, templates and redirects, and links
//! to a component of the same page (#1385).

use bails::{
    App, Component, ComponentExt, Constant, Container, Handle, Label, Link, ListView, Mode, Page, PageContext,
    PageLink, Result, UrlOf, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/fragments_of_urls.html")]
struct OrderView;

#[derive(Clone, Serialize, Deserialize)]
struct OrderId {
    id: u32,
}

struct OrderPage;

impl Page for OrderPage {
    type Params = OrderId;
    type State = u32;

    async fn init(params: OrderId, cx: &PageContext<'_>) -> Result<u32> {
        match params.id {
            1 => assert!(cx.redirect_to_fragment::<OrderPage>(OrderId { id: 7 }, "payment")?),
            // Itself, which would never end.
            2 => assert!(!cx.redirect_to_fragment::<OrderPage>(OrderId { id: 2 }, "payment")?),
            _ => {}
        }
        Ok(params.id)
    }

    fn params(id: &u32) -> Option<OrderId> {
        Some(OrderId { id: *id })
    }

    fn build(_: &u32) -> Box<dyn Component<u32>> {
        let (total, own, lost, marks) = (Handle::new(), Handle::new(), Handle::new(), Handle::new());
        Box::new(OrderView {
            other: PageLink::to::<OrderPage>(Constant(OrderId { id: 8 }))
                .with_fragment(|id: &u32| format!("a {id}%#é\"")),
            here: PageLink::to::<OrderPage>(|id: &u32| OrderId { id: *id }).with_fragment(|_: &u32| "total"),
            none: PageLink::to::<OrderPage>(Constant(OrderId { id: 8 })).with_fragment(|_: &u32| ""),
            to_total: PageLink::to_component(total),
            to_own: PageLink::to_component(own),
            pay: Link::new(|_: &mut u32, cx| {
                cx.redirect_to_fragment::<OrderPage>(OrderId { id: 7 }, "payment")
                    .unwrap()
            }),
            frame: Container::empty().set_attribute("src", |_: &u32| {
                UrlOf::page::<OrderPage>(OrderId { id: 9 }).with_fragment("total")
            }),
            icon: Container::empty()
                .set_attribute("src", |_: &u32| UrlOf::path("/icons.svg#old").with_fragment("cart"))
                .set_attribute("data-at", move |_: &u32| UrlOf::component(total)),
            total: Label::new(|id: &u32| *id).handle(total),
            own: Label::new(|id: &u32| *id).handle(own),
            rows: ListView::new(
                |_: &u32| vec![1_u64, 2],
                move |_key: u64| order_view::Rows {
                    link: PageLink::to_component(marks),
                    mark: Label::new(|id: &u32| *id).handle(marks),
                },
            ),
            to_lost: PageLink::to_component(lost).visible_when(|id: &u32| *id == 404),
            to_rows: PageLink::to_component(marks).visible_when(|id: &u32| *id == 405),
        })
    }
}

fn tester() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount_named::<OrderPage>("order", "/orders/{id}");
    Tester::new(app.build())
}

fn attribute(tester: &Tester, path: &str, name: &str) -> Option<String> {
    tester.element(path).unwrap().attribute(name).map(str::to_owned)
}

#[tokio::test]
async fn links_and_attributes_write_the_fragment_encoded() {
    let mut tester = tester();
    tester.get("/orders/7").await;
    let href = |path| attribute(&tester, path, "href").unwrap();
    assert_eq!(href("other"), "/orders/8#a%207%25%23%C3%A9%22");
    assert_eq!(href("none"), "/orders/8");
    assert_eq!(href("here"), "/orders/7#total");
    assert_eq!(attribute(&tester, "frame", "src").unwrap(), "/orders/9#total");
    assert_eq!(attribute(&tester, "icon", "src").unwrap(), "/icons.svg#cart");
    assert_eq!(attribute(&tester, "icon", "data-at").unwrap(), "#bails-total");
}

#[tokio::test]
async fn a_link_with_a_fragment_is_the_one_to_the_page_shown() {
    let mut tester = tester();
    tester.get("/orders/7").await;
    assert_eq!(attribute(&tester, "here", "aria-current").as_deref(), Some("page"));
    assert_eq!(attribute(&tester, "other", "aria-current"), None);
    let link = "<a class=\"current\" href=\"/orders/7#payment\" aria-current=\"page\">Payment</a>";
    assert!(tester.html().contains(link), "{}", tester.html());
}

#[tokio::test]
async fn a_link_to_a_component_goes_to_the_id_it_writes() {
    let mut tester = tester();
    tester.get("/orders/7").await;
    for (link, target) in [
        ("to_total", "total"),
        ("to_own", "own"),
        ("rows:1:link", "rows:1:mark"),
        ("rows:2:link", "rows:2:mark"),
    ] {
        let id = attribute(&tester, target, "id").unwrap();
        assert_eq!(attribute(&tester, link, "href").unwrap(), format!("#{id}"), "{link}");
        assert_eq!(attribute(&tester, link, "aria-current"), None, "{link}");
    }
}

#[tokio::test]
async fn a_link_to_no_component_or_to_two_fails_the_render() {
    let mut tester = tester();
    for (page, problem) in [
        ("/orders/404", "no component on the page carries the handle"),
        ("/orders/405", "2 components that carry the handle"),
    ] {
        tester.get(page).await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(tester.html().contains(problem), "{}", tester.html());
    }
}

#[tokio::test]
async fn a_handler_and_an_init_redirect_to_a_fragment() {
    for javascript in [true, false] {
        let mut tester = tester();
        tester.set_javascript(javascript);
        tester.get("/orders/8").await;
        tester.click("pay").await;
        tester.assert_redirect("/orders/7#payment");
        tester.assert_text("total", "7");
        // The page shown differs only in the fragment.
        tester.click("pay").await;
        tester.assert_redirect("/orders/7#payment");
        tester.assert_text("total", "7");
    }
    let mut tester = tester();
    tester.get("/orders/1").await;
    tester.assert_redirect("/orders/7#payment");
    tester.assert_text("total", "7");
    tester.get("/orders/2").await;
    assert!(tester.redirects().is_empty());
    tester.assert_text("total", "2");
}

#[tokio::test]
async fn the_tester_goes_to_a_place_within_the_page() {
    for javascript in [true, false] {
        let mut tester = tester();
        tester.set_javascript(javascript);
        tester.get("/orders/7").await;
        tester.click("to_total").await;
        assert_eq!(tester.url(), "/orders/7#bails-total");
        tester.click("pay").await;
        tester.assert_redirect("/orders/7#payment");
    }
}
