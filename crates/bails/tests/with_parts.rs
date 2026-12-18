//! The `with_<field>` methods `#[template]` writes (#37): one part of a ready-made panel, of an element's nested
//! components, of a fragment or of a layout, replaced by a component of another type.

mod common;

use bails::{Component, Container, Label, Link, Mode, template};
use common::{render, render_at};

struct Person {
    name: String,
    city: String,
}

fn ana() -> Person {
    Person {
        name: "Ana".into(),
        city: "Colón".into(),
    }
}

#[template("templates/address.html")]
struct AddressPanel;

fn address_panel() -> AddressPanel<impl Component<Person>, impl Component<Person>> {
    AddressPanel {
        street: Label::new(|_: &Person| "Calle 50"),
        city: Label::new(|person: &Person| person.city.clone()),
    }
}

#[test]
fn a_part_of_a_panel_is_replaced_and_the_others_stay() {
    assert_eq!(
        render(&address_panel(), &ana(), Mode::Production),
        "<span>Calle 50</span>, Colón"
    );

    let city: Box<dyn Component<Person>> = Box::new(Label::new(|person: &Person| person.city.to_uppercase()));
    let panel = address_panel().with_city(city);

    assert_eq!(render(&panel, &ana(), Mode::Production), "<span>Calle 50</span>, COLÓN");
}

#[test]
fn several_parts_are_replaced_one_after_the_other() {
    let panel = address_panel()
        .with_street(Label::new(|person: &Person| person.name.clone()))
        .with_city(Label::new(|_: &Person| "Panamá"));

    assert_eq!(render(&panel, &ana(), Mode::Production), "<span>Ana</span>, Panamá");
}

#[template("templates/form.html")]
struct FormView;

fn buttons() -> form_view::form::Buttons<impl Component<Person>> {
    form_view::form::Buttons {
        save: Link::new(|_: &mut Person, _| {}),
    }
}

fn form() -> form_view::Form<impl Component<Person>, Container<form_view::form::Buttons<impl Component<Person>>>> {
    form_view::Form {
        name: Container::empty(),
        buttons: Container::new(buttons()),
    }
}

#[test]
fn a_part_of_a_nested_struct_is_replaced() {
    let save = Label::new(|person: &Person| format!("Save {}", person.name));
    let view = FormView {
        form: Container::new(form().with_buttons(Container::new(buttons().with_save(save)))),
    };

    assert_eq!(
        render(&view, &ana(), Mode::Production),
        "<form method=\"post\">\n\
         <input type=\"text\" name=\"name\">\n\
         <button>Save Ana</button>\n\
         </form>\n"
    );
}

#[template("templates/fragments/people.html")]
struct PeopleView;

#[test]
fn a_part_of_a_fragment_is_replaced() {
    let show = people_view::Show {
        name: Label::new(|person: &Person| person.name.clone()),
        edit: Link::new(|_: &mut Person, _| {}),
    };

    let show = show.with_edit(Label::new(|_: &Person| "Locked"));

    let name = render_at(&show, "name", &ana()).expect("the name stays");
    let edit = render_at(&show, "edit", &ana()).expect("the label is there");
    assert!(name.contains("Ana"), "{name}");
    assert!(
        edit.contains("Locked") && !edit.contains("data-bails-on-click"),
        "{edit}"
    );
}

#[template("templates/inheritance/base.html")]
struct Base;

#[template("templates/inheritance/admin.html")]
struct Admin;

#[test]
fn a_layout_is_replaced_by_the_same_layout_with_other_components() {
    let admin = Admin {
        layout: Base {
            user: Label::new(|person: &Person| person.name.clone()),
        },
        back: Link::new(|_: &mut Person, _| {}),
    };

    let admin = admin.with_layout(Base {
        user: AddressPanel {
            street: Label::new(|_: &Person| "Calle 50"),
            city: Label::new(|person: &Person| person.city.clone()),
        },
    });

    let html = render_at(&admin, "user:city", &ana());
    assert_eq!(html.as_deref(), Some("Colón"));
}

#[template("templates/with_parts.html")]
struct WithParts;

#[test]
fn the_methods_are_named_after_the_fields() {
    let parts = WithParts {
        r#type: Label::new(|_: &Person| "old"),
        first_name: Label::new(|_: &Person| "old"),
    }
    .with_type(Label::new(|person: &Person| person.city.clone()))
    .with_first_name(Label::new(|person: &Person| person.name.clone()));

    assert_eq!(render(&parts, &ana(), Mode::Production), "<b>Colón</b> <i>Ana</i>\n");
}
