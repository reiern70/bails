//! The components of a template's markup that two readings of it must agree on (#245, #255).

use std::fmt;

use crate::template::{Kind, Piece, Slot};

/// A component of a template's markup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The `bails:id`.
    pub id: String,
    /// The kind of its element.
    pub kind: ShapeKind,
    /// The paths of the enclosures it sits in, innermost first.
    pub enclosures: Vec<Vec<String>>,
    /// The components it holds.
    pub children: Vec<Shape>,
}

/// The kind of a component's element, as far as the component cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    /// A void element: `<input>`.
    Void,
    /// An element with a body and a tag.
    Body,
    /// A `<bails:container>`.
    Container,
}

impl ShapeKind {
    /// The kind of an element of a template.
    pub fn of(kind: Kind) -> Self {
        match kind {
            Kind::Void => Self::Void,
            Kind::Normal | Kind::SelfClosing => Self::Body,
            Kind::Container => Self::Container,
        }
    }
}

impl fmt::Display for ShapeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Void => "a void element",
            Self::Body => "an element with a body",
            Self::Container => "a <bails:container>",
        })
    }
}

/// The components `slot` holds, those inside its enclosures too.
pub fn of(slot: &Slot) -> Vec<Shape> {
    let mut found = Vec::new();
    add(&slot.body, &mut Vec::new(), &mut found);
    found
}

/// Adds the components of `body`, inside the enclosures `around`, to `found`.
fn add(body: &[Piece], around: &mut Vec<Vec<String>>, found: &mut Vec<Shape>) {
    for piece in body {
        match piece {
            Piece::Slot(slot) => found.push(Shape {
                id: slot.id.clone(),
                kind: slot
                    .element
                    .as_ref()
                    .map_or(ShapeKind::Body, |element| ShapeKind::of(element.kind)),
                enclosures: around.iter().rev().cloned().collect(),
                children: of(slot),
            }),
            Piece::Enclosure(enclosure) => {
                around.push(enclosure.child.clone());
                add(&enclosure.body, around, found);
                around.pop();
            }
            Piece::Message { parts, .. } => {
                for part in parts {
                    add(&part.body, around, found);
                }
            }
            Piece::Text(_)
            | Piece::PathAttribute(_)
            | Piece::PageAttribute(_)
            | Piece::MessageAttribute(_)
            | Piece::LabelFor(_)
            | Piece::LabelText(_)
            | Piece::LabelName(_)
            | Piece::Child
            | Piece::Nonce
            | Piece::Body
            | Piece::HeadItems(_) => {}
        }
    }
}

/// Whether `new` holds the components of `old`, at the level `at`, in the same order; the error says what changed.
pub fn compare(old: &[Shape], new: &[Shape], at: &str) -> Result<(), String> {
    compare_at(old, new, at, true)
}

/// Whether `new` holds the components of `old`, at the level `at`, in any order at each level (#990); the error says
/// what changed.
pub fn compare_in_any_order(old: &[Shape], new: &[Shape], at: &str) -> Result<(), String> {
    compare_at(old, new, at, false)
}

fn compare_at(old: &[Shape], new: &[Shape], at: &str, ordered: bool) -> Result<(), String> {
    let old_ids: Vec<&str> = old.iter().map(|shape| shape.id.as_str()).collect();
    let new_ids: Vec<&str> = new.iter().map(|shape| shape.id.as_str()).collect();
    let level = if at.is_empty() {
        "at its root".to_owned()
    } else {
        format!("in `{at}`")
    };
    if old_ids != new_ids {
        let added: Vec<&str> = new_ids.iter().copied().filter(|id| !old_ids.contains(id)).collect();
        let removed: Vec<&str> = old_ids.iter().copied().filter(|id| !new_ids.contains(id)).collect();
        let mut changes = Vec::new();
        if !added.is_empty() {
            changes.push(format!("added {}", listed(&added)));
        }
        if !removed.is_empty() {
            changes.push(format!("removed {}", listed(&removed)));
        }
        if changes.is_empty() && ordered {
            changes.push(format!("ordered {} as {}", listed(&old_ids), listed(&new_ids)));
        }
        if !changes.is_empty() {
            return Err(format!("{level}, {}", changes.join(" and ")));
        }
    }
    for old in old {
        let id = &old.id;
        // A bails:id appears once at a level, so the ids being the same set finds each.
        let Some(new) = new.iter().find(|new| new.id == *id) else {
            return Err(format!("{level}, removed `{id}`"));
        };
        if old.kind != new.kind {
            return Err(format!("{level}, `{id}` became {} where it was {}", new.kind, old.kind));
        }
        if old.enclosures != new.enclosures {
            return Err(format!("{level}, the enclosures around `{id}` changed"));
        }
        let path = if at.is_empty() {
            id.clone()
        } else {
            format!("{at}:{id}")
        };
        compare_at(&old.children, &new.children, &path, ordered)?;
    }
    Ok(())
}

