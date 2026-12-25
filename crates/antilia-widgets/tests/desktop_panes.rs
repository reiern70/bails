//! The buttons of a desktop's panes, as `Desktop::panes` says (#1733): none, those that show a pane, or also those that
//! add, rename and remove one.

use antilia_widgets::{Desktop, DesktopState, DesktopWindow, Panes, WidgetTextsExt, WidgetsExt};
use bails::{App, Component, Container, Mode, Page, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/desktop_panes.html")]
struct PanesView;

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Said {
    Nothing,
    Hidden,
    Fixed,
    Editable,
}

#[derive(Clone, Serialize, Deserialize)]
struct Asked {
    said: Said,
}

#[derive(Serialize, Deserialize)]
struct Office {
    said: Said,
    desktop: DesktopState,
}

struct PanesPage;

impl Page for PanesPage {
    type Params = Asked;
    type State = Office;

    async fn init(asked: Asked, _cx: &PageContext<'_>) -> Result<Office> {
        let mut desktop = DesktopState::default();
        desktop.add_pane("Play");
        Ok(Office {
            said: asked.said,
            desktop,
        })
    }

    fn build(office: &Office) -> Box<dyn Component<Office>> {
        let desktop = Desktop::new(lens!(Office => desktop)).window(DesktopWindow::new("notes"));
        let desktop = match office.said {
            Said::Nothing => desktop,
            Said::Hidden => desktop.panes(Panes::Hidden),
            Said::Fixed => desktop.panes(Panes::Fixed),
            Said::Editable => desktop.panes(Panes::Editable),
        };
        Box::new(PanesView {
            desktop: desktop.with_children(panes_view::Desktop {
                notes: Container::empty(),
            }),
        })
    }
}

#[tokio::test]
async fn the_taskbar_has_the_buttons_of_the_panes_the_desktop_says() {
    for (said, shown, editable) in [
        (Said::Nothing, true, true),
        (Said::Hidden, false, false),
        (Said::Fixed, true, false),
        (Said::Editable, true, true),
    ] {
        let texts = Texts::builder()
            .add("en", "notes = Notes")
            .widget_texts(&["en"])
            .build()
            .expect("the texts read");
        let app = App::builder()
            .mount::<PanesPage>("/panes")
            .widgets()
            .texts(texts)
            .mode(Mode::Development)
            .build();
        let mut tester = Tester::new(app);
        tester.start::<PanesPage>(Asked { said }).await;
        tester.assert_status(StatusCode::OK);
        let html = tester.html();
        assert_eq!(html.contains(r#"title="Play""#), shown, "{html}");
        for part in [
            "data-editable-panes",
            r#"data-action="add-pane""#,
            r#"data-action="rename-pane""#,
            r#"data-action="remove-pane""#,
        ] {
            assert_eq!(html.contains(part), editable, "{part} in {html}");
        }
    }
}
