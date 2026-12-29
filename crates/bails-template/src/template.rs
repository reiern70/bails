//! Reads a template: static chunks of HTML, the elements with a `bails:id`, nested as in the file, the
//! `<bails:message>`s and `bails:message-…` attributes (#242), the layout it extends and where it holds `<bails:child/>`, its `<bails:head>`s (#36), its
//! `<bails:fragment>`s (#157) and its enclosures (#158).

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::html::{self, Attribute, Element, Error, Node, Syntax};

/// A template file, as read.
#[derive(Debug)]
pub struct Template {
    /// The body: the whole file, what its `<bails:panel>` holds, or what its `<bails:extend>` holds.
    pub root: Slot,
    /// The path of the layout its `<bails:extend>` names, next to the file, and the offset of the attribute.
    pub layout: Option<(String, usize)>,
    /// The offset of its `<bails:child/>`, where the content of the templates that extend it goes.
    pub child: Option<usize>,
    /// Whether it is a border (#943): what its `<bails:border>` holds, around its `<bails:body/>`.
    pub border: bool,
    /// What its `<bails:head>`s add to the page's head, in the order of the file.
    pub head: Vec<HeadPiece>,
    /// Its `<bails:fragment>`s, in the order of the file (#157).
    pub fragments: Vec<Fragment>,
}

/// A `<bails:fragment name="…">` (#157): markup of the template that is not rendered where it is written, but by a
/// component the code puts in a slot.
#[derive(Debug)]
pub struct Fragment {
    /// Its `name`, which names its struct.
    pub name: String,
    /// What it holds, as the root of a template: no element, and the line and column of the `<bails:fragment>`.
    pub root: Slot,
}

/// A part of a `<bails:head>`.
#[derive(Debug)]
pub enum HeadPiece {
    /// A plain `<link rel="stylesheet" href="…">`: the style sheet's URL.
    Style(String),
    /// A plain `<script type="module" src="…"></script>`: the module's URL.
    Script(String),
    /// A `<link rel="stylesheet" bails:href="…">` (#331): the style sheet's path within the application.
    StylePath(String),
    /// A `<script type="module" bails:src="…"></script>` (#331): the module's path within the application.
    ScriptPath(String),
    /// A `<link rel="stylesheet" bails:asset="…">` or a `<script type="module" bails:asset="…"></script>` (#255): the
    /// style sheet or module of a file next to the template, which the macro compiles into the binary as an asset.
    Asset {
        /// A style sheet or a module.
        kind: AssetKind,
        /// The file's path, relative to the folder of the template.
        path: String,
        /// The template's file, which the merge with the layouts sets: `None` as the template is read.
        template: Option<PathBuf>,
        /// The offset of the attribute, for the errors about the file.
        offset: usize,
    },
    /// The rest: static chunks and `<bails:message>`s, starting at `line` and `column` of the template `label`.
    Markup {
        /// The pieces.
        body: Vec<Piece>,
        /// The template it is in.
        label: Rc<str>,
        /// The line it starts at.
        line: usize,
        /// The column it starts at.
        column: usize,
    },
}

/// What a `bails:asset` of a `<bails:head>` asks for (#255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    /// A style sheet: `<link rel="stylesheet" bails:asset="…">`.
    Style,
    /// An ES module: `<script type="module" bails:asset="…"></script>`.
    Script,
}

/// The markup of one `bails:id`, or of the whole template (with an empty id and no element).
#[derive(Debug)]
pub struct Slot {
    /// The `bails:id`; empty for the root.
    pub id: String,
    /// The element that holds the `bails:id`; `None` for the root.
    pub element: Option<SlotElement>,
    /// What it holds.
    pub body: Vec<Piece>,
    /// Whether a `bails:for` names it (#316), so its element writes its id.
    pub labelled: bool,
    /// The template the slot is in, as errors and locations name it.
    pub label: Rc<str>,
    /// The line its element starts at.
    pub line: usize,
    /// The column its element starts at.
    pub column: usize,
}

/// A `<bails:enclosure child="…">`, or an element with `bails:enclosure="…"` (#158): markup around a component, which
/// renders only while the component is visible.
#[derive(Debug)]
pub struct Enclosure {
    /// The path of the component it shows with, from the level it is at: an id inside it, or a path through ids.
    pub child: Vec<String>,
    /// The element that holds `bails:enclosure`, which it writes; `None` for a `<bails:enclosure>`, which writes none.
    pub element: Option<SlotElement>,
    /// What it holds, whose ids belong to the level around it.
    pub body: Vec<Piece>,
    /// The template it is in.
    pub label: Rc<str>,
    /// The line it starts at.
    pub line: usize,
    /// The column it starts at.
    pub column: usize,
}

/// A piece of a body.
#[derive(Debug)]
pub enum Piece {
    /// HTML written as it is.
    Text(String),
    /// The markup of a `bails:id`.
    Slot(Slot),
    /// An enclosure (#158), whose ids belong to the level around it.
    Enclosure(Enclosure),
    /// A `<bails:message key="…">`: the text `key`, where the element starts.
    Message {
        /// The key of the text.
        key: String,
        /// The template it is in.
        label: Rc<str>,
        /// The line it starts at.
        line: usize,
        /// The column it starts at.
        column: usize,
        /// The children it holds (#263), each written where its text names it; empty for a text alone.
        parts: Vec<MessagePart>,
    },
    /// A `bails:message-…` attribute of a plain element (#242), in its start tag, after the attributes it writes as
    /// they are: the attribute, whose value is a text of the component whose markup holds the element.
    MessageAttribute(MessageAttribute),
    /// A `bails:href`, or another of [`PATH_ATTRIBUTES`], of a plain element (#331), in its start tag, after the
    /// attributes it writes as they are.
    PathAttribute(PathAttribute),
    /// A `bails:page` of a plain `<a>` (#159), in its start tag, after the attributes it writes as they are.
    PageAttribute(PageAttribute),
    /// A `bails:for` of a plain element (#316), in its start tag, after the attributes it writes as they are.
    LabelFor(LabelFor),
    /// The body of a plain element with a `bails:for` and nothing in it (#1382): what names the field.
    LabelText(LabelFor),
    /// A `<bails:label>` inside a plain element with a `bails:for` (#1583): the name of the field.
    LabelName(LabelName),
    /// The `<bails:child/>` of a layout, where the content of the template that extends it goes.
    Child,
    /// The answer's nonce, in the start tag of a plain `<script>` or `<style>` (#183).
    Nonce,
    /// The `<bails:body/>` of a border (#943), where the markup written inside the component's element goes.
    Body,
    /// A `<bails:head-items/>` (#1579): where the page writes its head items, or those of a named place.
    HeadItems(HeadPlace),
}

/// A `<bails:head-items/>` (#1579).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadPlace {
    /// The name of the place, its `place`; `None` for where all the items without a place go.
    pub name: Option<String>,
    /// The template it is in.
    pub label: Rc<str>,
    /// The line it starts at.
    pub line: usize,
    /// The column it starts at.
    pub column: usize,
}

impl HeadPlace {
    /// The element, as an error names it.
    pub fn shown(&self) -> String {
        match &self.name {
            Some(name) => format!("<bails:head-items place=\"{name}\"/>"),
            None => "<bails:head-items/>".to_owned(),
        }
    }
}

/// A child of a `<bails:message>` (#263): an element with a `bails:id`, or plain markup with an `id`, which the text
/// places where it writes `{ $name }`. Its ids belong to the level around the message.
#[derive(Debug)]
pub struct MessagePart {
    /// The name the text places it by: its `bails:id`, or its `id`.
    pub name: String,
    /// The child, as any markup at the message's level.
    pub body: Vec<Piece>,
}

/// The element of a slot, with its attributes ready to be written between double quotes.
#[derive(Debug)]
pub struct SlotElement {
    /// The name as written.
    pub name: String,
    /// The attributes, names and values, in the order written, without its `bails:message-…`s.
    pub attributes: Vec<(String, Option<String>)>,
    /// Its `bails:message-…` attributes (#242), in the order written: the attributes whose values are texts.
    pub messages: Vec<MessageAttribute>,
    /// Its `bails:href` and the others of [`PATH_ATTRIBUTES`] (#331), in the order written.
    pub paths: Vec<PathAttribute>,
    /// Its `bails:for` (#316), whose component is at the level of the element.
    pub label_for: Option<LabelFor>,
    /// What kind of element it is.
    pub kind: Kind,
}

/// A `bails:page="orders?tab=open"` of a plain `<a>` (#159): a link to the page mounted under the name `orders`, with
/// the parameters after the `?`, which marks itself while the page shown is that one.
#[derive(Debug)]
pub struct PageAttribute {
    /// The name the page is mounted under.
    pub page: String,
    /// The page's parameters, URL-encoded, as in a query; empty without any.
    pub query: String,
    /// The place within the page the link goes to, after the `#` (#1385), not encoded; empty without any.
    pub fragment: String,
    /// The value of the element's `class`, ready to be written between double quotes.
    pub class: Option<String>,
    /// The class the link to the page shown gets, ready to be written between double quotes.
    pub current_class: String,
    /// Whether the link to the page shown has no `href`.
    pub current_disabled: bool,
    /// The template it is in.
    pub label: Rc<str>,
    /// The line it starts at.
    pub line: usize,
    /// The column it starts at.
    pub column: usize,
}

/// A `bails:href="/favicon.svg"` (#331), or another of [`PATH_ATTRIBUTES`]: the attribute `href`, whose value is a path
/// within the application, which the page writes with its base path in front; or a `bails:asset="logo.png"` (#1814): the
/// attribute `src`, whose value is the URL of the file next to the template.
#[derive(Debug, Clone)]
pub struct PathAttribute {
    /// The attribute the path goes into, in lowercase.
    pub name: &'static str,
    /// The path, its character references replaced; for one of [`PATH_LIST_ATTRIBUTES`], the paths, each with a space and
    /// its descriptor after it if it has one, and `, ` between them.
    pub path: String,
    /// The file of a `bails:asset`, whose path is from the template's folder (#1814); [`layouts::Read`] finds it.
    ///
    /// [`layouts::Read`]: crate::layouts::Read
    pub asset: Option<AssetFile>,
}

/// The file of a `bails:asset` in the markup (#1814).
#[derive(Debug, Clone)]
pub struct AssetFile {
    /// The file, once it is found.
    pub file: PathBuf,
    /// The content type of its extension.
    pub content_type: &'static str,
    /// Where the attribute is in the template.
    pub offset: usize,
}

impl Template {
    /// Calls `visit` with each `bails:href` and its like, and each `bails:asset` of the markup, in the template's body, its
    /// fragments and its heads, until one fails.
    ///
    /// # Errors
    ///
    /// The first of `visit`.
    pub fn visit_paths<E>(&mut self, visit: &mut impl FnMut(&mut PathAttribute) -> Result<(), E>) -> Result<(), E> {
        visit_paths(&mut self.root.body, visit)?;
        for fragment in &mut self.fragments {
            visit_paths(&mut fragment.root.body, visit)?;
        }
        for piece in &mut self.head {
            if let HeadPiece::Markup { body, .. } = piece {
                visit_paths(body, visit)?;
            }
        }
        Ok(())
    }
}

fn visit_paths<E>(body: &mut [Piece], visit: &mut impl FnMut(&mut PathAttribute) -> Result<(), E>) -> Result<(), E> {
    for piece in body {
        let (element, body) = match piece {
            Piece::PathAttribute(attribute) => {
                visit(attribute)?;
                continue;
            }
            Piece::Slot(slot) => (slot.element.as_mut(), &mut slot.body),
            Piece::Enclosure(enclosure) => (enclosure.element.as_mut(), &mut enclosure.body),
            Piece::Message { parts, .. } => {
                for part in parts {
                    visit_paths(&mut part.body, visit)?;
                }
                continue;
            }
            Piece::LabelName(name) => (None, &mut name.body),
            Piece::Text(_)
            | Piece::MessageAttribute(_)
            | Piece::PageAttribute(_)
            | Piece::LabelFor(_)
            | Piece::LabelText(_)
            | Piece::Child
            | Piece::Nonce
            | Piece::Body
            | Piece::HeadItems(_) => continue,
        };
        for attribute in element.into_iter().flat_map(|element| &mut element.paths) {
            visit(attribute)?;
        }
        visit_paths(body, visit)?;
    }
    Ok(())
}

/// A `bails:message-…` attribute (#242), `bails:message-placeholder="search-hint"`: the attribute `placeholder`,
/// whose value is the text `search-hint`, in the page's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageAttribute {
    /// The attribute the text goes into, one of [`TEXT_ATTRIBUTES`], in lowercase.
    pub name: String,
    /// The key of the text.
    pub key: String,
    /// The template it is in.
    pub label: Rc<str>,
    /// The line of the `bails:message-…` attribute.
    pub line: usize,
    /// Its column.
    pub column: usize,
}

/// A `bails:for` (#316), `bails:for="guest"`: the attribute `for`, whose value is the id of a component's control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelFor {
    /// The path of the component, from the level the element is at.
    pub target: Vec<String>,
    /// The `class` of its plain element, ready to be written between double quotes, which is written with the state of
    /// the component's control (#1158).
    pub class: Option<String>,
    /// The template it is in.
    pub label: Rc<str>,
    /// The line of the attribute.
    pub line: usize,
    /// Its column.
    pub column: usize,
    /// Its offset in the template.
    offset: usize,
}

/// A `<bails:label>` (#1583): the text of a label that names the field its `bails:for` points at.
#[derive(Debug)]
pub struct LabelName {
    /// The `bails:for` around it.
    pub field: LabelFor,
    /// What it holds: text and `<bails:message>`s without children.
    pub body: Vec<Piece>,
}

/// What kind of element a slot's is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An element with a body and an end tag.
    Normal,
    /// A void element, with no body and no end tag.
    Void,
    /// An element written without a body, `<span bails:id="x"/>`.
    SelfClosing,
    /// `<bails:container>`, whose body renders without an element.
    Container,
}

impl Slot {
    /// The nested slots, in order, those inside its enclosures too (#158).
    pub fn children(&self) -> std::vec::IntoIter<&Slot> {
        slots(&self.body).into_iter()
    }

    /// Whether this slot, or one nested in it, holds a `<bails:message>` or a `bails:message-…` attribute (#242), its
    /// own element's too.
    pub fn has_messages(&self) -> bool {
        self.element
            .as_ref()
            .is_some_and(|element| !element.messages.is_empty())
            || has_messages(&self.body)
    }

    /// Whether this slot holds nested slots.
    pub fn has_children(&self) -> bool {
        self.children().next().is_some()
    }
}

/// Whether `body`, or a slot nested in it, holds a `<bails:message>` or a `bails:message-…` attribute (#242).
pub fn has_messages(body: &[Piece]) -> bool {
    body.iter().any(|piece| match piece {
        Piece::Message { .. } | Piece::MessageAttribute(_) => true,
        Piece::Slot(slot) => slot.has_messages(),
        Piece::LabelName(name) => has_messages(&name.body),
        Piece::Enclosure(enclosure) => {
            enclosure
                .element
                .as_ref()
                .is_some_and(|element| !element.messages.is_empty())
                || has_messages(&enclosure.body)
        }
        Piece::Text(_)
        | Piece::PathAttribute(_)
        | Piece::PageAttribute(_)
        | Piece::LabelFor(_)
        | Piece::LabelText(_)
        | Piece::Child
        | Piece::Nonce
        | Piece::Body
        | Piece::HeadItems(_) => false,
    })
}

/// Whether a `bails:for` in `body`, or in a slot nested in it, names a slot (#316).
pub fn has_labels(body: &[Piece]) -> bool {
    slots(body)
        .into_iter()
        .any(|slot| slot.labelled || has_labels(&slot.body))
}

/// The slots of `body`, in order, those inside its enclosures too: the ids at one level (#158).
pub fn slots(body: &[Piece]) -> Vec<&Slot> {
    let mut found = Vec::new();
    add_slots(body, &mut found);
    found
}

fn add_slots<'p>(body: &'p [Piece], found: &mut Vec<&'p Slot>) {
    for piece in body {
        match piece {
            Piece::Slot(slot) => found.push(slot),
            Piece::Enclosure(enclosure) => add_slots(&enclosure.body, found),
            Piece::Message { parts, .. } => {
                for part in parts {
                    add_slots(&part.body, found);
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

/// The `<bails:head-items/>`s of `body`, in order, those inside its slots and enclosures too (#1579).
pub fn head_places(body: &[Piece]) -> Vec<&HeadPlace> {
    let mut found = Vec::new();
    add_head_places(body, &mut found);
    found
}

fn add_head_places<'p>(body: &'p [Piece], found: &mut Vec<&'p HeadPlace>) {
    for piece in body {
        match piece {
            Piece::HeadItems(place) => found.push(place),
            Piece::Slot(slot) => add_head_places(&slot.body, found),
            Piece::Enclosure(enclosure) => add_head_places(&enclosure.body, found),
            Piece::Message { parts, .. } => {
                for part in parts {
                    add_head_places(&part.body, found);
                }
            }
            _ => {}
        }
    }
}

/// The slot `id` at the level of `body`, as [`slots`] lists them.
fn slot_mut<'a>(body: &'a mut [Piece], id: &str) -> Option<&'a mut Slot> {
    body.iter_mut().find_map(|piece| match piece {
        Piece::Slot(slot) if slot.id == id => Some(slot),
        Piece::Enclosure(enclosure) => slot_mut(&mut enclosure.body, id),
        Piece::Message { parts, .. } => parts.iter_mut().find_map(|part| slot_mut(&mut part.body, id)),
        _ => None,
    })
}

/// Adds the `bails:for`s at the level of `body` to `found` (#316).
fn add_labels(body: &[Piece], found: &mut Vec<LabelFor>) {
    for piece in body {
        match piece {
            Piece::LabelFor(label) => found.push(label.clone()),
            Piece::Slot(slot) => found.extend(slot.element.as_ref().and_then(|element| element.label_for.clone())),
            Piece::Enclosure(enclosure) => {
                found.extend(enclosure.element.as_ref().and_then(|element| element.label_for.clone()));
                add_labels(&enclosure.body, found);
            }
            Piece::Message { parts, .. } => {
                for part in parts {
                    add_labels(&part.body, found);
                }
            }
            Piece::Text(_)
            | Piece::PathAttribute(_)
            | Piece::PageAttribute(_)
            | Piece::MessageAttribute(_)
            | Piece::LabelText(_)
            | Piece::LabelName(_)
            | Piece::Child
            | Piece::Nonce
            | Piece::Body
            | Piece::HeadItems(_) => {}
        }
    }
}

/// Marks the slots the `bails:for`s at the level of `body` name (#316); an error when one names none, or one whose
/// element is not written.
fn link_labels(body: &mut [Piece]) -> Result<(), Error> {
    let mut labels = Vec::new();
    add_labels(body, &mut labels);
    for label in labels {
        let refuse = |message: String| Error {
            offset: label.offset,
            message,
        };
        let path = label.target.join(":");
        let mut level = &mut *body;
        for (depth, id) in label.target.iter().enumerate() {
            let ids: Vec<String> = slots(level).iter().map(|slot| format!("`{}`", slot.id)).collect();
            let Some(slot) = slot_mut(level, id) else {
                let place = match depth {
                    0 => "at its level, which".to_owned(),
                    _ => format!("in `{}`, which", label.target[..depth].join(":")),
                };
                let holds = if ids.is_empty() {
                    "none".to_owned()
                } else {
                    ids.join(", ")
                };
                return Err(refuse(format!(
                    "bails:for names `{path}`, but there is no bails:id `{id}` {place} holds {holds}"
                )));
            };
            if depth + 1 < label.target.len() {
                level = &mut slot.body;
                continue;
            }
            if slot
                .element
                .as_ref()
                .is_some_and(|element| element.kind == Kind::Container)
            {
                return Err(refuse(format!(
                    "bails:for names `{path}`, a <bails:container>, which writes no element to point at"
                )));
            }
            slot.labelled = true;
            break;
        }
    }
    Ok(())
}

const ID: &str = "bails:id";
const FOR: &str = "bails:for";
const CONTAINER: &str = "bails:container";
const PANEL: &str = "bails:panel";
const MESSAGE: &str = "bails:message";
const EXTEND: &str = "bails:extend";
const CHILD: &str = "bails:child";
const BORDER: &str = "bails:border";
const BODY: &str = "bails:body";
const HEAD: &str = "bails:head";
const LABEL: &str = "bails:label";
const HEAD_ITEMS: &str = "bails:head-items";
const FRAGMENT: &str = "bails:fragment";
const ENCLOSURE: &str = "bails:enclosure";
const REMOVE: &str = "bails:remove";
const ASSET: &str = "bails:asset";
/// The file of a `<video>`'s `poster` (#1814).
const ASSET_POSTER: &str = "bails:asset-poster";
/// The name of the page a plain `<a>` links to (#159).
const PAGE: &str = "bails:page";
/// The class a `bails:page` link gets while it links to the page shown (#159).
const CURRENT_CLASS: &str = "bails:current-class";
/// Leaves the `href` out of a `bails:page` link while it links to the page shown (#159).
const CURRENT_DISABLED: &str = "bails:current-disabled";
/// The class of the link to the page shown without a `bails:current-class` (#159).
pub const DEFAULT_CURRENT_CLASS: &str = "current";
/// The attribute of an element whose text keeps its white space as written (#184).
pub const KEEP_WHITESPACE: &str = "bails:keep-whitespace";
/// The attribute of an element whose comments are written when the template strips its own (#322).
pub const KEEP_COMMENTS: &str = "bails:keep-comments";
/// What an attribute whose value is a text starts with (#242): `bails:message-placeholder="search-hint"`.
pub const MESSAGE_ATTRIBUTE: &str = "bails:message-";

/// The attributes that take a text with `bails:message-…` (#242): those whose value a person reads or hears, and a
/// browser never runs as code nor follows as a URL. `value` takes one only on an `<input>` whose `type` is one of
/// [`CAPTION_TYPES`]: its caption. The list grows one name at a time, each argued in the issue that adds it.
pub const TEXT_ATTRIBUTES: &[&str] = &[
    "title",
    "alt",
    "placeholder",
    "label",
    "abbr",
    "aria-label",
    "aria-description",
    "aria-roledescription",
    "aria-placeholder",
    "aria-valuetext",
    "aria-braillelabel",
    "aria-brailleroledescription",
    "value",
];

/// The `type`s of an `<input>` whose `value` is its caption, the button's word, which `bails:message-value` may give
/// a text (#242).
pub const CAPTION_TYPES: &[&str] = &["submit", "button", "reset"];

/// The attributes that take a path within the application after `bails:` (#331): `bails:href="/favicon.svg"`.
pub const PATH_ATTRIBUTES: &[&str] = &["href", "src", "action", "formaction", "poster", "srcset", "imagesrcset"];

/// Those of [`PATH_ATTRIBUTES`] that take a list of paths, `/a.png 1x, /a2.png 2x` (#1815).
pub const PATH_LIST_ATTRIBUTES: &[&str] = &["srcset", "imagesrcset"];

/// The attributes whose value is a URL, which a text never is (#242): what the refusal of one says.
const URL_ATTRIBUTES: &[&str] = &[
    "href",
    "src",
    "srcset",
    "imagesrcset",
    "action",
    "formaction",
    "poster",
    "data",
    "cite",
    "ping",
    "background",
    "codebase",
    "archive",
    "manifest",
    "longdesc",
    "usemap",
    "profile",
    "classid",
    "icon",
    "itemid",
    "itemtype",
    "xlink:href",
    "xmlns",
];

/// The elements whose text keeps its white space whatever the template says (#184): where it shows as written, or is
/// code.
const KEEPS_WHITESPACE: &[&str] = &["pre", "textarea", "script", "style", "listing", "xmp"];

/// The elements whose comments stay when the template strips its own (#322): those whose text a browser reads as text,
/// not markup, where a comment is no comment, as `<script>`, `<textarea>` and `<xmp>`, and those whose text shows as
/// written.
const KEEPS_COMMENTS: &[&str] = &[
    "script",
    "style",
    "textarea",
    "title",
    "pre",
    "listing",
    "xmp",
    "plaintext",
    "iframe",
    "noembed",
    "noframes",
    "noscript",
];

/// How a template is read (#184, #322): what it does with its white space and with its comments. The settings of a
/// template are those of the layouts it extends, as read for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Settings {
    /// What it does with the white space of its text.
    pub whitespace: Whitespace,
    /// What it does with its comments.
    pub comments: Comments,
}

