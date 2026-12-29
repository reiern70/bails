//! The markup of templates, as the `#[template]` macro reads it at compile time (#2).
//!
//! A template is split into static chunks of HTML and the elements that carry a `bails:id`. Each such element becomes a
//! [`Markup`]: the element as the template wrote it, and its body, which is again static chunks and nested
//! [`Markup`]s. All of it is `'static` data written by the macro; nothing is parsed at runtime.
//!
//! A `<bails:message key="…">` becomes a [`Message`] node: the text `key`, in the page's language, of the component
//! whose markup holds it (#11). An attribute whose value is a text, `bails:message-placeholder="search-hint"` (#242),
//! becomes a [`MessageAttribute`]: a node in the start tag of a plain element, or one of the
//! [`messages`](Element::messages) of a component's or an enclosure's element.
//!
//! A template that extends a layout with `<bails:extend layout="…">` is merged with its layouts at compile time (#36): its
//! markup is the layouts' with its own content where `<bails:child/>` was, and each [`Markup`] of it knows the
//! [`TemplateInfo`] of the template it belongs to: the template's file, its layouts' and what their `<bails:head>`s
//! add to the page's head ([`HeadPart`]).
//!
//! A `<bails:fragment name="…">` is markup of the template that is not rendered where it is written (#157): its body is
//! the root of a [`Markup`] of its own, with a [`TemplateInfo`] of its own, which the struct the macro writes for it
//! renders inside the element of the slot it is put in.
//!
//! An enclosure (#158), a `<bails:enclosure child="…">` or an element with `bails:enclosure="…"`, is an
//! [`Enclosure`] node: markup around a component, rendered only while the component is visible. Its ids belong to the
//! level around it, and each [`Markup`] inside it knows the enclosure it sits in, so every walk of the components
//! leaves out those of a hidden enclosure.

use std::fmt;
use std::sync::OnceLock;

use bails_template::html::Syntax;

use crate::reread::Source;

/// The part of a template that belongs to one `bails:id`: its element and its body. The root of a template, the whole
/// file, has no element and an empty id.
pub struct Markup {
    id: &'static str,
    element: Option<Element>,
    body: &'static [Node],
    location: &'static str,
    template: Option<&'static TemplateInfo>,
    /// The nested ids, those inside the body's enclosures too, when the body holds enclosures (#158).
    children: Option<&'static [&'static Markup]>,
    /// The innermost enclosure the markup sits in, at the level of its parent (#158).
    enclosure: Option<&'static Enclosure>,
    /// Whether a `bails:for` names it (#316).
    labelled: bool,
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
    /// The files the template was read from, and which of its roots this is, the template's (0) or a fragment's, in a
    /// build with debug assertions: what development mode reads again when they change (#255).
    source: Option<(&'static Source, usize)>,
    /// Its forms in other languages, and which of their roots this is (#245).
    forms: Option<(&'static Forms, usize)>,
}

/// The roots of a template's forms in variations, styles and languages (#245).
#[derive(Debug)]
pub struct Forms {
    own: &'static [&'static Markup],
    forms: &'static [Form],
}

/// The roots of a template's form in a variation, a style and a language (#245); `""` for none.
#[derive(Debug)]
pub struct Form {
    variation: &'static str,
    style: &'static str,
    tag: &'static str,
    roots: &'static [&'static Markup],
}

impl Forms {
    /// The forms of a template whose own roots are `own`.
    #[doc(hidden)]
    pub const fn new(own: &'static [&'static Markup], forms: &'static [Form]) -> Self {
        Self { own, forms }
    }

    /// The keys of its forms, as their names write them: `es`, `style-dark.es`, `variation-compact`.
    pub fn keys(&self) -> impl Iterator<Item = String> + use<> {
        let some = |value: &'static str| (!value.is_empty()).then_some(value);
        self.forms
            .iter()
            .map(move |form| bails_template::forms::key(some(form.variation), some(form.style), some(form.tag)))
    }

    /// The `k`-th root a request in `variation`, `style` and `tag` renders.
    fn root(
        &self,
        k: usize,
        variation: Option<&str>,
        style: Option<&str>,
        tag: Option<&str>,
    ) -> Option<&'static Markup> {
        let form = bails_template::forms::candidates(variation, style, tag).find_map(|(variation, style, tag)| {
            let [variation, style, tag] = [variation, style, tag].map(Option::unwrap_or_default);
            self.forms
                .iter()
                .find(|form| form.variation == variation && form.style == style && form.tag == tag)
        });
        form.map_or(self.own, |form| form.roots).get(k).copied()
    }
}

impl Form {
    /// The form in `variation`, `style` and `tag`, `""` for none, whose roots are `roots`.
    #[doc(hidden)]
    pub const fn new(
        variation: &'static str,
        style: &'static str,
        tag: &'static str,
        roots: &'static [&'static Markup],
    ) -> Self {
        Self {
            variation,
            style,
            tag,
            roots,
        }
    }
}

