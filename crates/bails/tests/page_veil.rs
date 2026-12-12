//! The page's veil (#462): the application's, written into each page for the client, unless a page's render chooses
//! its own, after how long or none; a page with neither leaves the client's `veilDelay`.

use std::time::Duration;

use bails::ajax::Veil;
use bails::{App, AppBuilder, Component, Label, Markup, Page, PageContext, RenderContext, Result, template};
use bails_test::{StatusCode, Tester};

#[template("templates/html_attributes_plain.html")]
struct View;

/// Chooses the page's veil, then renders the label it wraps.
struct Veiled(Veil, Box<dyn Component<()>>);

impl Component<()> for Veiled {
    fn render(&self, markup: &Markup, state: &(), cx: &mut RenderContext<'_>) -> Result<()> {
        cx.page_veil(self.0);
        self.1.render(markup, state, cx)
    }
}

struct OffPage;

impl Page for OffPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(View {
            styler: Veiled(Veil::Off, Box::new(Label::new(|_: &()| "off".to_owned()))),
        })
    }
}

struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(View {
            styler: Label::new(|_: &()| "plain".to_owned()),
        })
    }
}

fn builder() -> AppBuilder {
    App::builder().mount::<OffPage>("/off").mount::<PlainPage>("/plain")
}

#[tokio::test]
async fn a_page_takes_the_application_s_veil() {
    let mut tester = Tester::new(builder().veil(Veil::After(Duration::from_millis(1500))).build());
    tester.start::<PlainPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<meta name=\"bails-veil\" content=\"1500\">");
}

#[tokio::test]
async fn a_page_s_render_chooses_its_own_veil_over_the_application_s() {
    let mut tester = Tester::new(builder().veil(Veil::After(Duration::ZERO)).build());
    tester.start::<OffPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<meta name=\"bails-veil\" content=\"none\">");
    assert_eq!(tester.html().matches("bails-veil").count(), 1, "{}", tester.html());
}

#[tokio::test]
async fn without_either_a_page_leaves_the_client_s_delay() {
    let mut tester = Tester::new(builder().build());
    tester.start::<PlainPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_not_contains("bails-veil");
}
