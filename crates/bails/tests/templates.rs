//! Templates (#2): plain HTML with `bails:id`s, read at compile time into structs with one field per id.

mod common;

use bails::{Component, ComponentExt, Constant, Container, Label, Link, ListView, Mode, Template, template};
use common::render;

struct Count {
    count: u32,
}

#[template("templates/counter.html")]
struct CounterView;

fn counter() -> impl Component<Count> {
    CounterView {
        count: Label::new(|state: &Count| state.count),
        increment: Link::new(|state: &mut Count, _| state.count += 1),
    }
}

#[test]
fn a_template_renders_its_static_chunks_and_fills_its_ids() {
    let html = render(&counter(), &Count { count: 5 }, Mode::Production);

    assert_eq!(
        html,
        "<p>Clicked <span class=\"count\" id=\"bails-count\">5</span> times.</p>\n\
         <a href=\"/e/increment/click\" data-bails-on-click=\"/e/increment/click\" id=\"bails-increment\">More</a>\n"
    );
}

#[test]
fn development_mode_keeps_the_bails_attributes_and_adds_the_path() {
    let html = render(&counter(), &Count { count: 5 }, Mode::Development);

    assert!(
        html.contains(r#"<span class="count" bails:id="count" id="bails-count" bails:path="count">5</span>"#),
        "{html}"
    );
}

#[test]
fn the_markup_is_static_data_read_at_compile_time() {
    let markup = <CounterView<(), ()> as Template>::markup();
    let ids: Vec<&str> = markup.children().map(|child| child.id()).collect();

    assert_eq!(ids, ["count", "increment"]);
    let count = markup.find("count").unwrap();
    assert_eq!(count.location(), "templates/counter.html:1:12");
    assert_eq!(count.element().unwrap().name(), "span");
    assert_eq!(count.element().unwrap().attribute("class"), Some("count"));
}

#[template("templates/form.html")]
struct FormView;

struct Person {
    name: String,
}

#[test]
fn nested_ids_are_filled_through_the_structs_of_their_elements() {
    let view = FormView {
        form: Container::new(form_view::Form {
            name: Container::empty().set_attribute("value", |state: &Person| state.name.clone()),
            buttons: Container::new(form_view::form::Buttons {
                save: Link::new(|_: &mut Person, _| {}),
            }),
        }),
    };

    let html = render(
        &view,
        &Person {
            name: "Ana \"la grande\"".into(),
        },
        Mode::Production,
    );

    // Each run of white space between the tags is one newline (#184).
    assert_eq!(
        html,
        "<form method=\"post\" id=\"bails-form\">\n\
         <input type=\"text\" name=\"name\" value=\"Ana &quot;la grande&quot;\" id=\"bails-form:name\">\n\
         <button data-bails-on-click=\"/e/form:buttons:save/click\" id=\"bails-form:buttons:save\">Save</button>\n\
         </form>\n"
    );
}

#[template("templates/form.html", whitespace = "keep")]
struct KeptFormView;

#[test]
fn a_template_keeps_its_white_space_when_it_says_so() {
    let view = KeptFormView {
        form: Container::new(kept_form_view::Form {
            name: Container::empty(),
            buttons: Container::new(kept_form_view::form::Buttons {
                save: Link::new(|_: &mut Person, _| {}),
            }),
        }),
    };
    let person = Person { name: "Ana".into() };

    for mode in [Mode::Production, Mode::Development] {
        let html = render(&view, &person, mode);
        assert!(html.contains("\">\n  <input "), "{html}");
        assert!(html.contains("\">\n  <button "), "{html}");
    }
}

struct Directory {
    title: String,
    people: Vec<Resident>,
}

struct Resident {
    id: u32,
    name: String,
    street: String,
    city: String,
}

fn resident(state: &Directory, id: u32) -> &Resident {
    state
        .people
        .iter()
        .find(|resident| resident.id == id)
        .expect("the resident is listed")
}

#[template("templates/people.html")]
struct PeoplePage;

#[template("templates/address.html")]
struct AddressPanel;

fn people_page() -> impl Component<Directory> {
    PeoplePage {
        title: Label::new(|state: &Directory| state.title.clone()),
        people: ListView::new(
            |state: &Directory| state.people.iter().map(|resident| resident.id).collect::<Vec<_>>(),
            |id: u32| people_page::People {
                name: Label::new(move |state: &Directory| resident(state, id).name.clone()),
                address: AddressPanel {
                    street: Label::new(move |state: &Directory| resident(state, id).street.clone()),
                    city: Label::new(move |state: &Directory| resident(state, id).city.clone()),
                },
            },
        ),
        footer: Label::new(Constant("Two people")),
    }
}

fn directory() -> Directory {
    Directory {
        title: "Neighbours".into(),
        people: vec![
            Resident {
                id: 7,
                name: "Ana".into(),
                street: "Calle 50".into(),
                city: "Panamá".into(),
            },
            Resident {
                id: 9,
                name: "Luis <3".into(),
                street: "Vía España".into(),
                city: "Colón".into(),
            },
        ],
    }
}

#[test]
fn a_page_with_a_list_of_panels() {
    let html = render(&people_page(), &directory(), Mode::Production);

    assert_eq!(
        html,
        "<!DOCTYPE html>\n<html>\n\
         <head><title>People</title><script>if (a < b) { document.write('<b bails:id=\"fake\">'); }</script></head>\n\
         <body>\n<!-- <div bails:id=\"commented\"></div> -->\n\
         <h1 id=\"bails-title\">Neighbours</h1>\n<ul>\
         <li id=\"bails-people:7\"><span id=\"bails-people:7:name\">Ana</span> \
         <div id=\"bails-people:7:address\"><span id=\"bails-people:7:address:street\">Calle 50</span>, Panamá</div></li>\
         <li id=\"bails-people:9\"><span id=\"bails-people:9:name\">Luis &lt;3</span> \
         <div id=\"bails-people:9:address\"><span id=\"bails-people:9:address:street\">Vía España</span>, Colón</div></li>\
         </ul>\n<p id=\"bails-footer\">Two people</p>\n</body>\n</html>\n"
    );
}

#[test]
fn a_panel_template_is_only_what_its_bails_panel_holds() {
    let markup = <AddressPanel<(), ()> as Template>::markup();

    assert_eq!(
        markup.children().map(|child| child.id()).collect::<Vec<_>>(),
        ["street", "city"]
    );
    assert!(
        markup.body().len() == 3,
        "street, the comma, and city: {:?}",
        markup.body()
    );
}

#[test]
fn templates_lenses_and_assets_that_break_the_rules_do_not_compile() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/*.rs");
}