/// What a template does with its comments (#322): `#[template("page.html", comments = "strip")]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Comments {
    /// They are written as the template has them. The default.
    #[default]
    Keep,
    /// They are left out of the page, as [`strip_comments`] does, but inside `<script>`, `<style>`, `<textarea>`,
    /// `<title>`, `<pre>`, `<listing>`, `<xmp>`, `<plaintext>`, `<iframe>`, `<noembed>`, `<noframes>`, `<noscript>` and
    /// an element with `bails:keep-comments`.
    Strip,
}

impl Comments {
    /// The setting named `name`: `keep` or `strip`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "keep" => Some(Self::Keep),
            "strip" => Some(Self::Strip),
            _ => None,
        }
    }
}

/// `text`, the text of a template between its tags, without its comments (#322). The text on both sides of one keeps
/// its white space, so no words run together. A comment stays when it is a conditional one, `<!--[if IE]>…<![endif]-->`
/// or `<!--<![endif]-->`, or when leaving it out would join what comes before it to what follows: after a `<`, or after
/// a character reference not yet ended, as `&am<!-- -->p;`, which would become `&amp;`. A comment a browser ends
/// elsewhere than at its `-->` stays, with all that follows it (the reader of templates refuses them). The CDATA
/// sections, the doctype and the other declarations stay as they are.
pub fn strip_comments(text: &str) -> Cow<'_, str> {
    let mut out = String::new();
    // Where the text not yet added to `out` starts: after the last comment left out.
    let mut kept = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find('<').map(|found| at + found) {
        let rest = &text[found..];
        at = if rest.starts_with("<!--") {
            match html::comment_end(text, found) {
                Ok(end) => {
                    let data = &text[found + "<!--".len()..end - "-->".len()];
                    if !is_conditional(data) && !joins(&text[kept..found]) {
                        out.push_str(&text[kept..found]);
                        kept = end;
                    }
                    end
                }
                Err(_) => text.len(),
            }
        } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
            let from = found + "<![CDATA[".len();
            after.find("]]>").map_or(text.len(), |end| from + end + "]]>".len())
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest[2..].find('>').map_or(text.len(), |end| found + 2 + end + 1)
        } else {
            found + 1
        };
    }
    if kept == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[kept..]);
    Cow::Owned(out)
}

/// Whether a comment holding `data` is a conditional one (#322), which old browsers read: `[if IE]>…<![endif]`, or
/// `<![endif]`, the end of one whose content other browsers show.
fn is_conditional(data: &str) -> bool {
    let starts = |prefix: &str| {
        data.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    };
    (starts("[if") && data.as_bytes().get(3).is_some_and(|b| b.is_ascii_whitespace())) || starts("<![endif]")
}

/// Whether `before`, the text before a comment, would join what follows the comment were it left out (#322): it ends
/// with a `<`, which could start a tag, or with a character reference not yet ended, which could go on.
fn joins(before: &str) -> bool {
    before.ends_with('<')
        || before.rfind('&').is_some_and(|amp| {
            before[amp + 1..]
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'#')
        })
}

/// What a template does with the white space of its text (#184): `#[template("page.html", whitespace = "keep")]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Whitespace {
    /// Each run of white space in the text becomes one newline, when it holds one, or one space: what a browser shows
    /// is the same, in fewer bytes. Never inside `<pre>`, `<textarea>`, `<script>`, `<style>`, `<listing>`, `<xmp>`, an
    /// element with `bails:keep-whitespace`, or a comment; nor in attributes. A run is never removed. The default.
    #[default]
    Compress,
    /// The text is written as the template has it.
    Keep,
}

impl Whitespace {
    /// The setting named `name`: `compress` or `keep`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "compress" => Some(Self::Compress),
            "keep" => Some(Self::Keep),
            _ => None,
        }
    }
}

/// `text`, the text of a template between its tags, with each run of white space made one newline, when it holds one,
/// or one space; its comments and CDATA sections as they are (#184). White space is that of HTML: spaces, tabs, line
/// feeds, form feeds and carriage returns, never a no-break space.
pub fn compress(text: &str) -> Cow<'_, str> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<!") {
        let close = if rest[at..].starts_with("<!--") {
            Some(("<!--", "-->"))
        } else if rest[at..].starts_with("<![CDATA[") {
            Some(("<![CDATA[", "]]>"))
        } else {
            None
        };
        let Some((open, close)) = close else {
            collapse(&rest[..at + 2], &mut out);
            rest = &rest[at + 2..];
            continue;
        };
        collapse(&rest[..at], &mut out);
        let from = at + open.len();
        let end = rest[from..]
            .find(close)
            .map_or(rest.len(), |found| from + found + close.len());
        out.push_str(&rest[at..end]);
        rest = &rest[end..];
    }
    collapse(rest, &mut out);
    if out == text {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(out)
    }
}

/// Adds `text` to `out`, each run of white space made one newline, when it holds one, or one space.
fn collapse(text: &str, out: &mut String) {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        if is_space(bytes[at]) {
            let mut newline = false;
            while at < bytes.len() && is_space(bytes[at]) {
                newline |= matches!(bytes[at], b'\n' | b'\r');
                at += 1;
            }
            out.push(if newline { '\n' } else { ' ' });
        } else {
            while at < bytes.len() && !is_space(bytes[at]) {
                at += 1;
            }
            // A run of white space is ASCII, so the text between two runs is whole characters.
            out.push_str(&text[start..at]);
        }
    }
}

/// Whether `byte` is white space, as HTML has it.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')
}

/// Whether the text inside `element` keeps its white space: an element where it shows as written or is code, or one
/// with `bails:keep-whitespace`.
fn keeps_whitespace(element: &Element) -> bool {
    KEEPS_WHITESPACE.iter().any(|name| element.is(name)) || has_attribute(element, KEEP_WHITESPACE)
}

/// Whether the comments inside `element` stay when the template strips its own (#322): an element whose text is no
/// markup or shows as written, or one with `bails:keep-comments`.
fn keeps_comments(element: &Element) -> bool {
    KEEPS_COMMENTS.iter().any(|name| element.is(name)) || has_attribute(element, KEEP_COMMENTS)
}

fn has_attribute(element: &Element, name: &str) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case(name))
}

/// Whether the attribute `name` only says how the template reads its element, `bails:keep-whitespace` (#184) or
/// `bails:keep-comments` (#322), and is never written.
fn reads_element(name: &str) -> bool {
    name.eq_ignore_ascii_case(KEEP_WHITESPACE) || name.eq_ignore_ascii_case(KEEP_COMMENTS)
}

/// The elements of a file that say what its template is.
#[derive(Default)]
struct Found<'n> {
    panels: Vec<&'n Element>,
    extends: Vec<&'n Element>,
    borders: Vec<&'n Element>,
    heads: Vec<&'n Element>,
    fragments: Vec<&'n Element>,
}

/// Reads a template, its white space compressed and its comments kept; `label` names it in locations, and one that ends
/// in `.xml` or `.svg` is read by the rules of XML (#1591). When it holds a
/// `<bails:panel>` or a `<bails:extend>`, only what is inside it counts: the rest lets the file be previewed in a
/// browser. Its `<bails:head>`s count wherever they are.
pub fn read(source: &str, label: &str) -> Result<Template, Error> {
    read_with(source, label, Settings::default())
}

/// Reads a template as [`read`] does, with its white space and its comments as `settings` say (#184, #322).
pub fn read_with(source: &str, label: &str, settings: Settings) -> Result<Template, Error> {
    let xml = Syntax::of(label) == Syntax::Xml;
    let mut nodes = if xml {
        html::parse_xml(source)?
    } else {
        html::parse(source)?
    };
    drop_removed(&mut nodes, source)?;
    if xml {
        refuse_html_only(&nodes)?;
    }
    let mut found = Found::default();
    find(&nodes, None, &mut found)?;
    for (elements, name) in [
        (&found.panels, PANEL),
        (&found.extends, EXTEND),
        (&found.borders, BORDER),
    ] {
        if let [_, second, ..] = elements.as_slice() {
            return Err(Error {
                offset: second.start,
                message: format!("a template holds at most one <{name}>"),
            });
        }
    }
    if let Some(border) = found.borders.first()
        && let Some(other) = found.panels.first().or(found.extends.first())
    {
        return Err(Error {
            offset: border.start.max(other.start),
            message: format!(
                "a template holds a <bails:border> or a <{}>, not both: what either holds is the template",
                other.name
            ),
        });
    }
    let border = found.borders.first().copied();
    if let Some(attribute) = border.and_then(|border| border.attributes.first()) {
        return Err(Error {
            offset: attribute.offset,
            message: "<bails:border> takes no attributes".into(),
        });
    }
    let (body_nodes, layout) = match (found.panels.first(), found.extends.first()) {
        (None, None) => (
            border.map_or(nodes.as_slice(), |border| border.children.as_slice()),
            None,
        ),
        (Some(panel), Some(extend)) => {
            return Err(Error {
                offset: panel.start.max(extend.start),
                message: "a template holds a <bails:panel> or a <bails:extend>, not both: what either holds is the \
                          template"
                    .into(),
            });
        }
        (Some(panel), None) => {
            if let Some(attribute) = panel.attributes.first() {
                return Err(Error {
                    offset: attribute.offset,
                    message: "<bails:panel> takes no attributes".into(),
                });
            }
            (panel.children.as_slice(), None)
        }
        (None, Some(extend)) => (extend.children.as_slice(), Some(layout_of(extend)?)),
    };
    let label: Rc<str> = label.into();
    let mut reader = Reader {
        source,
        label: label.clone(),
        depth: 0,
        child: None,
        in_border: border.is_some(),
        in_panel: !found.panels.is_empty(),
        in_head: 0,
        components: 0,
        head_places: Vec::new(),
        body: None,
        in_fragment: false,
        enclosures: 0,
        settings,
        kept: 0,
        comments_kept: 0,
        labelling: None,
    };
    let mut body = Vec::new();
    reader.pieces(body_nodes, &mut body, &mut Vec::new())?;
    if let Some(border) = border
        && reader.body.is_none()
    {
        return Err(Error {
            offset: border.start,
            message: "<bails:border> holds no <bails:body/>, where the markup written inside the component's element \
                      goes"
                .into(),
        });
    }
    link_labels(&mut body)?;
    let mut head = Vec::new();
    for element in found.heads {
        reader.head(element, &mut head)?;
    }
    let mut fragments: Vec<Fragment> = Vec::new();
    for element in found.fragments {
        let fragment = reader.fragment(element)?;
        if let Some(first) = fragments.iter().find(|first| first.name == fragment.name) {
            return Err(Error {
                offset: element.start,
                message: format!(
                    "two <bails:fragment>s are named `{}`; the first is at line {}, column {}",
                    fragment.name, first.root.line, first.root.column
                ),
            });
        }
        fragments.push(fragment);
    }
    Ok(Template {
        root: Slot {
            id: String::new(),
            element: None,
            body,
            labelled: false,
            label,
            line: 1,
            column: 1,
        },
        layout,
        child: reader.child,
        border: border.is_some(),
        head,
        fragments,
    })
}

/// Refuses, among the `nodes` of a template of XML (#1591), the markup that only a page of HTML has a place for.
fn refuse_html_only(nodes: &[Node]) -> Result<(), Error> {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        let local = element.name.rsplit(':').next().unwrap_or_default();
        if element.is(HEAD) || element.is(HEAD_ITEMS) || local.eq_ignore_ascii_case("script") {
            return Err(Error {
                offset: element.start,
                message: format!(
                    "a template of XML has no <{}>: it is no page, and runs no script",
                    element.name
                ),
            });
        }
        if let Some(attribute) = element
            .attributes
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(FOR) || is_page_attribute(&a.name))
        {
            return Err(Error {
                offset: attribute.offset,
                message: format!(
                    "a template of XML has no {}, which writes attributes of HTML",
                    attribute.name
                ),
            });
        }
        refuse_html_only(&element.children)?;
    }
    Ok(())
}

/// Drops the `<bails:remove>`s of `nodes` with all they hold (#944): markup that only previews the template.
fn drop_removed(nodes: &mut Vec<Node>, source: &str) -> Result<(), Error> {
    for node in nodes.iter_mut() {
        let Node::Element(element) = node else {
            continue;
        };
        if element.is(REMOVE) {
            if let Some(attribute) = element.attributes.first() {
                return Err(Error {
                    offset: attribute.offset,
                    message: "<bails:remove> takes no attributes".into(),
                });
            }
            refuse_nested_remove(element, element.start, source)?;
            continue;
        }
        if element.is("title") || element.is("textarea") {
            for child in &element.children {
                if let Node::Text { start, end } = child
                    && let Some(at) = source[*start..*end].to_ascii_lowercase().find("<bails:remove")
                {
                    return Err(Error {
                        offset: start + at,
                        message: format!(
                            "<bails:remove> cannot be inside a <{}>, whose content is text: put it around the element",
                            element.name
                        ),
                    });
                }
            }
        }
        drop_removed(&mut element.children, source)?;
    }
    nodes.retain(|node| !matches!(node, Node::Element(element) if element.is(REMOVE)));
    Ok(())
}

/// Refuses a `<bails:remove>` among what `element` holds, inside the one that starts at `outer` (#944).
fn refuse_nested_remove(element: &Element, outer: usize, source: &str) -> Result<(), Error> {
    for child in &element.children {
        let Node::Element(child) = child else {
            continue;
        };
        if child.is(REMOVE) {
            let (line, column) = html::line_column(source, outer);
            return Err(Error {
                offset: child.start,
                message: format!(
                    "<bails:remove> cannot be inside another <bails:remove>; the outer one is at line {line}, column \
                     {column}"
                ),
            });
        }
        refuse_nested_remove(child, outer, source)?;
    }
    Ok(())
}

/// Finds the `<bails:panel>`s, `<bails:extend>`s, `<bails:head>`s and `<bails:fragment>`s among `nodes`. `inside` says
/// what the nodes are in that a `<bails:head>` and a `<bails:fragment>` cannot be.
fn find<'n>(nodes: &'n [Node], inside: Option<&'static str>, found: &mut Found<'n>) -> Result<(), Error> {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if element.is(HEAD) {
            if let Some(inside) = inside {
                return Err(Error {
                    offset: element.start,
                    message: format!(
                        "a <bails:head> cannot be inside {inside}: it adds to the page's head for the whole template"
                    ),
                });
            }
            // What it holds is read with it.
            found.heads.push(element);
            continue;
        }
        let in_fragment = inside == Some(IN_FRAGMENT);
        if element.is(FRAGMENT) {
            if let Some(inside) = inside {
                return Err(Error {
                    offset: element.start,
                    message: format!(
                        "a <bails:fragment> cannot be inside {inside}: it is markup of the whole template, which a \
                         component renders in the slot the code puts it in"
                    ),
                });
            }
            found.fragments.push(element);
        } else if element.is(PANEL) || element.is(EXTEND) || element.is(BORDER) {
            if in_fragment {
                return Err(Error {
                    offset: element.start,
                    message: format!("<{}> cannot be inside a <bails:fragment>", element.name),
                });
            }
            if element.is(PANEL) {
                found.panels.push(element);
            } else if element.is(BORDER) {
                found.borders.push(element);
            } else {
                found.extends.push(element);
            }
        }
        let inside = if element.is(FRAGMENT) {
            Some(IN_FRAGMENT)
        } else if in_fragment {
            inside
        } else if element.is(MESSAGE) {
            Some("a <bails:message>")
        } else if element.attributes.iter().any(|a| a.name.eq_ignore_ascii_case(ID)) {
            Some("an element with a bails:id")
        } else if element.is(ENCLOSURE)
            || element
                .attributes
                .iter()
                .any(|a| a.name.eq_ignore_ascii_case(ENCLOSURE))
        {
            Some("an enclosure")
        } else {
            inside
        };
        find(&element.children, inside, found)?;
    }
    Ok(())
}

/// What [`find`] says the nodes inside a `<bails:fragment>` are in.
const IN_FRAGMENT: &str = "a <bails:fragment>";

/// The layout a `<bails:extend>` names, with the offset of its attribute.
fn layout_of(extend: &Element) -> Result<(String, usize), Error> {
    let mut layout = None;
    for attribute in &extend.attributes {
        if !attribute.name.eq_ignore_ascii_case("layout") {
            return Err(Error {
                offset: attribute.offset,
                message: format!("<bails:extend> takes only `layout`, not `{}`", attribute.name),
            });
        }
        layout = Some((attribute.value.clone().unwrap_or_default(), attribute.offset));
    }
    match layout {
        Some((path, offset)) if !path.is_empty() => Ok((path, offset)),
        _ => Err(Error {
            offset: extend.start,
            message: "<bails:extend> needs the `layout` it extends: the path of the layout's file, next to this one"
                .into(),
        }),
    }
}

