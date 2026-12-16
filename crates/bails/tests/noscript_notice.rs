//! A page tells the user, in a `<noscript>` at the start of its body, that JavaScript is off and the page may not work
//! (#835): in the page's language, in the application's words when its texts have them; an application turns it off.

use bails::{App, AppBuilder, Component, Page, PageContext, Result, Texts, template};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

#[template("templates/html_lang_plain.html")]
struct PlainView;

#[derive(Default, Serialize, Deserialize)]
struct Plain;

struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = Plain;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Plain> {
        Ok(Plain)
    }

    fn build(_plain: &Plain) -> Box<dyn Component<Plain>> {
        Box::new(PlainView {})
    }
}

fn builder() -> AppBuilder {
    App::builder().mount::<PlainPage>("/")
}

const ENGLISH: &str = "<body><noscript id=\"bails~noscript\"><p class=\"bails-noscript\" role=\"alert\">JavaScript is turned off in your \
                       browser. Parts of this page may not work as they should, and what you type may be lost.</p>\
                       </noscript><p>This application has no texts.</p>";

#[tokio::test]
async fn a_page_tells_the_user_that_javascript_is_off_by_default() {
    for javascript in [true, false] {
        let mut tester = Tester::new(builder().build());
        tester.set_javascript(javascript);
        tester.start::<PlainPage>(()).await;
        tester.assert_status(StatusCode::OK);
        tester.assert_contains(ENGLISH);
    }
}

#[tokio::test]
async fn an_application_turns_the_notice_off() {
    for javascript in [true, false] {
        let mut tester = Tester::new(builder().noscript_notice(false).build());
        tester.set_javascript(javascript);
        tester.start::<PlainPage>(()).await;
        tester.assert_status(StatusCode::OK);
        tester.assert_not_contains("<noscript");
        tester.assert_contains("<body><p>This application has no texts.</p>");
    }
}

#[tokio::test]
async fn the_notice_is_in_the_page_language_or_the_application_own_words() {
    let texts = |es: &str| {
        Texts::builder()
            .add("en", "title = Notice")
            .add("es", es)
            .default_language("en")
            .build()
            .expect("the texts read")
    };

    let mut spanish = Tester::new(builder().texts(texts("title = Aviso")).build());
    spanish.set_header(ACCEPT_LANGUAGE, "es-PA,es;q=0.9");
    spanish.start::<PlainPage>(()).await;
    spanish.assert_contains("role=\"alert\">JavaScript está desactivado en su navegador.");

    let mut own = Tester::new(
        builder()
            .texts(texts("title = Aviso\nbails-noscript = Active <JavaScript>, por favor."))
            .build(),
    );
    own.set_header(ACCEPT_LANGUAGE, "es");
    own.start::<PlainPage>(()).await;
    own.assert_contains("role=\"alert\">Active &lt;JavaScript&gt;, por favor.</p></noscript>");
}
