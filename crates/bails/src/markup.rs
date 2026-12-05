//! The markup of templates, as the `#[template]` macro reads it at compile time (#2).
//!
//! A template is split into static chunks of HTML and the elements that carry a `bails:id`. Each such element becomes a
//! [`Markup`]: the element as the template wrote it, and its body, which is again static chunks and nested
//! [`Markup`]s. All of it is `'static` data written by the macro; nothing is parsed at runtime.
//!
//! A `<bails:message key="…">` becomes a [`Message`] node: the text `key`, in the page's language, of the component
//! whose markup holds it (#11).
//!
//! A template that extends a layout with `<bails:extend layout="…">` is merged with its layouts at compile time (#36): its
//! markup is the layouts' with its own content where `<bails:child/>` was, and each [`Markup`] of it knows the
//! [`TemplateInfo`] of the template it belongs to: the template's file, its layouts' and what their `<bails:head>`s
//! add to the page's head ([`HeadPart`]).
//!
//! A `<bails:fragment name="…">` is markup of the template that is not rendered where it is written (#157): its body is
//! the root of a [`Markup`] of its own, with a [`TemplateInfo`] of its own, which the struct the macro writes for it
//! renders inside the element of the slot it is put in.

use std::fmt;

/// The part of a template that belongs to one `bails:id`: its element and its body. The root of a template, the whole
/// file, has no element and an empty id.
pub struct Markup {
    id: &'static str,
    element: Option<Element>,
    body: &'static [Node],
    location: &'static str,
    template: Option<&'static TemplateInfo>,
}

/// The template a [`Markup`] belongs to, as the `#[template]` macro read it (#36): its file, the layouts it extends,
/// and what the `<bails:head>`s of the layouts and of the template add to the page's `<head>`.
///
/// Each `<bails:fragment>` of a template has one of its own (#157), with the same file, layouts and head, so a
/// fragment's markup is told from the template's by the address of its `TemplateInfo`, which is a `static`.
#[derive(Debug)]
pub struct TemplateInfo {
    location: &'static str,
    layouts: &'static [&'static str],
    head: &'static [HeadPart],
}

/// A part of a template's `<bails:head>` (#36): what it adds to the page's `<head>` when the template renders.
///
/// A plain `<link rel="stylesheet" href="…">` and a plain `<script type="module" src="…"></script>` are a style sheet
/// and a module, asked for as components ask for theirs ([`Head`](crate::Head)): each URL once, and brought by an Ajax
/// answer too. The rest is markup, written into the page's `<head>` once however many times the template renders, and
/// left out of Ajax answers.
#[derive(Debug)]
#[non_exhaustive]
pub enum HeadPart {
    /// The style sheet at a URL.
    Style(&'static str),
    /// The ES module at a URL.
    Script(&'static str),
    /// Markup: static chunks of HTML and `<bails:message>`s, the texts of the template's component. `location` is where
    /// it starts in its template, `layout.html:4:1`, and its key: the page writes it once.
    Markup {
        /// The markup.
        body: &'static [Node],
        /// Where it starts in its template.
        location: &'static str,
    },
}

/// What the struct the `#[template]` macro writes for a layout implements, `FILE` being the key of the layout's file
/// (#36): a template that extends the layout holds, in its field `layout`, a value of that struct, the layout's own
/// components.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not the struct of the layout this template extends",
    label = "not the layout's struct",
    note = "a template that extends a layout with `<bails:extend layout=\"…\">` holds, in its field `layout`, the struct \
            that `#[template]` writes for the layout's file"
)]
pub trait LayoutOf<const FILE: u64> {}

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
    /// The answer's nonce, ` nonce="…"`, in the start tag of a plain `<script>` or `<style>` the template wrote, when
    /// the page renders under a Content Security Policy (#183); nothing otherwise.
    Nonce,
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
            template: None,
        }
    }

    /// The markup of the `bails:id` `id`. `location` is where the element starts: `counter.html:3:5`.
    pub const fn new(id: &'static str, element: Element, body: &'static [Node], location: &'static str) -> Self {
        Self {
            id,
            element: Some(element),
            body,
            location,
            template: None,
        }
    }

    /// The markup, belonging to `template` (#36).
    pub const fn of(self, template: &'static TemplateInfo) -> Self {
        Self {
            template: Some(template),
            ..self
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

    /// The template the markup belongs to, when the `#[template]` macro wrote it (#36).
    pub fn template(&self) -> Option<&'static TemplateInfo> {
        self.template
    }

    /// The file of the template the markup belongs to, `templates/home.html`: the one the template's struct names, for
    /// the markup of its layouts too (#36).
    pub fn template_file(&self) -> &'static str {
        match self.template {
            Some(template) => template.location,
            None => file_of(self.location),
        }
    }

    /// What the `<bails:head>`s of the template add to the page's `<head>`, from its outermost layout in (#36): for the
    /// root of a template.
    pub fn head(&self) -> &'static [HeadPart] {
        match self.template {
            Some(template) if self.element.is_none() => template.head,
            _ => &[],
        }
    }

    /// The markup of the nested `bails:id` `id`, among this markup's direct children.
    pub fn find(&self, id: &str) -> Option<&'static Markup> {
        self.children().find(|child| child.id == id)
    }

    /// The markup of the nested `bails:id`s, in the order of the template.
    pub fn children(&self) -> impl Iterator<Item = &'static Markup> + use<> {
        self.body.iter().filter_map(|node| match node {
            Node::Child(child) => Some(*child),
            Node::Text(_) | Node::Message(_) | Node::Nonce => None,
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

impl TemplateInfo {
    /// The template of the file at `location`, `templates/home.html`, which extends `layouts`, from the one it names
    /// out, and whose `<bails:head>`s and its layouts' add `head` to the page, from the outermost layout in.
    pub const fn new(location: &'static str, layouts: &'static [&'static str], head: &'static [HeadPart]) -> Self {
        Self {
            location,
            layouts,
            head,
        }
    }

    /// The template's file, `templates/home.html`.
    pub fn location(&self) -> &'static str {
        self.location
    }

    /// The files of the layouts the template extends: the one it names, then the one that one extends, and so on.
    pub fn layouts(&self) -> &'static [&'static str] {
        self.layouts
    }

    /// The template's file, then its layouts', in the order of [`layouts`](Self::layouts).
    pub fn files(&self) -> impl Iterator<Item = &'static str> + use<> {
        std::iter::once(self.location).chain(self.layouts.iter().copied())
    }

    /// What the `<bails:head>`s of the template and of its layouts add to the page's `<head>`, from the outermost
    /// layout in.
    pub fn head(&self) -> &'static [HeadPart] {
        self.head
    }
}

/// The file of a location: `templates/address.html` of `templates/address.html:3:5`.
pub(crate) fn file_of(location: &'static str) -> &'static str {
    let mut rest = location;
    for _ in 0..2 {
        match rest.rsplit_once(':') {
            Some((before, number)) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => {
                rest = before;
            }
            _ => return location,
        }
    }
    rest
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
