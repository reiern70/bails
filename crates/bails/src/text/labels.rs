//! The names templates write for their fields, a `<bails:label>` in a label with a `bails:for` (#1583), found by the
//! path of the field, as its texts are, so each render finds the name in its own language.

use super::{Language, Scope, Texts, name, private};
use crate::component::unescape;
use crate::markup::{Choice, LabelName, Node, TemplateInfo};
use crate::{ComponentPath, Result};

impl Texts {
    /// What the `<bails:label>` for the field at `path` says, in the form of its template for `locale`; `None` without
    /// one. `template` is the template the field is written in, when known: only that one is looked in.
    pub(crate) fn written_label(
        &self,
        language: &Language,
        locale: &Language,
        scope: &Scope,
        path: &ComponentPath,
        template: Option<&TemplateInfo>,
    ) -> Result<Option<String>> {
        let Some((label, depth)) = written(locale, scope, path, template) else {
            return Ok(None);
        };
        // Its messages are texts of the component whose markup holds the label.
        let mut holder = ComponentPath::root();
        for segment in path.segments().take(depth) {
            holder
                .push(segment)
                .map_err(|error| crate::Error::new(crate::ErrorKind::Internal, error.to_string()))?;
        }
        let scope = Scope {
            owners: scope
                .owners
                .iter()
                .filter(|(_, owner)| *owner <= depth)
                .cloned()
                .collect(),
            items: scope.items.iter().take(depth).copied().collect(),
        };
        let mut text = String::new();
        for node in label.body() {
            match node {
                Node::Text(html) => text.push_str(&unescape(html)),
                Node::Message(message) => {
                    if let Some(said) = self.try_find(language, locale, &scope, &holder, message.key(), None)? {
                        text.push_str(&said);
                    }
                }
                _ => {}
            }
        }
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        Ok((!words.is_empty()).then(|| words.join(" ")))
    }
}

/// What tells `template`, which the field at `path` is written in, from another whose file has the same name and which
/// names a field at that path too: `scope` knows templates by name alone. `None` when there is no such other; empty for
/// a template without labels. [`template_of`] gives the template back, in any process of the same program.
pub(crate) fn id_when_shared(scope: &Scope, path: &ComponentPath, template: &TemplateInfo) -> Option<&'static str> {
    let is_of = |labels: &private::TemplateLabels| labels.root.template().is_some_and(|of| same_forms(of, template));
    let shared =
        owners(scope, path).any(|(labels, ids)| !is_of(labels) && label_in(labels.root.body(), &ids).is_some());
    shared.then(|| {
        inventory::iter::<private::TemplateLabels>
            .into_iter()
            .find(|labels| is_of(labels))
            .map_or("", |labels| labels.id)
    })
}

/// The template `id` tells from the others, as [`id_when_shared`] gives it; `None` for one without labels.
pub(crate) fn template_of(id: &str) -> Option<&'static TemplateInfo> {
    inventory::iter::<private::TemplateLabels>
        .into_iter()
        .find(|labels| labels.id == id)
        .and_then(|labels| labels.root.template())
}

/// An id on the way down to a field, with its depth.
type Id<'a> = (usize, &'a str);

/// The templates with labels among those the field at `path` sits in, from the page's down, each with the ids down to
/// the field in its markup: a repeater's items have none.
fn owners<'a>(
    scope: &'a Scope,
    path: &'a ComponentPath,
) -> impl Iterator<Item = (&'static private::TemplateLabels, Vec<Id<'a>>)> {
    scope.owners.iter().flat_map(move |(template, depth)| {
        inventory::iter::<private::TemplateLabels>
            .into_iter()
            .filter(move |labels| name(labels.root.template_file()) == template.as_ref())
            .map(move |labels| {
                let ids = path
                    .segments()
                    .enumerate()
                    .skip(*depth)
                    .filter(|&(index, _)| !scope.items.get(index).copied().unwrap_or(false))
                    .collect();
                (labels, ids)
            })
    })
}

/// The first `<bails:label>` for the field at `path`, in the templates it sits in, from the page's down, or in
/// `template` alone.
fn written(
    locale: &Language,
    scope: &Scope,
    path: &ComponentPath,
    template: Option<&TemplateInfo>,
) -> Option<(&'static LabelName, usize)> {
    owners(scope, path)
        .filter(|(labels, _)| {
            template.is_none_or(|template| labels.root.template().is_some_and(|of| same_forms(of, template)))
        })
        .find_map(|(labels, ids)| {
            let root = crate::reread::current(labels.root.pick(|| Choice {
                tag: Some(locale.form_tag()),
                ..Choice::default()
            }));
            label_in(root.body(), &ids)
        })
}

/// The first `<bails:label>` in `body` that names the field at `ids`, each an id with its depth, and the depth of the
/// component whose markup holds it. One with nothing written in it names nothing.
fn label_in(body: &'static [Node], ids: &[Id<'_>]) -> Option<(&'static LabelName, usize)> {
    let ((holder, first), rest) = ids.split_first()?;
    body.iter().find_map(|node| match node {
        Node::LabelName(label) => {
            let names = label.field().target().iter().eq(ids.iter().map(|(_, id)| id));
            (names && !is_blank(label)).then_some((label, *holder))
        }
        Node::Enclosure(enclosure) => label_in(enclosure.body(), ids),
        Node::Child(child) if child.id() == *first => label_in(child.body(), rest),
        _ => None,
    })
}

fn is_blank(label: &LabelName) -> bool {
    label
        .body()
        .iter()
        .all(|node| matches!(node, Node::Text(text) if text.trim().is_empty()))
}

/// Whether `a` and `b` are of the same template, or fragment, in any of its forms (#245).
fn same_forms(a: &TemplateInfo, b: &TemplateInfo) -> bool {
    match (a.forms_and_root(), b.forms_and_root()) {
        (Some((a, a_root)), Some((b, b_root))) => std::ptr::eq(a, b) && a_root == b_root,
        _ => std::ptr::eq(a, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::Markup;

    #[test]
    fn a_blank_label_names_nothing_and_the_first_other_names_the_field() {
        static BLANK: [Node; 1] = [Node::Text(" ")];
        static NAME: [Node; 1] = [Node::Text("Name")];
        const fn named(target: &'static [&'static str], body: &'static [Node]) -> Node {
            Node::LabelName(LabelName::new(crate::markup::LabelFor::new(target, "a.html:1:1"), body))
        }
        static INNER: [Node; 2] = [named(&["name"], &BLANK), named(&["name"], &NAME)];
        static FORM: Markup = Markup::new(
            "form",
            crate::markup::Element::new("form", &[], crate::markup::ElementKind::Normal),
            &INNER,
            "a.html:1:1",
        );
        static BODY: [Node; 1] = [Node::Child(&FORM)];

        let found = label_in(&BODY, &[(2, "form"), (4, "name")]).map(|(label, holder)| (label.body().len(), holder));
        assert_eq!(found, Some((1, 4)));
        assert!(label_in(&BODY, &[(2, "form"), (4, "other")]).is_none());
        assert!(label_in(&BODY, &[(2, "form")]).is_none());
    }
}