/// A part of a template's `<bails:head>` (#36): what it adds to the page's `<head>` when the template renders.
///
/// A plain `<link rel="stylesheet" href="…">` and a plain `<script type="module" src="…"></script>` are a style sheet
/// and a module, asked for as components ask for theirs ([`Head`](crate::Head)): each URL once, and brought by an Ajax
/// answer too; with `bails:asset="…"`, the asset of a file next to the template (#255). The rest is markup, written into the page's `<head>` once however many times the template renders, and
/// left out of Ajax answers.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum HeadPart {
    /// The style sheet at a URL.
    Style(&'static str),
    /// The ES module at a URL.
    Script(&'static str),
    /// The style sheet at a path within the application, `<link rel="stylesheet" bails:href="…">` (#331).
    StylePath(&'static str),
    /// The ES module at a path within the application, `<script type="module" bails:src="…"></script>` (#331).
    ScriptPath(&'static str),
    /// The style sheet of a file next to the template, `<link rel="stylesheet" bails:asset="…">` (#255): an asset the
    /// macro compiled in, at its [URL](crate::asset::Asset::url).
    StyleAsset(&'static crate::asset::Asset),
    /// The ES module of a file next to the template, `<script type="module" bails:asset="…"></script>` (#255).
    ScriptAsset(&'static crate::asset::Asset),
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
    /// A `bails:message-…` attribute in the start tag of a plain element (#242): the attribute, ` name="…"`, whose value
    /// is a text of the component whose markup holds the element, in the page's language.
    MessageAttribute(MessageAttribute),
    /// A `bails:href`, or another attribute that takes a path within the application, in the start tag of a plain
    /// element (#331).
    PathAttribute(PathAttribute),
    /// The `bails:page` in the start tag of a plain `<a>` (#159): its `class`, its `href` and its mark.
    PageAttribute(PageAttribute),
    /// The `bails:for` in the start tag of a plain element (#316): the attribute ` for="…"`, whose value is the id of
    /// the control of the component it names.
    LabelFor(LabelFor),
    /// The body of a plain element with a `bails:for` and nothing in it (#1382): the
    /// [label](crate::ComponentExt::label) of the field it names, else its text `label`, else nothing.
    LabelText(LabelFor),
    /// A `<bails:label>` inside a plain element with a `bails:for` (#1583): the [label](crate::ComponentExt::label) of
    /// the field it names, else its text `label`, else what the template wrote, which names the field in its messages.
    LabelName(LabelName),
    /// An enclosure (#158): markup around a component, rendered only while the component is visible.
    Enclosure(&'static Enclosure),
    /// The answer's nonce, ` nonce="…"`, in the start tag of a plain `<script>` or `<style>` the template wrote, when
    /// the page renders under a Content Security Policy (#183); nothing otherwise.
    Nonce,
    /// The `<bails:body/>` of a border (#943), where [`Border`](crate::Border) renders the markup written inside its
    /// element.
    Body,
    /// A `<bails:head-items/>` (#1579), where the page writes its head items, or those of a named place.
    HeadItems(HeadPlace),
}

/// A `<bails:head-items/>` of a page's template or of its layout (#1579): where the page writes its head items, or,
/// with a name, those sent to that place ([`HeadItem::at_place`](crate::HeadItem::at_place)).
#[derive(Debug)]
pub struct HeadPlace {
    name: Option<&'static str>,
    location: &'static str,
}

impl HeadPlace {
    /// The place `name`, or that of all the items without one, written at `location`, `layout.html:4:1`.
    pub const fn new(name: Option<&'static str>, location: &'static str) -> Self {
        Self { name, location }
    }

    /// The name of the place; `None` for where all the items without a place go.
    pub fn name(&self) -> Option<&'static str> {
        self.name
    }

    /// Where the template wrote it.
    pub fn location(&self) -> &'static str {
        self.location
    }
}

impl Node {
    /// Whether it writes an attribute, so what follows it is in a start tag.
    pub(crate) fn is_in_tag(&self) -> bool {
        matches!(
            self,
            Node::MessageAttribute(_)
                | Node::PathAttribute(_)
                | Node::PageAttribute(_)
                | Node::LabelFor(_)
                | Node::Nonce
        )
    }
}

/// A `<bails:message key="…">` of a template: written as the text `key` of the component whose markup holds it, in the
/// page's language, escaped (#11). What the template wrote inside it only previews the template, but for its children
/// with a `bails:id`, or plain elements with an `id` (#263): the nodes after the message in its body are theirs, which
/// its text places where it writes `{ $name }`.
#[derive(Debug)]
pub struct Message {
    key: &'static str,
    location: &'static str,
    parts: &'static [MessagePart],
}

/// A child of a [`Message`] (#263): its name, and how many of the nodes after the message are its.
#[derive(Debug)]
pub struct MessagePart {
    name: &'static str,
    nodes: usize,
}

/// A `bails:message-…` attribute of a template (#242), `bails:message-placeholder="search-hint"`: the attribute
/// `placeholder`, whose value is the text `search-hint`, in the page's language, escaped.
///
/// On a plain element, or one with `bails:enclosure`, the text is one of the component whose markup holds the element,
/// as a `<bails:message>`'s; on a component's element, one of that component. The attribute is one people read or hear,
/// never code nor a URL: the template's reader admits only those it lists.
#[derive(Debug)]
pub struct MessageAttribute {
    name: &'static str,
    message: Message,
}

/// A `bails:href="/favicon.svg"` of a template (#331), or `bails:src`, `bails:action`, `bails:formaction` or
/// `bails:poster`, or the paths of a `bails:srcset` or `bails:imagesrcset` (#1815): the attribute `href`, whose value is a path within the application, written with the
/// [base path](crate::AppBuilder::base_path) in front
/// ([`RenderContext::url_of_path`](crate::RenderContext::url_of_path)); or a `bails:asset="logo.png"` (#1814): the
/// attribute `src`, whose value is the URL of the file next to the template
/// ([`RenderContext::url_of_asset`](crate::RenderContext::url_of_asset)).
#[derive(Debug)]
pub struct PathAttribute {
    name: &'static str,
    path: &'static str,
    asset: Option<&'static crate::asset::Asset>,
}

impl PathAttribute {
    /// The attribute `name`, whose value is `path`, not escaped.
    pub const fn new(name: &'static str, path: &'static str) -> Self {
        Self {
            name,
            path,
            asset: None,
        }
    }

    /// The attribute `name`, whose value is the URL of `asset` (#1814).
    pub const fn asset(name: &'static str, asset: &'static crate::asset::Asset) -> Self {
        Self {
            name,
            path: "",
            asset: Some(asset),
        }
    }

    /// Its value, for what `cx` renders.
    pub(crate) fn value(&self, cx: &crate::RenderContext<'_>) -> crate::Result<String> {
        match self.asset {
            Some(asset) => Ok(cx.url_of_asset(asset)),
            // The template's reader wrote the list so (#1815).
            None if bails_template::template::PATH_LIST_ATTRIBUTES.contains(&self.name) => {
                let pictures = self.path.split(", ").map(|picture| match picture.split_once(' ') {
                    Some((path, descriptor)) => Ok(format!("{} {descriptor}", cx.url_of_path(path)?)),
                    None => cx.url_of_path(picture),
                });
                Ok(pictures.collect::<crate::Result<Vec<_>>>()?.join(", "))
            }
            None => cx.url_of_path(self.path),
        }
    }

    /// The attribute the path goes into, in lowercase: `href`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The path within the application, not escaped, or the list of a `srcset`; the [name](crate::asset::Asset::name) of the asset for a
    /// `bails:asset`.
    pub fn path(&self) -> &'static str {
        self.asset.map_or(self.path, crate::asset::Asset::name)
    }
}

/// A `bails:page="orders?tab=open"` of a plain `<a>` of a template (#159), as Wicket's `<wicket:link>`: a link to the
/// page mounted under the name `orders` ([`AppBuilder::mount_named`](crate::AppBuilder::mount_named)), with the
/// parameters after the `?`, and to the place within it after a `#`, if any (#1385). While the page shown is that one ([`RenderContext::shows`](crate::RenderContext::shows)),
/// it has `aria-current="page"` and a class more, and no `href` when it has a `bails:current-disabled`.
#[derive(Clone, Copy, Debug)]
pub struct PageAttribute {
    page: &'static str,
    query: &'static str,
    fragment: &'static str,
    class: Option<&'static str>,
    current_class: &'static str,
    current_disabled: bool,
    location: &'static str,
}

impl PageAttribute {
    /// The `bails:page` at `location` that links to `page` with the parameters of `query`; `class`, the element's own,
    /// and `current_class` are written as they are between double quotes.
    pub const fn new(
        page: &'static str,
        query: &'static str,
        class: Option<&'static str>,
        current_class: &'static str,
        current_disabled: bool,
        location: &'static str,
    ) -> Self {
        Self {
            page,
            query,
            fragment: "",
            class,
            current_class,
            current_disabled,
            location,
        }
    }

    /// The same link, to the place `fragment` names within the page (#1385), not encoded.
    pub const fn with_fragment(mut self, fragment: &'static str) -> Self {
        self.fragment = fragment;
        self
    }

    /// The place within the page the link goes to, not encoded; empty without any.
    pub fn fragment(&self) -> &'static str {
        self.fragment
    }

    /// The name the page is mounted under.
    pub fn page(&self) -> &'static str {
        self.page
    }

    /// The page's parameters, URL-encoded; empty without any.
    pub fn query(&self) -> &'static str {
        self.query
    }

    /// Where the template wrote it, `layout.html:3:8`.
    pub fn location(&self) -> &'static str {
        self.location
    }

    /// Writes the attributes of the link to `url`, which is the page shown when it is `current`.
    pub(crate) fn write(&self, out: &mut crate::HtmlWriter, url: &str, current: bool) {
        let mark = current.then_some(self.current_class);
        if self.class.is_some() || mark.is_some() {
            out.markup(" class=\"");
            out.markup(self.class.unwrap_or_default());
            if self.class.is_some_and(|class| !class.is_empty()) && mark.is_some() {
                out.markup(" ");
            }
            out.markup(mark.unwrap_or_default());
            out.markup("\"");
        }
        if current && self.current_disabled {
            out.attribute("aria-disabled", "true");
        } else {
            out.attribute("href", url);
        }
        if current {
            out.attribute("aria-current", "page");
        }
    }
}

