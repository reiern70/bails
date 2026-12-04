//! Reads a template: static chunks of HTML, the elements with a `bails:id`, nested as in the file, and the
//! `<bails:message>`s.

use crate::html::{self, Element, Error, Node};

/// The markup of one `bails:id`, or of the whole template (with an empty id and no element).
#[derive(Debug)]
pub struct Slot {
    pub id: String,
    pub element: Option<SlotElement>,
    pub body: Vec<Piece>,
    pub line: usize,
    pub column: usize,
}

/// A piece of a body.
#[derive(Debug)]
pub enum Piece {
    Text(String),
    Slot(Slot),
    /// A `<bails:message key="…">`: the text `key`, where the element starts.
    Message {
        key: String,
        line: usize,
        column: usize,
    },
}

/// The element of a slot, with its attributes ready to be written between double quotes.
#[derive(Debug)]
pub struct SlotElement {
    pub name: String,
    pub attributes: Vec<(String, Option<String>)>,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Void,
    SelfClosing,
    Container,
}

impl Slot {
    /// The nested slots, in order.
    pub fn children(&self) -> impl Iterator<Item = &Slot> {
        self.body.iter().filter_map(|piece| match piece {
            Piece::Slot(slot) => Some(slot),
            Piece::Text(_) | Piece::Message { .. } => None,
        })
    }

    /// Whether this slot, or one nested in it, holds a `<bails:message>`.
    pub fn has_messages(&self) -> bool {
        self.body.iter().any(|piece| match piece {
            Piece::Message { .. } => true,
            Piece::Slot(slot) => slot.has_messages(),
            Piece::Text(_) => false,
        })
    }

    /// Whether this slot holds nested slots.
    pub fn has_children(&self) -> bool {
        self.children().next().is_some()
    }
}

const ID: &str = "bails:id";
const CONTAINER: &str = "bails:container";
const PANEL: &str = "bails:panel";
const MESSAGE: &str = "bails:message";

/// Reads a template. When it holds a `<bails:panel>`, only what is inside it counts: the rest lets the file be
/// previewed in a browser.
pub fn read(source: &str) -> Result<Slot, Error> {
    let nodes = html::parse(source)?;
    let mut panels = Vec::new();
    find_panels(&nodes, &mut panels);
    let body_nodes = match panels.as_slice() {
        [] => &nodes,
        [panel] => {
            if let Some(attribute) = panel.attributes.first() {
                return Err(Error {
                    offset: attribute.offset,
                    message: "<bails:panel> takes no attributes".into(),
                });
            }
            &panel.children
        }
        [_, second, ..] => {
            return Err(Error {
                offset: second.start,
                message: "a template holds at most one <bails:panel>".into(),
            });
        }
    };
    let mut reader = Reader { source };
    let mut body = Vec::new();
    reader.pieces(body_nodes, &mut body, &mut Vec::new())?;
    Ok(Slot {
        id: String::new(),
        element: None,
        body,
        line: 1,
        column: 1,
    })
}

fn find_panels<'n>(nodes: &'n [Node], panels: &mut Vec<&'n Element>) {
    for node in nodes {
        if let Node::Element(element) = node {
            if element.is(PANEL) {
                panels.push(element);
            }
            find_panels(&element.children, panels);
        }
    }
}

struct Reader<'s> {
    source: &'s str,
}

