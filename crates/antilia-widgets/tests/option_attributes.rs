//! The attributes a renderer gives the choices of a drop-down and of a palette (#1649): all on the `<option>`, the
//! classes, the `title`, the `lang` and the `dir` on what the widget shows for it too, escaped, and never those the
//! widget writes or code.

use antilia_widgets::{Dropdown, MultiDropdown, Palette, WidgetTextsExt, WidgetsExt};
use bails::form::{ChoiceRenderer, DisplayChoices, TagAttributes};
use bails::{App, Component, Form, Mode, Page, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/option_attributes.html")]
struct OrderView;

/// An attribute added to the choices of the field `field`; to none by default.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Extra {
    field: String,
    name: String,
    value: String,
}

#[derive(Serialize, Deserialize)]
struct Order {
    size: String,
    sizes: Vec<String>,
    palette: Vec<String>,
    extra: Extra,
}

fn sizes(_: &Order) -> Vec<String> {
    vec!["S".to_owned(), "L".to_owned()]
}

fn renderer(field: &'static str, extra: &Extra) -> impl ChoiceRenderer<String> + use<> {
    let extra = extra.clone();
    DisplayChoices.with_attributes(move |size: &String| {
        let attributes = TagAttributes::new()
            .class_when("large", size == "L")
            .attribute("title", format!("\"><b>{size}"))
            .attribute("data-size", size.to_lowercase())
            .attribute("lang", "en");
        if extra.field == field {
            attributes.attribute(extra.name.clone(), extra.value.clone())
        } else {
            attributes
        }
    })
}

struct OrderPage;

impl Page for OrderPage {
    type Params = Extra;
    type State = Order;

    async fn init(extra: Extra, _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            size: "L".to_owned(),
            sizes: vec!["L".to_owned()],
            palette: vec!["L".to_owned()],
            extra,
        })
    }

    fn build(order: &Order) -> Box<dyn Component<Order>> {
        Box::new(OrderView {
            form: Form::new(order_view::Form {
                size: Dropdown::new(lens!(Order => size), sizes).renderer(renderer("size", &order.extra)),
                sizes: MultiDropdown::new(lens!(Order => sizes), sizes).renderer(renderer("sizes", &order.extra)),
                palette: Palette::new(lens!(Order => palette), sizes).renderer(renderer("palette", &order.extra)),
            }),
        })
    }
}

async fn order(extra: Extra) -> Tester {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<OrderPage>("/order")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OrderPage>(extra).await;
    tester
}

#[tokio::test]
async fn each_option_and_what_shows_it_get_the_attributes_of_their_choice() {
    let tester = order(Extra::default()).await;
    tester.assert_status(StatusCode::OK);
    let html = tester.html();
    for (shown, times) in [
        (
            r#"<option value="S" title="&quot;&gt;&lt;b&gt;S" data-size="s" lang="en">S</option>"#,
            3,
        ),
        (
            r#"<option value="L" selected class="large" title="&quot;&gt;&lt;b&gt;L" data-size="l" lang="en">L</option>"#,
            3,
        ),
        (
            r#"<li class="antilia-dropdown-option" title="&quot;&gt;&lt;b&gt;S" lang="en" id="#,
            2,
        ),
        (
            r#"<li class="antilia-dropdown-option large" title="&quot;&gt;&lt;b&gt;L" lang="en" id="#,
            2,
        ),
        (
            r#"<li class="antilia-palette-item" title="&quot;&gt;&lt;b&gt;S" lang="en" id="#,
            1,
        ),
        (
            r#"<li class="antilia-palette-item large" title="&quot;&gt;&lt;b&gt;L" lang="en" id="#,
            1,
        ),
        // The template's row, of no choice.
        (r#"<li class="antilia-palette-item" role="option""#, 1),
    ] {
        assert_eq!(html.matches(shown).count(), times, "{shown} in {html}");
    }
}

#[tokio::test]
async fn an_attribute_of_the_widget_or_of_code_fails_the_render() {
    for field in ["size", "sizes", "palette"] {
        for (name, value) in [
            ("value", "x"),
            ("selected", ""),
            ("disabled", ""),
            ("id", "x"),
            ("onclick", "alert(1)"),
            ("style", "color: red"),
            ("data-bails-on-click", "x"),
            ("href", "javascript:alert(1)"),
        ] {
            order(Extra {
                field: field.to_owned(),
                name: name.to_owned(),
                value: value.to_owned(),
            })
            .await
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains("s option takes no attribute");
        }
    }
}
