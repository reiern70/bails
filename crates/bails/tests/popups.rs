//! Links that open a popup window (#1143).

use bails::popup::{Bar, Popup};
use bails::{
    App, Component, ComponentExt, Constant, Container, Link, Mode, Page, PageContext, PageLink, Result, template,
};
use bails_test::{StatusCode, Tester};

#[template("templates/popups.html")]
struct LinksView;

#[template("templates/popup_button.html")]
struct ButtonView;

#[template("templates/popup_closes.html")]
struct ClosesView;

struct Closes;

impl Page for Closes {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ClosesView {
            opens: PageLink::to::<Links>(Constant(())).opens_popup(Popup::new("help").publishes_closed("/help/closed")),
            close: PageLink::to::<Links>(Constant(())).closes_popup(),
            closed: PageLink::to::<Links>(Constant(()))
                .closes_popup()
                .enabled_when(Constant(false)),
            save: Link::new(|_: &mut (), cx| cx.close_popup::<Links>(()).unwrap()),
            leave: Link::new(|_: &mut (), cx| {
                cx.close_popup::<Closes>(()).unwrap();
                cx.redirect::<Links>(()).unwrap();
            }),
        })
    }
}

fn closes() -> Tester {
    Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<Links>("/links")
            .mount::<Wrong>("/wrong")
            .mount::<Closes>("/closes")
            .build(),
    )
}

struct Links;

impl Page for Links {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        let popup = Popup::new("help").size(640, 480).with(Bar::Scroll);
        Box::new(LinksView {
            help: PageLink::to::<Wrong>(Constant(())).opens_popup(popup.clone()),
            terms: Container::empty().opens_popup(Popup::new("terms")),
            closed: PageLink::to::<Wrong>(Constant(()))
                .opens_popup(popup)
                .enabled_when(Constant(false)),
        })
    }
}

struct Wrong;

impl Page for Wrong {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ButtonView {
            help: Container::empty().opens_popup(Popup::new("help")),
        })
    }
}

#[tokio::test]
async fn a_link_names_its_window_and_says_how_it_opens() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<Links>("/links")
        .mount::<Wrong>("/wrong")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<Links>(()).await;
    tester
        .assert_attribute("help", "href", "/wrong")
        .assert_attribute("help", "target", "help")
        .assert_attribute("help", "rel", "help noopener")
        .assert_attribute("help", "data-bails-popup", "popup,width=640,height=480,scrollbars")
        .assert_attribute("terms", "target", "terms")
        .assert_attribute("terms", "rel", "noopener")
        .assert_attribute("terms", "data-bails-popup", "popup")
        .assert_no_attribute("closed", "data-bails-popup")
        .assert_no_attribute("closed", "target");

    tester.get("/wrong").await;
    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("opens a popup, which needs an");
}

#[tokio::test]
async fn a_link_closes_its_window_and_names_the_page_shown_otherwise() {
    let mut tester = closes();
    tester.start::<Closes>(()).await;
    tester
        .assert_attribute("opens", "data-bails-popup-closed", "/help/closed")
        .assert_attribute("close", "href", "/links")
        .assert_attribute("close", "data-bails-popup-close", "")
        .assert_no_attribute("closed", "data-bails-popup-close")
        .assert_no_attribute("closed", "href");
}

#[tokio::test]
async fn a_handler_closes_its_window_unless_it_sends_the_browser_away_after() {
    let mut tester = closes();
    for (link, close) in [("save", true), ("leave", false)] {
        tester.start::<Closes>(()).await;
        tester.click(link).await;
        tester.assert_redirect("/links");
        let answer = tester.ajax_answer().expect("an Ajax answer");
        assert_eq!(
            (answer.redirect.as_deref(), answer.close),
            (Some("/links"), close),
            "{link}"
        );
    }
}