/// A `bails:for` of a template (#316), `bails:for="guest"`, as Wicket's `wicket:for`: the path of a component, from the
/// level its element is at.
#[derive(Debug)]
pub struct LabelFor {
    target: &'static [&'static str],
    class: Option<&'static str>,
    location: &'static str,
}

impl LabelFor {
    /// The `bails:for` at `location` that names the component at `target`.
    pub const fn new(target: &'static [&'static str], location: &'static str) -> Self {
        Self {
            target,
            class: None,
            location,
        }
    }

    /// The same one, of a plain element with the `class` given, escaped (#1158).
    pub const fn with_class(self, class: &'static str) -> Self {
        Self {
            class: Some(class),
            ..self
        }
    }

    /// Writes the `for` and the `class` of its plain element, with those of the control's state (#1158).
    pub(crate) fn write(&self, out: &mut crate::HtmlWriter, control: Option<&Control>) {
        let own = self.class.unwrap_or_default();
        let state = control.map_or("", |control| control.class.as_str());
        if self.class.is_some() || !state.is_empty() {
            out.markup(" class=\"");
            out.markup(own);
            if !own.is_empty() && !state.is_empty() {
                out.markup(" ");
            }
            out.text(state);
            out.markup("\"");
        }
        if let Some(control) = control {
            out.attribute("for", &control.id);
        }
    }

    /// The path of the component it names, from the level its element is at.
    pub fn target(&self) -> &'static [&'static str] {
        self.target
    }

    /// Where the template wrote it, `order.html:3:8`.
    pub fn location(&self) -> &'static str {
        self.location
    }
}