impl Reader<'_> {
    /// Adds the pieces of `nodes` to `out`. `siblings` holds the ids met so far at this level, with their offsets.
    fn pieces(
        &mut self,
        nodes: &[Node],
        out: &mut Vec<Piece>,
        siblings: &mut Vec<(String, usize)>,
    ) -> Result<(), Error> {
        for node in nodes {
            match node {
                Node::Text { start, end } => push_text(out, &self.source[*start..*end]),
                Node::Element(element) => self.element(element, out, siblings)?,
            }
        }
        Ok(())
    }

    fn element(
        &mut self,
        element: &Element,
        out: &mut Vec<Piece>,
        siblings: &mut Vec<(String, usize)>,
    ) -> Result<(), Error> {
        if element.is(MESSAGE) {
            return self.message(element, out);
        }
        let mut id = None;
        for attribute in &element.attributes {
            if !is_bails(&attribute.name) {
                continue;
            }
            if !attribute.name.eq_ignore_ascii_case(ID) {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!(
                        "unknown attribute `{}`: the only `bails:` attribute is bails:id",
                        attribute.name
                    ),
                });
            }
            let value = attribute.value.as_deref().unwrap_or("");
            if !is_valid_id(value) {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!(
                        "bails:id `{value}` must start with a letter and hold only ASCII letters, digits, `_` and `-`"
                    ),
                });
            }
            id = Some(value.to_owned());
        }

        let container = element.is(CONTAINER);
        if is_bails(&element.name) && !container {
            let message = if element.is(PANEL) {
                "<bails:panel> cannot be inside another <bails:panel>".to_owned()
            } else {
                format!(
                    "unknown element <{}>: Bails knows <bails:container>, <bails:message> and <bails:panel>",
                    element.name
                )
            };
            return Err(Error {
                offset: element.start,
                message,
            });
        }

        let Some(id) = id else {
            if container {
                return Err(Error {
                    offset: element.start,
                    message: "<bails:container> needs a bails:id".into(),
                });
            }
            // A plain element: its tags are static text, and its ids belong to the same level as its siblings.
            push_text(out, &self.source[element.start..element.start_tag_end]);
            self.pieces(&element.children, out, siblings)?;
            if let Some((start, end)) = element.end_tag {
                push_text(out, &self.source[start..end]);
            }
            return Ok(());
        };

        if let Some((_, first)) = siblings.iter().find(|(sibling, _)| *sibling == id) {
            let (line, column) = html::line_column(self.source, *first);
            return Err(Error {
                offset: element.start,
                message: format!(
                    "bails:id `{id}` appears twice at the same level; the first is at line {line}, column {column}"
                ),
            });
        }
        siblings.push((id.clone(), element.start));

        let kind = if container {
            if let Some(attribute) = element.attributes.iter().find(|a| !a.name.eq_ignore_ascii_case(ID)) {
                return Err(Error {
                    offset: attribute.offset,
                    message: "<bails:container> takes only bails:id: it writes no element to put attributes on".into(),
                });
            }
            Kind::Container
        } else if element.void {
            Kind::Void
        } else if element.self_closing {
            Kind::SelfClosing
        } else {
            Kind::Normal
        };
        let attributes = element
            .attributes
            .iter()
            .map(|a| {
                let value = a.value.as_ref().map(|v| {
                    if a.single_quoted {
                        v.replace('"', "&quot;")
                    } else {
                        v.clone()
                    }
                });
                (a.name.clone(), value)
            })
            .collect();

        let mut body = Vec::new();
        self.pieces(&element.children, &mut body, &mut Vec::new())?;
        let (line, column) = html::line_column(self.source, element.start);
        out.push(Piece::Slot(Slot {
            id,
            element: Some(SlotElement {
                name: element.name.clone(),
                attributes,
                kind,
            }),
            body,
            line,
            column,
        }));
        Ok(())
    }

    /// Reads a `<bails:message key="…">`: it takes only `key`, the key of a text, and what it holds only previews the
    /// template, so it holds no `bails:` markup.
    fn message(&mut self, element: &Element, out: &mut Vec<Piece>) -> Result<(), Error> {
        let mut key = None;
        for attribute in &element.attributes {
            if !attribute.name.eq_ignore_ascii_case("key") {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!("<bails:message> takes only `key`, not `{}`", attribute.name),
                });
            }
            let value = attribute.value.as_deref().unwrap_or("");
            if !is_key(value) {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!(
                        "`{value}` is not the key of a text: a Fluent identifier, which starts with a letter and holds \
                         only ASCII letters, digits, `_` and `-`, with an attribute after a `.`"
                    ),
                });
            }
            key = Some(value.to_owned());
        }
        let Some(key) = key else {
            return Err(Error {
                offset: element.start,
                message: "<bails:message> needs the `key` of its text".into(),
            });
        };
        if let Some(offset) = bails_markup(&element.children) {
            return Err(Error {
                offset,
                message: "a <bails:message> is replaced by its text: what it holds only previews the template, and \
                          cannot be a bails:id or a <bails:…> element"
                    .into(),
            });
        }
        let (line, column) = html::line_column(self.source, element.start);
        out.push(Piece::Message { key, line, column });
        Ok(())
    }
}

