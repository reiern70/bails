//! Fields bound to a getter and a setter (#69), as Wicket's `LambdaModel`: they show and write values computed from
//! the state, with the same conversion, validation and refused input as fields bound to a place.

use bails::form::{FeedbackPanel, FileField, FilesField, Range, UploadedFile};
use bails::table::TextFilter;
use bails::{
    App, Binding, Button, CheckBox, CheckBoxMultipleChoice, Component, Computed, DataPage, DropDownChoice, FnLens,
    Form, InState, Label, Lens, Loaded, Mode, Page, PageContext, PasswordField, RadioChoice, Result, TextArea,
    TextField, binding, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/bindings.html")]
struct BindingsView;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Order {
    cents: i64,
    first: String,
    last: String,
    lines: Vec<String>,
    pin: u32,
    closed: bool,
    country: String,
    city: String,
    grams: u32,
    days: u8,
}

impl Order {
    fn summary(&self) -> String {
        format!(
            "{} {}/{} {:?} {} {} {}-{} {} {}",
            self.cents,
            self.first,
            self.last,
            self.lines,
            self.pin,
            self.closed,
            self.country,
            self.city,
            self.grams,
            self.days
        )
    }
}

/// An amount kept in cents and edited in dollars.
fn amount() -> impl Binding<Order, Computed, Value = f64> {
    binding(
        |order: &Order| order.cents as f64 / 100.0,
        |order: &mut Order, dollars: f64| order.cents = (dollars * 100.0).round() as i64,
    )
}

type View = Loaded<Order, Vec<String>>;

struct OrderPage;

impl DataPage for OrderPage {
    type Params = ();
    type State = Order;
    type Data = Vec<String>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order {
            cents: 1250,
            first: "Ana".to_owned(),
            last: "Gómez".to_owned(),
            lines: vec!["one".to_owned(), "two".to_owned()],
            pin: 1,
            closed: true,
            country: "PA".to_owned(),
            city: "Colón".to_owned(),
            grams: 1000,
            days: 0b01,
        })
    }

    async fn load(_order: &Order, _cx: &PageContext<'_>) -> Result<Vec<String>> {
        Ok(vec!["PA".to_owned(), "ES".to_owned()])
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(BindingsView {
            order: Form::new(bindings_view::Order {
                feedback: FeedbackPanel::new(),
                amount: TextField::new(InState(amount()))
                    .required()
                    .validator(Range::between(1.0, 99.0)),
                name: TextField::new(InState(binding(
                    |order: &Order| format!("{} {}", order.first, order.last),
                    |order: &mut Order, name: String| {
                        let (first, last) = name.split_once(' ').unwrap_or((&name, ""));
                        order.first = first.to_owned();
                        order.last = last.to_owned();
                    },
                ))),
                lines: TextArea::new(InState(binding(
                    |order: &Order| order.lines.join("\n"),
                    |order: &mut Order, text: String| order.lines = text.lines().map(str::to_owned).collect(),
                ))),
                pin: PasswordField::new(InState(binding(
                    |_: &Order| String::new(),
                    |order: &mut Order, pin: String| order.pin = pin.len() as u32,
                )))
                .optional(),
                open: CheckBox::new(InState(binding(
                    |order: &Order| !order.closed,
                    |order: &mut Order, open| order.closed = !open,
                ))),
                // What depends on the value is reset with it; here through the page, with its loaded data.
                country: DropDownChoice::new(
                    binding(
                        |page: &View| page.country.clone(),
                        |page: &mut View, country: String| {
                            if page.country != country {
                                page.country = country;
                                page.city.clear();
                            }
                        },
                    ),
                    |page: &View| page.data().clone(),
                ),
                size: RadioChoice::new(
                    InState(binding(
                        |order: &Order| order.grams / 1000,
                        |order: &mut Order, kilos| order.grams = kilos * 1000,
                    )),
                    |_: &View| vec![1, 2],
                ),
                days: CheckBoxMultipleChoice::new(
                    InState(binding(
                        |order: &Order| {
                            (0..3_u8)
                                .filter(|day| order.days & (1 << day) != 0)
                                .collect::<Vec<u8>>()
                        },
                        |order: &mut Order, days: Vec<u8>| order.days = days.iter().map(|day| 1 << day).sum(),
                    )),
                    |_: &View| vec![0, 1, 2],
                ),
                save: Button::new(|_: &mut View, _| {}),
            }),
            state: Label::new(InState(Order::summary)),
        })
    }
}

async fn started() -> Tester {
    let app = App::builder().mount::<OrderPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.start::<OrderPage>(()).await;
    tester
}

