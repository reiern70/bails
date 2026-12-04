//! Models and lenses (#4): `lens!` through fields, options and list items by key, lenses composed, and labels and
//! list rows bound through them.

mod common;

use bails::{Keyed, Label, Lens, ListView, Mode, keys, lens, template};
use common::render;

#[derive(Debug, Default, Clone, PartialEq)]
struct Customer {
    name: String,
    nickname: Option<String>,
    address: Option<Address>,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Address {
    street: String,
    point: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    id: u32,
    product: String,
    quantity: u32,
}

impl Keyed for Line {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

#[derive(Debug, Default)]
struct Order {
    customer: Customer,
    lines: Vec<Line>,
}

fn order() -> Order {
    Order {
        customer: Customer {
            name: "Ana".into(),
            ..Customer::default()
        },
        lines: vec![
            Line {
                id: 7,
                product: "Pears".into(),
                quantity: 2,
            },
            Line {
                id: 3,
                product: "Plums".into(),
                quantity: 5,
            },
        ],
    }
}

#[test]
fn a_lens_reads_and_writes_a_nested_field() {
    let mut order = order();
    let name = lens!(Order => customer.name);

    assert_eq!(name.get(&order).map(String::as_str), Some("Ana"));
    assert!(name.set(&mut order, "Luis".into()));
    assert_eq!(order.customer.name, "Luis");
}

#[test]
fn a_lens_goes_through_an_option_when_it_is_there() {
    let mut order = order();
    let street = lens!(Order => customer.address?.street);
    let latitude = lens!(Order => customer.address?.point.0);

    assert_eq!(street.get(&order), None);
    assert!(!street.set(&mut order, "Calle 50".into()));
    assert_eq!(order.customer.address, None, "nothing was made up");

    order.customer.address = Some(Address::default());
    assert!(street.set(&mut order, "Calle 50".into()));
    assert!(latitude.set(&mut order, 8.98));
    let address = order.customer.address.as_ref().unwrap();
    assert_eq!((address.street.as_str(), address.point.0), ("Calle 50", 8.98));
}

#[test]
fn a_lens_finds_a_list_item_by_its_key_wherever_it_is() {
    let mut order = order();
    let key = 3;
    let plums = lens!(Order => lines[key].quantity);
    let gone = lens!(Order => lines[key + 100].quantity);

    assert_eq!(plums.get(&order), Some(&5));
    order.lines.reverse();
    assert!(plums.set(&mut order, 6));
    assert_eq!(
        order.lines[0],
        Line {
            id: 3,
            product: "Plums".into(),
            quantity: 6
        }
    );

    order.lines.retain(|line| line.id != 3);
    assert_eq!(
        plums.get(&order),
        None,
        "the item is gone, not another one in its place"
    );
    assert_eq!(gone.get(&order), None);
}

#[test]
fn lenses_compose() {
    let mut order = order();
    let customer = lens!(Order => customer);
    let nickname = customer.then(lens!(Customer => nickname?));

    assert_eq!(nickname.get(&order), None);
    order.customer.nickname = Some("Anita".into());
    assert!(nickname.set(&mut order, "Ani".into()));
    assert_eq!(order.customer.nickname.as_deref(), Some("Ani"));
}

#[template("templates/order.html")]
struct OrderView;

fn view() -> impl bails::Component<Order> {
    OrderView {
        customer: Label::new(lens!(Order => customer.name)),
        nickname: Label::new(lens!(Order => customer.nickname?)),
        lines: ListView::new(keys(lens!(Order => lines)), |key: u32| order_view::Lines {
            product: Label::new(lens!(Order => lines[key].product)),
            quantity: Label::new(lens!(Order => lines[key].quantity)),
        }),
    }
}

#[test]
fn labels_and_list_rows_bind_through_lenses() {
    let html = render(&view(), &order(), Mode::Production).replace('\n', "");

    assert_eq!(
        html,
        "<h1 id=\"bails-customer\">Ana</h1><p id=\"bails-nickname\"></p><ul>\
         <li id=\"bails-lines:7\"><span id=\"bails-lines:7:product\">Pears</span> × \
         <span id=\"bails-lines:7:quantity\">2</span></li>\
         <li id=\"bails-lines:3\"><span id=\"bails-lines:3:product\">Plums</span> × \
         <span id=\"bails-lines:3:quantity\">5</span></li></ul>"
    );
}

#[test]
fn a_row_keeps_its_path_and_its_item_when_the_list_changes() {
    let mut order = order();
    order.lines.insert(
        0,
        Line {
            id: 9,
            product: "Figs".into(),
            quantity: 1,
        },
    );
    order.lines.retain(|line| line.id != 7);

    let html = render(&view(), &order, Mode::Production);

    assert!(
        html.contains("<span id=\"bails-lines:3:product\">Plums</span>"),
        "{html}"
    );
    assert!(
        html.contains("<span id=\"bails-lines:9:product\">Figs</span>"),
        "{html}"
    );
    assert!(!html.contains("bails-lines:7"), "{html}");
}