/// Where the first `bails:` element or attribute among `nodes` and what they hold starts.
fn bails_markup(nodes: &[Node]) -> Option<usize> {
    nodes.iter().find_map(|node| match node {
        Node::Text { .. } => None,
        Node::Element(element) if is_bails(&element.name) => Some(element.start),
        Node::Element(element) => element
            .attributes
            .iter()
            .find(|attribute| is_bails(&attribute.name))
            .map(|attribute| attribute.offset)
            .or_else(|| bails_markup(&element.children)),
    })
}

fn push_text(out: &mut Vec<Piece>, text: &str) {
    if text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(Piece::Text(last)) => last.push_str(text),
        _ => out.push(Piece::Text(text.to_owned())),
    }
}

fn is_bails(name: &str) -> bool {
    name.len() > 6 && name[..6].eq_ignore_ascii_case("bails:")
}

/// The key of a text, as `bails::Texts` looks it up: a Fluent identifier, `[a-zA-Z][a-zA-Z0-9_-]*`, with an
/// attribute after a `.`.
fn is_key(key: &str) -> bool {
    let identifier = |text: &str| {
        text.starts_with(|c: char| c.is_ascii_alphabetic())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    match key.split_once('.') {
        Some((id, attribute)) => identifier(id) && identifier(attribute),
        None => identifier(key),
    }
}

/// A `bails:id`: a path segment that also makes a Rust name, so it starts with a letter.
fn is_valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphabetic())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts_and_ids(slot: &Slot) -> Vec<String> {
        slot.body
            .iter()
            .map(|piece| match piece {
                Piece::Text(text) => text.clone(),
                Piece::Slot(slot) => format!("[{}]", slot.id),
                Piece::Message { key, line, column } => format!("{{{key} at {line}:{column}}}"),
            })
            .collect()
    }

    fn refused(source: &str) -> String {
        read(source).expect_err("the template should be refused").message
    }

    #[test]
    fn a_template_splits_into_static_chunks_and_ids() {
        let template =
            read(r#"<p>Clicked <span class="n" bails:id="count">0</span> times.</p><a bails:id="more">More</a>"#)
                .unwrap();

        assert_eq!(
            texts_and_ids(&template),
            ["<p>Clicked ", "[count]", " times.</p>", "[more]"]
        );
        let count = template.children().next().unwrap();
        let element = count.element.as_ref().unwrap();
        assert_eq!(element.name, "span");
        assert_eq!(
            element.attributes,
            [
                ("class".into(), Some("n".into())),
                ("bails:id".into(), Some("count".into()))
            ]
        );
        assert_eq!(element.kind, Kind::Normal);
        assert_eq!(texts_and_ids(count), ["0"]);
    }

    #[test]
    fn ids_inside_plain_elements_belong_to_the_level_around_them() {
        let template = read(
            r#"<div><ul><li bails:id="a"></li></ul></div><form bails:id="f"><div><input bails:id="b"></div></form>"#,
        )
        .unwrap();

        assert_eq!(texts_and_ids(&template), ["<div><ul>", "[a]", "</ul></div>", "[f]"]);
        let form = template.children().nth(1).unwrap();
        assert_eq!(texts_and_ids(form), ["<div>", "[b]", "</div>"]);
        assert_eq!(
            form.children().next().unwrap().element.as_ref().unwrap().kind,
            Kind::Void
        );
    }

    #[test]
    fn containers_self_closing_elements_and_panels() {
        let template = read(
            r#"<html><body><bails:panel><bails:container bails:id="c"><i bails:id="x"/></bails:container></bails:panel></body></html>"#,
        )
        .unwrap();

        assert_eq!(texts_and_ids(&template), ["[c]"]);
        let container = template.children().next().unwrap();
        assert_eq!(container.element.as_ref().unwrap().kind, Kind::Container);
        assert_eq!(
            container.children().next().unwrap().element.as_ref().unwrap().kind,
            Kind::SelfClosing
        );
    }

    #[test]
    fn single_quoted_values_are_kept_for_double_quotes() {
        let template = read(r#"<b title='say "hi"' bails:id="b"></b>"#).unwrap();
        let element = template.children().next().unwrap().element.as_ref().unwrap();

        assert_eq!(element.attributes[0].1.as_deref(), Some("say &quot;hi&quot;"));
    }

    #[test]
    fn the_same_id_may_repeat_at_different_levels() {
        assert!(
            read(r#"<div bails:id="a"><b bails:id="name"></b></div><div bails:id="b"><b bails:id="name"></b></div>"#)
                .is_ok()
        );
    }

    #[test]
    fn duplicate_ids_at_one_level_are_refused() {
        assert_eq!(
            refused("<b bails:id=\"x\"></b>\n<div><i bails:id=\"x\"></i></div>"),
            "bails:id `x` appears twice at the same level; the first is at line 1, column 1"
        );
    }

    #[test]
    fn bad_bails_markup_is_refused() {
        assert!(refused(r#"<b bails:id="9a"></b>"#).starts_with("bails:id `9a` must start with a letter"));
        assert!(refused(r#"<b bails:id="a:b"></b>"#).starts_with("bails:id `a:b` must start"));
        assert!(refused(r#"<b bails:id></b>"#).starts_with("bails:id `` must start"));
        assert!(refused(r#"<b bails:foo="x"></b>"#).starts_with("unknown attribute `bails:foo`"));
        assert_eq!(
            refused(r#"<bails:thing></bails:thing>"#),
            "unknown element <bails:thing>: Bails knows <bails:container>, <bails:message> and <bails:panel>"
        );
        assert_eq!(
            refused(r#"<bails:container>x</bails:container>"#),
            "<bails:container> needs a bails:id"
        );
        assert!(
            refused(r#"<bails:container bails:id="c" class="x"></bails:container>"#)
                .starts_with("<bails:container> takes only")
        );
        assert_eq!(
            refused("<bails:panel></bails:panel><bails:panel></bails:panel>"),
            "a template holds at most one <bails:panel>"
        );
        assert_eq!(
            refused("<bails:panel class=\"x\"></bails:panel>"),
            "<bails:panel> takes no attributes"
        );
    }

    #[test]
    fn a_message_is_the_key_of_its_text_and_drops_what_it_holds() {
        let template = read(
            "<h1><bails:message key=\"title\">Orders</bails:message></h1>\n\
             <form bails:id=\"f\"><bails:message key=\"email.placeholder\"/> <b>x</b></form>\n\
             <BAILS:MESSAGE KEY=\"intro\"><p>Some <i>preview</i></p></BAILS:MESSAGE>",
        )
        .unwrap();

        assert_eq!(
            texts_and_ids(&template),
            ["<h1>", "{title at 1:5}", "</h1>\n", "[f]", "\n", "{intro at 3:1}"]
        );
        let form = template.children().next().unwrap();
        assert_eq!(texts_and_ids(form), ["{email.placeholder at 2:20}", " <b>x</b>"]);
        assert!(template.has_messages());
        assert!(form.has_messages());
        assert!(!read(r#"<b bails:id="b"></b>"#).unwrap().has_messages());
    }

    #[test]
    fn bad_messages_are_refused() {
        assert_eq!(
            refused("<bails:message>Title</bails:message>"),
            "<bails:message> needs the `key` of its text"
        );
        for bad in ["", "2nd", "-brand", "a.b.c", "title.", "na me", "a:b"] {
            let message = refused(&format!("<bails:message key=\"{bad}\"/>"));
            assert!(
                message.starts_with(&format!("`{bad}` is not the key of a text")),
                "{bad}: {message}"
            );
        }
        assert_eq!(
            refused(r#"<bails:message key="a" bails:id="m"/>"#),
            "<bails:message> takes only `key`, not `bails:id`"
        );
        assert_eq!(
            refused(r#"<bails:message key="a" class="x"/>"#),
            "<bails:message> takes only `key`, not `class`"
        );
        for holding in [
            r#"<bails:message key="a">Hi <b bails:id="name"></b></bails:message>"#,
            r#"<bails:message key="a"><p><bails:message key="b"/></p></bails:message>"#,
            r#"<bails:message key="a"><bails:container bails:id="c"></bails:container></bails:message>"#,
        ] {
            assert!(
                refused(holding).starts_with("a <bails:message> is replaced by its text"),
                "{holding}"
            );
        }
    }
}
