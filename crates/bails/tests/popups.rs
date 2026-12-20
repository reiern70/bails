//! Links that open a popup window (#1143).

use bails::popup::{Bar, Popup};
use bails::{App, Component, ComponentExt, Constant, Container, Mode, Page, PageContext, PageLink, Result, template};
use bails_test::{StatusCode, Tester};

#[template("templates/popups.html")]
struct LinksView;

#[template("templates/popup_button.html")]
struct ButtonView;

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
