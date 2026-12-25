//! `KindPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/type/KindPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, ComponentExt, Container, EventContext, Label, Link, ListView, template};

#[template("kind_panel.html")]
pub struct KindPanelView;

/// The components of the panel `KindPanel`.
pub fn kind_panel<S: Send + Sync + 'static>() -> impl Component<S> {
    KindPanelView {
        first_name: Link::new(|_: &mut S, _: &mut EventContext<'_>| {
            todo!("KindPanel.java:7: onClick of the Link `first-name`")
        })
        .with_children(kind_panel_view::FirstName {
            first_name: Label::new(|_: &S| "Dogs"),
        }),
        kinds: ListView::new(
            |_: &S| -> Vec<u64> {
                todo!("KindPanel.java:10: the key of each row of the ListView `kinds`, as the id of its item, made in KindPanel")
            },
            |_key: u64| kind_panel_view::Kinds {
                kind: Container::empty()
                    .visible_when(|_: &S| -> bool {
                        todo!("`kind` is `KindPanel`, which is inside itself: box it")
                    }),
                chosen: Container::empty()
                    .visible_when(|_: &S| -> bool {
                        todo!("KindPanel.java:13: the CheckBox `chosen` is a field of a row, whose value is found by the key of the row: write its lens")
                    }),
            },
        ),
    }
}
