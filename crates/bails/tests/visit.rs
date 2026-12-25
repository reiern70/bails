//! The visitor of components (#1378): it sees those below one, by type or by handle, whatever they are wrapped in,
//! skips what one holds and stops; a handler's adds and focuses what it finds on the tree of the state it left.

use std::sync::atomic::{AtomicUsize, Ordering};

use bails::{
    App, Button, Component, ComponentExt, ComponentPath, Container, Form, Handle, Label, Link, ListView, Markup, Mode,
    Page, PageContext, RepeatingView, Result, TextField, Visited, lens, template, visit_children,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/visited.html")]
struct VisitedView;

#[template("templates/visited_address.html")]
struct AddressPanel;

#[derive(Default, Serialize, Deserialize)]
struct Order {
    name: String,
    street: String,
    city: String,
    code: String,
    /// Whether the code shows.
    coded: bool,
    /// Whether the hint shows, and what is in its enclosure.
    hinted: bool,
}

/// A panel used twice: its link visits the panel it is in.
fn address() -> impl Component<Order> {
    let panel = Handle::new();
    AddressPanel {
        street: TextField::new(lens!(Order => street)).required(),
        city: TextField::new(lens!(Order => city)),
        clear: Link::new(move |order: &mut Order, cx| {
            order.street.clear();
            order.city.clear();
            cx.visit_children(&panel, |found, visit| {
                if found.is_field() {
                    visit.add();
                }
            });
        }),
    }
    .handle(panel)
}

struct OrderPage;

impl Page for OrderPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        Ok(Order::default())
    }

    fn build(_order: &Order) -> Box<dyn Component<Order>> {
        let form = Handle::new();
        let nothing = Handle::new();
        Box::new(VisitedView {
            form: Form::new(visited_view::Form {
                name: TextField::new(lens!(Order => name)).set_attribute("title", |_: &Order| "Name"),
                home: address(),
                work: address().enabled_when(|order: &Order| order.coded),
                extra: Container::new(visited_view::form::Extra {
                    code: TextField::new(lens!(Order => code)),
                })
                .visible_when(|order: &Order| order.coded)
                .with_placeholder(),
                hint: Label::new(|_: &Order| "hint").visible_when(|order: &Order| order.hinted),
                why: Label::new(|_: &Order| "why"),
                save: Button::new(|_: &mut Order, _| ()),
            })
            .handle(form),
            rows: ListView::new(
                |_: &Order| vec![1_u64, 2],
                |key: u64| visited_view::Rows {
                    label: Label::new(move |_: &Order| key),
                },
            ),
            fields: Link::new(move |_: &mut Order, cx| {
                cx.visit_children(&form, |found, visit| {
                    if found.is_field() {
                        visit.add();
                    }
                });
            }),
            outside: Link::new(|_: &mut Order, cx| {
                cx.visit_children_path("form", |found, visit| {
                    if found.is::<AddressPanel>() {
                        visit.skip_children();
                    } else if found.is_field() {
                        visit.add();
                    }
                });
            }),
            first: Link::new(move |_: &mut Order, cx| {
                cx.focus_path("form:name");
                cx.visit_children(&form, |found, visit| {
                    if found.is_required() {
                        visit.focus();
                        visit.stop();
                    }
                });
            }),
            show: Link::new(move |order: &mut Order, cx| {
                order.coded = true;
                order.hinted = true;
                cx.call("before", Vec::new());
                let mut shown = 0;
                cx.visit_children(&form, move |found, visit| {
                    if found.is_visible() && !found.path().as_str().contains("street") {
                        shown += 1;
                        visit.call("shown", vec![shown.into(), found.markup_id().into()]);
                    }
                });
            }),
            labels: Link::new(|_: &mut Order, cx| {
                cx.visit_children_path("", |found, visit| {
                    if found.is::<Label<()>>() {
                        visit.call("label", vec![found.path().as_str().into(), found.is_visible().into()]);
                    }
                });
            }),
            lost: Link::new(move |_: &mut Order, cx| cx.visit_children(&nothing, |_, _| ())),
            nowhere: Link::new(|_: &mut Order, cx| cx.visit_children_path("form:phone", |_, _| ())),
        })
    }
}

