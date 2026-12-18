//! `<bails:remove>` (#944): sample markup of a template, dropped as it compiles, whose ids are no components.

use bails::{App, Component, Constant, Label, ListView, Page, PageContext, Result, template};
use bails_test::Tester;

#[template("templates/remove/people.html")]
struct PeopleView;

struct PeoplePage;

impl Page for PeoplePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(PeopleView {
            people: ListView::new(Constant(vec!["Luis", "Marta"]), |name: &'static str| {
                people_view::People {
                    name: Label::new(Constant(name)),
                }
            }),
        })
    }
}

#[tokio::test]
async fn the_samples_of_a_template_are_not_rendered_nor_components() {
    let mut tester = Tester::new(App::builder().mount::<PeoplePage>("/people").build());
    tester.start::<PeoplePage>(()).await;
    let html = tester.html();

    assert!(
        html.contains(
            "<li id=\"bails-people:Luis\"><b>Luis</b></li><li id=\"bails-people:Marta\"><b>Marta</b></li></ul>"
        ),
        "{html}"
    );
    for gone in ["Eva", "preview.css", "bails:remove"] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
}
