//! The element that had the focus when the browser sent a call (#1164).

use bails::ajax::{FOCUS_FIELD, FOCUS_ID_LIMIT};
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;

const HEARD: Handle = Handle::new();

#[template("templates/focused.html")]
struct FocusedView;

struct FocusedPage;

impl Page for FocusedPage {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok(String::new())
    }

    fn build(_heard: &String) -> Box<dyn Component<String>> {
        Box::new(FocusedView {
            heard: Label::new(|heard: &String| heard.clone()).handle(HEARD),
            save: Link::new(|heard: &mut String, cx| {
                *heard = cx.focused().map_or("none".to_owned(), |id| id.len().to_string());
                cx.add(&HEARD);
            }),
        })
    }
}

#[tokio::test]
async fn a_handler_reads_the_focused_element_s_id_and_none_that_is_no_id_or_too_long() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<FocusedPage>("/focused")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<FocusedPage>(()).await;
    let longest = "x".repeat(FOCUS_ID_LIMIT);
    let longer = "x".repeat(FOCUS_ID_LIMIT + 1);

    for (id, heard) in [
        ("bails-form:name", "15"),
        (&longest, "1024"),
        (&longer, "none"),
        ("", "none"),
        ("a b", "none"),
        ("a\0", "none"),
    ] {
        tester.fire_with("save", "click", &[(FOCUS_FIELD, id)]).await;
        tester.assert_text("heard", heard);
    }

    tester.click("save").await;
    tester.assert_text("heard", "none");
}
