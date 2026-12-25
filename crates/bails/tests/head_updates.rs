//! What an Ajax answer changes in the page's head (#1606): the content of a `<meta>`, and the style sheet of a name. A
//! full render of the new version and the page the answers left have the same head, whatever the application's items,
//! its decorators and its bundles add.

use bails::asset::{Asset, Bundle};
use bails::head::{GlobalHeadItem, HeadContext, HeadItems};
use bails::{
    App, AppBuilder, Children, Component, ComponentExt, Handle, Head, HeadItem, Label, Link, Markup, Mode, Page,
    PageContext, RenderContext, Result, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const NOTE: Handle = Handle::new();
const ORDER: Handle = Handle::new();

static LIGHT: Asset = Asset::new("updates/light.css", "text/css; charset=utf-8", b"p { color: black }");
static DARK: Asset = Asset::new("updates/dark.css", "text/css; charset=utf-8", b"p { color: white }");

#[template("templates/head_updates.html")]
struct UpdatesView;

#[derive(Serialize, Deserialize)]
struct Order {
    number: u32,
}

/// Says in the head which order it shows, and brings its theme.
struct Shown;

impl Component<Order> for Shown {
    fn render(&self, markup: &Markup, order: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &() as &dyn Children<Order>, order)
    }

    fn head(&self, order: &Order, head: &mut Head<'_>) -> Result<()> {
        let theme = if order.number == 1 { &LIGHT } else { &DARK };
        head.add(description(&format!("Order \"{}\"", order.number)))
            .add(HeadItem::style(theme.url()).named("theme"));
        Ok(())
    }
}

struct UpdatesPage;

impl Page for UpdatesPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order { number: 1 })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(UpdatesView {
            order: Shown.handle(ORDER),
            next: Link::new(|order: &mut Order, cx| {
                order.number += 1;
                cx.add(&ORDER);
            }),
            note: Label::new(|order: &Order| format!("Order {}", order.number)).handle(NOTE),
            touch: Link::new(|_: &mut Order, cx| cx.add(&NOTE)),
        })
    }
}

fn description(content: &str) -> HeadItem {
    HeadItem::meta("description", content)
}

fn theme(asset: &Asset) -> HeadItem {
    HeadItem::style(asset.url()).named("theme")
}

fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<UpdatesPage>("/order")
        .asset(&LIGHT)
        .asset(&DARK)
        .mode(mode)
}

async fn open(app: App) -> Tester {
    let mut tester = Tester::new(app);
    tester.start::<UpdatesPage>(()).await;
    assert_eq!(tester.status(), StatusCode::OK, "{}", tester.html());
    tester
}

#[tokio::test]
async fn an_answer_gives_a_meta_its_new_content_and_swaps_the_named_style_sheet() {
    let mut tester = open(builder(Mode::Development).build()).await;
    assert_eq!(tester.head(), [description("Order \"1\""), theme(&LIGHT)]);
    assert!(
        tester.html().contains("data-bails-head=\"style theme\""),
        "{}",
        tester.html()
    );

    tester.click("next").await;

    let expected = [description("Order \"2\""), theme(&DARK)];
    assert_eq!(tester.ajax_answer().unwrap().head, expected);
    assert_eq!(tester.head(), expected);
}

#[tokio::test]
async fn what_every_answer_brings_does_not_undo_what_a_component_asked_for() {
    let app = builder(Mode::Development)
        .head(GlobalHeadItem::new(description("Shop")).after_components())
        .head_decorator(|_cx: &HeadContext<'_>, head: &mut HeadItems| {
            if head.get("style theme").is_none() {
                head.push(theme(&LIGHT));
            }
        })
        .build();
    let mut tester = open(app).await;
    tester.click("next").await;
    let expected = [description("Order \"2\""), theme(&DARK)];
    assert_eq!(tester.head(), expected);
    assert!(tester.ajax_answer().unwrap().head.iter().all(|item| !item.is_kept()));

    tester.click("touch").await;

    let brought = &tester.ajax_answer().unwrap().head;
    assert_eq!(brought.len(), 2, "{brought:?}");
    assert!(brought.iter().all(HeadItem::is_kept), "{brought:?}");
    assert_eq!(tester.head(), expected);
}

#[tokio::test]
async fn a_decorator_changes_what_the_components_ask_for_on_the_page_and_in_answers() {
    let app = builder(Mode::Development)
        .head_decorator(|_cx: &HeadContext<'_>, head: &mut HeadItems| {
            let asked = head.remove("name description").expect("the component asks for it");
            head.push(description(&format!("{} | Shop", asked.content().unwrap())));
        })
        .build();
    let mut tester = open(app).await;
    assert_eq!(tester.head(), [theme(&LIGHT), description("Order \"1\" | Shop")]);

    tester.click("next").await;

    assert_eq!(tester.head(), [theme(&DARK), description("Order \"2\" | Shop")]);
}

#[tokio::test]
async fn a_named_style_sheet_loads_on_its_own_when_a_bundle_holds_it() {
    let bundle = Bundle::styles("updates/all.css", [&LIGHT, &DARK]);
    let mut tester = open(builder(Mode::Development).bundle(bundle).bundling(true).build()).await;
    let urls = |tester: &Tester| -> Vec<String> { tester.head()[1..].iter().map(|item| item.url.clone()).collect() };
    assert_eq!(urls(&tester), [LIGHT.url()]);

    tester.click("next").await;

    assert_eq!(urls(&tester), [DARK.url()]);
}

#[tokio::test]
async fn two_style_sheets_of_one_name_fail_in_development_and_the_applications_is_written_in_production() {
    let with = |mode| builder(mode).head(theme(&DARK)).build();
    let mut tester = Tester::new(with(Mode::Development));
    tester.start::<UpdatesPage>(()).await;
    assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let tester = open(with(Mode::Production)).await;

    let themes: Vec<String> = tester
        .head()
        .into_iter()
        .filter(|item| item.key() == "style theme")
        .map(|item| item.url)
        .collect();
    assert_eq!(themes, [DARK.url()]);
}

#[test]
#[should_panic(expected = "the style sheet's name")]
fn a_malformed_name_is_refused() {
    let _ = App::builder().head(HeadItem::style("/a.css").named("a b"));
}

#[test]
fn only_a_style_sheet_takes_a_name() {
    let script = HeadItem::script("/a.js").named("theme");

    assert_eq!((script.key().as_ref(), script.name()), ("/a.js", None));
    assert_eq!(description("x").named("theme"), description("x"));
}
