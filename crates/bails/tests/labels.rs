//! `bails:for` (#316), as Wicket's `wicket:for`: a label points at a component by its `bails:id`, and writes the id of
//! the component's control, wherever the component is.

use bails::{
    App, CheckBox, Component, ComponentExt, Form, Handle, Keyed, Label, ListView, Markup, Mode, Page, PageContext,
    RenderContext, Result, TextField, keys, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const CAPTION: Handle = Handle::new();
const HELD: Handle = Handle::new();
const KEPT: Handle = Handle::new();
const NOTE: Handle = Handle::new();

#[template("templates/labels.html")]
struct LabelsView;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Line {
    id: u32,
    name: String,
}

impl Keyed for Line {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Order {
    terms: bool,
    text: String,
    shown: bool,
    lines: Vec<Line>,
}

/// Draws its control inside its element.
struct Widget;

impl Component<Order> for Widget {
    fn render(&self, markup: &Markup, _order: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        let id = cx.markup_id(markup).unwrap_or_default();
        cx.open_tag(markup);
        cx.out().markup("<input");
        cx.out().attribute("id", &format!("{id}-control"));
        cx.out().markup(">");
        cx.close_tag(markup);
        Ok(())
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
    }
}

fn text() -> impl Component<Order> {
    TextField::new(lens!(Order => text))
}

struct LabelsPage;

impl Page for LabelsPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            lines: vec![
                Line {
                    id: 7,
                    ..Line::default()
                },
                Line {
                    id: 9,
                    ..Line::default()
                },
            ],
            ..Order::default()
        })
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(LabelsView {
            form: Form::new(labels_view::Form {
                terms: CheckBox::new(lens!(Order => terms)),
                guest: text(),
                caption: Label::new(|_: &Order| "Own")
                    .handle(CAPTION)
                    .on("click", |order: &mut Order, cx| {
                        order.shown = !order.shown;
                        for part in [&CAPTION, &KEPT, &NOTE, &HELD] {
                            cx.add(part);
                        }
                    }),
                own: text(),
                widget: Widget,
                kept: Widget
                    .visible_when(|order: &Order| order.shown)
                    .with_placeholder()
                    .handle(KEPT),
                gone: text().visible_when(|order: &Order| order.shown),
                note: text().visible_when(|order: &Order| order.shown).handle(NOTE),
                held: text().visible_when(|order: &Order| order.shown).handle(HELD),
                lines: ListView::new(keys(lens!(Order => lines)), |key: u32| labels_view::form::Lines {
                    name: TextField::new(lens!(Order => lines[key].name)),
                }),
            }),
            plain: Label::new(|_: &Order| "Plain"),
        })
    }
}

async fn started<P: Page<Params = ()>>(mode: Mode) -> Tester {
    let mut tester = Tester::new(App::builder().mount::<P>("/").mode(mode).build());
    tester.start::<P>(()).await;
    tester
}

#[tokio::test]
async fn a_label_names_the_control_of_its_component() {
    let tester = started::<LabelsPage>(Mode::Production).await;

    for label in [
        r#"<label for="bails-form:guest">Guest</label>"#,
        r#"<label for="bails-form:terms">Terms</label>"#,
        r#" for="mine" id="bails-form:caption">Own</label>"#,
        r#"<label for="bails-form:widget-control">Widget</label>"#,
        r#"<label for="bails-form:lines:7:name">Name</label>"#,
        r#"<label for="bails-form:lines:9:name">Name</label>"#,
        // It keeps its place, and an Ajax answer may show it without its label.
        r#"<label for="bails-form:kept-control">Kept</label>"#,
        // The page has no element of theirs.
        "<label>Gone</label>",
        "<label>Held</label>",
        // A component whose element carries no id else.
        r#"<i for="bails-plain"></i><b id="bails-plain">Plain</b>"#,
    ] {
        tester.assert_contains(label);
    }
}

#[tokio::test]
async fn an_ajax_answer_writes_the_label_s_target_too() {
    let mut tester = started::<LabelsPage>(Mode::Development).await;

    tester.fire("form:caption", "click").await;

    tester
        .assert_updated("form:caption")
        .assert_attribute("form:caption", "for", "mine")
        .assert_contains(r#"id="bails-form:kept-control""#)
        .assert_contains(r#"for="bails-form:note""#);
}

#[template("templates/labels_row.html")]
struct RowView;

/// A label outside a list, which names a field of its rows: no one component.
struct RowPage;

impl Page for RowPage {
    type Params = ();
    type State = Order;

    async fn init(params: (), cx: &PageContext<'_>) -> Result<Order> {
        LabelsPage::init(params, cx).await
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(RowView {
            lines: ListView::new(keys(lens!(Order => lines)), |key: u32| row_view::Lines {
                name: TextField::new(lens!(Order => lines[key].name)),
            }),
        })
    }
}

#[template("templates/labels_silent.html")]
struct SilentView;

/// Writes its body without its element.
struct Silent;

impl Component<Order> for Silent {
    fn render(&self, _markup: &Markup, _order: &Order, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.out().text("silent");
        Ok(())
    }
}

struct SilentPage;

impl Page for SilentPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        Box::new(SilentView { silent: Silent })
    }
}

#[tokio::test]
async fn a_label_that_names_no_one_element_fails_the_render_in_development_alone() {
    started::<RowPage>(Mode::Development)
        .await
        .assert_status(bails_test::StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("labels_row.html:1:8 names `lines:name`, but there is no component there");
    started::<RowPage>(Mode::Production)
        .await
        .assert_contains("<label>Name</label>");

    started::<SilentPage>(Mode::Development)
        .await
        .assert_status(bails_test::StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("a bails:for names `silent`");
}