/// `names` as a list, `none` when empty.
pub fn listed<S: AsRef<str>>(names: &[S]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names
            .iter()
            .map(|name| format!("`{}`", name.as_ref()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::read;

    fn shapes(source: &str) -> Vec<Shape> {
        of(&read(source, "page.html").unwrap().root)
    }

    #[test]
    fn the_same_components_may_be_written_otherwise() {
        let old =
            shapes(r#"<form bails:id="form"><input bails:id="name"><button bails:id="save">Save</button></form>"#);
        let new = shapes(
            r#"<div><section class="x" bails:id="form"><p>Nombre</p><input type="text" bails:id="name"/>
            <a bails:id="save">Guardar</a></section></div>"#,
        );
        assert_eq!(compare(&old, &new, ""), Ok(()));
    }

    #[test]
    fn other_components_are_told() {
        let old = shapes(r#"<form bails:id="form"><input bails:id="name"></form><p bails:id="note"></p>"#);
        let cases = [
            (
                r#"<form bails:id="form"><input bails:id="name"><input bails:id="email"></form><p bails:id="note"></p>"#,
                "in `form`, added `email`",
            ),
            (
                r#"<form bails:id="form"><input bails:id="name"></form>"#,
                "at its root, removed `note`",
            ),
            (
                r#"<p bails:id="note"></p><form bails:id="form"><input bails:id="name"></form>"#,
                "at its root, ordered `form`, `note` as `note`, `form`",
            ),
            (
                r#"<form bails:id="form"><span bails:id="name"></span></form><p bails:id="note"></p>"#,
                "in `form`, `name` became an element with a body where it was a void element",
            ),
            (
                r#"<form bails:id="form"><input bails:id="name"></form><bails:enclosure><p bails:id="note"></p></bails:enclosure>"#,
                "at its root, the enclosures around `note` changed",
            ),
        ];
        for (source, change) in cases {
            assert_eq!(compare(&old, &shapes(source), "").unwrap_err(), change, "{source}");
        }
    }

    #[test]
    fn reordered_components_are_the_same_in_any_order() {
        let old = shapes(
            r#"<form bails:id="form"><input bails:id="name"><input bails:id="email"></form><p bails:id="note"></p>"#,
        );
        let new = shapes(
            r#"<p bails:id="note"></p><form bails:id="form"><input bails:id="email"><input bails:id="name"></form>"#,
        );
        assert_eq!(compare_in_any_order(&old, &new, ""), Ok(()));
        assert_eq!(
            compare(&old, &new, "").unwrap_err(),
            "at its root, ordered `form`, `note` as `note`, `form`"
        );
        let changed = shapes(r#"<p bails:id="note"></p><form bails:id="form"><input bails:id="email"></form>"#);
        assert_eq!(
            compare_in_any_order(&old, &changed, "").unwrap_err(),
            "in `form`, removed `name`"
        );
    }

    #[test]
    fn lists_name_each_id() {
        assert_eq!(listed::<&str>(&[]), "none");
        assert_eq!(listed(&["a", "b"]), "`a`, `b`");
    }
}
