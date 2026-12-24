//! The attributes of each option, radio button, check box and label of a choice (#1581), as Wicket's
//! `setOptionAttributes`: given by the choice's renderer, escaped, and never those the field writes or code.

use bails::form::{ChoiceRenderer, DisplayChoices, LabelPosition, TagAttributes};
use bails::{
    App, CheckBoxMultipleChoice, Component, DropDownChoice, Form, ListChoice, ListMultipleChoice, Mode, Page,
    PageContext, RadioChoice, Result, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/choice_attributes.html")]
struct OrderView;

#[derive(Serialize, Deserialize)]
struct Order {
    size: String,
    maybe: Option<String>,
    sizes: Vec<String>,
    extra: Extra,
}

/// An attribute added to the choices of one place of the page: `option`, `control` or `label`; nowhere by default.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Extra {
    place: String,
    name: String,
    value: String,
}

impl Extra {
    fn add(&self, place: &str, attributes: TagAttributes) -> TagAttributes {
        if self.place == place {
            attributes.attribute(self.name.clone(), self.value.clone())
        } else {
            attributes
        }
    }
}

struct OrderPage;

fn sizes(_: &Order) -> Vec<String> {
    vec!["S".to_owned(), "L".to_owned()]
}

/// The class and the title of a choice.
fn shown(size: &String) -> TagAttributes {
    TagAttributes::new()
        .class_when("large", size == "L")
        .attribute("title", format!("\"><b>{size}"))
        .attribute("data-size", size.to_lowercase())
}

/// The attributes of a choice's label.
fn label(size: &str) -> TagAttributes {
    TagAttributes::new()
        .class("size")
        .attribute("lang", size.to_lowercase())
}

fn renderer() -> impl ChoiceRenderer<String> {
    DisplayChoices
        .with_attributes(shown)
        .with_label_attributes(|size: &String| label(size))
}

/// The renderer of the field at `place`, with the attribute `extra` adds there.
fn with_extra(place: &'static str, extra: &Extra) -> impl ChoiceRenderer<String> + use<> {
    let (own, labels) = (extra.clone(), extra.clone());
    DisplayChoices
        .with_attributes(move |size: &String| own.add(place, shown(size)))
        .with_label_attributes(move |size: &String| labels.add("label", label(size)))
}

impl Page for OrderPage {
    type Params = Extra;
    type State = Order;

    async fn init(extra: Extra, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            size: "L".to_owned(),
            maybe: None,
            sizes: vec!["L".to_owned()],
            extra,
        })
    }

    fn build(order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            order: Form::new(order_view::Order {
                drop_down: DropDownChoice::new(lens!(Order => size), sizes)
                    .renderer(with_extra("option", &order.extra)),
                optional: DropDownChoice::optional(lens!(Order => maybe), sizes).renderer(renderer()),
                list: ListChoice::new(lens!(Order => size), sizes).renderer(renderer()),
                several: ListMultipleChoice::new(lens!(Order => sizes), sizes).renderer(renderer()),
                radios: RadioChoice::new(lens!(Order => size), sizes)
                    .renderer(with_extra("control", &order.extra))
                    .disabled_when(|_: &Order, size: &String| size == "S"),
                boxes: CheckBoxMultipleChoice::new(lens!(Order => sizes), sizes).renderer(renderer()),
                wrapped: RadioChoice::new(lens!(Order => size), sizes)
                    .renderer(renderer())
                    .label_position(LabelPosition::WrapAfter),
            }),
        })
    }
}

async fn order(extra: Extra) -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<OrderPage>("/order")
            .build(),
    );
    tester.start::<OrderPage>(extra).await;
    tester
}

const SMALL: &str = "title=\"&quot;&gt;&lt;b&gt;S\" data-size=\"s\"";
const LARGE: &str = "class=\"large\" title=\"&quot;&gt;&lt;b&gt;L\" data-size=\"l\"";

#[tokio::test]
async fn the_options_of_every_select_get_the_attributes_of_their_choice() {
    let tester = order(Extra::default()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html();
    let small = format!("<option value=\"S\" {SMALL}>S</option>");
    let large = format!("<option value=\"L\" selected {LARGE}>L</option>");
    assert_eq!(html.matches(&small).count(), 4, "{html}");
    // The optional one holds none: its empty option, which is no choice, is chosen.
    assert_eq!(html.matches(&large).count(), 3, "{html}");
    assert!(
        html.contains(&format!("<option value=\"L\" {LARGE}>L</option>")),
        "{html}"
    );
    assert!(html.contains("<option value=\"\" selected>"), "{html}");
}

#[tokio::test]
async fn the_controls_and_their_labels_get_the_attributes_of_their_choice() {
    let tester = order(Extra::default()).await;
    let html = tester.html();
    for shown in [
        format!("value=\"S\" disabled {SMALL}><label for="),
        format!("value=\"L\" checked {LARGE}><label for="),
        format!("value=\"S\" {SMALL}><label for="),
        "<label class=\"bails-choice size\" lang=\"l\"><input type=\"radio\"".to_owned(),
        format!("value=\"L\" checked {LARGE}> L</label>"),
    ] {
        assert!(html.contains(&shown), "{shown} in {html}");
    }
    assert_eq!(
        html.matches(" class=\"size\" lang=\"s\">S</label>").count(),
        2,
        "{html}"
    );
}

#[tokio::test]
async fn an_attribute_of_the_field_or_of_code_fails_the_render() {
    for (place, what) in [
        ("option", "s option takes no attribute"),
        ("control", "s control takes no attribute"),
        ("label", "s label takes no attribute"),
    ] {
        for (name, value) in [
            ("value", "x"),
            ("selected", ""),
            ("checked", ""),
            ("disabled", ""),
            ("name", "x"),
            ("id", "x"),
            ("type", "text"),
            ("for", "x"),
            ("onclick", "alert(1)"),
            ("style", "color: red"),
            ("data-bails-on-click", "x"),
            ("Value", "x"),
            ("href", "javascript:alert(1)"),
            ("src", "data:text/html,x"),
        ] {
            order(Extra {
                place: place.to_owned(),
                name: name.to_owned(),
                value: value.to_owned(),
            })
            .await
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(what);
        }
    }
}
