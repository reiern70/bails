//! The markup of templates, as the `#[template]` macro reads it at compile time (#2).
//!
//! A template is split into static chunks of HTML and the elements that carry a `bails:id`. Each such element becomes a
//! [`Markup`]: the element as the template wrote it, and its body, which is again static chunks and nested
//! [`Markup`]s. All of it is `'static` data written by the macro; nothing is parsed at runtime.
//!
//! A `<bails:message key="…">` becomes a [`Message`] node: the text `key`, in the page's language, of the component
//! whose markup holds it (#11).

use std::fmt;

/// The part of a template that belongs to one `bails:id`: its element and its body. The root of a template, the whole
/// file, has no element and an empty id.
pub struct Markup {
    id: &'static str,
    element: Option<Element>,
    body: &'static [Node],
    location: &'static str,
}

/// A piece of a body: a static chunk of HTML, or the markup of a nested `bails:id`.
#[derive(Debug)]
#[non_exhaustive]
pub enum Node {
    /// HTML written as it is.
    Text(&'static str),
    /// The markup of a nested component.
    Child(&'static Markup),
    /// A `<bails:message key="…">`: a text of the component whose markup holds it, in the page's language (#11).
    Message(Message),
}

/// A `<bails:message key="…">` of a template: written as the text `key` of the component whose markup holds it, in the
/// page's language, escaped (#11). What the template wrote inside it only previews the template.
#[derive(Debug)]
pub struct Message {
    key: &'static str,
    location: &'static str,
}

/// The element of a `bails:id`, as the template wrote it.
#[derive(Debug)]
pub struct Element {
    name: &'static str,
    attributes: &'static [Attribute],
    kind: ElementKind,
}

/// What kind of element a component has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementKind {
    /// An element with a body and an end tag: `<span>…</span>`.
    Normal,
    /// A void element, with no body and no end tag: `<input>`, `<img>`.
    Void,
    /// An element written without a body, `<span bails:id="x"/>`. It renders as `<span …>…</span>`, since HTML has no
    /// self-closing elements besides the void ones.
    SelfClosing,
    /// `<bails:container>`: its body renders, the element itself does not.
    Container,
}

/// An attribute of an element, as the template wrote it.
#[derive(Debug)]
pub struct Attribute {
    name: &'static str,
    value: Option<&'static str>,
}

static EMPTY: Markup = Markup::root(&[], "");

impl Markup {
    /// The root of a template: its whole body, with no element of its own. `location` names the template file.
    pub const fn root(body: &'static [Node], location: &'static str) -> Self {
        Self {
            id: "",
            element: None,
            body,
            location,
        }
    }

    /// The markup of the `bails:id` `id`. `location` is where the element starts: `counter.html:3:5`.
    pub const fn new(id: &'static str, element: Element, body: &'static [Node], location: &'static str) -> Self {
        Self {
            id,
            element: Some(element),
            body,
            location,
        }
    }

    /// Markup with no element and nothing in it: what a page's root component gets, since it renders its own
    /// template.
    pub fn empty() -> &'static Markup {
        &EMPTY
    }

    /// The `bails:id`; empty for the root of a template.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// The element; `None` for the root of a template.
    pub fn element(&self) -> Option<&Element> {
        self.element.as_ref()
    }

    /// The body: static chunks and nested markup.
    pub fn body(&self) -> &'static [Node] {
        self.body
    }

    /// Where the element starts in its template, `counter.html:3:5`; the template file for the root.
    pub fn location(&self) -> &'static str {
        self.location
    }

    /// The markup of the nested `bails:id` `id`, among this markup's direct children.
    pub fn find(&self, id: &str) -> Option<&'static Markup> {
        self.children().find(|child| child.id == id)
    }

    /// The markup of the nested `bails:id`s, in the order of the template.
    pub fn children(&self) -> impl Iterator<Item = &'static Markup> + use<> {
        self.body.iter().filter_map(|node| match node {
            Node::Child(child) => Some(*child),
            Node::Text(_) | Node::Message(_) => None,
        })
    }

    /// Whether the element has a body that components can write into: not a void element.
    pub fn has_body(&self) -> bool {
        self.element
            .as_ref()
            .is_none_or(|element| element.kind != ElementKind::Void)
    }

    /// Whether the markup writes an element of its own: not the root of a template, nor a `<bails:container>`.
    pub fn has_tag(&self) -> bool {
        self.element
            .as_ref()
            .is_some_and(|element| element.kind != ElementKind::Container)
    }
}

impl fmt::Debug for Markup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Markup")
            .field("id", &self.id)
            .field("element", &self.element)
            .field("location", &self.location)
            .finish_non_exhaustive()
    }
}

impl Element {
    /// An element named `name` with its `attributes`.
    pub const fn new(name: &'static str, attributes: &'static [Attribute], kind: ElementKind) -> Self {
        Self { name, attributes, kind }
    }

    /// The element's name as the template wrote it: `span`, `bails:container`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The attributes as the template wrote them, `bails:id` included.
    pub fn attributes(&self) -> &'static [Attribute] {
        self.attributes
    }

    /// The value of the attribute `name`, compared without case; `Some("")` for an attribute without a value.
    pub fn attribute(&self, name: &str) -> Option<&'static str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
            .map(|a| a.value.unwrap_or(""))
    }

    /// What kind of element it is.
    pub fn kind(&self) -> ElementKind {
        self.kind
    }

    /// Whether the element is named `name`, compared without case.
    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

impl Message {
    /// The message of the text `key`, a Fluent message or one of its attributes (`email.placeholder`). `location` is
    /// where the element starts: `counter.html:3:5`.
    pub const fn new(key: &'static str, location: &'static str) -> Self {
        Self { key, location }
    }

    /// The key of the text.
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// Where the element starts in its template, `counter.html:3:5`.
    pub fn location(&self) -> &'static str {
        self.location
    }
}

impl Attribute {
    /// An attribute `name`, with its value as the template wrote it between the quotes: already escaped HTML. `None`
    /// for an attribute without a value, such as `disabled`.
    pub const fn new(name: &'static str, value: Option<&'static str>) -> Self {
        Self { name, value }
    }

    /// The name, as the template wrote it.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The value as the template wrote it, escaped HTML; `None` for an attribute without one.
    pub fn value(&self) -> Option<&'static str> {
        self.value
    }
}