struct Reader<'s> {
    source: &'s str,
    label: Rc<str>,
    /// How many elements with a `bails:id` are around the nodes being read.
    depth: usize,
    /// Where the `<bails:child/>` is, once read.
    child: Option<usize>,
    /// Whether the template is a border (#943).
    in_border: bool,
    /// Whether the template is what a `<bails:panel>` holds.
    in_panel: bool,
    /// How many `<head>`s are around the nodes being read (#1579).
    in_head: usize,
    /// How many elements with a `bails:id` are around the nodes being read, but `<html>`, `<head>` and `<body>`.
    components: usize,
    /// The names of the `<bails:head-items/>`s read so far, with their offsets (#1579).
    head_places: Vec<(Option<String>, usize)>,
    /// Where the `<bails:body/>` is, once read.
    body: Option<usize>,
    /// Whether the nodes being read are inside a `<bails:fragment>` (#157).
    in_fragment: bool,
    /// How many enclosures are around the nodes being read (#158).
    enclosures: usize,
    /// What the template does with the white space of its text and with its comments (#184, #322).
    settings: Settings,
    /// How many elements around the nodes being read keep the white space of their text (#184).
    kept: usize,
    /// How many elements around the nodes being read keep their comments (#322).
    comments_kept: usize,
    /// The `bails:for` of the plain element around the nodes being read, at their level (#1583).
    labelling: Option<LabelFor>,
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
                Node::Text { start, end } => self.text(*start, *end, out),
                Node::Element(element) => {
                    let read = self.around(element, |reader| reader.element(element, out, siblings));
                    read?;
                }
            }
        }
        Ok(())
    }

    /// Runs `read` on the nodes of `element`, counted among the elements around them that keep their white space or
    /// their comments (#184, #322), are a `<head>`, or are a component's (#1579).
    fn around<T>(&mut self, element: &Element, read: impl FnOnce(&mut Self) -> T) -> T {
        let (whitespace, comments) = (keeps_whitespace(element), keeps_comments(element));
        self.kept += usize::from(whitespace);
        self.comments_kept += usize::from(comments);
        let head = element.is("head");
        let component = !head
            && !element.is("html")
            && !element.is("body")
            && element.attributes.iter().any(|a| a.name.eq_ignore_ascii_case(ID));
        self.in_head += usize::from(head);
        self.components += usize::from(component);
        let read = read(self);
        self.in_head -= usize::from(head);
        self.components -= usize::from(component);
        self.kept -= usize::from(whitespace);
        self.comments_kept -= usize::from(comments);
        read
    }

    /// Adds the text of the template from `start` to `end` to `out`, as [`Self::written`].
    fn text(&self, start: usize, end: usize, out: &mut Vec<Piece>) {
        push_text(out, &self.written(&self.source[start..end]));
    }

    /// `text`, a text of the template, as the page gets it: without its comments when the template strips them and no
    /// element around it keeps them (#322), then with its white space compressed unless the template or an element
    /// around it keeps it (#184). The comments go first, so the white space on both sides of one is compressed as one
    /// run.
    fn written<'t>(&self, text: &'t str) -> Cow<'t, str> {
        let text = if self.settings.comments == Comments::Strip && self.comments_kept == 0 {
            strip_comments(text)
        } else {
            Cow::Borrowed(text)
        };
        if self.settings.whitespace == Whitespace::Keep || self.kept > 0 {
            return text;
        }
        match text {
            Cow::Borrowed(text) => compress(text),
            Cow::Owned(text) => Cow::Owned(compress(&text).into_owned()),
        }
    }

    fn element(
        &mut self,
        element: &Element,
        out: &mut Vec<Piece>,
        siblings: &mut Vec<(String, usize)>,
    ) -> Result<(), Error> {
        if element.is(MESSAGE) {
            return self.message(element, out, Some(siblings));
        }
        if element.is(HEAD) || element.is(FRAGMENT) {
            // Read apart: a head adds to the page's head, and a fragment is rendered where the code puts it, not here.
            return Ok(());
        }
        if element.is(CHILD) {
            return self.child(element, out);
        }
        if element.is(BODY) {
            return self.body(element, out);
        }
        if element.is(HEAD_ITEMS) {
            return self.head_items(element, out);
        }
        if element.is(LABEL) {
            return self.label_name(element, out);
        }
        if element.is(ENCLOSURE) {
            return self.enclosure(element, None, out, siblings);
        }
        let mut id = None;
        let mut enclosure = None;
        let mut label_for = None;
        for attribute in &element.attributes {
            if !is_bails(&attribute.name) {
                continue;
            }
            if attribute.name.eq_ignore_ascii_case(ENCLOSURE) {
                enclosure = Some(attribute);
                continue;
            }
            if reads_element(&attribute.name) {
                // XML has no attribute without a value, so an empty one is none (#1591).
                if attribute.value.as_deref().is_some_and(|value| !value.is_empty()) {
                    return Err(Error {
                        offset: attribute.offset,
                        message: format!("{} takes no value", attribute.name.to_ascii_lowercase()),
                    });
                }
                continue;
            }
            if is_message_attribute(&attribute.name) {
                // Read with the element, once it is known what it is.
                continue;
            }
            if is_path_attribute(&attribute.name) || is_page_attribute(&attribute.name) {
                continue;
            }
            if attribute.name.eq_ignore_ascii_case(FOR) {
                label_for = Some(self.label_for(element, attribute)?);
                continue;
            }
            if !attribute.name.eq_ignore_ascii_case(ID) {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!(
                        "unknown attribute `{}`: the `bails:` attributes are bails:id, bails:for, bails:enclosure, \
                         bails:href, bails:src, bails:action, bails:formaction, bails:poster, bails:srcset, bails:imagesrcset, \
                         bails:asset, bails:asset-poster, bails:page, \
                         bails:current-class, bails:current-disabled, bails:keep-whitespace, bails:keep-comments and bails:message-…",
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
            let message = if element.is(PANEL) || element.is(EXTEND) || element.is(BORDER) {
                format!(
                    "<{}> cannot be inside another <bails:panel>, <bails:extend> or <bails:border>",
                    element.name
                )
            } else {
                format!(
                    "unknown element <{}>: Bails knows <bails:container>, <bails:message>, <bails:panel>, \
                     <bails:extend>, <bails:child>, <bails:border>, <bails:body>, <bails:head>, \
                     <bails:head-items>, <bails:fragment>, <bails:enclosure>, <bails:label> and <bails:remove>",
                    element.name
                )
            };
            return Err(Error {
                offset: element.start,
                message,
            });
        }

        if (enclosure.is_some() || id.is_some())
            && let Some(attribute) = element.attributes.iter().find(|a| is_page_attribute(&a.name))
        {
            return Err(Error {
                offset: attribute.offset,
                message: format!(
                    "{} goes on a plain <a>: the component of one with a bails:id is a PageLink, and one with a \
                     bails:enclosure goes inside the enclosure",
                    attribute.name.to_ascii_lowercase()
                ),
            });
        }
        if let Some(attribute) = enclosure {
            if container || id.is_some() {
                return Err(Error {
                    offset: attribute.offset,
                    message: "bails:enclosure goes on an element without a bails:id: it shows the element while the \
                              component inside it is visible, and a component's own element shows with the component"
                        .into(),
                });
            }
            let messages = self.message_attributes(element)?;
            return self.enclosure(element, Some((attribute, messages, label_for)), out, siblings);
        }

        let Some(id) = id else {
            if container {
                return Err(Error {
                    offset: element.start,
                    message: "<bails:container> needs a bails:id".into(),
                });
            }
            // A plain element: its tags are static text, and its ids belong to the same level as its siblings.
            refuse_nonce(element)?;
            let messages = self.message_attributes(element)?;
            let page = self.page_attribute(element)?;
            let names = label_for.clone().filter(|_| self.is_blank(element));
            let around = label_for.clone().or_else(|| self.labelling.clone());
            self.start_tag(element, path_attributes(element)?, page, messages, label_for, out);
            out.extend(names.map(Piece::LabelText));
            self.labelled_by(around, |reader| reader.pieces(&element.children, out, siblings))?;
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
        refuse_nonce(element)?;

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
        let attributes = attributes(element);
        let paths = path_attributes(element)?;
        let messages = self.message_attributes(element)?;

        let mut body = Vec::new();
        self.depth += 1;
        let read = self.labelled_by(None, |reader| {
            reader.pieces(&element.children, &mut body, &mut Vec::new())
        });
        self.depth -= 1;
        read?;
        link_labels(&mut body)?;
        let (line, column) = html::line_column(self.source, element.start);
        out.push(Piece::Slot(Slot {
            id,
            element: Some(SlotElement {
                name: element.name.clone(),
                attributes,
                paths,
                messages,
                label_for,
                kind,
            }),
            body,
            labelled: false,
            label: self.label.clone(),
            line,
            column,
        }));
        Ok(())
    }

    /// Runs `read` on nodes with `label`, the closest `bails:for` around them at their level (#1583).
    fn labelled_by<T>(&mut self, label: Option<LabelFor>, read: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.labelling, label);
        let read = read(self);
        self.labelling = outer;
        read
    }

    /// Reads a `<bails:label>` (#1583), the name of the field the `bails:for` around it points at. Its text also goes in
    /// messages, which are no HTML: it holds no comments nor character references but those that escape HTML.
    fn label_name(&mut self, element: &Element, out: &mut Vec<Piece>) -> Result<(), Error> {
        let refuse = |offset, message: &str| {
            Err(Error {
                offset,
                message: message.into(),
            })
        };
        if let Some(attribute) = element.attributes.first() {
            return refuse(attribute.offset, "<bails:label> takes no attributes");
        }
        let Some(field) = self.labelling.clone() else {
            return refuse(
                element.start,
                "<bails:label> goes inside a label with a bails:for, whose field it names, and with no bails:id on the \
                 label nor between them",
            );
        };
        let mut body = Vec::new();
        for child in &element.children {
            match child {
                Node::Text { start, end } => {
                    let text = strip_comments(&self.source[*start..*end]);
                    if text.contains("<!") {
                        return refuse(*start, "a <bails:label> holds no conditional comments nor declarations");
                    }
                    if !text.is_empty() && unescape(&text).is_none() {
                        return refuse(
                            *start,
                            "a <bails:label> names its field in messages too: write its characters as they are, not as \
                             character references, but for &amp;, &lt;, &gt;, &quot; and &apos;",
                        );
                    }
                    push_text(&mut body, &self.written(&text));
                }
                Node::Element(message) if message.is(MESSAGE) => {
                    self.message(message, &mut body, Some(&mut Vec::new()))?;
                    if matches!(body.last(), Some(Piece::Message { parts, .. }) if !parts.is_empty()) {
                        return refuse(
                            message.start,
                            "a <bails:message> in a <bails:label> holds no children its text places",
                        );
                    }
                }
                Node::Element(other) => {
                    return refuse(other.start, "a <bails:label> holds only text and <bails:message>s");
                }
            }
        }
        out.push(Piece::LabelName(LabelName { field, body }));
        Ok(())
    }

    /// Reads `attribute`, the `bails:for="…"` of `element` (#316): the path of a component from the element's level,
    /// which [`link_labels`] finds once the level is read.
    fn label_for(&self, element: &Element, attribute: &Attribute) -> Result<LabelFor, Error> {
        let refuse = |message: String| Error {
            offset: attribute.offset,
            message,
        };
        if element.attributes.iter().any(|a| a.name.eq_ignore_ascii_case("for")) {
            return Err(refuse(
                "an element has `for` or bails:for, which writes `for`, not both".into(),
            ));
        }
        let value = attribute.value.as_deref().unwrap_or("");
        let target: Vec<String> = value.split(':').map(str::to_owned).collect();
        if !target.iter().all(|id| is_valid_id(id)) {
            return Err(refuse(format!(
                "bails:for `{value}` must be a bails:id at its level, or a path through ids, as `address:phone`"
            )));
        }
        let (line, column) = html::line_column(self.source, attribute.offset);
        Ok(LabelFor {
            target,
            class: None,
            label: self.label.clone(),
            line,
            column,
            offset: attribute.offset,
        })
    }

    /// Reads the `bails:page="…"` of the plain `element` (#159), with its `bails:current-class` and
    /// `bails:current-disabled`.
    fn page_attribute(&self, element: &Element) -> Result<Option<PageAttribute>, Error> {
        let find = |name: &str| element.attributes.iter().find(|a| a.name.eq_ignore_ascii_case(name));
        let refused = |attribute: &Attribute, message: String| Error {
            offset: attribute.offset,
            message,
        };
        let (class, disabled) = (find(CURRENT_CLASS), find(CURRENT_DISABLED));
        let Some(attribute) = find(PAGE) else {
            return match class.or(disabled) {
                Some(other) => Err(refused(
                    other,
                    format!("{} goes with a {PAGE}", other.name.to_ascii_lowercase()),
                )),
                None => Ok(None),
            };
        };
        if !element.is("a") {
            return Err(refused(
                attribute,
                format!("{PAGE} goes on an <a>, not on a <{}>", element.name),
            ));
        }
        if let Some(written) = ["href", "bails:href", "aria-current"].into_iter().find_map(find) {
            return Err(refused(
                attribute,
                format!("<a> has `{}`, which {PAGE} writes: keep one", written.name),
            ));
        }
        let value = attribute.value.as_deref().unwrap_or("");
        let unfit = |part: &str| part.bytes().any(|byte| byte <= b' ' || byte == 0x7f);
        let named = unescape(value).filter(|named| {
            let (page, fragment) = named
                .split_once('#')
                .map_or((&**named, None), |(page, fragment)| (page, Some(fragment)));
            let (page, query) = page.split_once('?').unwrap_or((page, ""));
            is_valid_id(page)
                && !unfit(query)
                && !fragment.is_some_and(|fragment| fragment.is_empty() || unfit(fragment))
        });
        let Some(named) = named else {
            return Err(refused(
                attribute,
                format!(
                    "{PAGE} `{value}` must be the name a page is mounted under, of ASCII letters, digits, `_` and `-`, \
                     and its parameters after a `?` and a place within it after a `#`, if any, as \
                     `orders?tab=open#list`"
                ),
            ));
        };
        if let Some(class) = class
            && class.value.as_deref().unwrap_or("").trim().is_empty()
        {
            return Err(refused(class, format!("{CURRENT_CLASS} needs a class")));
        }
        if let Some(disabled) = disabled
            && disabled.value.is_some()
        {
            return Err(refused(disabled, format!("{CURRENT_DISABLED} takes no value")));
        }
        let (page, fragment) = named.split_once('#').unwrap_or((&named, ""));
        let (page, query) = page.split_once('?').unwrap_or((page, ""));
        let (line, column) = html::line_column(self.source, attribute.offset);
        Ok(Some(PageAttribute {
            page: page.to_owned(),
            query: query.to_owned(),
            fragment: fragment.to_owned(),
            class: find("class").map(quoted),
            current_class: class.map_or_else(|| DEFAULT_CURRENT_CLASS.to_owned(), quoted),
            current_disabled: disabled.is_some(),
            label: self.label.clone(),
            line,
            column,
        }))
    }

    /// Reads a `<bails:message key="…">`: it takes only `key`, the key of a text. Its children with a `bails:id`, or
    /// plain elements with an `id`, are placed where the text names them (#263), their ids at the level of `siblings`
    /// (`None` in a `<bails:head>`, which holds none); the rest of what it holds only previews the template, so it
    /// holds no other `bails:` markup.
    fn message(
        &mut self,
        element: &Element,
        out: &mut Vec<Piece>,
        mut siblings: Option<&mut Vec<(String, usize)>>,
    ) -> Result<(), Error> {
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
                return Err(not_a_key(value, attribute.offset));
            }
            key = Some(value.to_owned());
        }
        let Some(key) = key else {
            return Err(Error {
                offset: element.start,
                message: "<bails:message> needs the `key` of its text".into(),
            });
        };
        let mut parts: Vec<MessagePart> = Vec::new();
        for child in &element.children {
            let Node::Element(child) = child else {
                continue;
            };
            let Some((name, offset)) = part_name(child)? else {
                if let Some(offset) = element_bails_markup(child) {
                    return Err(Error {
                        offset,
                        message: "a <bails:message> is replaced by its text: what it holds only previews the \
                                  template, but for its children with a bails:id or an id, which its text places; \
                                  this one cannot be a <bails:…> element nor hold one"
                            .into(),
                    });
                }
                continue;
            };
            let Some(siblings) = siblings.as_deref_mut() else {
                return Err(Error {
                    offset,
                    message: "a <bails:message> in a <bails:head> holds no children its text places".into(),
                });
            };
            if parts.iter().any(|part| part.name == name) {
                return Err(Error {
                    offset,
                    message: format!("a <bails:message> holds `{name}` twice: its text places each child once"),
                });
            }
            let mut body = Vec::new();
            let read = self.around(child, |reader| reader.element(child, &mut body, siblings));
            read?;
            parts.push(MessagePart { name, body });
        }
        let (line, column) = html::line_column(self.source, element.start);
        out.push(Piece::Message {
            key,
            label: self.label.clone(),
            line,
            column,
            parts,
        });
        Ok(())
    }

    /// Reads the `bails:message-…` attributes of `element` (#242), each the name of an attribute that takes a text and
    /// the key of its text: one the element does not write itself.
    fn message_attributes(&self, element: &Element) -> Result<Vec<MessageAttribute>, Error> {
        let mut found = Vec::new();
        for attribute in &element.attributes {
            if !is_message_attribute(&attribute.name) {
                continue;
            }
            let offset = attribute.offset;
            let name = attribute.name[MESSAGE.len()..].strip_prefix('-').unwrap_or_default();
            if name.is_empty() {
                return Err(Error {
                    offset,
                    message: format!(
                        "`{}` names no attribute: a text goes into the attribute a `bails:message-…` names, one each, \
                         as `bails:message-placeholder=\"search-hint\" bails:message-title=\"search-title\"`",
                        attribute.name
                    ),
                });
            }
            let name = name.to_ascii_lowercase();
            if let Some(why) = takes_no_text(&name) {
                return Err(Error {
                    offset,
                    message: format!("`{}` is refused: {why}. {}", attribute.name, where_texts_go()),
                });
            }
            if name == "value" && !is_caption_input(element) {
                return Err(Error {
                    offset,
                    message: format!(
                        "`{}` goes only on an <input> whose `type` is {}, written in the template: its value is its \
                         caption; a field's value is what it holds, never a text",
                        attribute.name,
                        caption_types()
                    ),
                });
            }
            if let Some(written) = element
                .attributes
                .iter()
                .find(|other| other.name.eq_ignore_ascii_case(&name))
            {
                return Err(Error {
                    offset,
                    message: format!(
                        "<{}> writes `{}` itself and gets it from the text of `{}` too: keep one",
                        element.name, written.name, attribute.name
                    ),
                });
            }
            let key = attribute.value.as_deref().unwrap_or("");
            if !is_key(key) {
                return Err(not_a_key(key, offset));
            }
            let (line, column) = html::line_column(self.source, offset);
            found.push(MessageAttribute {
                name,
                key: key.to_owned(),
                label: self.label.clone(),
                line,
                column,
            });
        }
        Ok(found)
    }

    /// Reads the `<bails:child/>` of a layout: one at most, holding nothing, and outside the elements with a
    /// `bails:id`, since what goes there is the content of the template that extends the layout, whose components are
    /// that template's.
    fn child(&mut self, element: &Element, out: &mut Vec<Piece>) -> Result<(), Error> {
        if self.in_border {
            return Err(Error {
                offset: element.start,
                message: "<bails:child/> cannot be inside a <bails:border>: a border is no layout, and its \
                          <bails:body/> is where the markup inside the component's element goes"
                    .into(),
            });
        }
        if self.in_fragment {
            return Err(Error {
                offset: element.start,
                message: "<bails:child/> cannot be inside a <bails:fragment>: the content of the templates that \
                          extend this one goes where the layout renders it, and a fragment renders where the code \
                          puts it"
                    .into(),
            });
        }
        if self.depth > 0 {
            return Err(Error {
                offset: element.start,
                message: "<bails:child/> cannot be inside an element with a bails:id: the components of the templates \
                          that extend this one would belong to that element's component"
                    .into(),
            });
        }
        if self.enclosures > 0 {
            return Err(Error {
                offset: element.start,
                message: "<bails:child/> cannot be inside an enclosure: an enclosure shows with a component it holds, \
                          and the components of the templates that extend this one are not known here"
                    .into(),
            });
        }
        if let Some(attribute) = element.attributes.first() {
            return Err(Error {
                offset: attribute.offset,
                message: "<bails:child/> takes no attributes".into(),
            });
        }
        if !element.children.is_empty() {
            return Err(Error {
                offset: element.start,
                message: "<bails:child/> holds nothing: the content of the template that extends this one goes there"
                    .into(),
            });
        }
        if let Some(first) = self.child {
            let (line, column) = html::line_column(self.source, first);
            return Err(Error {
                offset: element.start,
                message: format!(
                    "a template holds at most one <bails:child/>; the first is at line {line}, column {column}"
                ),
            });
        }
        self.child = Some(element.start);
        out.push(Piece::Child);
        Ok(())
    }

    /// Reads the `<bails:body/>` of a border (#943): one, holding nothing, and outside the elements with a `bails:id`,
    /// the enclosures and the fragments, since what goes there is at the border's own level, the using template's.
    fn body(&mut self, element: &Element, out: &mut Vec<Piece>) -> Result<(), Error> {
        let refuse = |offset: usize, message: String| Err(Error { offset, message });
        if self.in_fragment || !self.in_border {
            return refuse(
                element.start,
                "<bails:body/> goes inside a <bails:border>, outside its <bails:fragment>s: it is where the markup \
                 written inside the component's element goes"
                    .into(),
            );
        }
        if self.depth > 0 || self.enclosures > 0 {
            let around = if self.depth > 0 {
                "an element with a bails:id"
            } else {
                "an enclosure"
            };
            return refuse(
                element.start,
                format!(
                    "<bails:body/> cannot be inside {around}: the components of the body are at the level of the \
                     border, not of a component it holds"
                ),
            );
        }
        if let Some(attribute) = element.attributes.first() {
            return refuse(attribute.offset, "<bails:body/> takes no attributes".into());
        }
        if !element.children.is_empty() {
            return refuse(
                element.start,
                "<bails:body/> holds nothing: the markup written inside the component's element goes there".into(),
            );
        }
        if let Some(first) = self.body {
            let (line, column) = html::line_column(self.source, first);
            return refuse(
                element.start,
                format!("a <bails:border> holds one <bails:body/>; the first is at line {line}, column {column}"),
            );
        }
        self.body = Some(element.start);
        out.push(Piece::Body);
        Ok(())
    }

    /// Reads an enclosure (#158): a `<bails:enclosure child="…">`, or the element `attribute`, its `bails:enclosure="…"`,
    /// is on, with the element's `bails:message-…` attributes (#242). What it holds is at the level around it, whose ids
    /// met so far are `siblings`. Its child is the path it names, or the single id at its level inside it. Each id of
    /// the path is checked here, down to an element whose ids are not in this template, as a panel's or a fragment's
    /// slot: the rest of the path is checked as the enclosure renders.
    fn enclosure(
        &mut self,
        element: &Element,
        attribute: Option<(&Attribute, Vec<MessageAttribute>, Option<LabelFor>)>,
        out: &mut Vec<Piece>,
        siblings: &mut Vec<(String, usize)>,
    ) -> Result<(), Error> {
        let (attribute, written) = match attribute {
            Some((attribute, messages, label_for)) => (Some(attribute), Some((messages, label_for))),
            None => (None, None),
        };
        // The path it names, and where.
        let mut named = None;
        match attribute {
            Some(attribute) => {
                if let Some(child) = element.attributes.iter().find(|a| a.name.eq_ignore_ascii_case("child")) {
                    return Err(Error {
                        offset: child.offset,
                        message: "an element with bails:enclosure names the component it shows with in its value, \
                                  bails:enclosure=\"…\", not in `child`"
                            .into(),
                    });
                }
                if let Some(value) = attribute.value.as_deref().filter(|value| !value.is_empty()) {
                    named = Some((value, attribute.offset));
                }
            }
            None => {
                for attribute in &element.attributes {
                    if !attribute.name.eq_ignore_ascii_case("child") {
                        return Err(Error {
                            offset: attribute.offset,
                            message: format!("<bails:enclosure> takes only `child`, not `{}`", attribute.name),
                        });
                    }
                    named = Some((attribute.value.as_deref().unwrap_or(""), attribute.offset));
                }
            }
        }
        let named = named
            .map(|(value, offset)| {
                let path: Vec<String> = value.split(':').map(str::to_owned).collect();
                if path.iter().all(|id| is_valid_id(id)) {
                    Ok((path, offset))
                } else {
                    Err(Error {
                        offset,
                        message: format!(
                            "the enclosure's child `{value}` must be a bails:id inside it, or a path through ids, as \
                             `address:phone`"
                        ),
                    })
                }
            })
            .transpose()?;
        refuse_nonce(element)?;

        let mut body = Vec::new();
        self.enclosures += 1;
        let label_for = written.as_ref().and_then(|(_, label_for)| label_for.clone());
        let around = label_for.or_else(|| self.labelling.clone());
        let read = self.labelled_by(around, |reader| reader.pieces(&element.children, &mut body, siblings));
        self.enclosures -= 1;
        read?;

        let inside = slots(&body);
        let ids = || {
            inside
                .iter()
                .map(|slot| format!("`{}`", slot.id))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let child = match named {
            Some((path, offset)) => {
                let Some(mut slot) = inside.iter().copied().find(|slot| slot.id == path[0]) else {
                    let holds = if inside.is_empty() {
                        "it holds none".to_owned()
                    } else {
                        format!("it holds {}", ids())
                    };
                    return Err(Error {
                        offset,
                        message: format!(
                            "the enclosure's child `{}` is not a bails:id inside it, at its level: {holds}",
                            path[0]
                        ),
                    });
                };
                for id in &path[1..] {
                    if !slot.has_children() {
                        // A slot the code fills: the rest is checked at render.
                        break;
                    }
                    let Some(next) = slot.children().find(|nested| nested.id == *id) else {
                        return Err(Error {
                            offset,
                            message: format!(
                                "the enclosure's child `{}` is not there: `{}` at line {}, column {} holds no \
                                 bails:id `{id}`",
                                path.join(":"),
                                slot.id,
                                slot.line,
                                slot.column
                            ),
                        });
                    };
                    slot = next;
                }
                path
            }
            None => match inside.as_slice() {
                [only] => vec![only.id.clone()],
                _ => {
                    let how = if attribute.is_some() {
                        "bails:enclosure=\"…\""
                    } else {
                        "child=\"…\""
                    };
                    let what = if inside.is_empty() {
                        "it holds none".to_owned()
                    } else {
                        format!("it holds {}, so name one with {how}", ids())
                    };
                    return Err(Error {
                        offset: element.start,
                        message: format!(
                            "an enclosure shows with the bails:id inside it, at its level, its child: {what}"
                        ),
                    });
                }
            },
        };

        let paths = path_attributes(element)?;
        let element_written = written.map(|(messages, label_for)| SlotElement {
            name: element.name.clone(),
            attributes: attributes(element),
            paths,
            messages,
            label_for,
            kind: if element.void {
                Kind::Void
            } else if element.self_closing {
                Kind::SelfClosing
            } else {
                Kind::Normal
            },
        });
        let (line, column) = html::line_column(self.source, element.start);
        out.push(Piece::Enclosure(Enclosure {
            child,
            element: element_written,
            body,
            label: self.label.clone(),
            line,
            column,
        }));
        Ok(())
    }

    /// Reads a `<bails:fragment name="…">` (#157): its `name`, which names a struct as a `bails:id` names a field, and
    /// what it holds, as the body of a template: its ids are a level of their own.
    fn fragment(&mut self, element: &Element) -> Result<Fragment, Error> {
        let mut name = None;
        for attribute in &element.attributes {
            if !attribute.name.eq_ignore_ascii_case("name") {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!("<bails:fragment> takes only `name`, not `{}`", attribute.name),
                });
            }
            let value = attribute.value.as_deref().unwrap_or("");
            if !is_valid_id(value) {
                return Err(Error {
                    offset: attribute.offset,
                    message: format!(
                        "the fragment's name `{value}` must start with a letter and hold only ASCII letters, digits, \
                         `_` and `-`: it names the fragment's struct"
                    ),
                });
            }
            name = Some(value.to_owned());
        }
        let Some(name) = name else {
            return Err(Error {
                offset: element.start,
                message: "<bails:fragment> needs a `name`, which names the struct the template writes for it".into(),
            });
        };
        let mut body = Vec::new();
        self.in_fragment = true;
        let read = self.pieces(&element.children, &mut body, &mut Vec::new());
        self.in_fragment = false;
        read?;
        link_labels(&mut body)?;
        let (line, column) = html::line_column(self.source, element.start);
        Ok(Fragment {
            name,
            root: Slot {
                id: String::new(),
                element: None,
                body,
                labelled: false,
                label: self.label.clone(),
                line,
                column,
            },
        })
    }

    /// Reads a `<bails:head-items/>` (#1579), where the page writes its head items, or those of the place its `place`
    /// names: one of each at most, holding nothing, in the markup of a page or of a layout, not of a component it
    /// holds, whose updates would take the items away; the one without a name in the `<head>`.
    fn head_items(&mut self, element: &Element, out: &mut Vec<Piece>) -> Result<(), Error> {
        let refuse = |offset: usize, message: String| Err(Error { offset, message });
        let around = if self.in_fragment {
            Some("a <bails:fragment>")
        } else if self.in_border {
            Some("a <bails:border>")
        } else if self.in_panel {
            Some("a <bails:panel>")
        } else if self.components > 0 {
            Some("an element with a bails:id, but <html>, <head> and <body>")
        } else if self.enclosures > 0 {
            Some("an enclosure")
        } else {
            None
        };
        if let Some(around) = around {
            return refuse(
                element.start,
                format!(
                    "<bails:head-items/> cannot be inside {around}: it is a place of the page, in its template or in a \
                     layout, which no component's update takes away"
                ),
            );
        }
        let mut name = None;
        for attribute in &element.attributes {
            if !attribute.name.eq_ignore_ascii_case("place") {
                return refuse(
                    attribute.offset,
                    format!("<bails:head-items/> takes only `place`, not `{}`", attribute.name),
                );
            }
            let value = attribute.value.as_deref().unwrap_or("");
            if !is_valid_id(value) {
                return refuse(
                    attribute.offset,
                    format!(
                        "the place `{value}` must start with a letter and hold only ASCII letters, digits, `_` and `-`"
                    ),
                );
            }
            name = Some(value.to_owned());
        }
        if !element.children.is_empty() {
            return refuse(
                element.start,
                "<bails:head-items/> holds nothing: the page writes its head items there".into(),
            );
        }
        if name.is_none() && self.in_head == 0 {
            return refuse(
                element.start,
                "<bails:head-items/> goes inside the <head>; a `place` names one anywhere in the page".into(),
            );
        }
        let (line, column) = html::line_column(self.source, element.start);
        let place = HeadPlace {
            name,
            label: self.label.clone(),
            line,
            column,
        };
        if let Some((_, first)) = self.head_places.iter().find(|(name, _)| *name == place.name) {
            let (line, column) = html::line_column(self.source, *first);
            return refuse(
                element.start,
                format!(
                    "a page holds at most one {}; the first is at line {line}, column {column}",
                    place.shown()
                ),
            );
        }
        self.head_places.push((place.name.clone(), element.start));
        out.push(Piece::HeadItems(place));
        Ok(())
    }

    /// Reads a `<bails:head>` into `out`: its plain style sheets and modules as such, and the rest as markup, which
    /// holds plain HTML and `<bails:message>`s.
    fn head(&mut self, element: &Element, out: &mut Vec<HeadPiece>) -> Result<(), Error> {
        if let Some(attribute) = element.attributes.first() {
            return Err(Error {
                offset: attribute.offset,
                message: "<bails:head> takes no attributes".into(),
            });
        }
        let mut markup = Vec::new();
        let mut start = 0;
        for node in &element.children {
            match node {
                Node::Text { start: from, end } => {
                    let source = &self.source[*from..*end];
                    let text = self.written(source);
                    let text = text.as_ref();
                    if markup.is_empty() {
                        let trimmed = text.trim_start();
                        if !trimmed.is_empty() {
                            // Where it starts in the file, whose white space may be longer than the text's.
                            start = from + (source.len() - source.trim_start().len());
                            push_text(&mut markup, trimmed);
                        }
                    } else {
                        push_text(&mut markup, text);
                    }
                }
                Node::Element(child) => {
                    if let Some(item) = item(child)? {
                        self.end_head_markup(&mut markup, start, out);
                        out.push(item);
                        continue;
                    }
                    if markup.is_empty() {
                        start = child.start;
                    }
                    self.head_markup(child, &mut markup)?;
                }
            }
        }
        self.end_head_markup(&mut markup, start, out);
        Ok(())
    }

    /// Adds the markup of a `<bails:head>` read so far, which starts at `start`, to `out`, without the white space it
    /// ends with.
    fn end_head_markup(&self, markup: &mut Vec<Piece>, start: usize, out: &mut Vec<HeadPiece>) {
        if let Some(Piece::Text(last)) = markup.last_mut() {
            last.truncate(last.trim_end().len());
            if last.is_empty() {
                markup.pop();
            }
        }
        if markup.is_empty() {
            return;
        }
        let (line, column) = html::line_column(self.source, start);
        out.push(HeadPiece::Markup {
            body: std::mem::take(markup),
            label: self.label.clone(),
            line,
            column,
        });
    }

    /// Reads an element of a `<bails:head>`, which holds plain HTML and `<bails:message>`s.
    fn head_markup(&mut self, element: &Element, out: &mut Vec<Piece>) -> Result<(), Error> {
        if element.is(MESSAGE) {
            return self.message(element, out, None);
        }
        let not_plain = |offset, what: &str| Error {
            offset,
            message: format!("a <bails:head> holds plain HTML and <bails:message>s, not {what}"),
        };
        if is_bails(&element.name) {
            return Err(not_plain(element.start, &format!("<{}>", element.name)));
        }
        if let Some(attribute) = element
            .attributes
            .iter()
            .find(|a| is_bails(&a.name) && !is_path_attribute(&a.name))
        {
            return Err(not_plain(attribute.offset, &format!("`{}`", attribute.name)));
        }
        refuse_nonce(element)?;
        self.start_tag(element, path_attributes(element)?, None, Vec::new(), None, out);
        self.around(element, |reader| {
            for node in &element.children {
                match node {
                    Node::Text { start, end } => reader.text(*start, *end, out),
                    Node::Element(child) => reader.head_markup(child, out)?,
                }
            }
            Ok::<_, Error>(())
        })?;
        if let Some((start, end)) = element.end_tag {
            push_text(out, &self.source[start..end]);
        }
        Ok(())
    }
}

