//! A widget that draws around a form control, for the focus and the tester (#1843): an Ajax answer that focuses it names
//! the control, and the tester's assertions find the control's marks.

use antilia_widgets::{Autocomplete, ChoiceProvider, DatePicker, Dropdown, WidgetTextsExt, WidgetsExt};
use bails::{App, BoxFuture, Component, Form, Link, Mode, Page, PageContext, Result, TextField, Texts, lens, template};
use bails_test::Tester;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

const WIDGETS: [&str; 3] = ["form:kind", "form:day", "form:buyer"];

#[template("templates/control_asserts.html")]
struct SaleView;

#[derive(Default, Serialize, Deserialize)]
struct Sale {
    turn: usize,
    kind: String,
    day: Option<NaiveDate>,
    buyer: Option<String>,
    note: String,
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

struct SalePage;

impl Page for SalePage {
    type Params = ();
    type State = Sale;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sale> {
        Ok(Sale::default())
    }

    fn build(_sale: &Sale) -> Box<dyn Component<Sale>> {
        Box::new(SaleView {
            next: Link::new(|sale: &mut Sale, cx| {
                cx.focus_path(WIDGETS[sale.turn]);
                sale.turn += 1;
            }),
            form: Form::new(sale_view::Form {
                kind: Dropdown::new(lens!(Sale => kind), |_: &Sale| vec![String::new(), "Cash".to_owned()]).required(),
                day: DatePicker::new(lens!(Sale => day)).required(),
                buyer: Autocomplete::new(lens!(Sale => buyer), Customers).required(),
                note: TextField::new(lens!(Sale => note)),
            }),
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

#[tokio::test]
async fn the_control_of_a_widget_gets_the_focus() {
    let mut tester = sale().await;
    for path in WIDGETS {
        tester.click("next").await;
        tester.assert_focus(path);
        let id = format!("bails-{path}-control");
        assert_eq!(tester.ajax_answer().unwrap().focus.as_deref(), Some(id.as_str()));
    }
}

#[tokio::test]
async fn the_marks_of_a_widgets_control_are_the_components() {
    let mut tester = sale().await;
    for path in WIDGETS {
        tester
            .assert_required(path)
            .assert_attribute(path, "aria-required", "true")
            .assert_no_attribute(path, "aria-invalid");
    }
    tester.form("form").submit().await;
    for path in WIDGETS {
        tester.assert_attribute(path, "aria-invalid", "true");
    }
    // The element's own attribute goes before the control's.
    tester.assert_attribute("form:day", "id", "bails-form:day");
}

#[tokio::test]
#[should_panic(expected = "expected `form:note` to be required")]
async fn a_field_that_is_not_required_is_told() {
    sale().await.assert_required("form:note");
}

#[tokio::test]
#[should_panic(expected = "expected `form:day` to have no aria-required")]
async fn a_mark_of_the_control_alone_is_no_missing_one() {
    sale().await.assert_no_attribute("form:day", "aria-required");
}