/// A `<bails:label>` of a template (#1583): the text of a label that names the field its `bails:for` points at.
#[derive(Debug)]
pub struct LabelName {
    field: LabelFor,
    body: &'static [Node],
}

impl LabelName {
    /// The name `body`, text and messages, of the field `field` points at.
    pub const fn new(field: LabelFor, body: &'static [Node]) -> Self {
        Self { field, body }
    }

    /// The `bails:for` around it.
    pub fn field(&self) -> &LabelFor {
        &self.field
    }

    /// What the template wrote in it.
    pub fn body(&self) -> &'static [Node] {
        self.body
    }
}

/// The control a `bails:for` names, for its label.
#[derive(Clone, Debug)]
pub(crate) struct Control {
    /// The id of its element.
    pub(crate) id: String,
    /// The classes its state gives the label (#1158), one after the other: `bails-required bails-invalid`.
    pub(crate) class: String,
}

/// An enclosure of a template (#158): a `<bails:enclosure child="…">`, which writes no element, or an element with
/// `bails:enclosure="…"`, which writes it. It renders while its child, a component it holds, is visible, and every
/// component on the path to it, when the child is a path through ids, as `address:phone`; else nothing, or for an
/// element, a placeholder an Ajax answer can replace.
///
/// Its ids belong to the level around it, and the [`Markup`] of each knows the enclosure: a component inside a hidden
/// enclosure takes no events, input, announcements nor resource requests, as one inside a hidden component.
#[derive(Debug)]
pub struct Enclosure {
    child: &'static [&'static str],
    element: Option<Element>,
    body: EnclosureBody,
    location: &'static str,
    outer: Option<&'static Enclosure>,
}

