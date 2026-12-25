//! The attributes the code sets on a widget whose control is inside a wrapper: the control and the visible one have them,
//! the wrapper does not (#1345).

use antilia_widgets::{Autocomplete, ChoiceProvider, DatePicker, Dropdown, MultiDropdown, WidgetTextsExt, WidgetsExt};
use bails::{
    App, BoxFuture, Component, ComponentExt, Form, Handle, Link, Mode, Page, PageContext, Result, Texts, lens, template,
};
use bails_test::Tester;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[template("templates/control_attributes.html")]
struct SaleView;

#[derive(Default, Serialize, Deserialize)]
struct Sale {
    size: String,
    sizes: Vec<String>,
    day: Option<NaiveDate>,
    last: Option<NaiveDate>,
    buyer: Option<String>,
    seller: Option<String>,
    wrong: bool,
}

/// The one customer there is.
struct Customers;

impl ChoiceProvider<Sale> for Customers {
    type Choice = String;

    fn search<'a>(
        &'a self,
        _term: &'a str,
        _max: usize,
        _state: &'a Sale,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<String>>> {
        Box::pin(async { Ok(vec!["Ana".to_owned()]) })
    }

    fn key(&self, customer: &String) -> String {
        customer.clone()
    }

    fn label(&self, customer: &String) -> String {
        customer.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a Sale, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move { Some(key.to_owned()) })
    }
}

const FORM: Handle = Handle::new();

const PATHS: [&str; 6] = [
    "form:size",
    "form:sizes",
    "form:day",
    "form:last",
    "form:buyer",
    "form:seller",
];

/// The ids of the error, which needs escaping, while the state is wrong.
fn error(sale: &Sale) -> Option<&'static str> {
    sale.wrong.then_some("error a&b")
}

fn sizes(_: &Sale) -> Vec<String> {
    vec!["S".to_owned(), "M".to_owned()]
}

struct SalePage;

impl Page for SalePage {
    type Params = ();
    type State = Sale;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sale> {
        Ok(Sale::default())
    }

    fn build(_sale: &Sale) -> Box<dyn Component<Sale>> {
        Box::new(SaleView {
            turn: Link::new(|sale: &mut Sale, cx| {
                sale.wrong = !sale.wrong;
                for control in ["size", "sizes", "day", "last", "buyer", "seller"] {
                    cx.add_inside(&FORM, control);
                }
            }),
            form: Form::new(sale_view::Form {
                size: Dropdown::new(lens!(Sale => size), sizes).set_attribute("aria-describedby", error),
                sizes: MultiDropdown::new(lens!(Sale => sizes), sizes).append_attribute("aria-describedby", error, " "),
                day: DatePicker::new(lens!(Sale => day)).set_attribute("aria-describedby", error),
                last: DatePicker::new(lens!(Sale => last)).append_attribute("aria-describedby", error, " "),
                buyer: Autocomplete::new(lens!(Sale => buyer), Customers).set_attribute("aria-describedby", error),
                seller: Autocomplete::new(lens!(Sale => seller), Customers)
                    .set_attribute("aria-describedby", error)
                    .set_attribute("title", |sale: &Sale| if sale.wrong { "Wrong" } else { "Right" }),
            })
            .handle(FORM),
        })
    }
}

async fn sale() -> Tester {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<SalePage>("/sale")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SalePage>(()).await;
    tester
}

/// The start tags of the wrapper, the control and the visible control of the widget at `path`.
fn tags(tester: &Tester, path: &str) -> [String; 3] {
    let html = tester.element(path).expect("the widget is there").html().to_owned();
    let tag = |from: &str| {
        let html = &html[html.find(from).unwrap_or_else(|| panic!("{from} in {html}"))..];
        html[..=html.find('>').expect("the tag ends")].to_owned()
    };
    let (control, visible) = match path {
        "form:size" | "form:sizes" => ("<select", "<button"),
        "form:day" | "form:last" => ("<input", r#"<input class="antilia-datepicker-text""#),
        _ => ("<input", r#"<input class="antilia-autocomplete-text""#),
    };
    [tag("<div"), tag(control), tag(visible)]
}

#[tokio::test]
async fn a_description_by_the_state_is_on_the_control_and_the_visible_one_and_not_on_the_wrapper() {
    let mut tester = sale().await;
    for wrong in [false, true, false] {
        for path in PATHS {
            let ids = match (path, wrong) {
                ("form:sizes" | "form:last", false) => Some("hint"),
                ("form:sizes" | "form:last", true) => Some("hint error a&amp;b"),
                (_, true) => Some("error a&amp;b"),
                (_, false) => None,
            };
            let [wrapper, control, visible] = tags(&tester, path);
            assert!(!wrapper.contains("aria-describedby"), "{path}: {wrapper}");
            for tag in [control, visible] {
                match ids {
                    Some(ids) => assert!(tag.contains(&format!(r#" aria-describedby="{ids}""#)), "{path}: {tag}"),
                    None => assert!(!tag.contains("aria-describedby"), "{path}: {tag}"),
                }
            }
        }
        let [wrapper, control, visible] = tags(&tester, "form:seller");
        let title = if wrong {
            r#" title="Wrong""#
        } else {
            r#" title="Right""#
        };
        assert!(!wrapper.contains(" title="), "{wrapper}");
        assert!(
            control.contains(title) && visible.contains(title),
            "{control} {visible}"
        );
        tester.click("turn").await;
        tester.assert_updated("form:size");
    }
}