async fn page() -> Tester {
    let app = App::builder().mount::<OrderPage>("/").mode(Mode::Development).build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    tester
}

/// The page after a click on `link`.
async fn clicked(link: &str) -> Tester {
    let mut tester = page().await;
    tester.click(link).await;
    tester
}

/// The ids of the elements the last answer updates.
fn updated(tester: &Tester) -> Vec<&str> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.updates.iter().map(|update| update.id.as_str()).collect()
}

/// What `tell` says of each component of the page of `order`.
fn visited<T>(order: &Order, mut tell: impl FnMut(&Visited<'_>) -> Option<T>) -> Vec<(String, T)> {
    let mut told = Vec::new();
    visit_children(
        OrderPage::build(order).as_ref(),
        Markup::empty(),
        order,
        &ComponentPath::root(),
        |found, _visit| told.extend(tell(found).map(|said| (found.path().to_string(), said))),
    )
    .expect("the page is visited");
    told
}

/// The paths of the components of the page of `order` that `are` so.
fn those(order: &Order, are: impl Fn(&Visited<'_>) -> bool) -> Vec<String> {
    let found = visited(order, |found| are(found).then_some(()));
    found.into_iter().map(|(path, ())| path).collect()
}

#[test]
fn every_component_is_visited_before_those_inside_it() {
    let paths = those(&Order::default(), |_| true);
    assert_eq!(
        paths[..14],
        [
            "form",
            "form:name",
            "form:home",
            "form:home:street",
            "form:home:city",
            "form:home:clear",
            "form:work",
            "form:work:street",
            "form:work:city",
            "form:work:clear",
            // Hidden, with what it holds.
            "form:extra",
            "form:extra:code",
            "form:hint",
            "form:why",
        ]
    );
    assert!(paths.contains(&"rows:2:label".to_owned()), "{paths:?}");
    assert!(!paths.contains(&String::new()), "the one visited is left out");
}

#[test]
fn a_component_is_told_by_its_type_whatever_it_holds_or_is_wrapped_in() {
    let order = Order::default();
    assert_eq!(
        those(&order, |found| found.is::<AddressPanel>()),
        ["form:home", "form:work"]
    );
    assert_eq!(
        those(&order, |found| found.is::<Label<()>>()),
        ["form:hint", "form:why", "rows:1:label", "rows:2:label"]
    );
    assert_eq!(
        those(&order, |found| found.is::<TextField<(), ()>>()),
        those(&order, |found| found.is_field())
    );
    assert_eq!(those(&order, |found| found.is_form()), ["form"]);
    assert_eq!(those(&order, |found| found.is_submitter()), ["form:save"]);
}

#[test]
fn a_component_is_told_by_its_handle() {
    let one = Handle::new();
    let other = Handle::new();
    let view = RepeatingView::new()
        .child("one", Label::new(|_: &()| "1").handle(one))
        .child(
            "other",
            Label::new(|_: &()| "2").handle(other).visible_when(|_: &()| false),
        );
    let mut found = Vec::new();
    visit_children(&view, Markup::empty(), &(), &ComponentPath::root(), |seen, _| {
        found.push((seen.path().to_string(), seen.carries(&one), seen.carries(&other)));
    })
    .unwrap();
    assert_eq!(
        found,
        [("one".to_owned(), true, false), ("other".to_owned(), false, true)]
    );
}

#[test]
fn what_is_shown_enabled_and_required_is_so_for_what_is_around_too() {
    let order = Order::default();
    let hidden = those(&order, |found| !found.is_visible());
    // The enclosure of the hint hides what is beside it.
    assert_eq!(hidden, ["form:extra", "form:extra:code", "form:hint", "form:why"]);
    assert_eq!(
        those(&order, |found| found.is_visible() && !found.is_enabled()),
        ["form:work", "form:work:street", "form:work:city", "form:work:clear"]
    );
    assert_eq!(
        those(&order, |found| found.is_required()),
        ["form:home:street", "form:work:street"]
    );
}

#[test]
fn a_visit_that_stops_builds_no_more_rows() {
    static BUILT: AtomicUsize = AtomicUsize::new(0);
    let list = ListView::new(
        |_: &()| (0..1000_u64).collect::<Vec<_>>(),
        |key: u64| {
            BUILT.fetch_add(1, Ordering::Relaxed);
            visited_view::Rows {
                label: Label::new(move |_: &()| key),
            }
        },
    );
    let markup = visited_view_markup().find("rows").expect("the list's markup");
    let mut seen = 0;
    visit_children(
        &list,
        markup,
        &(),
        &ComponentPath::parse("rows").unwrap(),
        |found, visit| {
            seen += 1;
            // The row of the third key.
            if found.path().as_str() == "rows:2" {
                visit.stop();
            }
        },
    )
    .expect("a visit that stops is no error");
    // Three rows, and the labels of the first two.
    assert_eq!((seen, BUILT.load(Ordering::Relaxed)), (5, 3));
}

#[tokio::test]
async fn a_handler_adds_what_its_visitor_finds() {
    // The code is hidden, so the answer leaves it out.
    assert_eq!(
        updated(&clicked("fields").await),
        [
            "bails-form:name",
            "bails-form:home:street",
            "bails-form:home:city",
            "bails-form:work:street",
            "bails-form:work:city",
        ]
    );
}

#[tokio::test]
async fn a_visitor_leaves_out_what_a_component_holds() {
    assert_eq!(updated(&clicked("outside").await), ["bails-form:name"]);
}

#[tokio::test]
async fn of_a_panel_used_twice_the_nearest_is_visited() {
    assert_eq!(
        updated(&clicked("form:home:clear").await),
        ["bails-form:home:street", "bails-form:home:city"]
    );
}

#[tokio::test]
async fn a_visitor_focuses_the_first_it_stops_at() {
    let tester = clicked("first").await;
    tester.assert_focus("form:home:street");
    assert_eq!(updated(&tester), [""; 0]);
}

#[tokio::test]
async fn a_visitor_sees_the_components_of_the_state_the_handler_left() {
    let calls: Vec<(String, String)> = clicked("show")
        .await
        .calls()
        .into_iter()
        .map(|call| (call.name, serde_json::Value::from(call.args).to_string()))
        .collect();
    let ids = [
        "bails-form:name",
        "bails-form:home",
        "bails-form:home:city",
        "bails-form:home:clear",
        "bails-form:work",
        "bails-form:work:city",
        "bails-form:work:clear",
        "bails-form:extra",
        "bails-form:extra:code",
        "bails-form:hint",
        // Its markup gives it an id.
        "why-not",
        "bails-form:save",
    ];
    let mut expected = vec![("before".to_owned(), "[]".to_owned())];
    expected.extend(
        (1..)
            .zip(ids)
            .map(|(at, id)| ("shown".to_owned(), format!("[{at},\"{id}\"]"))),
    );
    assert_eq!(calls, expected);
}

#[tokio::test]
async fn the_empty_path_visits_the_whole_page() {
    let calls: Vec<String> = clicked("labels")
        .await
        .calls()
        .into_iter()
        .map(|call| serde_json::Value::from(call.args).to_string())
        .collect();
    assert_eq!(
        calls,
        [
            r#"["form:hint",false]"#,
            r#"["form:why",false]"#,
            r#"["rows:1:label",true]"#,
            r#"["rows:2:label",true]"#,
        ]
    );
}

#[tokio::test]
async fn a_visit_below_no_component_is_an_error() {
    for link in ["lost", "nowhere"] {
        assert_eq!(clicked(link).await.status(), 500, "{link}");
    }
}

#[tokio::test]
async fn without_javascript_the_page_loads_whole_and_nothing_is_visited() {
    let mut tester = page().await;
    tester.set_javascript(false).click("nowhere").await;
    tester.assert_page::<OrderPage>();
    assert!(tester.ajax_answer().is_none());
}
