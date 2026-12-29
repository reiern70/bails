//! A function gives back a part of a page, with components nested in it at every level, without spelling out the types
//! of what it holds (#1852).

mod common;

use bails::{
    Children, ChildrenOf, Component, ComponentExt, Constant, Container, Handle, Label, ListView, Mode, WithChildren,
    template,
};
use common::render;

const TABS: Handle = Handle::new();

/// The names of the rooms of each tab.
type Rooms = Vec<(u32, Vec<(u32, &'static str)>)>;

#[template("templates/parts_in_functions.html")]
struct RoomsView;

fn seats(
    name: &'static str,
) -> impl Component<Rooms> + WithChildren<Children: ChildrenOf<rooms_view::tabs::tab::rooms::Seats>> {
    Container::new(rooms_view::tabs::tab::rooms::Seats {
        name: Label::new(Constant(name)),
    })
}

fn room(name: &'static str) -> impl Children<Rooms> + ChildrenOf<rooms_view::tabs::tab::Rooms> {
    rooms_view::tabs::tab::Rooms { seats: seats(name) }
}

fn tab(key: u32) -> impl Children<Rooms> + ChildrenOf<rooms_view::tabs::Tab> {
    let rooms = move |rooms: &Rooms| {
        rooms
            .iter()
            .find(|(tab, _)| *tab == key)
            .map(|(_, rooms)| rooms.clone())
    };
    rooms_view::tabs::Tab {
        number: Label::new(Constant(key)),
        rooms: ListView::new(
            move |state: &Rooms| rooms(state).unwrap_or_default().into_iter().map(|(id, _)| id).collect(),
            |id: u32| room(if id == 1 { "Library" } else { "Garden" }),
        ),
    }
}

fn tabs() -> impl Component<Rooms> + WithChildren<Children: ChildrenOf<rooms_view::Tabs>> {
    Container::new(rooms_view::Tabs {
        tab: ListView::new(|rooms: &Rooms| rooms.iter().map(|(tab, _)| *tab).collect(), tab),
    })
}

#[test]
fn the_parts_of_a_page_come_from_functions_at_every_level() {
    let view = RoomsView {
        tabs: tabs().visible_when(|rooms: &Rooms| !rooms.is_empty()).handle(TABS),
    };
    let rooms = vec![(7, vec![(1, ""), (2, "")]), (8, vec![(2, "")])];
    let html = render(&view, &rooms, Mode::Production);
    for (at, name) in [
        ("7:rooms:1", "Library"),
        ("7:rooms:2", "Garden"),
        ("8:rooms:2", "Garden"),
    ] {
        assert!(html.contains(&format!("id=\"bails-tabs:tab:{at}\"")), "{html}");
        assert!(html.contains(&format!("<b>{name}</b>")), "{html}");
    }
}