/// What an enclosure holds: written with it by the macro, or set once it is made, by a template read again in
/// development (#255), whose markups and enclosures refer to each other.
#[derive(Clone, Copy, Debug)]
enum EnclosureBody {
    Written(&'static [Node]),
    Set(&'static OnceLock<&'static [Node]>),
}

/// The element of a `bails:id`, as the template wrote it.
#[derive(Debug)]
pub struct Element {
    name: &'static str,
    attributes: &'static [Attribute],
    paths: &'static [PathAttribute],
    messages: &'static [MessageAttribute],
    label_for: Option<LabelFor>,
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
            children: None,
            enclosure: None,
            labelled: false,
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
            children: None,
            enclosure: None,
            labelled: false,
        }
    }

    /// The markup, belonging to `template` (#36).
    pub const fn of(self, template: &'static TemplateInfo) -> Self {
        Self {
            template: Some(template),
            ..self
        }
    }

    /// The markup, whose body holds enclosures, with the nested ids, `children`, those inside its enclosures too, in the
    /// order of the template (#158).
    pub const fn with_children(self, children: &'static [&'static Markup]) -> Self {
        Self {
            children: Some(children),
            ..self
        }
    }

    /// The markup, sitting in `enclosure`, the innermost enclosure around it at the level of its parent (#158).
    pub const fn in_enclosure(self, enclosure: &'static Enclosure) -> Self {
        Self {
            enclosure: Some(enclosure),
            ..self
        }
    }

    /// The markup, which a `bails:for` names (#316).
    pub const fn labelled(self) -> Self {
        Self { labelled: true, ..self }
    }

    /// Whether a `bails:for` names it (#316), so the component writes its id.
    pub fn is_labelled(&self) -> bool {
        self.labelled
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

    /// The same part without its element: what the components inside it are looked up in (#946).
    pub(crate) fn inside(&self) -> Markup {
        Markup { element: None, ..*self }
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

    /// The markup of the nested `bails:id` `id`, among this markup's direct children, those inside its enclosures too.
    pub fn find(&self, id: &str) -> Option<&'static Markup> {
        self.children().find(|child| child.id == id)
    }

    /// The markup of the nested `bails:id`s, in the order of the template, those inside its enclosures too (#158).
    pub fn children(&self) -> impl Iterator<Item = &'static Markup> + use<> {
        // A body with enclosures lists them all; else they are the body's.
        let (listed, body) = match self.children {
            Some(children) => (children, &[][..]),
            None => (&[][..], self.body),
        };
        listed.iter().copied().chain(body.iter().filter_map(|node| match node {
            Node::Child(child) => Some(*child),
            Node::Text(_)
            | Node::Message(_)
            | Node::MessageAttribute(_)
            | Node::PathAttribute(_)
            | Node::PageAttribute(_)
            | Node::LabelFor(_)
            | Node::LabelText(_)
            | Node::LabelName(_)
            | Node::Nonce
            | Node::Body
            | Node::HeadItems(_)
            | Node::Enclosure(_) => None,
        }))
    }

    /// Where the `<bails:body/>` of a border is among the nodes of its root's body (#943); `None` for other templates.
    pub(crate) fn border_body(&self) -> Option<usize> {
        self.body.iter().position(|node| matches!(node, Node::Body))
    }

    /// The innermost enclosure the markup sits in (#158), at the level of its parent: the component renders only while
    /// that enclosure, and those around it, show.
    pub fn enclosure(&self) -> Option<&'static Enclosure> {
        self.enclosure
    }

    /// The root of the same template or fragment that a request in `language` renders (#245).
    pub fn in_language(&'static self, language: &crate::Language) -> &'static Markup {
        self.in_form(None, None, language)
    }

    /// The root of the same template or fragment that a component in `variation` renders on a page in `style` and
    /// `language` (#245).
    pub fn in_form(
        &'static self,
        variation: Option<&crate::Variation>,
        style: Option<&crate::Style>,
        language: &crate::Language,
    ) -> &'static Markup {
        self.pick(|| Choice {
            variation: variation.cloned(),
            style: style.cloned(),
            tag: Some(language.form_tag()),
        })
    }

    /// The root of the same template or fragment in the `choice` asked for only when it has forms.
    pub(crate) fn pick(&'static self, choice: impl FnOnce() -> Choice) -> &'static Markup {
        match self.template.and_then(TemplateInfo::forms_and_root) {
            Some((forms, k)) if self.element.is_none() => {
                let choice = choice();
                let variation = choice.variation.as_ref().map(crate::Variation::name);
                let style = choice.style.as_ref().map(crate::Style::name);
                forms.root(k, variation, style, choice.tag.as_deref()).unwrap_or(self)
            }
            _ => self,
        }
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

    /// The one element whose `class` holds `class` in the static start of the body, the HTML the template wrote before
    /// its first component or enclosure (#437), which a component may give an attribute as it renders its body
    /// ([`RenderContext::render_body_with_attribute`](crate::RenderContext::render_body_with_attribute)). `None` when
    /// none is there, or more than one: what components render is never looked into.
    pub fn static_element(&self, class: &str) -> Option<StaticElement> {
        // The static start, each text and attribute of the page's language read as a space, which keeps tags whole.
        let mut start = String::new();
        let mut texts = Vec::new();
        for (index, node) in self.body.iter().enumerate() {
            match node {
                Node::Text(text) => {
                    texts.push((start.len(), index));
                    start.push_str(text);
                }
                // A message's children (#263) go where its text places them.
                Node::Message(message) if !message.parts().is_empty() => break,
                Node::Message(_)
                | Node::MessageAttribute(_)
                | Node::PathAttribute(_)
                | Node::LabelFor(_)
                | Node::Nonce
                | Node::HeadItems(_) => start.push(' '),
                Node::PageAttribute(link) => {
                    if let Some(class) = link.class {
                        start.push_str(" class=\"");
                        start.push_str(class);
                        start.push('"');
                    }
                    start.push(' ');
                }
                Node::Child(_) | Node::Enclosure(_) | Node::LabelText(_) | Node::LabelName(_) | Node::Body => break,
            }
        }
        let tags = bails_template::html::start_tags(&start).ok()?;
        let mut found = tags.iter().filter(|tag| {
            tag.attributes.iter().any(|attribute| {
                attribute.name.eq_ignore_ascii_case("class")
                    && attribute
                        .value
                        .as_deref()
                        .is_some_and(|classes| classes.split_ascii_whitespace().any(|name| name == class))
            })
        });
        let tag = found.next()?;
        if found.next().is_some() {
            return None;
        }
        // Its name ends in the text its `<` is in.
        let name_end = tag.start + 1 + tag.name.len();
        let &(text_start, node) = texts.iter().rev().find(|(text_start, _)| *text_start <= tag.start)?;
        let id = tag
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("id"))
            .map(|attribute| attribute.value.clone().unwrap_or_default());
        Some(StaticElement {
            body: self.body.as_ptr() as usize,
            node,
            at: name_end - text_start,
            id,
        })
    }
}

