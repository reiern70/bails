//! The Ajax answer to an event whose handler keeps the page (#10): the components it added, each rendered alone from
//! the state it left, the scripts and style sheets they ask for (#60), the element to focus and the functions to
//! call.
//!
//! A component renders alone as it renders within the whole page: the walk down to it finds the templates it sits in,
//! for its texts (#11), whether a component around it is disabled, so that it writes no event URLs then, and the form
//! it sits in, whose fields are named after their paths from it (#9). It shows the feedback of the event (#9).
//!
//! An enclosure (#158) comes and goes with its child: an update of the child, or of a component on the way to it,
//! renders the enclosure in its place, the element it writes, or its placeholder while it is hidden, under the
//! enclosure's `id`. A `<bails:enclosure>`, which writes no element, has the update render the component whose markup
//! holds it.

use std::sync::Mutex;

use crate::ajax::{AjaxResponse, Call, Place, Update};
use crate::app::routes::Routes;
use crate::component::{OwnId, shows, unescape, warn_once};
use crate::event::Requested;
use crate::form::{Feedback, FormPart, PagePanels, Panels};
use crate::given::{Gifts, Given};
use crate::markup::Enclosure;
use crate::text::Scope;
use crate::{
    Component, ComponentPath, Error, ErrorKind, EventUrls, Head, HeadItem, Language, Markup, Mode, PageContext,
    RenderContext, Result, Texts,
};

/// How the page renders: what a [`RenderContext`] needs besides the component.
pub(crate) struct Rendering<'a> {
    pub(crate) mode: Mode,
    pub(crate) urls: &'a dyn EventUrls,
    pub(crate) routes: &'a Routes,
    pub(crate) texts: &'a Texts,
    pub(crate) language: &'a Language,
    /// The feedback of the event: its messages, and the input a form refused (#9).
    pub(crate) feedback: &'a Feedback,
    /// The request the components render for (#66).
    pub(crate) page: PageContext<'a>,
    /// The application's listeners, which change the Ajax attributes of the elements rendered (#186).
    pub(crate) listeners: &'a [Box<dyn crate::AjaxRequestListener>],
    /// The application's listeners of its components' rendering (#181).
    pub(crate) components: &'a [crate::lifecycle::Named<dyn crate::lifecycle::ComponentListener>],
    /// Whether their panics go to the hook before Bails' too (#156).
    pub(crate) forward_panics: bool,
    /// How often, at most, the files of a template are looked at in development mode (#255).
    pub(crate) poll: std::time::Duration,
    /// The lazy panel whose content the answer loads (#771).
    pub(crate) lazy: Option<&'a ComponentPath>,
}

/// What a handler, and the application's Ajax listeners (#152), asked the answer for, with its paths read.
#[derive(Default)]
pub(crate) struct Wanted {
    /// The components to render, none within another one, in the order they came.
    updates: Vec<Target>,
    focus: Option<Target>,
    prepended: Vec<Call>,
    calls: Vec<Call>,
    /// Where the elements of the components rendered go when the page lacks them, by the components' paths (#409).
    places: Vec<(ComponentPath, Place)>,
}

/// A component the answer renders or focuses.
struct Target {
    path: ComponentPath,
    /// Whether the answer leaves it out when the page has no component at its path, as when an Ajax listener, which
    /// serves every page, added it (#152); else that is an error.
    lenient: bool,
}

