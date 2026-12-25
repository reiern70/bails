//! The resizable elements (#417): what the server writes for the module, the sizes the browser sends kept in the
//! page state within their bounds, and what it refuses.

use antilia_widgets::{Resizable, ResizableSize, ResizeAxis, WidgetTextsExt};
use bails::text::Texts;
use bails::{App, Component, ComponentExt, Container, Handle, Label, Mode, Page, PageContext, Result, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const PLACE: Handle = Handle::new();
const SIZES: Handle = Handle::new();

#[template("templates/resizable.html")]
struct ResizablesView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    note: ResizableSize,
    side: ResizableSize,
    card: ResizableSize,
    locked: ResizableSize,
    fixed: ResizableSize,
    is_fixed: bool,
    hidden: bool,
    heard: u32,
}

struct ResizablesPage;

impl Page for ResizablesPage {
    type Params = ();
    type State = Desk;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk {
            card: ResizableSize::of(320, 180),
            ..Desk::default()
        })
    }

    fn build(_desk: &Desk) -> Box<dyn Component<Desk>> {
        Box::new(ResizablesView {
            note: Resizable::new(Container::empty(), ResizeAxis::Vertical, lens!(Desk => note))
                .min_height(80)
                .max_height(480)
                .on_resize(|desk: &mut Desk, _size, cx| {
                    desk.heard += 1;
                    cx.add(&SIZES);
                }),
            side: Resizable::new(
                Container::new(resizables_view::Side {
                    count: Label::new(|desk: &Desk| desk.heard.to_string()),
                }),
                ResizeAxis::Horizontal,
                lens!(Desk => side),
            )
            .min_width(140)
            .max_width(520)
            .label("grip"),
            place: Container::new(resizables_view::Place {
                card: Resizable::new(
                    Container::empty().visible_when(|desk: &Desk| !desk.hidden),
                    ResizeAxis::Both,
                    lens!(Desk => card),
                )
                .min_width(180)
                .min_height(100),
            })
            .handle(PLACE),
            locked: Resizable::new(
                Container::empty().enabled_when(|_: &Desk| false),
                ResizeAxis::Vertical,
                lens!(Desk => locked),
            ),
            fixed: Resizable::new(
                Container::new(resizables_view::Fixed {
                    press: Container::empty().on("click", |desk: &mut Desk, _cx| desk.heard += 1),
                }),
                ResizeAxis::Vertical,
                lens!(Desk => fixed),
            )
            .step(25)
            .resizable_when(|desk: &Desk| !desk.is_fixed),
            fix: Container::empty().on("click", |desk: &mut Desk, _cx| desk.is_fixed = true),
            toggle: Container::empty().on("click", |desk: &mut Desk, cx| {
                desk.hidden = !desk.hidden;
                cx.add(&PLACE);
            }),
            sizes: Label::new(|desk: &Desk| {
                let pixels = |value: Option<u32>| value.map_or_else(|| "-".to_owned(), |value| value.to_string());
                format!(
                    "note {} side {} card {}x{} heard {}",
                    pixels(desk.note.height),
                    pixels(desk.side.width),
                    pixels(desk.card.width),
                    pixels(desk.card.height),
                    desk.heard
                )
            })
            .handle(SIZES),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "grip = Width of the side panel")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ResizablesPage>("/resizables")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

async fn page() -> Tester {
    let mut tester = tester();
    tester.start::<ResizablesPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

fn sizes(tester: &Tester) -> String {
    tester.element("sizes").expect("the sizes are there").text().to_owned()
}

#[tokio::test]
async fn each_element_tells_the_module_its_axis_bounds_size_and_event() {
    let tester = page().await;
    let note = written(&tester, "note");
    for part in [
        r#"class="note antilia-resizable antilia-resizable-vertical""#,
        r#"data-antilia-resizable="vertical""#,
        r#"data-antilia-handle-label="Drag, or use the arrow keys, to resize""#,
        r#"data-antilia-min-height="80""#,
        r#"data-antilia-max-height="480""#,
        r#"data-bails-on-resize="/resizables?e=note.resize""#,
        r#" id=""#,
        "<p>A note</p>",
    ] {
        assert!(note.contains(part), "{part} in {note}");
    }
    assert!(
        !note.contains("data-antilia-height=") && !note.contains("width"),
        "{note}"
    );
    let side = written(&tester, "side");
    for part in [
        r#"class="antilia-resizable antilia-resizable-horizontal""#,
        r#"data-antilia-handle-label="Width of the side panel""#,
        r#"data-antilia-min-width="140""#,
        r#"data-antilia-max-width="520""#,
        ">0</span></nav>",
    ] {
        assert!(side.contains(part), "{part} in {side}");
    }
    assert!(!side.contains("height"), "{side}");
    let card = written(&tester, "place:card");
    for part in [
        r#"data-antilia-resizable="both""#,
        r#"data-antilia-min-width="180""#,
        r#"data-antilia-width="320""#,
        r#"data-antilia-min-height="100""#,
        r#"data-antilia-height="180""#,
    ] {
        assert!(card.contains(part), "{part} in {card}");
    }
    let locked = written(&tester, "locked");
    assert!(locked.contains("antilia-resizable-disabled"), "{locked}");
    assert!(!locked.contains("data-bails-on-resize"), "{locked}");
    let html = tester.html();
    assert!(
        html.contains("/_bails/widgets/modules/resizable-"),
        "the module is in the head"
    );
    assert!(
        html.contains("/_bails/widgets/resizable-"),
        "the style sheet is in the head"
    );
}

#[tokio::test]
async fn a_size_sent_is_kept_within_its_bounds_and_heard() {
    let mut tester = page().await;
    tester
        .fire_with("note", "resize", &[("width", "300"), ("height", "220")])
        .await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("sizes");
    tester.assert_not_updated("note");
    assert_eq!(sizes(&tester), "note 220 side - card 320x180 heard 1");
    tester.fire_with("note", "resize", &[("height", "9000")]).await;
    assert_eq!(sizes(&tester), "note 480 side - card 320x180 heard 2");
    tester.fire_with("note", "resize", &[("height", "3")]).await;
    assert_eq!(sizes(&tester), "note 80 side - card 320x180 heard 3");
    tester
        .fire_with("side", "resize", &[("width", "1000"), ("height", "50")])
        .await;
    tester
        .fire_with("place:card", "resize", &[("width", "100"), ("height", "260")])
        .await;
    tester.reload().await;
    assert_eq!(sizes(&tester), "note 80 side 520 card 180x260 heard 3");
    assert!(written(&tester, "note").contains(r#"data-antilia-height="80""#));
    assert!(written(&tester, "side").contains(r#"data-antilia-width="520""#));
}

#[tokio::test]
async fn an_empty_size_gives_the_element_back_to_the_page() {
    let mut tester = page().await;
    tester
        .fire_with("place:card", "resize", &[("width", ""), ("height", "")])
        .await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    let card = written(&tester, "place:card");
    assert!(
        !card.contains("data-antilia-width") && !card.contains("data-antilia-height="),
        "{card}"
    );
    assert_eq!(sizes(&tester), "note - side - card -x- heard 0");
}

#[tokio::test]
async fn an_element_taken_away_comes_back_in_its_size() {
    let mut tester = page().await;
    tester
        .fire_with("place:card", "resize", &[("width", "400"), ("height", "200")])
        .await;
    tester.fire("toggle", "click").await;
    tester.assert_updated("place");
    assert!(tester.element("place:card").is_none());
    tester.fire("toggle", "click").await;
    let card = written(&tester, "place:card");
    assert!(
        card.contains(r#"data-antilia-width="400""#) && card.contains(r#"data-antilia-height="200""#),
        "{card}"
    );
}

#[tokio::test]
async fn an_element_without_a_smallest_size_goes_down_to_32_pixels() {
    let mut tester = page().await;
    tester.fire_with("side", "resize", &[("width", "5")]).await;
    tester.fire_with("fixed", "resize", &[("height", "5")]).await;
    tester.reload().await;
    assert!(written(&tester, "side").contains(r#"data-antilia-width="140""#));
    assert!(written(&tester, "fixed").contains(r#"data-antilia-height="32""#));
}

#[tokio::test]
async fn an_element_switched_off_keeps_its_size_and_its_content_usable() {
    let mut tester = page().await;
    let fixed = written(&tester, "fixed");
    assert!(
        fixed.contains(r#"data-antilia-step="25""#) && !fixed.contains("antilia-resizable-disabled"),
        "{fixed}"
    );
    assert!(!written(&tester, "note").contains("data-antilia-step"));
    tester.fire_with("fixed", "resize", &[("height", "90")]).await;
    tester.fire("fix", "click").await;
    tester.reload().await;
    let fixed = written(&tester, "fixed");
    for part in [
        "antilia-resizable-disabled",
        r#"data-antilia-height="90""#,
        "data-bails-on-click",
    ] {
        assert!(fixed.contains(part), "{part} in {fixed}");
    }
    assert!(!fixed.contains("data-bails-on-resize"), "{fixed}");
    tester.fire("fixed:press", "click").await;
    tester.assert_status(StatusCode::OK);
    tester.reload().await;
    assert!(sizes(&tester).ends_with("heard 1"));
}

#[tokio::test]
async fn a_size_sent_to_an_element_switched_off_is_refused() {
    let mut tester = page().await;
    tester.fire("fix", "click").await;
    tester.fire_with("fixed", "resize", &[("height", "200")]).await;
    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn sizes_that_are_no_pixels_are_refused() {
    for value in ["abc", "0", "-5", "10001", "1.5", "99999999999"] {
        let mut tester = page().await;
        tester.fire_with("note", "resize", &[("height", value)]).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}
