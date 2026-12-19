//! An icon on its own in the template (#1035): an SVG, a font's classes, and one of each row of a list.

use antilia_widgets::font_awesome::{FOLDER, HOUSE};
use antilia_widgets::{Icon, WidgetsExt};
use bails::{App, Component, ListView, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use http::StatusCode;

#[template("templates/icon.html")]
struct IconsView;

struct IconsPage;

impl Page for IconsPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(IconsView {
            house: HOUSE,
            gear: Icon::font("fas fa-gear"),
            places: ListView::new(
                |_: &()| vec![0, 1],
                |place: usize| icons_view::Places {
                    icon: [HOUSE, FOLDER][place],
                },
            ),
        })
    }
}

#[tokio::test]
async fn an_icon_shows_in_the_element_of_the_template() {
    let app = App::builder()
        .mode(Mode::Development)
        .widgets()
        .mount::<IconsPage>("/")
        .build();
    let mut tester = Tester::new(app);
    tester.start::<IconsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html().to_owned();
    assert!(html.contains(r#"class="place" bails:path="house"><svg"#), "{html}");
    assert!(!html.contains("a sample"), "{html}");
    assert!(
        html.contains(r#"<i class="fas fa-gear" aria-hidden="true"></i>"#),
        "{html}"
    );
    assert_eq!(html.matches("<svg").count(), 3, "{html}");
}
