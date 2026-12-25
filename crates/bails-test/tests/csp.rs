//! The tester checks each page, and each Ajax update of it, against the page's Content Security Policy (#183): what
//! the browser would refuse fails the test, as an inline style here.

use bails::headers::{Csp, SecurityHeaders};
use bails::{App, Component, ComponentExt, Container, Handle, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const RED: Handle = Handle::new();

#[template("templates/painted.html")]
struct PaintedView;

#[derive(Serialize, Deserialize)]
struct Painted {
    red: bool,
}

struct PaintedPage;

impl Page for PaintedPage {
    type Params = Painted;
    type State = Painted;

    async fn init(params: Painted, _cx: &PageContext<'_>) -> Result<Painted> {
        Ok(params)
    }

    fn build(_state: &Painted) -> Box<dyn Component<Painted>> {
        Box::new(PaintedView {
            red: Container::empty()
                .visible_when(|painted: &Painted| painted.red)
                .with_placeholder()
                .handle(RED),
            paint: Link::new(|painted: &mut Painted, cx| {
                painted.red = true;
                cx.add(&RED);
            }),
        })
    }
}

fn app(policy: Option<Csp>) -> App {
    App::builder()
        .mount::<PaintedPage>("/painted")
        .mode(Mode::Development)
        .security_headers(SecurityHeaders::default().csp(policy))
        .build()
}

async fn painted(policy: Option<Csp>, red: bool) -> Tester {
    let mut tester = Tester::new(app(policy));
    tester.start::<PaintedPage>(Painted { red }).await;
    tester
}

#[tokio::test]
async fn the_plain_scripts_and_styles_of_a_template_carry_the_page_s_nonce() {
    let tester = painted(Some(Csp::strict()), false).await;

    let nonce = tester.nonce().expect("the page has a nonce");
    assert_eq!(nonce.len(), 24, "16 bytes in base64");
    tester
        .assert_contains("<style nonce=\"\">p { margin: 0; }</style>")
        .assert_contains("<script nonce=\"\">window.painted = true;</script>")
        .assert_not_contains(nonce);
}

#[tokio::test]
async fn each_page_has_a_nonce_of_its_own() {
    let first = painted(Some(Csp::strict()), false).await;
    let second = painted(Some(Csp::strict()), false).await;

    assert_ne!(first.nonce(), second.nonce());
}

#[tokio::test]
#[should_panic(
    expected = "`<p style=\"color: red\">` in the page at `/painted?red=true` is blocked by the Content \
                           Security Policy: its Content-Security-Policy has `style-src 'self' 'nonce-"
)]
async fn a_page_with_an_inline_style_fails() {
    painted(Some(Csp::strict()), true).await;
}

#[tokio::test]
#[should_panic(
    expected = "`<p style=\"color: red\">` in the update of `bails-red` is blocked by the Content Security \
                           Policy"
)]
async fn an_ajax_update_with_an_inline_style_fails() {
    painted(Some(Csp::strict()), false).await.click("paint").await;
}

#[tokio::test]
#[should_panic(expected = "is reported by the Content Security Policy: its Content-Security-Policy-Report-Only has")]
async fn a_policy_that_only_reports_fails_too() {
    painted(Some(Csp::strict().report_only()), true).await;
}

#[tokio::test]
async fn without_a_policy_a_page_may_have_inline_styles() {
    let mut tester = painted(None, true).await;
    assert_eq!(tester.nonce(), None);
    tester.assert_contains("<style>p { margin: 0; }</style>");

    tester.click("paint").await.assert_visible("red");
}