impl Wanted {
    /// Reads the paths of `requested`; `None` when it adds the page's root: the whole page, which the browser loads as
    /// the page's new version.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when a path is malformed.
    pub(crate) fn read(requested: Requested) -> Result<Option<Self>> {
        let updates = requested
            .updates
            .iter()
            .map(|path| read(path))
            .collect::<Result<Vec<_>>>()?;
        if updates.iter().any(ComponentPath::is_root) {
            return Ok(None);
        }
        let focus = requested.focus.as_deref().map(read).transpose()?;
        let places = requested
            .places
            .iter()
            .map(|(path, into, before)| {
                Ok((
                    read(path)?,
                    Place {
                        into: read(into)?.markup_id(),
                        before: before
                            .as_deref()
                            .map(read)
                            .transpose()?
                            .map(|before| before.markup_id()),
                    },
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut wanted = Self {
            prepended: requested.prepended,
            calls: requested.calls,
            places,
            ..Self::default()
        };
        for path in updates {
            wanted.add(path, false);
        }
        if let Some(path) = focus {
            wanted.focus(path, false);
        }
        Ok(Some(wanted))
    }

    /// Renders the component at `path`, which is not the root, unless a component added before holds it; it takes the
    /// place of those it holds. `lenient`: see [`Target::lenient`].
    pub(crate) fn add(&mut self, path: ComponentPath, lenient: bool) {
        if let Some(held) = self.updates.iter_mut().find(|other| path.is_within(&other.path)) {
            if held.path == path {
                held.lenient &= lenient;
            }
            return;
        }
        self.updates.retain(|other| !other.path.is_within(&path));
        self.updates.push(Target { path, lenient });
    }

    /// Moves the focus to the component at `path`, in place of the one asked for before.
    pub(crate) fn focus(&mut self, path: ComponentPath, lenient: bool) {
        self.focus = Some(Target { path, lenient });
    }

    /// Makes `call` after the others.
    pub(crate) fn call(&mut self, call: Call) {
        self.calls.push(call);
    }

    /// Makes `call` before the updates, after the others made then (#186).
    pub(crate) fn prepend(&mut self, call: Call) {
        self.prepended.push(call);
    }

    /// The paths of the components to render, none within another one, in the order they came.
    pub(crate) fn updates(&self) -> impl Iterator<Item = &ComponentPath> {
        self.updates.iter().map(|target| &target.path)
    }

    /// The answer, with the components rendered from `root` and `state`, as the page has them now; `None` when the page
    /// renders anew instead, as for an update of a `<bails:enclosure>` at the page's own level in production (#158).
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when a path names no component, unless it is lenient, or one
    /// that writes no element of its own, and in development, one that a `<bails:enclosure>` at the page's own level
    /// shows with; the errors of rendering.
    pub(crate) fn answer<S: Sync>(
        self,
        root: &dyn Component<S>,
        state: &S,
        rendering: &Rendering<'_>,
    ) -> Result<Option<AjaxResponse>> {
        // The way down to each component goes through the forms in the answer's language its render takes (#245), so
        // the component is rendered with the element, and focused by the id, of the form the page shows.
        let locale = if rendering.page.language() == rendering.language {
            rendering.page.locale()
        } else {
            rendering.language
        };
        let _chosen = crate::markup::choosing(locale, rendering.page.style().as_ref());
        let mut updates = Vec::with_capacity(self.updates.len());
        let mut head = Head::new();
        let rendered: Vec<ComponentPath> = self.updates().cloned().collect();
        let mut panels = Panels::of_page(root, state, (locale.clone(), rendering.page.style()));
        if rendering.lazy.is_none() {
            panels = panels.rendered(&rendered);
        }
        for target in &self.updates {
            match update(root, state, target, rendering, &panels)? {
                Updated::Shown(mut found, items) => {
                    found.place = self
                        .places
                        .iter()
                        .find(|(path, _)| *path == target.path)
                        .map(|(_, place)| place.clone());
                    updates.push(found);
                    for item in items {
                        head.add(item);
                    }
                }
                Updated::Hidden => {}
                Updated::Page => return Ok(None),
            }
        }
        let focus = match &self.focus {
            Some(target) => focus(root, state, target, rendering.mode)?,
            None => None,
        };
        Ok(Some(AjaxResponse {
            head: head.into_items(),
            prepend: self.prepended,
            updates,
            focus,
            append: self.calls,
            ..AjaxResponse::default()
        }))
    }
}

fn read(path: &str) -> Result<ComponentPath> {
    ComponentPath::parse(path).map_err(|error| Error::new(ErrorKind::Internal, format!("in the Ajax answer: {error}")))
}

/// What the answer does for a component it updates.
enum Updated {
    /// Its update, with the head items it and the components in it asked for (#60).
    Shown(Update, Vec<HeadItem>),
    /// Nothing: the page does not show it, because a component or an enclosure around it is hidden, or has no
    /// component there and the target is lenient.
    Hidden,
    /// The page renders anew (#158).
    Page,
}

/// The update of the component at `target`'s path: of the enclosure that shows with it, or with one on the way to it,
/// in its place (#158), or of the component that holds such a `<bails:enclosure>`.
///
/// A component whose element carries no id (#140), or that writes none of its own, cannot be updated: the page has no
/// element the answer could name. In development that is an error, which says so; in production the nearest component
/// around it that carries one is updated in its place, or the page renders anew when none does, with a warning the
/// first time for each place in a template.
fn update<S>(
    root: &dyn Component<S>,
    state: &S,
    target: &Target,
    rendering: &Rendering<'_>,
    panels: &dyn PagePanels,
) -> Result<Updated> {
    let path = &target.path;
    let mut found = Updated::Hidden;
    let mut holder = None;
    let mut no_id = None;
    let mut holder_location = "";
    walk(root, state, target, true, true, &mut |reached| {
        let base = |at: ComponentPath| {
            RenderContext::new(at, rendering.mode, rendering.urls)
                .with_poll(rendering.poll)
                .with_texts(rendering.texts, rendering.language.clone())
                .with_routes(rendering.routes)
                .with_listeners(rendering.listeners)
                .with_component_listeners(rendering.components, rendering.forward_panics)
                .with_feedback(rendering.feedback)
                .with_panels(panels)
                .with_page(rendering.page)
                .with_lazy(rendering.lazy)
        };
        match reached {
            Reached::Nowhere => {}
            Reached::Leaf(leaf) => {
                let cx = base(path.parent().unwrap_or_default())
                    .at_parent(leaf.scope, leaf.parent, leaf.enabled)
                    .in_form(leaf.form, leaf.inner_form)
                    .with_given(leaf.given);
                let (html, id, head) =
                    cx.render_update(leaf.id, leaf.component, leaf.markup, (leaf.holder, leaf.parent), state)?;
                match id {
                    OwnId::Id(id) => found = Updated::Shown(Update { id, html, place: None }, head),
                    OwnId::None => {
                        no_id = Some(format!(
                            "the Ajax answer updates `{path}`, a {} at {}, whose element carries no id, so the page \
                             cannot find it: give it `.with_markup_id()`, or update a component around it",
                            leaf.component.type_name(),
                            leaf.markup.location()
                        ));
                    }
                    OwnId::NoElement => {
                        no_id = Some(format!(
                            "the component at `{path}` writes no element of its own, so Ajax cannot update it: update \
                             a component around it, such as a Container ({}, at {})",
                            leaf.component.type_name(),
                            leaf.markup.location()
                        ));
                    }
                }
                if no_id.is_some() {
                    holder_location = leaf.markup.location();
                }
            }
            Reached::Enclosure(leaf) => {
                let cx = base(ancestor(path, leaf.at))
                    .at_parent(leaf.scope, leaf.markup, leaf.enabled)
                    .in_form(leaf.form, leaf.inner_form)
                    .with_given(leaf.given);
                let (html, id, head) = cx.render_enclosure_update(leaf.enclosure, leaf.holder, leaf.markup, state)?;
                found = Updated::Shown(Update { id, html, place: None }, head);
            }
            Reached::Holder { at, enclosure } => holder = Some((at, enclosure)),
        }
        Ok(())
    })?;
    if let Some(problem) = no_id {
        if rendering.mode == Mode::Development {
            return Err(Error::new(ErrorKind::Internal, problem));
        }
        warn_once("update without an id", holder_location, || {
            format!("{problem}; the component around it that carries an id is updated in its place")
        });
        return match path.parent() {
            Some(parent) if !parent.is_root() => update(
                root,
                state,
                &Target {
                    path: parent,
                    lenient: target.lenient,
                },
                rendering,
                panels,
            ),
            _ => Ok(Updated::Page),
        };
    }
    match holder {
        None => Ok(found),
        Some((0, enclosure)) => page_level(path, enclosure, rendering.mode),
        Some((at, _)) => update(
            root,
            state,
            &Target {
                path: ancestor(path, at),
                lenient: target.lenient,
            },
            rendering,
            panels,
        ),
    }
}

/// The answer to an update of the component at `path`, which `enclosure`, a `<bails:enclosure>` at the page's own
/// level, shows with (#158): there is no element around it to update. In development, an error that says so; in
/// production, the page renders anew, with a warning the first time for each enclosure.
fn page_level(path: &ComponentPath, enclosure: &'static Enclosure, mode: Mode) -> Result<Updated> {
    let problem = format!(
        "the Ajax answer updates `{path}`, which the <bails:enclosure> at {} shows with, but the enclosure is at the \
         page's own level, with no element around it to update: put bails:enclosure=\"…\" on an element around what it \
         holds instead",
        enclosure.location()
    );
    if mode == Mode::Development {
        return Err(Error::new(ErrorKind::Internal, problem));
    }
    static WARNED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut warned = WARNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !warned.contains(&enclosure.location()) {
        warned.push(enclosure.location());
        tracing::warn!("{problem}; the page renders anew");
    }
    Ok(Updated::Page)
}

/// The path of the component at depth `at` on `path`.
fn ancestor(path: &ComponentPath, at: usize) -> ComponentPath {
    path.ancestors()
        .find(|ancestor| ancestor.depth() == at)
        .unwrap_or_default()
}

/// The markup id of the element of the component at `target`'s path, to focus; `None` when the page does not show it.
///
/// A component whose element carries no id (#140) cannot be focused: an error in development, which says so; in
/// production nothing is focused, with a warning the first time for each place in a template.
fn focus<S>(root: &dyn Component<S>, state: &S, target: &Target, mode: Mode) -> Result<Option<String>> {
    let path = &target.path;
    let mut found = None;
    let mut problem = None;
    walk(root, state, target, false, false, &mut |reached| {
        if let Reached::Leaf(leaf) = reached
            && crate::configure::visible(leaf.component, path.as_str(), state)
        {
            let own = leaf
                .markup
                .element()
                .filter(|_| leaf.markup.has_tag())
                .and_then(|element| element.attribute("id"));
            let carried = leaf.markup.is_labelled()
                || leaf.component.has_markup_id()
                || matches!(leaf.component.form_part(), Some(FormPart::Form(_) | FormPart::Field(_)));
            match own {
                Some(id) => found = Some(unescape(id)),
                None if carried => found = Some(path.markup_id()),
                None => {
                    problem = Some((
                        format!(
                            "the Ajax answer focuses `{path}`, a {} at {}, whose element carries no id, so the page \
                             cannot find it: give it `.with_markup_id()`",
                            leaf.component.type_name(),
                            leaf.markup.location()
                        ),
                        leaf.markup.location(),
                    ));
                }
            }
        }
        Ok(())
    })?;
    if let Some((problem, location)) = problem {
        if mode == Mode::Development {
            return Err(Error::new(ErrorKind::Internal, problem));
        }
        warn_once("focus without an id", location, || {
            format!("{problem}; nothing is focused")
        });
    }
    Ok(found)
}

/// Where a walk to a component ends.
enum Reached<'a, S> {
    /// Nowhere the page shows: a component on the way is hidden, or an enclosure the component sits in, or one on the
    /// way does (#158); or there is no component there and the target is lenient.
    Nowhere,
    /// The component.
    Leaf(Leaf<'a, S>),
    /// An enclosure with an element, which shows with the component, or with one on the way to it (#158).
    Enclosure(EnclosureLeaf<'a, S>),
    /// A `<bails:enclosure>`, which writes no element, shows with the component, or with one on the way to it
    /// (#158): the component whose markup holds it is at depth `at`.
    Holder { at: usize, enclosure: &'static Enclosure },
}

/// An enclosure at the end of a walk (#158), with what rendering it alone needs.
struct EnclosureLeaf<'a, S> {
    enclosure: &'static Enclosure,
    /// The component whose markup holds it.
    holder: &'a dyn Component<S>,
    /// The markup of that component.
    markup: &'a Markup,
    /// The depth of that component.
    at: usize,
    /// Whether that component and the components around it are all enabled.
    enabled: bool,
    /// The templates the components in the enclosure sit in.
    scope: Scope,
    /// The depth of the outermost form around them.
    form: Option<usize>,
    /// The depth of the innermost form around them.
    inner_form: Option<usize>,
    /// The values the components on the way give them (#287), the holder's included.
    given: Gifts,
}

/// The component at the end of a walk, with what rendering it alone needs.
struct Leaf<'a, S> {
    id: &'a str,
    component: &'a dyn Component<S>,
    markup: &'a Markup,
    /// The component around it.
    holder: &'a dyn Component<S>,
    /// The markup of the component around it.
    parent: &'a Markup,
    /// Whether the components around it are all enabled.
    enabled: bool,
    /// The templates it sits in.
    scope: Scope,
    /// The depth of the outermost form around it, which names its fields (#142).
    form: Option<usize>,
    /// The depth of the innermost form around it.
    inner_form: Option<usize>,
    /// The values the components around it give it (#287).
    given: Gifts,
}

/// Walks from the page's `root` down to the component at `target`'s path, which is not the root, and calls `found` with
/// where it ends: the component, or nowhere when the page does not show it. With `enclosing`, it ends at an enclosure
/// on the way that shows with the component, or with one on the way to it (#158). With `giving`, it asks each component
/// on the way for the values it gives the ones inside it (#287), once, from the root down, for the component's render.
///
/// An error of kind [`Internal`](ErrorKind::Internal) when there is no component at the path and the target is not
/// lenient.
fn walk<S>(
    root: &dyn Component<S>,
    state: &S,
    target: &Target,
    enclosing: bool,
    giving: bool,
    found: &mut dyn FnMut(Reached<'_, S>) -> Result<()>,
) -> Result<()> {
    let path = &target.path;
    let segments: Vec<&str> = path.segments().collect();
    if segments.is_empty() {
        return Err(Error::new(
            ErrorKind::Internal,
            "in the Ajax answer: the page itself has no element of its own",
        ));
    }
    let way = Way {
        path,
        lenient: target.lenient,
        enclosing,
        state,
        scope: Scope::default(),
        enabled: true,
        form: None,
        inner_form: None,
        given: giving.then(Gifts::new),
    };
    way.down(root, Markup::empty(), &segments, found)
}

/// Where a walk is: the templates it went through, whether every component on the way is enabled, and the depths of
/// the outermost and the innermost form on the way.
struct Way<'p, S> {
    path: &'p ComponentPath,
    /// Whether a path that names no component leads nowhere, instead of being an error.
    lenient: bool,
    /// Whether the walk ends at an enclosure that shows with the component it walks to (#158).
    enclosing: bool,
    state: &'p S,
    scope: Scope,
    enabled: bool,
    form: Option<usize>,
    inner_form: Option<usize>,
    /// The values the components on the way give (#287), when the walk asks for them.
    given: Option<Gifts>,
}

impl<S> Way<'_, S> {
    /// Goes from `component`, at `markup`, down the segments of `here`, which are not none.
    fn down(
        mut self,
        component: &dyn Component<S>,
        markup: &Markup,
        here: &[&str],
        found: &mut dyn FnMut(Reached<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let depth = self.path.depth() - here.len();
        let configured = crate::configure::configured(component, self.path.prefix(depth), self.state);
        if !configured.is_visible() {
            return found(Reached::Nowhere);
        }
        self.enabled = self.enabled && configured.is_enabled();
        if let Some(given) = &mut self.given {
            component.provide(self.state, &mut Given::new(given, depth));
        }
        if let Some(FormPart::Form(_)) = component.form_part() {
            self.form.get_or_insert(depth);
            self.inner_form = Some(depth);
        }
        let Some((id, rest)) = here.split_first() else {
            return found(Reached::Nowhere);
        };
        let at = self.path.prefix(depth);
        let Some(child) = crate::configure::asking(markup, at, || component.child(markup, self.state, id)) else {
            if self.lenient {
                return found(Reached::Nowhere);
            }
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the Ajax answer names `{}`, but there is no component there", self.path),
            ));
        };
        self.scope.down(markup, child.markup());
        // The enclosures the child sits in, the outermost first, unless it is an item of a repeater, which sits in its
        // repeater's (#158).
        let mut enclosures = Vec::new();
        if !std::ptr::eq(markup, child.markup()) {
            let mut enclosure = child.markup().enclosure();
            while let Some(around) = enclosure {
                enclosures.push(around);
                enclosure = around.outer();
            }
        }
        for enclosure in enclosures.into_iter().rev() {
            if self.enclosing && enclosure.child().starts_with(here) {
                // It shows with the component walked to, or with one on the way to it: it renders in its place.
                if enclosure.element().is_none() {
                    return found(Reached::Holder { at: depth, enclosure });
                }
                self.scope.pop();
                return found(Reached::Enclosure(EnclosureLeaf {
                    enclosure,
                    holder: component,
                    markup,
                    at: depth,
                    enabled: self.enabled,
                    scope: self.scope,
                    form: self.form,
                    inner_form: self.inner_form,
                    given: self.given.unwrap_or_default(),
                }));
            }
            if !shows(component, self.path.prefix(depth), markup, enclosure, self.state) {
                return found(Reached::Nowhere);
            }
        }
        if rest.is_empty() {
            // The templates the child sits in, but not the child itself: rendering it goes down to it.
            self.scope.pop();
            return found(Reached::Leaf(Leaf {
                id,
                component: child.component(),
                markup: child.markup(),
                holder: component,
                parent: markup,
                enabled: self.enabled,
                scope: self.scope,
                form: self.form,
                inner_form: self.inner_form,
                given: self.given.unwrap_or_default(),
            }));
        }
        self.down(child.component(), child.markup(), rest, found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(texts: &[&str]) -> Vec<ComponentPath> {
        texts.iter().map(|text| ComponentPath::parse(text).unwrap()).collect()
    }

    fn outermost(texts: &[&str]) -> Vec<ComponentPath> {
        let mut wanted = Wanted::default();
        for path in paths(texts) {
            wanted.add(path, false);
        }
        wanted.updates().cloned().collect()
    }

    #[test]
    fn a_component_within_another_one_renders_with_it_once() {
        assert_eq!(
            outermost(&["form:name", "count", "form", "count", "form:buttons:save", "formal"]),
            paths(&["count", "form", "formal"])
        );
    }

    #[test]
    fn a_path_added_by_the_handler_and_by_a_listener_is_not_lenient() {
        let mut wanted = Wanted::default();
        wanted.add(ComponentPath::parse("feedback").unwrap(), true);
        wanted.add(ComponentPath::parse("feedback").unwrap(), false);
        wanted.add(ComponentPath::parse("count").unwrap(), false);
        wanted.add(ComponentPath::parse("count").unwrap(), true);

        assert!(wanted.updates.iter().all(|target| !target.lenient));
    }

    #[test]
    fn the_root_asks_for_the_whole_page() {
        let requested = Requested {
            updates: vec!["count".into(), String::new()],
            places: Vec::new(),
            focus: None,
            prepended: Vec::new(),
            calls: Vec::new(),
        };

        assert!(Wanted::read(requested).unwrap().is_none());
    }

    #[test]
    fn a_malformed_path_is_an_internal_error() {
        let requested = Requested {
            updates: vec!["form::name".into()],
            places: Vec::new(),
            focus: None,
            prepended: Vec::new(),
            calls: Vec::new(),
        };

        let error = Wanted::read(requested).err().unwrap();
        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("form::name"), "{error}");
    }
}