/// An element of the static start of a body, as [`Markup::static_element`] finds it (#437).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaticElement {
    /// The address of the body it is in.
    body: usize,
    /// The static chunk its start tag is in.
    node: usize,
    /// Where its name ends in that chunk.
    at: usize,
    id: Option<String>,
}

impl StaticElement {
    /// Its `id` as the template wrote it, escaped HTML; empty for an `id` without a value.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The static chunk of `body` its start tag is in, split where its name ends; `None` for another body.
    pub(crate) fn split(&self, body: &'static [Node]) -> Option<(usize, &'static str, &'static str)> {
        if body.as_ptr() as usize != self.body {
            return None;
        }
        match body.get(self.node)? {
            Node::Text(text) if text.is_char_boundary(self.at) && self.at <= text.len() => {
                let (before, after) = text.split_at(self.at);
                Some((self.node, before, after))
            }
            _ => None,
        }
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
            source: None,
            forms: None,
        }
    }

    /// The template, whose forms are `forms`, as their `root`-th root (#245).
    #[doc(hidden)]
    pub const fn with_forms(self, forms: &'static Forms, root: usize) -> Self {
        Self {
            forms: Some((forms, root)),
            ..self
        }
    }

    /// Its forms in other languages and which of their roots this is (#245).
    pub(crate) fn forms_and_root(&self) -> Option<(&'static Forms, usize)> {
        self.forms
    }

    /// Its forms in other languages (#245); `None` for a template without.
    pub fn forms(&self) -> Option<&'static Forms> {
        self.forms.map(|(forms, _)| forms)
    }

    /// The template, read from `source`, whose `root`-th root it is: the template's (0), then its fragments', in the
    /// order of the file (#255). The `#[template]` macro writes it in a build with debug assertions.
    #[doc(hidden)]
    pub const fn read_from(self, source: &'static Source, root: usize) -> Self {
        Self {
            source: Some((source, root)),
            ..self
        }
    }

    /// The files the template was read from and which of their roots it is, when it was built with debug assertions.
    pub(crate) fn source(&self) -> Option<(&'static Source, usize)> {
        self.source
    }

    /// The template's file, `templates/home.html`.
    pub fn location(&self) -> &'static str {
        self.location
    }

    /// The rules the template is read by (#1591).
    pub(crate) fn syntax(&self) -> Syntax {
        Syntax::of(self.location)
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

impl Enclosure {
    /// The enclosure written at `location`, `contact.html:4:5`, which shows with the component at `child`, a path from
    /// the level it is at, and holds `body`; it writes no element.
    pub const fn new(child: &'static [&'static str], body: &'static [Node], location: &'static str) -> Self {
        Self {
            child,
            element: None,
            body: EnclosureBody::Written(body),
            location,
            outer: None,
        }
    }

    /// The enclosure of [`new`](Self::new), whose body is set once, by [`set_body`](Self::set_body): one made at
    /// runtime, whose markups refer to it (#255).
    pub(crate) fn later(child: &'static [&'static str], location: &'static str) -> Self {
        Self {
            child,
            element: None,
            body: EnclosureBody::Set(Box::leak(Box::new(OnceLock::new()))),
            location,
            outer: None,
        }
    }

    /// Sets the body of an enclosure made [`later`](Self::later); once.
    pub(crate) fn set_body(&self, body: &'static [Node]) {
        if let EnclosureBody::Set(cell) = self.body {
            let _ = cell.set(body);
        }
    }

    /// The enclosure, writing `element`, the one that holds `bails:enclosure`.
    pub const fn with_element(self, element: Element) -> Self {
        Self {
            element: Some(element),
            ..self
        }
    }

    /// The enclosure, sitting in `outer`.
    pub const fn within(self, outer: &'static Enclosure) -> Self {
        Self {
            outer: Some(outer),
            ..self
        }
    }

    /// The path of its child, from the level it is at: `["phone"]`, or `["address", "phone"]`.
    pub fn child(&self) -> &'static [&'static str] {
        self.child
    }

    /// The element it writes, which holds `bails:enclosure`; `None` for a `<bails:enclosure>`.
    pub fn element(&self) -> Option<&Element> {
        self.element.as_ref()
    }

    /// What it holds.
    pub fn body(&self) -> &'static [Node] {
        match self.body {
            EnclosureBody::Written(body) => body,
            EnclosureBody::Set(cell) => cell.get().copied().unwrap_or(&[]),
        }
    }

    /// Where it starts in its template, `contact.html:4:5`.
    pub fn location(&self) -> &'static str {
        self.location
    }

    /// The enclosure it sits in, at the same level.
    pub fn outer(&self) -> Option<&'static Enclosure> {
        self.outer
    }

    /// The markup of the id `id` it holds, at its level, inside the enclosures it holds too.
    pub(crate) fn find(&self, id: &str) -> Option<&'static Markup> {
        self.body().iter().find_map(|node| match node {
            Node::Child(child) if child.id == id => Some(*child),
            Node::Enclosure(inner) => inner.find(id),
            _ => None,
        })
    }
}