impl Reader<'_> {
    /// Whether `element` has a body with nothing but white space in it.
    fn is_blank(&self, element: &Element) -> bool {
        element.end_tag.is_some()
            && element.children.iter().all(|child| match child {
                Node::Text { start, end } => self.source[*start..*end].trim().is_empty(),
                Node::Element(_) => false,
            })
    }

    /// Adds the start tag of the plain element `element` to `out`: static text, but for the answer's nonce, which a
    /// `<script>` or a `<style>` gets before its `>` (#183), and the attributes of its `messages`, its
    /// `bails:message-…`s, after it (#242). The content of a `<script>` or a `<style>` is raw text, the template's own,
    /// so the nonce vouches for nothing read at runtime.
    fn start_tag(
        &self,
        element: &Element,
        paths: Vec<PathAttribute>,
        page: Option<PageAttribute>,
        messages: Vec<MessageAttribute>,
        mut label_for: Option<LabelFor>,
        out: &mut Vec<Piece>,
    ) {
        let tag = &self.source[element.start..element.start_tag_end];
        if let Some(label) = &mut label_for
            && page.is_none()
        {
            let class = element.attributes.iter().find(|a| a.name.eq_ignore_ascii_case("class"));
            label.class = class.map(quoted);
        }
        // `bails:keep-whitespace` and `bails:keep-comments` tell the template how to read the element, and a
        // `bails:message-…` is written as the attribute it names: the page sees none of them (#184, #242, #322). The
        // `class` of a link to a page is written with its own (#159), and that of a label with its control's (#1158).
        let labels = label_for.is_some();
        let mut left_out = element
            .attributes
            .iter()
            .filter(|attribute| {
                reads_element(&attribute.name)
                    || is_message_attribute(&attribute.name)
                    || is_path_attribute(&attribute.name)
                    || is_page_attribute(&attribute.name)
                    || ((page.is_some() || labels) && attribute.name.eq_ignore_ascii_case("class"))
                    || attribute.name.eq_ignore_ascii_case(FOR)
            })
            .peekable();
        let tag: Cow<'_, str> = if left_out.peek().is_none() {
            Cow::Borrowed(tag)
        } else {
            let mut kept = String::with_capacity(tag.len());
            let mut at = 0;
            for attribute in left_out {
                let (from, to) = (attribute.offset - element.start, attribute.end - element.start);
                let from = tag[..from].trim_end_matches(|c: char| c.is_ascii_whitespace()).len();
                kept.push_str(&tag[at..from.max(at)]);
                at = to;
            }
            kept.push_str(&tag[at..]);
            Cow::Owned(kept)
        };
        let nonce = takes_nonce(element);
        if !nonce && paths.is_empty() && page.is_none() && messages.is_empty() && label_for.is_none() {
            push_text(out, &tag);
            return;
        }
        let end = tag.len() - if element.self_closing { 2 } else { 1 };
        push_text(out, &tag[..end]);
        if nonce {
            out.push(Piece::Nonce);
        }
        out.extend(paths.into_iter().map(Piece::PathAttribute));
        out.extend(page.map(Piece::PageAttribute));
        out.extend(messages.into_iter().map(Piece::MessageAttribute));
        out.extend(label_for.map(Piece::LabelFor));
        push_text(out, &tag[end..]);
    }
}

/// The value of `attribute`, ready to be written between double quotes.
fn quoted(attribute: &Attribute) -> String {
    let value = attribute.value.as_deref().unwrap_or("");
    if attribute.single_quoted {
        value.replace('"', "&quot;")
    } else {
        value.to_owned()
    }
}

/// Whether `element` is a `<script>` or a `<style>`, whose start tag gets the answer's nonce when it is plain (#183).
fn takes_nonce(element: &Element) -> bool {
    element.is("script") || element.is("style")
}

/// Refuses a `nonce` attribute on a `<script>` or a `<style>` (#183): Bails writes the answer's on the plain ones, and a
/// component the one of its own element.
fn refuse_nonce(element: &Element) -> Result<(), Error> {
    if !takes_nonce(element) {
        return Ok(());
    }
    match element.attributes.iter().find(|a| a.name.eq_ignore_ascii_case("nonce")) {
        Some(attribute) => Err(Error {
            offset: attribute.offset,
            message: format!(
                "a template writes no nonce: Bails writes each answer's on a plain <{0}>, and the component of a \
                 <{0} bails:id=\"…\"> writes it with RenderContext::nonce",
                element.name
            ),
        }),
        None => Ok(()),
    }
}

/// The style sheet or module an element of a `<bails:head>` asks for, when it is a plain one, as a component asks:
/// `<link rel="stylesheet" href="…">` or `<script type="module" src="…"></script>`, with no other attributes; or, with
/// `bails:asset="…"` in the place of `href` or `src`, the file next to the template (#255).
fn item(element: &Element) -> Result<Option<HeadPiece>, Error> {
    let attribute = |name: &str| {
        element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
    };
    let value = |name: &str| attribute(name).and_then(|attribute| attribute.value.as_deref());
    let style = element.is("link") && value("rel").is_some_and(|rel| rel.eq_ignore_ascii_case("stylesheet"));
    let script = element.is("script")
        && element.children.is_empty()
        && value("type").is_some_and(|kind| kind.eq_ignore_ascii_case("module"));
    // On any other element it is an attribute of the markup (#1814).
    if let Some(asset) = attribute(ASSET).filter(|_| style || element.is("script")) {
        if element.attributes.len() != 2 || !(style || script) {
            return Err(Error {
                offset: asset.offset,
                message: format!(
                    "`{ASSET}` goes on a plain <link rel=\"stylesheet\"> or <script type=\"module\"></script>, with \
                     no other attribute"
                ),
            });
        }
        let path = asset.value.as_deref().unwrap_or("");
        if let Some(problem) = crate::assets::path_problem(path) {
            return Err(Error {
                offset: asset.offset,
                message: problem,
            });
        }
        return Ok(Some(HeadPiece::Asset {
            kind: if style { AssetKind::Style } else { AssetKind::Script },
            path: path.to_owned(),
            template: None,
            offset: asset.offset,
        }));
    }
    if element.attributes.len() != 2 {
        return Ok(None);
    }
    if attribute("bails:href").is_some() || attribute("bails:src").is_some() {
        let path = path_attributes(element)?.pop();
        return Ok(path.and_then(|attribute| match attribute.name {
            "href" if style => Some(HeadPiece::StylePath(attribute.path)),
            "src" if script => Some(HeadPiece::ScriptPath(attribute.path)),
            _ => None,
        }));
    }
    if style {
        return Ok(value("href").and_then(unescape).map(HeadPiece::Style));
    }
    if script {
        return Ok(value("src").and_then(unescape).map(HeadPiece::Script));
    }
    Ok(None)
}

/// The URL an attribute's value writes, its character references replaced; `None` when it is empty or holds one this
/// does not know, so the element stays markup.
fn unescape(value: &str) -> Option<String> {
    const REFERENCES: [(&str, char); 7] = [
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&#39;", '\''),
        ("&#x27;", '\''),
        ("&apos;", '\''),
    ];
    let mut url = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        url.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((reference, c)) = REFERENCES.iter().find(|(reference, _)| rest.starts_with(reference)) {
            url.push(*c);
            rest = &rest[reference.len()..];
        } else {
            let name = rest[1..]
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'#')
                .count();
            if name > 0 && rest[1 + name..].starts_with(';') {
                return None;
            }
            url.push('&');
            rest = &rest[1..];
        }
    }
    url.push_str(rest);
    (!url.is_empty()).then_some(url)
}

/// The attributes of `element`, ready to be written between double quotes, without its `bails:message-…`s (#242).
fn attributes(element: &Element) -> Vec<(String, Option<String>)> {
    element
        .attributes
        .iter()
        .filter(|a| {
            !reads_element(&a.name)
                && !is_message_attribute(&a.name)
                && !is_path_attribute(&a.name)
                && !a.name.eq_ignore_ascii_case(FOR)
        })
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
        .collect()
}

/// The attribute `name` writes, when it is one of [`PATH_ATTRIBUTES`] after `bails:` (#331).
fn path_attribute(name: &str) -> Option<&'static str> {
    let (prefix, name) = name.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("bails") {
        return None;
    }
    PATH_ATTRIBUTES
        .iter()
        .copied()
        .find(|known| known.eq_ignore_ascii_case(name))
}

/// Whether `name` is one of [`PATH_ATTRIBUTES`] after `bails:` (#331), or a `bails:asset` (#1814).
fn is_path_attribute(name: &str) -> bool {
    path_attribute(name).is_some()
        || [ASSET, ASSET_POSTER]
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
}

/// Reads the `bails:asset` or `bails:asset-poster` that `attribute` of `element` is (#1814): the attribute that names
/// the element's file, with the path of a file next to the template.
fn asset_attribute(element: &Element, attribute: &Attribute) -> Result<PathAttribute, String> {
    let written = attribute.name.to_ascii_lowercase();
    let path = attribute.value.as_deref().unwrap_or("");
    if let Some(problem) = crate::assets::path_problem(path) {
        return Err(problem);
    }
    let content_type = Path::new(path)
        .extension()
        .and_then(|extension| crate::assets::content_type(extension.to_str()?))
        .ok_or_else(|| {
            format!(
                "`{written}` knows no content type for `{path}`: make it an asset with \
                 `asset!(\"{path}\", \"type/subtype\")`, and write its URL with a component"
            )
        })?;
    let item = ["text/css", "text/javascript"]
        .iter()
        .any(|kind| content_type.starts_with(kind));
    let poster = written == ASSET_POSTER;
    let name = match element.name.to_ascii_lowercase().as_str() {
        "video" if poster => "poster",
        _ if poster => return Err(format!("`{ASSET_POSTER}` goes on a <video>")),
        // A <picture>'s has its picture in `srcset`, and that of a <video> or an <audio> its file in `src`.
        "source" if content_type.starts_with("image/") => "srcset",
        "img" | "source" | "video" | "audio" | "track" => "src",
        "a" => "href",
        "link" if !item => "href",
        _ => {
            return Err(format!(
                "`{ASSET}` goes on an <img>, a <source>, a <video>, an <audio>, a <track> or an <a>, on a <link> to a \
                 file that is no style sheet or script, as rel=\"icon\", and in a <bails:head> on a plain \
                 <link rel=\"stylesheet\"> or <script type=\"module\"></script>"
            ));
        }
    };
    Ok(PathAttribute {
        name,
        path: path.to_owned(),
        asset: Some(AssetFile {
            file: PathBuf::new(),
            content_type,
            offset: attribute.offset,
        }),
    })
}

