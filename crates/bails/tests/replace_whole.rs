//! An Ajax update that replaces its element whole instead of morphing it (#852): a component's choice, carried on its
//! element, and the application's default, carried by the page's meta element.

use bails::ajax::{REPLACE_ATTRIBUTE, REPLACE_META};
use bails::{App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const KEPT: Handle = Handle::new();

#[template("templates/replace_whole.html")]
struct View;

#[derive(Default, Serialize, Deserialize)]
struct Count {
    n: u32,
}

struct CountPage;

impl Page for CountPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        Box::new(View {
            count: Label::new(|count: &Count| count.n)
                .handle(COUNT)
                .replaced_on_update(true),
            kept: Label::new(|count: &Count| count.n)
                .handle(KEPT)
                .replaced_on_update(false),
            more: Link::new(|count: &mut Count, cx| {
                count.n += 1;
                cx.add(&COUNT);
                cx.add(&KEPT);
            }),
        })
    }
}

fn tester(replace: bool) -> Tester {
    Tester::new(
        App::builder()
            .mode(Mode::Development)
            .replace_updates(replace)
            .mount::<CountPage>("/")
            .build(),
    )
}

#[tokio::test]
async fn a_component_s_element_says_whether_its_update_replaces_it() {
    let mut tester = tester(false);
    tester.start::<CountPage>(()).await;
    tester.assert_attribute("count", REPLACE_ATTRIBUTE, "1");
    tester.assert_attribute("kept", REPLACE_ATTRIBUTE, "0");
    tester.assert_not_contains(&format!("name=\"{REPLACE_META}\""));

    tester.click("more").await;
    tester.assert_updated("count");
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let html = |id: &str| {
        answer
            .updates
            .iter()
            .find(|update| update.id == id)
            .map(|update| update.html.as_str())
    };
    assert!(html("bails-count").is_some_and(|html| html.contains("data-bails-replace=\"1\"")));
    assert!(html("bails-kept").is_some_and(|html| html.contains("data-bails-replace=\"0\"")));
}

#[tokio::test]
async fn an_application_replaces_its_updates_when_told() {
    let mut tester = tester(true);
    tester.start::<CountPage>(()).await;
    tester.assert_contains("<meta name=\"bails-replace\" content=\"1\">");
}