impl Element {
    /// An element named `name` with its `attributes`.
    pub const fn new(name: &'static str, attributes: &'static [Attribute], kind: ElementKind) -> Self {
        Self {
            name,
            attributes,
            paths: &[],
            messages: &[],
            label_for: None,
            kind,
        }
    }

    /// The element, with its `bails:message-…` attributes, `messages` (#242).
    pub const fn with_messages(self, messages: &'static [MessageAttribute]) -> Self {
        Self { messages, ..self }
    }

    /// The element, with its `bails:href` and the other attributes that take a path (#331).
    pub const fn with_paths(self, paths: &'static [PathAttribute]) -> Self {
        Self { paths, ..self }
    }

    /// Its `bails:href` and the other attributes that take a path within the application (#331), which its start tag
    /// gets after its [`attributes`](Self::attributes).
    pub fn paths(&self) -> &'static [PathAttribute] {
        self.paths
    }

    /// The element, with its `bails:for` (#316).
    pub const fn with_label_for(self, label: LabelFor) -> Self {
        Self {
            label_for: Some(label),
            ..self
        }
    }

    /// Its `bails:for` (#316), whose component is at the level of the element.
    pub fn label_for(&self) -> Option<&LabelFor> {
        self.label_for.as_ref()
    }

    /// The element's name as the template wrote it: `span`, `bails:container`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The attributes as the template wrote them, `bails:id` included; not its `bails:message-…`s, which are its
    /// [`messages`](Self::messages).
    pub fn attributes(&self) -> &'static [Attribute] {
        self.attributes
    }

    /// Its `bails:message-…` attributes (#242), in the order the template wrote them: the attributes whose values are
    /// texts, which its start tag gets after its [`attributes`](Self::attributes).
    pub fn messages(&self) -> &'static [MessageAttribute] {
        self.messages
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
        Self {
            key,
            location,
            parts: &[],
        }
    }

    /// The message with the children `parts` (#263), whose nodes follow it in its body, in order.
    pub const fn with_parts(self, parts: &'static [MessagePart]) -> Self {
        Self { parts, ..self }
    }

    /// Its children (#263), whose nodes follow it in its body, in order; empty for a text alone.
    pub fn parts(&self) -> &'static [MessagePart] {
        self.parts
    }

    /// How many nodes after it in its body are its children's (#263).
    pub fn part_nodes(&self) -> usize {
        self.parts.iter().map(|part| part.nodes).sum()
    }

    /// The key of the text.
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// Where it is in its template, `counter.html:3:5`: where the `<bails:message>` starts, or the `bails:message-…`
    /// attribute (#242).
    pub fn location(&self) -> &'static str {
        self.location
    }
}

impl MessagePart {
    /// The child `name`, whose nodes are the `nodes` after those of the children before it.
    pub const fn new(name: &'static str, nodes: usize) -> Self {
        Self { name, nodes }
    }

    /// The name its message's text places it by, `{ $name }`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// How many nodes are its.
    pub fn nodes(&self) -> usize {
        self.nodes
    }
}

impl MessageAttribute {
    /// The attribute `name`, whose value is the text `key`. `location` is where the `bails:message-…` is in its
    /// template: `search.html:3:12`.
    pub const fn new(name: &'static str, key: &'static str, location: &'static str) -> Self {
        Self {
            name,
            message: Message::new(key, location),
        }
    }