#[tokio::test]
async fn fields_show_what_their_getters_compute() {
    let tester = started().await;

    tester
        .assert_value("order:amount", "12.5")
        .assert_value("order:name", "Ana Gómez")
        .assert_value("order:lines", "one\ntwo")
        .assert_value("order:pin", "")
        .assert_no_attribute("order:open", "checked")
        .assert_contains(r#"<option value="PA" selected>"#);
}

#[tokio::test]
async fn a_submit_writes_through_the_setters() {
    let mut tester = started().await;

    tester
        .form("order")
        .fill("amount", "7.25")
        .fill("name", "Eva Ruiz")
        .fill("lines", "three")
        .fill("pin", "1234")
        .check("open", true)
        .select("country", "ES")
        .select("size", "2")
        .select_many("days", &["2"])
        .submit_with("save")
        .await;

    tester
        .assert_text("state", r#"725 Eva/Ruiz ["three"] 4 false ES- 2000 4"#)
        .assert_value("order:amount", "7.25")
        .assert_attribute("order:open", "checked", "");
}

#[tokio::test]
async fn a_setter_sees_a_value_that_did_not_change() {
    let mut tester = started().await;

    tester.form("order").submit_with("save").await;

    tester.assert_text("state", r#"1250 Ana/Gómez ["one", "two"] 0 true PA-Colón 1000 1"#);
}

#[tokio::test]
async fn refused_input_is_kept_and_no_setter_s_write_stays() {
    for refused in ["many", "100", ""] {
        let mut tester = started().await;

        tester
            .form("order")
            .fill("amount", refused)
            .fill("name", "Eva Ruiz")
            .submit_with("save")
            .await;

        tester
            .assert_value("order:amount", refused)
            .assert_attribute("order:amount", "aria-invalid", "true")
            .assert_value("order:name", "Eva Ruiz")
            .assert_text("state", r#"1250 Ana/Gómez ["one", "two"] 1 true PA-Colón 1000 1"#);
    }
}

#[test]
fn a_lens_is_a_binding_that_writes_nothing_where_its_place_is_not_there() {
    struct Customer {
        nickname: Option<String>,
    }
    let nickname = lens!(Customer => nickname?);
    let mut customer = Customer { nickname: None };

    assert_eq!(nickname.read(&customer, String::len), None);
    assert!(!nickname.write(&mut customer, "Anita".to_owned()));

    customer.nickname = Some(String::new());
    assert!(nickname.write(&mut customer, "Anita".to_owned()));
    assert_eq!(nickname.read(&customer, String::len), Some(5));
}

#[test]
fn a_lens_and_a_binding_of_functions_are_cloned_whatever_they_point_at() {
    /// Cannot be cloned.
    struct Counter {
        count: Count,
    }
    struct Count(u32);

    let count = FnLens::new(
        |counter: &Counter| Some(&counter.count),
        |counter: &mut Counter| Some(&mut counter.count),
    );
    let doubled = binding(
        |counter: &Counter| counter.count.0 * 2,
        |counter: &mut Counter, doubled: u32| counter.count.0 = doubled / 2,
    );
    let mut counter = Counter { count: Count(1) };

    assert!(count.clone().set(&mut counter, Count(2)));
    assert_eq!(count.get(&counter).map(|count| count.0), Some(2));
    assert!(doubled.clone().write(&mut counter, 10));
    assert_eq!(doubled.read(&counter, |doubled| *doubled), Some(10));
    assert_eq!(counter.count.0, 5);
}

#[template("templates/file_bindings.html")]
struct FilesView;

#[derive(Default, Serialize, Deserialize)]
struct Names {
    photo: String,
    papers: Vec<String>,
}

struct FilesPage;

impl Page for FilesPage {
    type Params = ();
    type State = Names;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Names> {
        Ok(Names::default())
    }

    fn build(_names: &Names) -> Box<dyn Component<Names>> {
        Box::new(FilesView {
            form: Form::new(files_view::Form {
                photo: FileField::new(binding(
                    |_: &Names| None,
                    |names: &mut Names, photo: Option<UploadedFile>| {
                        names.photo = photo.map_or_else(String::new, |photo| photo.file_name().to_owned());
                    },
                )),
                papers: FilesField::new(binding(
                    |_: &Names| Vec::new(),
                    |names: &mut Names, papers: Vec<UploadedFile>| {
                        names.papers = papers.iter().map(|paper| paper.file_name().to_owned()).collect();
                    },
                )),
                save: Button::new(|_: &mut Names, _| {}),
            }),
            names: Label::new(|names: &Names| format!("{} {:?}", names.photo, names.papers)),
        })
    }
}

#[tokio::test]
async fn the_file_fields_write_their_files_through_the_setters() {
    let app = App::builder().mount::<FilesPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.start::<FilesPage>(()).await;

    tester
        .form("form")
        .attach("photo", "me.png", "image/png", "png")
        .attach("papers", "a.txt", "text/plain", "a")
        .attach("papers", "b.txt", "text/plain", "b")
        .submit_with("save")
        .await;

    tester.assert_text("names", r#"me.png ["a.txt", "b.txt"]"#);
}

#[test]
fn a_table_s_text_filter_is_bound_to_a_getter_and_a_setter_too() {
    fn component<C: Component<Order>>(_: C) {}
    component(TextFilter::new(amount()));
}