/// Whether `name` is a `bails:page`, or an attribute that goes with one (#159).
fn is_page_attribute(name: &str) -> bool {
    [PAGE, CURRENT_CLASS, CURRENT_DISABLED]
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// Reads the `bails:href` of `element` and the others of [`PATH_ATTRIBUTES`] (#331), each a path within the application
/// the element does not write itself, and its `bails:asset`s (#1814).
fn path_attributes(element: &Element) -> Result<Vec<PathAttribute>, Error> {
    let mut found: Vec<PathAttribute> = Vec::new();
    for attribute in &element.attributes {
        if !is_path_attribute(&attribute.name) {
            continue;
        }
        let refused = |message| Error {
            offset: attribute.offset,
            message,
        };
        let asset = match path_attribute(&attribute.name) {
            Some(_) => None,
            None => Some(asset_attribute(element, attribute).map_err(refused)?),
        };
        let name = match &asset {
            Some(asset) => asset.name,
            None => path_attribute(&attribute.name).expect("one of them"),
        };
        if found.iter().any(|other| other.name == name) {
            return Err(refused(format!(
                "<{}> gets its `{name}` from `{}` and from another attribute too: keep one",
                element.name, attribute.name
            )));
        }
        if let Some(written) = element.attributes.iter().find(|a| a.name.eq_ignore_ascii_case(name)) {
            return Err(refused(format!(
                "<{}> writes `{}` itself and gets it from `{}` too: keep one",
                element.name, written.name, attribute.name
            )));
        }
        if let Some(asset) = asset {
            found.push(asset);
            continue;
        }
        let value = attribute.value.as_deref().unwrap_or("");
        if PATH_LIST_ATTRIBUTES.contains(&name) {
            let list = path_list(element, name, value)
                .map_err(|problem| refused(format!("`{}`: {problem}", attribute.name)))?;
            found.push(PathAttribute {
                name,
                path: list,
                asset: None,
            });
            continue;
        }
        let path = unescape(value).ok_or_else(|| {
            refused(format!(
                "`{}` needs a path within the application, as `/favicon.svg`, with no character reference but those of \
                 `&`, `<`, `>` and the quotes",
                attribute.name
            ))
        })?;
        if let Some(problem) = app_path_problem(&path) {
            return Err(refused(format!("`{}`: {problem}", attribute.name)));
        }
        found.push(PathAttribute {
            name,
            path,
            asset: None,
        });
    }
    Ok(found)
}

/// The list of pictures `value` of the attribute `name` of `element` (#1815), as [`PathAttribute::path`] has it: each a
/// path within the application, with its width, `480w`, or its density, `2x`, after it.
fn path_list(element: &Element, name: &str, value: &str) -> Result<String, String> {
    let (goes, on) = match name {
        "imagesrcset" => (element.is("link"), "a <link rel=\"preload\" as=\"image\">"),
        _ => (element.is("img") || element.is("source"), "an <img> or a <source>"),
    };
    if !goes {
        return Err(format!("it goes on {on}"));
    }
    let value = unescape(value).ok_or(
        "it needs a list of paths, as `/a.png 1x, /a2.png 2x`, with no character reference but those of `&`, `<`, `>` and \
         the quotes",
    )?;
    let space = |c: char| c.is_ascii_whitespace();
    let mut list: Vec<String> = Vec::new();
    // The unit and the size of each, `1x` for one without a descriptor.
    let mut sizes: Vec<(char, f64)> = Vec::new();
    let mut rest = value.trim_matches(space);
    while !rest.is_empty() {
        // As a browser reads it: a path runs to a space, and a comma at its end ends the picture.
        let (path, after) = rest.split_at(rest.find(space).unwrap_or(rest.len()));
        let (path, descriptor, after) = match path.strip_suffix(',') {
            Some(path) => (path, "", after),
            None => {
                let (descriptor, after) = after.split_once(',').unwrap_or((after, ""));
                (path, descriptor.trim_matches(space), after)
            }
        };
        if path.ends_with(',') {
            return Err(format!("`{}` has a comma too many", value.escape_debug()));
        }
        if let Some(problem) = app_path_problem(path) {
            return Err(problem);
        }
        let size = size_of(descriptor).ok_or_else(|| {
            format!(
                "`{}` after `{path}` is neither a width, as `480w`, nor a density, as `2x`, above 0",
                descriptor.escape_debug()
            )
        })?;
        if sizes.first().is_some_and(|first| first.0 != size.0) {
            return Err("it has widths and densities: give each picture a width, or each a density".into());
        }
        if sizes.contains(&size) {
            return Err(format!(
                "`{path}` has the {} of another picture",
                if size.0 == 'w' { "width" } else { "density" }
            ));
        }
        sizes.push(size);
        list.push(match descriptor {
            "" => path.to_owned(),
            descriptor => format!("{path} {descriptor}"),
        });
        rest = after.trim_start_matches(space);
    }
    match list.is_empty() {
        true => Err("it names no picture".into()),
        false => Ok(list.join(", ")),
    }
}

/// The unit and the size of a `descriptor` of a picture in a list, `480w` or `1.5x`; `1x` for an empty one.
fn size_of(descriptor: &str) -> Option<(char, f64)> {
    if descriptor.is_empty() {
        return Some(('x', 1.0));
    }
    let unit = descriptor.chars().last().filter(|unit| matches!(unit, 'w' | 'x'))?;
    let number = &descriptor[..descriptor.len() - 1];
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let written = match number.split_once('.') {
        Some((whole, part)) => unit == 'x' && digits(whole) && digits(part),
        None => digits(number),
    };
    let size: f64 = written.then(|| number.parse().ok())??;
    (size > 0.0).then_some((unit, size))
}

/// Why `path` is not a path within the application (#331), with its query and fragment, that stays below the base path
/// it gets in front, if it is not: it starts with one `/`, has no `.` or `..` segment, and holds no space, control
/// character or backslash.
pub fn app_path_problem(path: &str) -> Option<String> {
    let shown = path.escape_debug();
    if !path.starts_with('/') || path.starts_with("//") {
        return Some(format!(
            "`{shown}` is not a path within the application, which starts with one `/`, as `/favicon.svg`"
        ));
    }
    if path.bytes().any(|byte| byte <= b' ' || byte == 0x7f || byte == b'\\') {
        return Some(format!(
            "the path `{shown}` holds a space, a control character or a backslash"
        ));
    }
    let end = path.find(['?', '#']).unwrap_or(path.len());
    path[..end]
        .split('/')
        .any(|segment| matches!(segment.to_ascii_lowercase().replace("%2e", ".").as_str(), "." | ".."))
        .then(|| format!("the path `{shown}` has a `.` or `..` segment"))
}

/// Where the first `bails:` element or attribute among `nodes` and what they hold starts.
fn bails_markup(nodes: &[Node]) -> Option<usize> {
    nodes.iter().find_map(|node| match node {
        Node::Text { .. } => None,
        Node::Element(element) => element_bails_markup(element),
    })
}

/// Where `element`, or what it holds, has `bails:` markup.
fn element_bails_markup(element: &Element) -> Option<usize> {
    if is_bails(&element.name) {
        return Some(element.start);
    }
    element
        .attributes
        .iter()
        .find(|attribute| is_bails(&attribute.name))
        .map(|attribute| attribute.offset)
        .or_else(|| bails_markup(&element.children))
}

/// The name a child of a `<bails:message>` is placed by (#263), and the offset of the attribute that gives it: its
/// `bails:id`, or for a plain element, its `id`; `None` for a child that only previews the template.
fn part_name(element: &Element) -> Result<Option<(String, usize)>, Error> {
    if is_bails(&element.name) && !element.is(CONTAINER) {
        return Ok(None);
    }
    let find = |name: &str| {
        element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
    };
    if let Some(attribute) = find(ID) {
        // Reading the element checks the bails:id.
        return Ok(Some((attribute.value.clone().unwrap_or_default(), attribute.offset)));
    }
    if element.is(CONTAINER) {
        return Ok(None);
    }
    let Some(attribute) = find("id") else {
        return Ok(None);
    };
    let value = attribute.value.as_deref().unwrap_or("");
    if !is_valid_id(value) {
        return Err(Error {
            offset: attribute.offset,
            message: format!(
                "the id `{value}` of a child of a <bails:message> names it in its text, `{{ $name }}`: it must start \
                 with a letter and hold only ASCII letters, digits, `_` and `-`"
            ),
        });
    }
    Ok(Some((value.to_owned(), attribute.offset)))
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

/// Whether `name` is a `bails:message-…` attribute (#242), or `bails:message` alone, which names no attribute.
fn is_message_attribute(name: &str) -> bool {
    name.get(..MESSAGE.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(MESSAGE))
        && matches!(name.as_bytes().get(MESSAGE.len()), None | Some(b'-'))
}

/// Why the attribute `name`, in lowercase, takes no text, with `bails:message-…` (#242) or from the code (#243), if it
/// does not: `None` for one of [`TEXT_ATTRIBUTES`].
pub fn takes_no_text(name: &str) -> Option<String> {
    if TEXT_ATTRIBUTES.contains(&name) {
        return None;
    }
    Some(if name.starts_with("on") {
        format!("a text is never code, and `{name}` holds a script")
    } else if name == "style" {
        "a text is never code, and `style` holds CSS".to_owned()
    } else if name == "srcdoc" {
        "a text is never code, and `srcdoc` holds HTML".to_owned()
    } else if URL_ATTRIBUTES.contains(&name) || name.starts_with("xmlns") {
        format!("a text is never a URL, and `{name}` holds one")
    } else if name.starts_with("data-") {
        format!("a text is never code nor a URL, and a script may take `{name}` for either")
    } else {
        format!("`{name}` takes no text")
    })
}

/// Where a text goes, as the refusal of another attribute says it (#242, #243): `A text goes only into an attribute
/// people read or hear: `title`, …, and `value` on an <input> of type submit, button or reset`.
pub fn where_texts_go() -> String {
    format!(
        "A text goes only into an attribute people read or hear: {}, and `value` on an <input> of type {}",
        TEXT_ATTRIBUTES
            .iter()
            .filter(|admitted| **admitted != "value")
            .map(|admitted| format!("`{admitted}`"))
            .collect::<Vec<_>>()
            .join(", "),
        caption_types()
    )
}

/// The types of [`CAPTION_TYPES`], as a sentence says them: `submit, button or reset`.
pub fn caption_types() -> String {
    match CAPTION_TYPES.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// Whether `element` is an `<input>` whose `type`, written in the template, makes its `value` its caption (#242).
fn is_caption_input(element: &Element) -> bool {
    element.is("input")
        && element.attributes.iter().any(|attribute| {
            attribute.name.eq_ignore_ascii_case("type")
                && attribute
                    .value
                    .as_deref()
                    .is_some_and(|kind| CAPTION_TYPES.iter().any(|caption| kind.eq_ignore_ascii_case(caption)))
        })
}

/// The refusal of `value`, at `offset`, as the key of a text.
fn not_a_key(value: &str, offset: usize) -> Error {
    Error {
        offset,
        message: format!(
            "`{value}` is not the key of a text: a Fluent identifier, which starts with a letter and holds only ASCII \
             letters, digits, `_` and `-`, with an attribute after a `.`"
        ),
    }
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
        pieces(&slot.body)
    }

    fn pieces(body: &[Piece]) -> Vec<String> {
        body.iter()
            .map(|piece| match piece {
                Piece::Text(text) => text.clone(),
                Piece::Slot(slot) => format!("[{}]", slot.id),
                Piece::Message {
                    key,
                    line,
                    column,
                    parts,
                    ..
                } => {
                    let parts: Vec<String> = parts
                        .iter()
                        .map(|part| format!(" ${}={}", part.name, pieces(&part.body).join("|")))
                        .collect();
                    format!("{{{key} at {line}:{column}{}}}", parts.concat())
                }
                Piece::PageAttribute(link) => format!(
                    "{{{}?{}{} class={:?}+{} disabled={} at {}:{}}}",
                    link.page,
                    link.query,
                    match &*link.fragment {
                        "" => String::new(),
                        fragment => format!("#{fragment}"),
                    },
                    link.class,
                    link.current_class,
                    link.current_disabled,
                    link.line,
                    link.column
                ),
                Piece::PathAttribute(attribute) => format!("{{{}=<{}>}}", attribute.name, attribute.path),
                Piece::MessageAttribute(attribute) => message_attribute(attribute),
                Piece::LabelFor(label) => {
                    format!("{{for {} at {}:{}}}", label.target.join(":"), label.line, label.column)
                }
                Piece::LabelText(label) => format!("{{label {}}}", label.target.join(":")),
                Piece::LabelName(name) => {
                    format!(
                        "{{name {}={}}}",
                        name.field.target.join(":"),
                        pieces(&name.body).join("|")
                    )
                }
                Piece::Child => "<child>".to_owned(),
                Piece::Nonce => "{nonce}".to_owned(),
                Piece::Body => "<body>".to_owned(),
                Piece::HeadItems(place) => place.shown(),
                Piece::Enclosure(enclosure) => format!(
                    "<{} {} at {}:{}>{}</>",
                    enclosure
                        .element
                        .as_ref()
                        .map_or("enclosure", |element| element.name.as_str()),
                    enclosure.child.join(":"),
                    enclosure.line,
                    enclosure.column,
                    pieces(&enclosure.body).join("|")
                ),
            })
            .collect()
    }

    fn message_attribute(attribute: &MessageAttribute) -> String {
        format!(
            "{{@{}={} at {}:{}}}",
            attribute.name, attribute.key, attribute.line, attribute.column
        )
    }

    /// The body of a template.
    fn read(source: &str) -> Result<Slot, Error> {
        template(source).map(|template| template.root)
    }

    fn template(source: &str) -> Result<Template, Error> {
        super::read(source, "t.html")
    }

    const KEEP_WHITESPACE_SETTINGS: Settings = Settings {
        whitespace: Whitespace::Keep,
        comments: Comments::Keep,
    };

    /// The body of a template that strips its comments (#322), its white space as `whitespace` says: its texts and ids.
    fn stripped(source: &str, whitespace: Whitespace) -> Vec<String> {
        let settings = Settings {
            whitespace,
            comments: Comments::Strip,
        };
        texts_and_ids(&read_with(source, "t.html", settings).unwrap().root)
    }

    fn refused(source: &str) -> String {
        template(source).expect_err("the template should be refused").message
    }

    #[test]
    fn a_link_to_a_page_keeps_its_class_for_the_mark() {
        let read = |source| pieces(&template(source).unwrap().root.body);
        assert_eq!(
            read(r#"<p><a class="item" id="l" bails:page="orders?tab=a&amp;n=1">Orders</a></p>"#),
            [
                r#"<p><a id="l""#,
                r#"{orders?tab=a&n=1 class=Some("item")+current disabled=false at 1:27}"#,
                ">Orders</a></p>"
            ]
        );
        assert_eq!(
            read(r#"<a bails:page="home" bails:current-class="active on" bails:current-disabled>Home</a>"#),
            ["<a", "{home? class=None+active on disabled=true at 1:4}", ">Home</a>"]
        );
    }

    #[test]
    fn a_malformed_link_to_a_page_is_refused() {
        for (source, why) in [
            (r#"<b bails:page="orders"></b>"#, "goes on an <a>, not on a <b>"),
            (r#"<a bails:page="orders" href="/orders"></a>"#, "has `href`"),
            (
                r#"<a bails:page="orders" bails:href="/orders"></a>"#,
                "has `bails:href`",
            ),
            (
                r#"<a bails:page="orders" aria-current="page"></a>"#,
                "has `aria-current`",
            ),
            (r#"<a bails:page></a>"#, "must be the name"),
            (r#"<a bails:page="/orders"></a>"#, "must be the name"),
            (r##"<a bails:page="orders#"></a>"##, "must be the name"),
            (r##"<a bails:page="orders?a=b#the top"></a>"##, "must be the name"),
            (r##"<a bails:page="#top"></a>"##, "must be the name"),
            (
                r#"<a bails:page="orders" bails:current-class=" "></a>"#,
                "needs a class",
            ),
            (
                r#"<a bails:page="orders" bails:current-disabled="no"></a>"#,
                "takes no value",
            ),
            (
                r#"<a bails:current-class="active" href="/"></a>"#,
                "goes with a bails:page",
            ),
            (r#"<a bails:id="x" bails:page="orders"></a>"#, "is a PageLink"),
            (
                r#"<a bails:enclosure="x" bails:page="orders"><b bails:id="x"></b></a>"#,
                "goes inside the enclosure",
            ),
        ] {
            let message = refused(source);
            assert!(message.contains(why), "{source}: {message}");
        }
        let message = refused(r#"<bails:head><a bails:page="orders"></a></bails:head>"#);
        assert!(message.contains("bails:page"), "{message}");
    }

    #[test]
    fn a_label_marks_the_component_it_names() {
        let read = template(
            r#"<label class="x" bails:for="form:name" id="l">Name</label><form bails:id="form"><input bails:id="name"></form>"#,
        )
        .unwrap()
        .root;
        assert_eq!(pieces(&read.body)[..2], [r#"<label id="l""#, "{for form:name at 1:18}"]);
        // Its class is written with the state of the control.
        let mut labels = Vec::new();
        add_labels(&read.body, &mut labels);
        assert_eq!(labels[0].class.as_deref(), Some("x"));
        let form = read.children().next().unwrap();
        assert!(!form.labelled, "only the component named");
        assert!(form.children().next().unwrap().labelled);

        // At the level of an enclosure's and a message's ids, before or after the component, from a component's element.
        for source in [
            r#"<p bails:enclosure="a"><input bails:id="a"></p><label bails:for="a"></label>"#,
            r#"<bails:message key="k"><input bails:id="a"><b id="l"><i bails:for="a"></i></b></bails:message>"#,
            r#"<input bails:id="a"><label bails:id="b" bails:for="a"></label>"#,
            r#"<p bails:enclosure="b" bails:for="a"><i bails:id="b"></i></p><input bails:id="a">"#,
        ] {
            let read = template(source).unwrap().root;
            assert!(read.children().any(|slot| slot.id == "a" && slot.labelled), "{source}");
        }
    }

    #[test]
    fn a_label_s_text_names_the_field_of_the_closest_bails_for() {
        let read = |source| pieces(&template(source).unwrap().root.body);
        assert_eq!(
            read(
                r#"<label bails:for="a"><b><bails:label>A <!-- x -->&amp; b<bails:message key="k"/></bails:label></b></label><i bails:id="a"></i>"#
            )[2..4],
            ["><b>", "{name a=A &amp; b|{k at 1:57}}"]
        );
        let nested = read(
            r#"<p bails:for="a"><b bails:for="b"><bails:label/></b><bails:label>A</bails:label></p><i bails:id="a"></i><i bails:id="b"></i>"#,
        );
        assert!(nested.contains(&"{name b=}".to_owned()), "{nested:?}");
        assert!(nested.contains(&"{name a=A}".to_owned()), "{nested:?}");
    }

    #[test]
    fn a_label_s_text_out_of_place_or_with_other_markup_is_refused() {
        let outside = "<bails:label> goes inside a label with a bails:for";
        for (source, says) in [
            ("<bails:label>A</bails:label>", outside),
            (
                r#"<label bails:id="l" bails:for="a"><bails:label>A</bails:label></label><i bails:id="a"></i>"#,
                outside,
            ),
            (
                r#"<p bails:for="a"><b bails:id="b"><bails:label>A</bails:label></b></p><i bails:id="a"></i>"#,
                outside,
            ),
            (
                r#"<p bails:for="a"><bails:label key="k"/></p><i bails:id="a"></i>"#,
                "<bails:label> takes no attributes",
            ),
            (
                r#"<p bails:for="a"><bails:label><b>A</b></bails:label></p><i bails:id="a"></i>"#,
                "a <bails:label> holds only text and <bails:message>s",
            ),
            (
                r#"<p bails:for="a"><bails:label>A&eacute;</bails:label></p><i bails:id="a"></i>"#,
                "a <bails:label> names its field in messages too",
            ),
            (
                r#"<p bails:for="a"><bails:label><!--[if IE]>A<![endif]--></bails:label></p><i bails:id="a"></i>"#,
                "a <bails:label> holds no conditional comments",
            ),
            (
                r#"<p bails:for="a"><bails:label><bails:message key="k"><b id="x"></b></bails:message></bails:label></p><i bails:id="a"></i>"#,
                "a <bails:message> in a <bails:label> holds no children",
            ),
        ] {
            let refused = refused(source);
            assert!(refused.starts_with(says), "{source}: {refused}");
        }
    }

    #[test]
    fn a_label_that_names_no_element_is_refused() {
        for (source, says) in [
            (
                r#"<b bails:for="x"></b>"#,
                "bails:for names `x`, but there is no bails:id `x` at its level, which holds none",
            ),
            (
                r#"<b bails:for="f:y"></b><form bails:id="f"><i bails:id="x"></i></form>"#,
                "bails:for names `f:y`, but there is no bails:id `y` in `f`, which holds `x`",
            ),
            (
                r#"<form bails:id="f"><b bails:for="x"></b></form><i bails:id="x"></i>"#,
                "bails:for names `x`, but there is no bails:id `x` at its level, which holds none",
            ),
            (
                r#"<b bails:for="x"></b><bails:container bails:id="x"></bails:container>"#,
                "bails:for names `x`, a <bails:container>, which writes no element to point at",
            ),
            (
                r#"<b bails:for></b>"#,
                "bails:for `` must be a bails:id at its level, or a path through ids, as `address:phone`",
            ),
            (
                r#"<b for="y" bails:for="x"></b>"#,
                "an element has `for` or bails:for, which writes `for`, not both",
            ),
        ] {
            assert_eq!(refused(source), says);
        }
        assert!(
            refused(r#"<bails:head><b bails:for="x"></b></bails:head>"#).starts_with("a <bails:head> holds plain HTML")
        );
    }

    fn head(source: &str) -> Vec<String> {
        template(source)
            .unwrap()
            .head
            .iter()
            .map(|piece| match piece {
                HeadPiece::Style(url) => format!("style {url}"),
                HeadPiece::Script(url) => format!("script {url}"),
                HeadPiece::StylePath(path) => format!("style <{path}>"),
                HeadPiece::ScriptPath(path) => format!("script <{path}>"),
                HeadPiece::Asset { kind, path, .. } => format!("{kind:?} asset {path}"),
                HeadPiece::Markup { body, line, column, .. } => format!("{line}:{column} {}", pieces(body).join("|")),
            })
            .collect()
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
    fn a_border_is_what_its_element_holds_around_its_body() {
        let border = super::read(
            "<html><body><bails:border><h2 bails:id=\"title\">T</h2><div><bails:body/></div></bails:border></body></html>",
            "t.html",
        )
        .unwrap();
        assert!(border.border);
        assert_eq!(texts_and_ids(&border.root), ["[title]", "<div>", "<body>", "</div>"]);
        assert!(!super::read("<p>x</p>", "t.html").unwrap().border);
    }

    #[test]
    fn bad_borders_are_refused() {
        for (source, message) in [
            (
                "<bails:border><p>x</p></bails:border>",
                "<bails:border> holds no <bails:body/>",
            ),
            ("<p><bails:body/></p>", "<bails:body/> goes inside a <bails:border>"),
            (
                "<bails:border><bails:body/><p bails:id=\"a\"><bails:body/></p></bails:border>",
                "<bails:body/> cannot be inside an element with a bails:id",
            ),
            (
                "<bails:border><p bails:enclosure><b bails:id=\"a\"></b><bails:body/></p></bails:border>",
                "<bails:body/> cannot be inside an enclosure",
            ),
            (
                "<bails:border><bails:body/><bails:body/></bails:border>",
                "a <bails:border> holds one <bails:body/>; the first is at line 1, column 15",
            ),
            (
                "<bails:border><bails:body>x</bails:body></bails:border>",
                "<bails:body/> holds nothing",
            ),
            (
                "<bails:border><bails:body class=\"x\"/></bails:border>",
                "<bails:body/> takes no attributes",
            ),
            (
                "<bails:border class=\"x\"><bails:body/></bails:border>",
                "<bails:border> takes no attributes",
            ),
            (
                "<bails:border><bails:body/><bails:child/></bails:border>",
                "<bails:child/> cannot be inside a <bails:border>",
            ),
            (
                "<bails:border><bails:body/><bails:fragment name=\"f\"><bails:body/></bails:fragment></bails:border>",
                "<bails:body/> goes inside a <bails:border>, outside its <bails:fragment>s",
            ),
            (
                "<bails:panel></bails:panel><bails:border><bails:body/></bails:border>",
                "a template holds a <bails:border> or a <bails:panel>, not both",
            ),
            (
                "<bails:border><bails:body/></bails:border><bails:border><bails:body/></bails:border>",
                "a template holds at most one <bails:border>",
            ),
        ] {
            let refused = refused(source);
            assert!(refused.starts_with(message), "{source}: {refused}");
        }
    }

    #[test]
    fn removed_markup_is_dropped_with_all_it_holds() {
        let template = read(
            "<bails:head><link rel=\"stylesheet\" href=\"/a.css\"><bails:remove><link rel=\"stylesheet\" \
             href=\"preview.css\"></bails:remove></bails:head><ul><li bails:id=\"row\">1</li><BAILS:REMOVE>\
             <li bails:id=\"row\">2</li><li bails:id=\"9\" bails:foo><bails:panel></bails:panel></li></BAILS:REMOVE>\
             </ul><p bails:id=\"p\">a<bails:remove>b</bails:remove>c</p><bails:remove/>",
        )
        .unwrap();

        assert_eq!(texts_and_ids(&template), ["<ul>", "[row]", "</ul>", "[p]"]);
        assert_eq!(texts_and_ids(template.children().nth(1).unwrap()), ["ac"]);

        let head = super::read(
            "<bails:head><bails:remove><link rel=\"stylesheet\" href=\"/p.css\"></bails:remove></bails:head>",
            "t.html",
        )
        .unwrap()
        .head;
        assert!(head.is_empty(), "{head:?}");
    }

    #[test]
    fn bad_removed_markup_is_refused_where_it_is() {
        let error = |source: &str| {
            let error = super::read(source, "t.html").unwrap_err();
            (html::line_column(source, error.offset), error.message)
        };
        assert_eq!(
            error("<p>x</p>\n <bails:remove><b>y</b>"),
            ((2, 2), "<bails:remove> is never closed".to_owned())
        );
        assert_eq!(
            error("<div>\n<bails:remove><b>y</b></div>"),
            (
                (2, 23),
                "</div> closes <bails:remove> of line 2, column 1: close it first".to_owned()
            )
        );
        assert_eq!(
            error("<bails:remove>\n<p><bails:remove></bails:remove></p></bails:remove>"),
            (
                (2, 4),
                "<bails:remove> cannot be inside another <bails:remove>; the outer one is at line 1, column 1"
                    .to_owned()
            )
        );
        assert_eq!(
            error("<bails:remove class=\"x\"></bails:remove>"),
            ((1, 15), "<bails:remove> takes no attributes".to_owned())
        );
        assert_eq!(
            error("<title>a<bails:remove>b</bails:remove></title>"),
            (
                (1, 9),
                "<bails:remove> cannot be inside a <title>, whose content is text: put it around the element"
                    .to_owned()
            )
        );
    }

    #[test]
    fn head_items_mark_where_the_page_writes_them() {
        let page = "<html><head><bails:head-items/><style></style></head><body bails:id=\"page\">\
                    <bails:head-items place=\"scripts\"></bails:head-items></body></html>";
        let template = template(page).unwrap();
        let places: Vec<String> = head_places(&template.root.body)
            .into_iter()
            .map(|place| format!("{} {}:{}", place.shown(), place.line, place.column))
            .collect();
        assert_eq!(
            places,
            ["<bails:head-items/> 1:13", "<bails:head-items place=\"scripts\"/> 1:76"]
        );
    }

    #[test]
    fn bad_head_items_are_refused() {
        for (source, message) in [
            (
                "<head><bails:head-items/> <bails:head-items/></head>",
                "a page holds at most one <bails:head-items/>; the first is at line 1, column 7",
            ),
            (
                "<bails:head-items place=\"a\"/><p><bails:head-items place=\"a\"/></p>",
                "a page holds at most one <bails:head-items place=\"a\"/>; the first is at line 1, column 1",
            ),
            (
                "<body><bails:head-items/></body>",
                "<bails:head-items/> goes inside the <head>",
            ),
            (
                "<head><bails:head-items>x</bails:head-items></head>",
                "<bails:head-items/> holds nothing",
            ),
            (
                "<bails:head-items place=\"1\"/>",
                "the place `1` must start with a letter",
            ),
            ("<bails:head-items place/>", "the place `` must start with a letter"),
            (
                "<bails:head-items name=\"a\"/>",
                "<bails:head-items/> takes only `place`, not `name`",
            ),
            (
                "<div bails:id=\"x\"><bails:head-items place=\"a\"/></div>",
                "<bails:head-items/> cannot be inside an element with a bails:id",
            ),
            (
                "<bails:panel><bails:head-items place=\"a\"/></bails:panel>",
                "<bails:head-items/> cannot be inside a <bails:panel>",
            ),
            (
                "<bails:border><bails:head-items place=\"a\"/><bails:body/></bails:border>",
                "<bails:head-items/> cannot be inside a <bails:border>",
            ),
            (
                "<bails:fragment name=\"f\"><bails:head-items place=\"a\"/></bails:fragment>",
                "<bails:head-items/> cannot be inside a <bails:fragment>",
            ),
            (
                "<bails:enclosure><bails:head-items place=\"a\"/><i bails:id=\"x\"></i></bails:enclosure>",
                "<bails:head-items/> cannot be inside an enclosure",
            ),
        ] {
            let refused = refused(source);
            assert!(refused.starts_with(message), "{source}: {refused}");
        }
    }

    #[test]
    fn bad_bails_markup_is_refused() {
        assert!(refused(r#"<b bails:id="9a"></b>"#).starts_with("bails:id `9a` must start with a letter"));
        assert!(refused(r#"<b bails:id="a:b"></b>"#).starts_with("bails:id `a:b` must start"));
        assert!(refused(r#"<b bails:id></b>"#).starts_with("bails:id `` must start"));
        assert!(refused(r#"<b bails:foo="x"></b>"#).starts_with("unknown attribute `bails:foo`"));
        assert_eq!(
            refused(r#"<bails:thing></bails:thing>"#),
            "unknown element <bails:thing>: Bails knows <bails:container>, <bails:message>, <bails:panel>, \
             <bails:extend>, <bails:child>, <bails:border>, <bails:body>, <bails:head>, \
             <bails:head-items>, <bails:fragment>, <bails:enclosure>, <bails:label> and <bails:remove>"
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
            r#"<bails:message key="a">Hi <b bails:enclosure="name"></b></bails:message>"#,
            r#"<bails:message key="a"><p><bails:message key="b"/></p></bails:message>"#,
            r#"<bails:message key="a"><bails:container></bails:container></bails:message>"#,
        ] {
            assert!(
                refused(holding).starts_with("a <bails:message> is replaced by its text"),
                "{holding}"
            );
        }
    }

    #[test]
    fn a_message_holds_the_children_its_text_places() {
        let template = read(
            "<p bails:id=\"p\"><bails:message key=\"see\">Also <a bails:id=\"link\">x</a>, \
             <i>preview</i> <a id=\"docs\" href=\"/d\"><bails:message key=\"d\"/></a> \
             <bails:container bails:id=\"c\"><b bails:id=\"in\"></b></bails:container></bails:message>\
             <b bails:id=\"after\"></b></p>",
        )
        .unwrap();

        let p = template.children().next().unwrap();
        assert_eq!(
            texts_and_ids(p),
            [
                "{see at 1:17 $link=[link] $docs=<a id=\"docs\" href=\"/d\">|{d at 1:111}|</a> $c=[c]}",
                "[after]"
            ]
        );
        // Its children are components of the message's parent.
        let ids: Vec<&str> = p.children().map(|slot| slot.id.as_str()).collect();
        assert_eq!(ids, ["link", "c", "after"]);
        assert!(template.has_messages());
    }

    #[test]
    fn bad_message_children_are_refused() {
        assert_eq!(
            refused(r#"<bails:message key="a"><b bails:id="x"></b><i id="x"></i></bails:message>"#),
            "a <bails:message> holds `x` twice: its text places each child once"
        );
        assert_eq!(
            refused(r#"<b bails:id="x"></b><bails:message key="a"><i bails:id="x"></i></bails:message>"#)
                .split(';')
                .next()
                .unwrap(),
            "bails:id `x` appears twice at the same level"
        );
        assert!(
            refused(r#"<bails:message key="a"><i id="no good"></i></bails:message>"#)
                .starts_with("the id `no good` of a child of a <bails:message> names it in its text"),
        );
        assert_eq!(
            refused(r#"<head><bails:head><bails:message key="a"><i id="x"></i></bails:message></bails:head></head>"#),
            "a <bails:message> in a <bails:head> holds no children its text places"
        );
    }

    #[test]
    fn a_message_attribute_is_written_after_the_attributes_of_a_plain_element() {
        let template = read(
            "<p><input type=\"search\" bails:message-placeholder=\"search-hint\" class=\"q\" \
             BAILS:MESSAGE-Title=\"search.title\"></p>\n\
             <img src=\"a.png\" bails:message-alt=\"logo\" />\
             <style bails:message-title=\"sheet\">p{}</style>\
             <pre bails:keep-whitespace bails:message-title=\"code\"> a </pre>",
        )
        .unwrap();

        assert_eq!(
            texts_and_ids(&template),
            [
                "<p><input type=\"search\" class=\"q\"",
                "{@placeholder=search-hint at 1:25}",
                "{@title=search.title at 1:75}",
                "></p>\n<img src=\"a.png\" ",
                "{@alt=logo at 2:18}",
                "/><style",
                "{nonce}",
                "{@title=sheet at 2:52}",
                ">p{}</style><pre",
                "{@title=code at 2:118}",
                "> a </pre>",
            ]
        );
        assert!(template.has_messages());
    }

    #[test]
    fn the_element_of_a_component_or_an_enclosure_holds_its_message_attributes_apart() {
        let template = read(
            "<form bails:id=\"f\"><input type=\"submit\" bails:id=\"save\" bails:message-value=\"save\" \
             bails:message-title=\"save.title\"></form>\
             <p bails:enclosure=\"n\" bails:message-title=\"note\"><b bails:id=\"n\"></b></p>",
        )
        .unwrap();

        let form = template.children().next().unwrap();
        assert!(form.element.as_ref().unwrap().messages.is_empty());
        assert!(form.has_messages());
        let save = form.children().next().unwrap().element.as_ref().unwrap();
        assert_eq!(
            save.attributes,
            [
                ("type".into(), Some("submit".into())),
                ("bails:id".into(), Some("save".into()))
            ]
        );
        assert_eq!(
            save.messages.iter().map(message_attribute).collect::<Vec<_>>(),
            ["{@value=save at 1:57}", "{@title=save.title at 1:84}"]
        );
        let Some(Piece::Enclosure(enclosure)) = template.body.last() else {
            panic!("an enclosure: {:?}", template.body);
        };
        let element = enclosure.element.as_ref().unwrap();
        assert_eq!(element.attributes, [("bails:enclosure".into(), Some("n".into()))]);
        assert_eq!(
            element.messages.iter().map(message_attribute).collect::<Vec<_>>(),
            ["{@title=note at 1:147}"]
        );
        // A template whose only texts are in the attributes of its components has texts, for `Texts::check`.
        assert!(
            read(r#"<b bails:id="b" bails:message-title="t"></b>"#)
                .unwrap()
                .has_messages()
        );
        assert!(read(r#"<b bails:message-title="t"></b>"#).unwrap().has_messages());
    }

    #[test]
    fn a_path_within_the_application_is_held_apart_from_the_attributes_written_as_they_are() {
        let root = read(
            "<a BAILS:HREF=\"/a?x=1&amp;y=2\" class=\"a\">A</a><img bails:id=\"i\" alt=\"I\" bails:src='/i.png'>\
             <p bails:enclosure=\"n\" bails:href=\"/n\"><b bails:id=\"n\"></b></p>",
        )
        .unwrap();
        assert_eq!(
            pieces(&root.body[..3]),
            ["<a class=\"a\"", "{href=</a?x=1&y=2>}", ">A</a>"]
        );
        let Piece::Slot(image) = &root.body[3] else { panic!() };
        let image = image.element.as_ref().unwrap();
        assert_eq!((image.paths[0].name, image.paths[0].path.as_str()), ("src", "/i.png"));
        assert!(!image.attributes.iter().any(|(name, _)| name.ends_with("src")));
        let Piece::Enclosure(enclosure) = &root.body[4] else {
            panic!()
        };
        assert_eq!(enclosure.element.as_ref().unwrap().paths[0].path, "/n");

        assert_eq!(
            head(
                "<bails:head><link rel=\"stylesheet\" bails:href=\"/a.css\">\
                 <script type=\"module\" bails:src=\"/a.js\"></script>\
                 <link rel=\"icon\" bails:href=\"/a.svg\"></bails:head>"
            ),
            [
                "style </a.css>",
                "script </a.js>",
                "1:105 <link rel=\"icon\"|{href=</a.svg>}|>"
            ]
        );
    }

    #[test]
    fn a_path_that_would_leave_the_base_path_is_refused() {
        for bad in [
            "",
            "a.css",
            "./a.css",
            "https://example.com/",
            "//example.com/",
            "/\\example.com/",
            "/a b",
            "/../a",
            "/a/./b",
            "/a/%2E%2e",
            "/a&sol;b",
        ] {
            assert!(read(&format!("<a bails:href=\"{bad}\">A</a>")).is_err(), "{bad:?}");
        }
        for good in ["/", "/a..b", "/a?next=../b", "/a#./b"] {
            assert!(read(&format!("<a bails:href=\"{good}\">A</a>")).is_ok(), "{good:?}");
        }
        assert_eq!(
            refused(r#"<a HREF="/b" bails:href="/a">A</a>"#),
            "<a> writes `HREF` itself and gets it from `bails:href` too: keep one"
        );
    }

    #[test]
    fn a_text_goes_only_into_an_attribute_people_read_or_hear() {
        let why = |source: &str| {
            let message = refused(source);
            let (why, list) = message
                .split_once(". A text goes only into an attribute people read or hear: ")
                .unwrap_or_else(|| panic!("{source}: {message}"));
            assert!(list.starts_with("`title`, `alt`, `placeholder`"), "{list}");
            assert!(
                list.ends_with("and `value` on an <input> of type submit, button or reset"),
                "{list}"
            );
            why.to_owned()
        };
        assert_eq!(
            why(r#"<button bails:message-onclick="go">Go</button>"#),
            "`bails:message-onclick` is refused: a text is never code, and `onclick` holds a script"
        );
        assert_eq!(
            why(r#"<b bails:message-ONLOAD="go"></b>"#),
            "`bails:message-ONLOAD` is refused: a text is never code, and `onload` holds a script"
        );
        assert_eq!(
            why(r#"<a bails:message-href="home">Home</a>"#),
            "`bails:message-href` is refused: a text is never a URL, and `href` holds one"
        );
        assert_eq!(
            why(r#"<form bails:message-action="send"></form>"#),
            "`bails:message-action` is refused: a text is never a URL, and `action` holds one"
        );
        assert_eq!(
            why(r#"<button bails:message-formaction="send"></button>"#),
            "`bails:message-formaction` is refused: a text is never a URL, and `formaction` holds one"
        );
        assert_eq!(
            why(r#"<img bails:message-src="logo">"#),
            "`bails:message-src` is refused: a text is never a URL, and `src` holds one"
        );
        assert_eq!(
            why(r#"<p bails:message-style="look"></p>"#),
            "`bails:message-style` is refused: a text is never code, and `style` holds CSS"
        );
        assert_eq!(
            why(r#"<iframe bails:message-srcdoc="page"></iframe>"#),
            "`bails:message-srcdoc` is refused: a text is never code, and `srcdoc` holds HTML"
        );
        assert_eq!(
            why(r#"<p bails:message-data-x="x"></p>"#),
            "`bails:message-data-x` is refused: a text is never code nor a URL, and a script may take `data-x` for \
             either"
        );
        for name in ["class", "id", "name", "type", "lang", "content"] {
            assert_eq!(
                why(&format!(r#"<meta bails:message-{name}="x">"#)),
                format!("`bails:message-{name}` is refused: `{name}` takes no text")
            );
        }
    }

    #[test]
    fn bad_message_attributes_are_refused() {
        for (source, message) in [
            (
                r#"<input bails:message="placeholder:hint">"#,
                "`bails:message` names no attribute: a text goes into the attribute a `bails:message-…` names, one \
                 each, as `bails:message-placeholder=\"search-hint\" bails:message-title=\"search-title\"`",
            ),
            (
                r#"<input bails:message-="hint">"#,
                "`bails:message-` names no attribute: a text goes into the attribute a `bails:message-…` names, one \
                 each, as `bails:message-placeholder=\"search-hint\" bails:message-title=\"search-title\"`",
            ),
            (
                r#"<input placeholder="Search" bails:message-placeholder="hint">"#,
                "<input> writes `placeholder` itself and gets it from the text of `bails:message-placeholder` too: \
                 keep one",
            ),
            (
                r#"<b bails:id="b" bails:message-title="t" TITLE="x"></b>"#,
                "<b> writes `TITLE` itself and gets it from the text of `bails:message-title` too: keep one",
            ),
            (
                r#"<b bails:message-title="t" bails:message-TITLE="u"></b>"#,
                "the attribute `bails:message-TITLE` appears twice in <b>",
            ),
            (
                r#"<bails:container bails:id="c" bails:message-title="t"></bails:container>"#,
                "<bails:container> takes only bails:id: it writes no element to put attributes on",
            ),
            (
                r#"<bails:enclosure child="b" bails:message-title="t"><b bails:id="b"></b></bails:enclosure>"#,
                "<bails:enclosure> takes only `child`, not `bails:message-title`",
            ),
            (
                r#"<bails:message key="k"><b bails:message-title="t"></b></bails:message>"#,
                "a <bails:message> is replaced by its text: what it holds only previews the template, but for its \
                 children with a bails:id or an id, which its text places; this one cannot be a <bails:…> element nor \
                 hold one",
            ),
            (
                r#"<html><bails:head><meta name="x" bails:message-title="t"></bails:head></html>"#,
                "a <bails:head> holds plain HTML and <bails:message>s, not `bails:message-title`",
            ),
        ] {
            assert_eq!(refused(source), message, "{source}");
        }
        for bad in ["", "2nd", "a.b.c", "a:b"] {
            let message = refused(&format!(r#"<input bails:message-title="{bad}">"#));
            assert!(
                message.starts_with(&format!("`{bad}` is not the key of a text")),
                "{bad}: {message}"
            );
        }
        assert!(refused(r#"<input bails:message-title>"#).starts_with("`` is not the key of a text"));
    }

    #[test]
    fn a_value_takes_a_text_only_as_the_caption_of_an_input_button() {
        for kind in ["submit", "button", "RESET"] {
            let template = read(&format!(r#"<input type="{kind}" bails:message-value="go">"#)).unwrap();
            assert_eq!(
                texts_and_ids(&template)[1],
                format!("{{@value=go at 1:{}}}", 16 + kind.len())
            );
        }
        for source in [
            r#"<input type="text" bails:message-value="go">"#,
            r#"<input bails:message-value="go">"#,
            r#"<input type bails:message-value="go">"#,
            r#"<button type="submit" bails:message-value="go"></button>"#,
            r#"<option bails:message-value="go"></option>"#,
            r#"<input bails:id="q" bails:message-value="go">"#,
        ] {
            assert_eq!(
                refused(source),
                "`bails:message-value` goes only on an <input> whose `type` is submit, button or reset, written in the \
                 template: its value is its caption; a field's value is what it holds, never a text",
                "{source}"
            );
        }
    }

    #[test]
    fn a_template_that_extends_a_layout_is_what_its_bails_extend_holds() {
        let template = template(
            "<html><bails:head><title>Home</title></bails:head><body>\n\
             <bails:extend layout=\"../layout.html\"><h1 bails:id=\"title\">Hi</h1></bails:extend></body></html>",
        )
        .unwrap();

        assert_eq!(
            template.layout.as_ref().map(|(path, _)| path.as_str()),
            Some("../layout.html")
        );
        assert_eq!(texts_and_ids(&template.root), ["[title]"]);
        assert_eq!(template.root.children().next().unwrap().label.as_ref(), "t.html");
        assert_eq!(template.child, None);
    }

    #[test]
    fn a_layout_marks_where_the_content_goes_with_bails_child() {
        let template = template(
            "<body><nav bails:id=\"menu\"></nav><main><bails:child/></main>\n<bails:child></bails:child></body>",
        )
        .unwrap_err();
        assert_eq!(
            template.message,
            "a template holds at most one <bails:child/>; the first is at line 1, column 40"
        );

        let layout = super::read(
            "<body><nav bails:id=\"menu\"></nav><main><bails:child/></main></body>",
            "l.html",
        )
        .unwrap();
        assert_eq!(
            texts_and_ids(&layout.root),
            ["<body>", "[menu]", "<main>", "<child>", "</main></body>"]
        );
        assert_eq!(layout.child, Some(39));
        assert_eq!(layout.root.children().count(), 1, "the child is not a slot");
    }

    #[test]
    fn bad_extends_and_children_are_refused() {
        assert_eq!(
            refused("<bails:extend></bails:extend>"),
            "<bails:extend> needs the `layout` it extends: the path of the layout's file, next to this one"
        );
        assert_eq!(
            refused("<bails:extend layout=\"\"></bails:extend>"),
            "<bails:extend> needs the `layout` it extends: the path of the layout's file, next to this one"
        );
        assert_eq!(
            refused("<bails:extend layout=\"l.html\" class=\"x\"></bails:extend>"),
            "<bails:extend> takes only `layout`, not `class`"
        );
        assert_eq!(
            refused("<bails:extend layout=\"a.html\"></bails:extend><bails:extend layout=\"b.html\"></bails:extend>"),
            "a template holds at most one <bails:extend>"
        );
        assert!(
            refused("<bails:panel></bails:panel><bails:extend layout=\"l.html\"></bails:extend>")
                .starts_with("a template holds a <bails:panel> or a <bails:extend>, not both")
        );
        assert!(
            refused("<div bails:id=\"wrap\"><bails:child/></div>")
                .starts_with("<bails:child/> cannot be inside an element with a bails:id")
        );
        assert_eq!(
            refused("<bails:child class=\"x\"/>"),
            "<bails:child/> takes no attributes"
        );
        assert!(refused("<bails:child>x</bails:child>").starts_with("<bails:child/> holds nothing"));
    }

    #[test]
    fn a_head_is_read_wherever_it_is_with_its_style_sheets_and_modules_apart() {
        let source = "<html><head><bails:head>\n\
            <title><bails:message key=\"title\">Home</bails:message> · Shop</title>\n\
            <link rel=\"stylesheet\" href=\"/shop.css?v=1&amp;x=2\">\n\
            <meta name=\"description\" content=\"A shop\">\n\
            <link rel=\"stylesheet\" href=\"/print.css\" media=\"print\">\n\
            <script type=\"module\" src=\"/shop.js\"></script>\n\
            </bails:head></head><body><bails:panel><b bails:id=\"x\"></b>\
            <bails:head><link rel=\"stylesheet\" href=\"/panel.css\"></bails:head></bails:panel></body></html>";

        assert_eq!(
            head(source),
            [
                "2:1 <title>|{title at 2:8}| · Shop</title>",
                "style /shop.css?v=1&x=2",
                "4:1 <meta name=\"description\" content=\"A shop\">\n<link rel=\"stylesheet\" href=\"/print.css\" media=\"print\">",
                "script /shop.js",
                "style /panel.css",
            ]
        );
        assert_eq!(
            texts_and_ids(&read(source).unwrap()),
            ["[x]"],
            "the heads are not in the body"
        );
        assert!(head("<p>x</p>").is_empty());
        assert_eq!(head("<bails:head> </bails:head>"), Vec::<String>::new());
        assert_eq!(
            head("<bails:head><link rel=\"stylesheet\" href=\"/a&eacute;.css\"></bails:head>"),
            ["1:13 <link rel=\"stylesheet\" href=\"/a&eacute;.css\">"],
            "a reference it does not know keeps the element as markup"
        );
    }

    #[test]
    fn plain_scripts_and_styles_get_the_nonce_and_write_none_of_their_own() {
        let template = read(
            "<STYLE media=\"print\">p > b {}</STYLE><script>if (a < b) {}</script><script src=\"/a.js\"/>\
             <p><svg><style>circle {}</style></svg></p><b bails:id=\"x\"></b>",
        )
        .unwrap();
        assert_eq!(
            texts_and_ids(&template),
            [
                "<STYLE media=\"print\"",
                "{nonce}",
                ">p > b {}</STYLE><script",
                "{nonce}",
                ">if (a < b) {}</script><script src=\"/a.js\"",
                "{nonce}",
                "/><p><svg><style",
                "{nonce}",
                ">circle {}</style></svg></p>",
                "[x]",
            ]
        );
        assert_eq!(
            head(
                "<bails:head><title>x</title><style>a {}</style><script type=\"module\" src=\"/m.js\"></script>\
                  <script src=\"/classic.js\"></script></bails:head>"
            ),
            [
                "1:13 <title>x</title><style|{nonce}|>a {}</style>",
                "script /m.js",
                "1:91 <script src=\"/classic.js\"|{nonce}|></script>",
            ]
        );

        for source in [
            "<script nonce=\"abc\">x()</script>",
            "<style NONCE>a {}</style>",
            "<script bails:id=\"s\" nonce=\"abc\"></script>",
            "<bails:head><style nonce=\"x\"></style></bails:head>",
        ] {
            assert!(refused(source).starts_with("a template writes no nonce"), "{source}");
        }
        let element = read("<script bails:id=\"s\" src=\"/a.js\"></script>").unwrap();
        assert_eq!(
            texts_and_ids(&element),
            ["[s]"],
            "a component's own element gets none by itself"
        );
    }

    #[test]
    fn bad_heads_are_refused() {
        assert!(
            refused("<div bails:id=\"a\"><bails:head></bails:head></div>")
                .starts_with("a <bails:head> cannot be inside an element with a bails:id")
        );
        assert!(
            refused("<bails:head><bails:head></bails:head></bails:head>")
                .starts_with("a <bails:head> holds plain HTML and <bails:message>s, not <bails:head>")
        );
        assert_eq!(
            refused("<bails:head><b bails:id=\"x\"></b></bails:head>"),
            "a <bails:head> holds plain HTML and <bails:message>s, not `bails:id`"
        );
        assert_eq!(
            refused("<bails:head id=\"x\"></bails:head>"),
            "<bails:head> takes no attributes"
        );
        assert!(
            refused("<bails:message key=\"a\"><bails:head></bails:head></bails:message>")
                .starts_with("a <bails:head> cannot be inside a <bails:message>")
        );
    }

    #[test]
    fn a_head_asks_for_the_files_next_to_the_template_with_bails_asset() {
        assert_eq!(
            head(
                "<bails:head><link rel=\"stylesheet\" bails:asset=\"cart.css\">\n\
                 <script type=\"module\" bails:asset=\"js/cart.js\"></script></bails:head>"
            ),
            ["Style asset cart.css", "Script asset js/cart.js"]
        );
    }

    #[test]
    fn bad_head_assets_are_refused() {
        let misplaced = "`bails:asset` goes on a plain <link rel=\"stylesheet\"> or <script type=\"module\"></script>, \
                         with no other attribute";
        for source in [
            "<bails:head><link rel=\"stylesheet\" media=\"print\" bails:asset=\"a.css\"></bails:head>",
            "<bails:head><link rel=\"stylesheet\" href=\"/a.css\" bails:asset=\"a.css\"></bails:head>",
            "<bails:head><script bails:asset=\"a.js\"></script></bails:head>",
        ] {
            assert_eq!(refused(source), misplaced, "{source}");
        }
        assert!(
            refused("<bails:head><link rel=\"stylesheet\" bails:asset=\"../a.css\"></bails:head>")
                .starts_with("`../a.css` is not a path below the folder of this file")
        );
    }

    #[test]
    fn a_list_of_pictures_is_read_and_a_wrong_one_refused() {
        for (source, list) in [
            ("<img bails:srcset=\"/a.png 1x, /a2.png 2x\">", "/a.png 1x, /a2.png 2x"),
            (
                "<img bails:srcset=\" /a.png,\n /a2.png   1.5x , \">",
                "/a.png, /a2.png 1.5x",
            ),
            (
                "<source bails:srcset=\"/a,b.png?c=1&amp;d 480w,/b.png 960w\">",
                "/a,b.png?c=1&d 480w, /b.png 960w",
            ),
            (
                "<bails:head><link rel=\"preload\" as=\"image\" bails:imagesrcset=\"/a.png\"></bails:head>",
                "/a.png",
            ),
        ] {
            let mut found = Vec::new();
            template(source)
                .unwrap()
                .visit_paths(&mut |path| {
                    found.push(path.path.clone());
                    Ok::<_, ()>(())
                })
                .unwrap();
            assert_eq!(found, [list], "{source}");
        }
        for (list, problem) in [
            ("", "needs a list of paths"),
            (" ", "it names no picture"),
            ("a.png 1x", "`a.png` is not a path within the application"),
            ("/a.png 1x, https://example.com/a.png 2x", "is not a path within"),
            ("/a.png 1x, /../b.png 2x", "`.` or `..` segment"),
            ("/a.png,, /b.png 2x", "a comma too many"),
            ("/a.png 1x,, /b.png 2x", "is not a path within"),
            ("/a.png 2", "neither a width"),
            ("/a.png 0x", "neither a width"),
            ("/a.png 1.5w", "neither a width"),
            ("/a.png 100w 50h", "neither a width"),
            ("/a.png é", "neither a width"),
            ("/a.png 100w, /b.png 2x", "widths and densities"),
            ("/a.png, /b.png 1x", "`/b.png` has the density of another picture"),
        ] {
            let message = refused(&format!("<img bails:srcset=\"{list}\">"));
            assert!(message.contains(problem), "{list}: {message}");
        }
        assert!(refused("<video bails:srcset=\"/a.png\"></video>").contains("goes on an <img> or a <source>"));
        assert!(refused("<img bails:imagesrcset=\"/a.png\">").contains("goes on a <link"));
        assert!(refused("<img srcset=\"/a.png\" bails:srcset=\"/a.png\">").contains("writes `srcset` itself"));
    }

    #[test]
    fn an_element_names_a_file_next_to_the_template_with_bails_asset() {
        for (source, name) in [
            ("<img alt=\"\" bails:asset=\"img/a.png\">", "src"),
            (
                "<picture><source media=\"print\" bails:asset=\"a.avif\"></picture>",
                "srcset",
            ),
            ("<video><source bails:asset=\"a.mp4\"></video>", "src"),
            ("<video bails:asset-poster=\"a.jpg\"></video>", "poster"),
            ("<audio bails:asset=\"a.mp3\"></audio>", "src"),
            ("<video><track bails:asset=\"a.vtt\"></video>", "src"),
            ("<a bails:asset=\"terms.pdf\">Terms</a>", "href"),
            (
                "<b bails:id=\"x\"><img bails:id=\"y\" bails:asset=\"a.png\"></b>",
                "src",
            ),
            (
                "<p bails:enclosure=\"x\"><img bails:asset=\"a.png\"><b bails:id=\"x\"></b></p>",
                "src",
            ),
            (
                "<bails:fragment name=\"f\"><img bails:asset=\"a.png\"></bails:fragment>",
                "src",
            ),
            (
                "<bails:head><link rel=\"icon\" bails:asset=\"a.svg\"></bails:head>",
                "href",
            ),
            (
                "<bails:head><link rel=\"preload\" as=\"font\" crossorigin bails:asset=\"a.woff2\"></bails:head>",
                "href",
            ),
        ] {
            let mut found = Vec::new();
            template(source)
                .unwrap()
                .visit_paths(&mut |path| {
                    found.push((path.name, path.asset.is_some()));
                    Ok::<_, ()>(())
                })
                .unwrap();
            assert_eq!(found, [(name, true)], "{source}");
        }
        for (source, problem) in [
            ("<img src=\"a.png\" bails:asset=\"a.png\">", "writes `src` itself"),
            (
                "<img bails:src=\"/a.png\" bails:asset=\"a.png\">",
                "from another attribute too",
            ),
            ("<img bails:asset=\"../a.png\">", "is not a path below"),
            ("<img bails:asset=\"a.what\">", "knows no content type for `a.what`"),
            ("<img bails:asset-poster=\"a.png\">", "goes on a <video>"),
            ("<p bails:asset=\"a.png\"></p>", "`bails:asset` goes on an <img>"),
            (
                "<link rel=\"stylesheet\" bails:asset=\"a.css\">",
                "`bails:asset` goes on an <img>",
            ),
        ] {
            let message = refused(source);
            assert!(message.contains(problem), "{source}: {message}");
        }
    }

    fn fragments(source: &str) -> Vec<(String, usize, usize, Vec<String>)> {
        template(source)
            .unwrap()
            .fragments
            .iter()
            .map(|fragment| {
                (
                    fragment.name.clone(),
                    fragment.root.line,
                    fragment.root.column,
                    texts_and_ids(&fragment.root),
                )
            })
            .collect()
    }

    #[test]
    fn a_fragment_is_read_apart_wherever_it_is_and_not_rendered_where_it_is_written() {
        let source = "<html><body><bails:panel><table><tr bails:id=\"row\"></tr></table>\n\
            <bails:fragment name=\"show\"><td bails:id=\"name\">Ana</td><td><a bails:id=\"edit\">Edit</a></td></bails:fragment>\n\
            </bails:panel>\n\
            <bails:fragment name=\"edit\"><td><form bails:id=\"row\"><input bails:id=\"name\">\
            <bails:message key=\"save\"/></form></td></bails:fragment></body></html>";

        assert_eq!(
            texts_and_ids(&read(source).unwrap()),
            ["<table>", "[row]", "</table>\n\n"],
            "the fragments are not in the body"
        );
        assert_eq!(
            fragments(source),
            [
                (
                    "show".to_owned(),
                    2,
                    1,
                    vec![
                        "[name]".to_owned(),
                        "<td>".to_owned(),
                        "[edit]".to_owned(),
                        "</td>".to_owned()
                    ]
                ),
                (
                    "edit".to_owned(),
                    4,
                    1,
                    vec!["<td>".to_owned(), "[row]".to_owned(), "</td>".to_owned()]
                ),
            ],
            "a fragment's ids are a level of their own, and one outside the <bails:panel> counts"
        );
        let edit = &template(source).unwrap().fragments[1].root;
        let form = edit.children().next().unwrap();
        assert_eq!(texts_and_ids(form), ["[name]", "{save at 4:77}"]);
        assert!(edit.has_messages());
        assert!(fragments("<p>x</p>").is_empty());
        assert_eq!(
            fragments("<bails:fragment name=\"empty\"></bails:fragment>"),
            [("empty".to_owned(), 1, 1, Vec::new())]
        );
    }

    #[test]
    fn bad_fragments_are_refused() {
        assert_eq!(
            refused("<bails:fragment name=\"a\"></bails:fragment>\n<bails:fragment name=\"a\"></bails:fragment>"),
            "two <bails:fragment>s are named `a`; the first is at line 1, column 1"
        );
        assert!(
            refused("<div bails:id=\"x\"><bails:fragment name=\"a\"></bails:fragment></div>")
                .starts_with("a <bails:fragment> cannot be inside an element with a bails:id")
        );
        assert!(
            refused("<bails:fragment name=\"a\"><p><bails:fragment name=\"b\"></bails:fragment></p></bails:fragment>")
                .starts_with("a <bails:fragment> cannot be inside a <bails:fragment>")
        );
        assert!(
            refused("<bails:message key=\"k\"><bails:fragment name=\"a\"></bails:fragment></bails:message>")
                .starts_with("a <bails:fragment> cannot be inside a <bails:message>")
        );
        assert_eq!(
            refused("<bails:head><bails:fragment name=\"a\"></bails:fragment></bails:head>"),
            "a <bails:head> holds plain HTML and <bails:message>s, not <bails:fragment>"
        );
        assert!(
            refused("<bails:fragment name=\"a\"><bails:head></bails:head></bails:fragment>")
                .starts_with("a <bails:head> cannot be inside a <bails:fragment>")
        );
        assert!(
            refused("<bails:fragment name=\"a\"><div><bails:child/></div></bails:fragment>")
                .starts_with("<bails:child/> cannot be inside a <bails:fragment>")
        );
        assert_eq!(
            refused("<bails:fragment name=\"a\"><bails:panel></bails:panel></bails:fragment>"),
            "<bails:panel> cannot be inside a <bails:fragment>"
        );
        assert_eq!(
            refused("<bails:fragment name=\"a\"><bails:extend layout=\"l.html\"></bails:extend></bails:fragment>"),
            "<bails:extend> cannot be inside a <bails:fragment>"
        );
        assert_eq!(
            refused("<bails:fragment></bails:fragment>"),
            "<bails:fragment> needs a `name`, which names the struct the template writes for it"
        );
        for bad in ["", "9a", "a:b", "a b"] {
            assert!(
                refused(&format!("<bails:fragment name=\"{bad}\"></bails:fragment>"))
                    .starts_with(&format!("the fragment's name `{bad}` must start with a letter")),
                "{bad}"
            );
        }
        assert_eq!(
            refused("<bails:fragment name=\"a\" class=\"x\"></bails:fragment>"),
            "<bails:fragment> takes only `name`, not `class`"
        );
        assert_eq!(
            refused("<bails:fragment name=\"a\" bails:id=\"x\"></bails:fragment>"),
            "<bails:fragment> takes only `name`, not `bails:id`"
        );
        assert_eq!(
            refused("<bails:fragment name=\"a\"><b bails:id=\"x\"></b><i bails:id=\"x\"></i></bails:fragment>"),
            "bails:id `x` appears twice at the same level; the first is at line 1, column 26"
        );
    }

    #[test]
    fn an_enclosure_holds_ids_of_the_level_around_it_and_names_its_child() {
        let template = read(concat!(
            "<dl><bails:enclosure child=\"phone\"><dt>Phone</dt><dd bails:id=\"phone\"></dd></bails:enclosure>\n",
            "<div class=\"row\" bails:enclosure><b bails:id=\"mail\"></b></div>\n",
            "<p bails:enclosure=\"address:city\"><i bails:id=\"address\"><u bails:id=\"city\"></u></i></p>\n",
            "<p bails:enclosure=\"slot:deep\"><i bails:id=\"slot\"></i><bails:enclosure><s bails:id=\"inner\"></s>",
            "</bails:enclosure></p></dl>"
        ))
        .unwrap();

        assert_eq!(
            texts_and_ids(&template),
            [
                "<dl>",
                "<enclosure phone at 1:5><dt>Phone</dt>|[phone]</>",
                "\n",
                "<div mail at 2:1>[mail]</>",
                "\n",
                "<p address:city at 3:1>[address]</>",
                "\n",
                // A path below a slot the code fills is checked at render.
                "<p slot:deep at 4:1>[slot]|<enclosure inner at 4:55>[inner]</></>",
                "</dl>"
            ]
        );
        // The ids inside enclosures belong to the level around them.
        let ids: Vec<&str> = template.children().map(|slot| slot.id.as_str()).collect();
        assert_eq!(ids, ["phone", "mail", "address", "slot", "inner"]);
        let Piece::Enclosure(row) = &template.body[3] else {
            panic!("an enclosure");
        };
        let element = row.element.as_ref().unwrap();
        assert_eq!(
            element.attributes,
            [("class".into(), Some("row".into())), ("bails:enclosure".into(), None)]
        );
        assert_eq!(element.kind, Kind::Normal);
    }

    #[test]
    fn enclosures_nest_and_sit_inside_ids_and_fragments() {
        let template = template(concat!(
            "<form bails:id=\"form\"><bails:enclosure child=\"a\"><b bails:id=\"a\"></b>",
            "<bails:enclosure child=\"c\"><i bails:id=\"c\"></i></bails:enclosure></bails:enclosure></form>",
            "<bails:fragment name=\"f\"><p bails:enclosure><b bails:id=\"x\"><bails:message key=\"k\">K</bails:message>",
            "</b></p></bails:fragment>"
        ))
        .unwrap();

        let form = template.root.children().next().unwrap();
        assert_eq!(
            texts_and_ids(form),
            ["<enclosure a at 1:23>[a]|<enclosure c at 1:70>[c]</></>"]
        );
        assert_eq!(texts_and_ids(&template.fragments[0].root), ["<p x at 1:185>[x]</>"]);
        assert!(template.fragments[0].root.has_messages());
    }

    #[test]
    fn bad_enclosures_are_refused() {
        assert_eq!(
            refused("<bails:enclosure child=\"b\"><i bails:id=\"a\"></i></bails:enclosure>"),
            "the enclosure's child `b` is not a bails:id inside it, at its level: it holds `a`"
        );
        assert_eq!(
            refused("<b bails:id=\"a\"></b><bails:enclosure child=\"a\"></bails:enclosure>"),
            "the enclosure's child `a` is not a bails:id inside it, at its level: it holds none"
        );
        assert_eq!(
            refused("<p bails:enclosure=\"a:c\"><i bails:id=\"a\"><b bails:id=\"b\"></b></i></p>"),
            "the enclosure's child `a:c` is not there: `a` at line 1, column 26 holds no bails:id `c`"
        );
        assert_eq!(
            refused("<bails:enclosure></bails:enclosure>"),
            "an enclosure shows with the bails:id inside it, at its level, its child: it holds none"
        );
        assert_eq!(
            refused("<div bails:enclosure><i bails:id=\"a\"></i><i bails:id=\"b\"></i></div>"),
            "an enclosure shows with the bails:id inside it, at its level, its child: it holds `a`, `b`, so name \
             one with bails:enclosure=\"…\""
        );
        assert_eq!(
            refused("<bails:enclosure><i bails:id=\"a\"></i><i bails:id=\"b\"></i></bails:enclosure>"),
            "an enclosure shows with the bails:id inside it, at its level, its child: it holds `a`, `b`, so name \
             one with child=\"…\""
        );
        for bad in ["", "a:", "a::b", "9a", "a b"] {
            assert!(
                refused(&format!(
                    "<bails:enclosure child=\"{bad}\"><i bails:id=\"a\"></i></bails:enclosure>"
                ))
                .starts_with(&format!("the enclosure's child `{bad}` must be a bails:id inside it")),
                "{bad}"
            );
        }
        assert_eq!(
            refused("<p bails:id=\"p\" bails:enclosure=\"a\"><i bails:id=\"a\"></i></p>"),
            "bails:enclosure goes on an element without a bails:id: it shows the element while the component \
             inside it is visible, and a component's own element shows with the component"
        );
        assert!(
            refused("<bails:container bails:id=\"p\" bails:enclosure></bails:container>")
                .starts_with("bails:enclosure goes on an element without a bails:id")
        );
        assert_eq!(
            refused("<p bails:enclosure child=\"a\"><i bails:id=\"a\"></i></p>"),
            "an element with bails:enclosure names the component it shows with in its value, \
             bails:enclosure=\"…\", not in `child`"
        );
        assert_eq!(
            refused("<bails:enclosure class=\"x\"><i bails:id=\"a\"></i></bails:enclosure>"),
            "<bails:enclosure> takes only `child`, not `class`"
        );
        assert_eq!(
            refused("<bails:head><bails:enclosure></bails:enclosure></bails:head>"),
            "a <bails:head> holds plain HTML and <bails:message>s, not <bails:enclosure>"
        );
        assert_eq!(
            refused("<bails:head><p bails:enclosure></p></bails:head>"),
            "a <bails:head> holds plain HTML and <bails:message>s, not `bails:enclosure`"
        );
        assert!(
            refused("<bails:message key=\"k\"><bails:enclosure></bails:enclosure></bails:message>")
                .starts_with("a <bails:message> is replaced by its text")
        );
        assert!(
            refused("<bails:enclosure><bails:head></bails:head><i bails:id=\"a\"></i></bails:enclosure>")
                .starts_with("a <bails:head> cannot be inside an enclosure")
        );
        assert!(
            refused("<p bails:enclosure><bails:fragment name=\"f\"></bails:fragment><i bails:id=\"a\"></i></p>")
                .starts_with("a <bails:fragment> cannot be inside an enclosure")
        );
        assert!(
            refused("<bails:enclosure><i bails:id=\"a\"></i><bails:child/></bails:enclosure>")
                .starts_with("<bails:child/> cannot be inside an enclosure")
        );
        assert_eq!(
            refused("<i bails:id=\"a\"></i><bails:enclosure><i bails:id=\"a\"></i></bails:enclosure>"),
            "bails:id `a` appears twice at the same level; the first is at line 1, column 1"
        );
        assert_eq!(
            refused("<p bails:enclosur=\"a\"></p>"),
            "unknown attribute `bails:enclosur`: the `bails:` attributes are bails:id, bails:for, bails:enclosure, \
             bails:href, bails:src, bails:action, bails:formaction, bails:poster, bails:srcset, bails:imagesrcset, \
             bails:asset, bails:asset-poster, bails:page, bails:current-class, \
             bails:current-disabled, bails:keep-whitespace, \
             bails:keep-comments and bails:message-…"
        );
    }

    #[test]
    fn a_run_of_white_space_becomes_one_newline_or_one_space() {
        assert_eq!(compress("a  \t b"), "a b");
        assert_eq!(compress("a \n\n   b"), "a\nb");
        assert_eq!(compress("a\r\n\tb"), "a\nb");
        assert_eq!(compress("a\x0c\x0cb"), "a b");
        // White space alone stays: it may be the space between two words.
        assert_eq!(compress("   "), " ");
        assert_eq!(compress("\n  \n"), "\n");
        // A no-break space is not white space to HTML.
        assert_eq!(compress("a \u{a0}\u{a0} b"), "a \u{a0}\u{a0} b");
        assert_eq!(compress("¿Qué  tal?"), "¿Qué tal?");
        // Comments and CDATA sections stay as they are.
        assert_eq!(compress("a  <!--  x\n\n y -->  b"), "a <!--  x\n\n y --> b");
        assert_eq!(compress("<![CDATA[  x  ]]>  b"), "<![CDATA[  x  ]]> b");
        assert_eq!(compress("<!DOCTYPE  html>\n\n<!  x"), "<!DOCTYPE html>\n<! x");
        assert_eq!(compress("a <!-- open  "), "a <!-- open  ");
        assert!(
            matches!(compress("a b\nc"), Cow::Borrowed(_)),
            "nothing to do, nothing copied"
        );
        assert_eq!(Whitespace::parse("keep"), Some(Whitespace::Keep));
        assert_eq!(Whitespace::parse("compress"), Some(Whitespace::Compress));
        assert_eq!(Whitespace::parse("Keep"), None);
        assert_eq!(Whitespace::default(), Whitespace::Compress);
    }

    #[test]
    fn a_template_is_compressed_but_where_white_space_shows() {
        let source = "<div class=\"a   b\">\n    <p>Hello,   <b>world</b> !</p>\n\n    <span bails:id=\"n\">  1  </span>\n</div>";
        assert_eq!(
            texts_and_ids(&read(source).unwrap()),
            [
                "<div class=\"a   b\">\n<p>Hello, <b>world</b> !</p>\n",
                "[n]",
                "\n</div>"
            ]
        );
        let compressed = read(source).unwrap();
        assert_eq!(texts_and_ids(compressed.children().next().unwrap()), [" 1 "]);
        let kept = read_with(source, "t.html", KEEP_WHITESPACE_SETTINGS).unwrap().root;
        assert_eq!(
            texts_and_ids(&kept),
            [
                "<div class=\"a   b\">\n    <p>Hello,   <b>world</b> !</p>\n\n    ",
                "[n]",
                "\n</div>"
            ]
        );
        assert_eq!(texts_and_ids(kept.children().next().unwrap()), ["  1  "]);

        // The elements where white space shows as written, or that hold code, keep it, with what is inside them.
        for kept in [
            "<pre>  a\n\n   <b> b  c </b>\n</pre>",
            "<textarea>  a\n\n  b  </textarea>",
            "<script>if (a)  {\n\n  b(\"  \");\n}</script>",
            "<style>p  {\n\n  margin: 0;\n}</style>",
            "<listing>  a\n\n  b</listing>",
            "<xmp>  a\n\n  b</xmp>",
            "<PRE>  a\n\n  b</PRE>",
        ] {
            let pieces: String = texts_and_ids(&read(kept).unwrap())
                .into_iter()
                .filter(|piece| piece != "{nonce}")
                .collect();
            assert_eq!(pieces, kept);
        }
        let pre = read("<p>  <pre bails:id=\"code\">  a\n\n  b  </pre>  </p>").unwrap();
        assert_eq!(texts_and_ids(&pre), ["<p> ", "[code]", " </p>"]);
        assert_eq!(texts_and_ids(pre.children().next().unwrap()), ["  a\n\n  b  "]);
        // Its siblings and what comes after it are compressed again.
        assert_eq!(
            texts_and_ids(&read("<pre> a  b </pre>  <i>  c  </i>").unwrap()),
            ["<pre> a  b </pre> <i> c </i>"]
        );
    }

    #[test]
    fn bails_keep_whitespace_keeps_an_elements_white_space_and_is_not_written() {
        assert_eq!(
            texts_and_ids(&read("<p class=\"x\" bails:keep-whitespace>  a  \n\n <b>  b  </b></p>  c").unwrap()),
            ["<p class=\"x\">  a  \n\n <b>  b  </b></p> c"]
        );
        assert_eq!(
            texts_and_ids(&read("<p\n   bails:keep-whitespace\n   class=\"x\">  a  </p>").unwrap()),
            ["<p\n   class=\"x\">  a  </p>"]
        );
        assert_eq!(texts_and_ids(&read("<p BAILS:KEEP-WHITESPACE/>").unwrap()), ["<p/>"]);
        let slot = read("<span bails:keep-whitespace bails:id=\"s\">  a  </span>").unwrap();
        let span = slot.children().next().unwrap();
        assert_eq!(
            span.element.as_ref().unwrap().attributes,
            [("bails:id".into(), Some("s".into()))]
        );
        assert_eq!(texts_and_ids(span), ["  a  "]);
        assert_eq!(
            refused("<p bails:keep-whitespace=\"yes\">a</p>"),
            "bails:keep-whitespace takes no value"
        );
    }

    #[test]
    fn a_heads_text_is_compressed_but_where_white_space_shows() {
        assert_eq!(
            head(
                "<bails:head>\n\n    <meta   name=\"a\">\n\n    <title>  A  </title>\n    <style>p  {}</style>\n</bails:head>"
            ),
            ["3:5 <meta   name=\"a\">\n<title> A </title>\n<style|{nonce}|>p  {}</style>"]
        );
    }
    #[test]
    fn a_comment_is_stripped_and_the_text_around_it_kept() {
        assert_eq!(strip_comments("a <!-- x --> b"), "a  b");
        assert_eq!(strip_comments("word<!-- x -->word"), "wordword");
        assert_eq!(
            strip_comments("<!-- a --><!-- b -->\n<!---->c<!-- <p> -- d --->"),
            "\nc"
        );
        assert_eq!(strip_comments("a <!-- x\n\n y --> b <!-- z -->"), "a  b ");
        assert!(
            matches!(strip_comments("a < b <![CDATA[ x ]]>"), Cow::Borrowed(_)),
            "nothing to do, nothing copied"
        );
        // CDATA sections, the doctype and the other declarations stay, with what looks like a comment in them.
        assert_eq!(
            strip_comments("<!DOCTYPE html><![CDATA[ <!-- a --> ]]><!x <!-- b --><? <!-- c --> ?><!-- d -->"),
            "<!DOCTYPE html><![CDATA[ <!-- a --> ]]><!x <!-- b --><? <!-- c --> ?>"
        );
        // A conditional comment stays, both its forms.
        for conditional in [
            "<!--[if IE]><p>Old</p><![endif]-->",
            "<!--[if lt IE 9]><script src=\"a.js\"></script><![endif]-->",
            "<!--[IF !IE]><!-->new<!--<![endif]-->",
            "<!--<![ENDIF]-->",
        ] {
            assert_eq!(strip_comments(conditional), conditional);
        }
        assert_eq!(strip_comments("<!--[iffy] note-->"), "");
        // A comment whose leaving out would join what is on both sides stays.
        for joined in [
            "a <<!-- x -->p>",
            "&am<!-- x -->p;",
            "&#6<!-- x -->5;",
            "&<!-- x -->amp;",
            "&#x<!---->41;",
        ] {
            assert_eq!(strip_comments(joined), joined);
        }
        assert_eq!(strip_comments("&amp;<!-- x -->p; a<!-- y -->b"), "&amp;p; ab");
        assert_eq!(strip_comments("&am<!-- x --><!-- y -->p;"), "&am<!-- x -->p;");
        // A comment a browser ends elsewhere stays, with what follows it.
        assert_eq!(strip_comments("<!-- a --><!-->b<!-- c -->"), "<!-->b<!-- c -->");
        assert_eq!(strip_comments("<!-- a --!> b -->"), "<!-- a --!> b -->");
        assert_eq!(strip_comments("<!-- open"), "<!-- open");

        assert_eq!(Comments::parse("strip"), Some(Comments::Strip));
        assert_eq!(Comments::parse("keep"), Some(Comments::Keep));
        assert_eq!(Comments::parse("Strip"), None);
        assert_eq!(Comments::default(), Comments::Keep);
    }

    #[test]
    fn a_template_strips_its_comments_when_it_says_so() {
        let source = "<div>\n  <!-- A note for the team. -->\n  <p>One <!-- two --> three</p>\n\
                      <span bails:id=\"n\"><!-- x -->1</span>\n</div>";
        assert_eq!(
            texts_and_ids(&read(source).unwrap()),
            [
                "<div>\n<!-- A note for the team. -->\n<p>One <!-- two --> three</p>\n",
                "[n]",
                "\n</div>"
            ]
        );
        assert_eq!(
            stripped(source, Whitespace::Compress),
            ["<div>\n<p>One three</p>\n", "[n]", "\n</div>"]
        );
        assert_eq!(
            stripped(source, Whitespace::Keep),
            ["<div>\n  \n  <p>One  three</p>\n", "[n]", "\n</div>"]
        );
        let settings = Settings {
            whitespace: Whitespace::Compress,
            comments: Comments::Strip,
        };
        let root = read_with(source, "t.html", settings).unwrap().root;
        assert_eq!(texts_and_ids(root.children().next().unwrap()), ["1"]);
        assert_eq!(
            Settings::default(),
            Settings {
                whitespace: Whitespace::Compress,
                comments: Comments::Keep,
            }
        );
    }

    #[test]
    fn what_looks_like_a_comment_in_code_or_in_an_attribute_is_written_as_it_is() {
        // Inside the elements whose text is no markup, or shows as written, a comment stays, with what is in them.
        for kept in [
            "<script>if (a <!-- b) { c(\"<!-- d -->\"); } // -->\n</script>",
            "<script type=\"module\">/* <!-- a --> */</script>",
            "<style><!-- p { color: red } --></style>",
            "<textarea><!-- a --></textarea>",
            "<title><!-- a --></title>",
            "<pre> <!-- a --> </pre>",
            "<listing><!-- a --></listing>",
            "<xmp><!-- a --></xmp>",
            "<plaintext><!-- a --></plaintext>",
            "<iframe><!-- a --></iframe>",
            "<noembed><!-- a --></noembed>",
            "<noframes><!-- a --></noframes>",
            "<noscript><!-- a --><p>No scripts</p></noscript>",
            "<PRE><b><!-- a --></b></PRE>",
            "<p title=\"<!-- a -->\" data-x='<!-- b -->'>x</p>",
            "<![CDATA[<!-- a -->]]>",
            "<!--[if IE]><p>Old</p><![endif]-->",
        ] {
            let written: String = stripped(kept, Whitespace::Keep)
                .into_iter()
                .filter(|piece| piece != "{nonce}")
                .collect();
            assert_eq!(written, kept);
        }
        // Next to them, and after them, comments go.
        assert_eq!(
            stripped(
                "<!-- a --><pre><!-- b --></pre><!-- c --><i><!-- d -->e</i>",
                Whitespace::Compress
            ),
            ["<pre><!-- b --></pre><i>e</i>"]
        );
        let slot = stripped(
            "<p><script bails:id=\"code\">a <!-- b --></script></p>",
            Whitespace::Compress,
        );
        assert_eq!(slot, ["<p>", "[code]", "</p>"]);
    }

    #[test]
    fn bails_keep_comments_keeps_an_elements_comments_and_is_not_written() {
        assert_eq!(
            stripped(
                "<div class=\"x\" bails:keep-comments><!-- a --><p><!-- b --></p></div><!-- c -->",
                Whitespace::Compress
            ),
            ["<div class=\"x\"><!-- a --><p><!-- b --></p></div>"]
        );
        assert_eq!(
            stripped(
                "<p\n   BAILS:KEEP-COMMENTS\n   class=\"x\"><!-- a --></p>",
                Whitespace::Compress
            ),
            ["<p\n   class=\"x\"><!-- a --></p>"]
        );
        assert_eq!(
            texts_and_ids(&read("<p bails:keep-comments><!-- a --></p>").unwrap()),
            ["<p><!-- a --></p>"],
            "kept, and not written, when the template keeps its comments"
        );
        let settings = Settings {
            whitespace: Whitespace::Compress,
            comments: Comments::Strip,
        };
        let slot = read_with(
            "<span bails:keep-comments bails:keep-whitespace bails:id=\"s\"> <!-- a --> </span>",
            "t.html",
            settings,
        )
        .unwrap()
        .root;
        let span = slot.children().next().unwrap();
        assert_eq!(
            span.element.as_ref().unwrap().attributes,
            [("bails:id".into(), Some("s".into()))]
        );
        assert_eq!(texts_and_ids(span), [" <!-- a --> "]);
        assert_eq!(
            refused("<p bails:keep-comments=\"yes\">a</p>"),
            "bails:keep-comments takes no value"
        );
        assert!(
            refused("<bails:head><meta bails:keep-comments></bails:head>")
                .starts_with("a <bails:head> holds plain HTML and <bails:message>s, not `bails:keep-comments`")
        );
    }

    #[test]
    fn a_heads_comments_are_stripped_when_the_template_says_so() {
        let source = "<bails:head>\n  <!-- The team's note. -->\n  <meta name=\"a\"><!-- b -->\n  <noscript><!-- c --></noscript>\n\
                      <!-- d -->\n</bails:head><bails:head><!-- e --></bails:head>";
        let settings = Settings {
            whitespace: Whitespace::Compress,
            comments: Comments::Strip,
        };
        let stripped: Vec<String> = read_with(source, "t.html", settings)
            .unwrap()
            .head
            .iter()
            .map(|piece| match piece {
                HeadPiece::Markup { body, line, column, .. } => format!("{line}:{column} {}", pieces(body).join("|")),
                _ => panic!("markup"),
            })
            .collect();
        assert_eq!(stripped, ["3:3 <meta name=\"a\">\n<noscript><!-- c --></noscript>"]);
        assert_eq!(
            head(source),
            [
                "2:3 <!-- The team's note. -->\n<meta name=\"a\"><!-- b -->\n<noscript><!-- c --></noscript>\n<!-- d -->",
                "6:26 <!-- e -->"
            ]
        );
    }

    #[test]
    fn a_template_of_xml_has_no_markup_of_pages() {
        for (source, wanted) in [
            ("<a><script/></a>", "no <script>"),
            ("<a><svg:script/></a>", "no <svg:script>"),
            ("<a><bails:head></bails:head></a>", "no <bails:head>"),
            ("<a><bails:head-items place=\"b\"/></a>", "no <bails:head-items>"),
            ("<a><b bails:for=\"c\"/><c bails:id=\"c\"/></a>", "no bails:for"),
            ("<a bails:page=\"home\"/>", "no bails:page"),
        ] {
            let error = super::read(source, "a.xml").expect_err(source);
            assert!(error.message.contains(wanted), "{source}: {}", error.message);
        }
    }

    #[test]
    fn a_template_of_xml_keeps_white_space_with_an_empty_value() {
        let template = super::read("<a bails:keep-whitespace=\"\">1  2</a>", "a.svg").unwrap();

        assert!(matches!(&template.root.body[..], [Piece::Text(text)] if text == "<a>1  2</a>"));
    }
}