    /// The attribute the text goes into, in lowercase: `placeholder`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The text: its key, and where the `bails:message-…` is in its template.
    pub fn message(&self) -> &Message {
        &self.message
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

/// The variation, the style and the language a page's forms are chosen in (#245).
#[derive(Clone, Debug, Default)]
pub(crate) struct Choice {
    /// The variation of the component around (#452).
    pub(crate) variation: Option<crate::Variation>,
    /// The style.
    pub(crate) style: Option<crate::Style>,
    /// The tag of the language, [`crate::Language::form_tag`].
    pub(crate) tag: Option<String>,
}

thread_local! {
    /// The choice of the render or Ajax answer made on this thread (#245).
    static CHOSEN: std::cell::RefCell<Option<Choice>> = const { std::cell::RefCell::new(None) };
}

/// Has the templates' structs give their forms in `locale` and `style`, in no variation, on this thread until the guard
/// drops (#245).
pub(crate) fn choosing(locale: &crate::Language, style: Option<&crate::Style>) -> Chosen {
    choose(Choice {
        variation: None,
        style: style.cloned(),
        tag: Some(locale.form_tag()),
    })
}

/// Has the templates' structs give their forms in `choice` on this thread until the guard drops.
fn choose(choice: Choice) -> Chosen {
    let before = CHOSEN.with(|chosen| chosen.replace(Some(choice)));
    Chosen { before }
}

/// Has the templates' structs give their forms in `language`, in the variation and the style chosen around, on this
/// thread until the guard drops: for a component in a language of its own (#954).
pub(crate) fn speaking(language: &crate::Language) -> Chosen {
    choose(Choice {
        tag: Some(language.form_tag()),
        ..choice()
    })
}

/// Has the templates' structs give their forms in `variation`, in the style and the language chosen around, on this
/// thread until the guard drops: for a component in a variation and those inside it (#452).
pub(crate) fn varying(variation: &crate::Variation) -> Chosen {
    choose(Choice {
        variation: Some(variation.clone()),
        ..choice()
    })
}

/// Has the templates' structs give their forms in `variation`, or in none, as [`varying`] does, for the body of a border
/// in a variation of its own (#943).
pub(crate) fn varying_as(variation: Option<crate::Variation>) -> Chosen {
    choose(Choice { variation, ..choice() })
}

/// The variation of the component being rendered, or asked for its children, on the thread (#452).
pub(crate) fn variation() -> Option<crate::Variation> {
    CHOSEN.with(|chosen| chosen.borrow().as_ref().and_then(|choice| choice.variation.clone()))
}

/// The guard of [`choosing`], [`speaking`] and [`varying`], which puts back the choice made before.
pub(crate) struct Chosen {
    before: Option<Choice>,
}

impl Drop for Chosen {
    fn drop(&mut self) {
        let before = self.before.take();
        let _ = CHOSEN.try_with(|chosen| chosen.replace(before));
    }
}

/// The choice of the render being made on the thread, else of the request being answered.
fn choice() -> Choice {
    CHOSEN
        .try_with(|chosen| chosen.borrow().clone())
        .ok()
        .flatten()
        .unwrap_or_else(|| Choice {
            variation: None,
            style: crate::current::style(),
            tag: crate::current::locale().map(|locale| locale.form_tag()),
        })
}

/// The root a template's struct gives for `root` (#245).
fn chosen(root: &'static Markup) -> &'static Markup {
    if root.template.and_then(TemplateInfo::forms_and_root).is_none() {
        return root;
    }
    root.pick(choice)
}

/// What the code the `#[template]` macro writes uses: not an interface of Bails.
#[doc(hidden)]
pub mod __private {
    pub use inventory;

    use super::PageAttribute;

    /// A `bails:page` of a template of the program (#159), registered by the code of the `#[template]` macro.
    pub struct TemplatePageLink(pub(crate) PageAttribute);

    impl TemplatePageLink {
        /// The one the template wrote.
        pub const fn new(link: PageAttribute) -> Self {
            Self(link)
        }
    }

    inventory::collect!(TemplatePageLink);

    pub use crate::reread::{Source, current, files_read, read_again, same};

    /// The root a template's struct gives for `root` (#245).
    pub fn chosen(root: &'static super::Markup) -> &'static super::Markup {
        super::chosen(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "dialog.html:1:1";
    static FIRST: Markup = Markup::new("first", Element::new("p", &[], ElementKind::Normal), &[], AT);
    static BODY: [Node; 7] = [
        Node::Text("<!-- <h3 class=\"title\"> --><div class=\"header\"><h2 class=\"big title\""),
        Node::MessageAttribute(MessageAttribute::new("title", "close", AT)),
        Node::Text("><textarea><h3 class=\"title\"></textarea>"),
        Node::Message(Message::new("close", AT)),
        Node::Text("</h2></div><input value=\"<h4 class='title'>\"><h5 id=\"kept\" class=\"named\">"),
        Node::Child(&FIRST),
        Node::Text("<h6 class=\"late\"></h6>"),
    ];
    static DIALOG: Markup = Markup::new("dialog", Element::new("div", &[], ElementKind::Normal), &BODY, AT);
    static TWICE: Markup = Markup::new(
        "twice",
        Element::new("div", &[], ElementKind::Normal),
        &[Node::Text("<h2 class=\"title\">One</h2><h2 class=\"title\">Two</h2>")],
        AT,
    );

    #[test]
    fn the_one_element_of_a_class_in_the_static_start_of_a_body_is_found_where_its_name_ends() {
        let title = DIALOG.static_element("title").unwrap();
        assert_eq!(title.id(), None);
        let (node, before, after) = title.split(DIALOG.body()).unwrap();
        assert_eq!(node, 0);
        assert!(before.ends_with("<div class=\"header\"><h2"), "{before}");
        assert_eq!(after, " class=\"big title\"");
        assert_eq!(DIALOG.static_element("named").unwrap().id(), Some("kept"));
        let header = DIALOG.static_element("header").unwrap();
        assert_eq!(
            header.split(DIALOG.body()).unwrap().2,
            " class=\"header\"><h2 class=\"big title\""
        );

        // Not after the first component, not twice, not of another class, nor of another body.
        assert_eq!(DIALOG.static_element("late"), None);
        assert_eq!(TWICE.static_element("title"), None);
        assert_eq!(DIALOG.static_element("big title"), None);
        assert_eq!(title.split(TWICE.body()), None);
    }
}
