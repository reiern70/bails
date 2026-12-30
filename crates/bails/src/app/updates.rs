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

use std::collections::{BTreeMap, HashMap};
use std::ops::Bound;
use std::sync::Mutex;

use crate::ajax::{AjaxResponse, Call, Place, Update};
use crate::app::routes::Routes;
use crate::component::{Beside, LimitsAround, OwnId, limits_within, shows, unescape, warn_once};
use crate::event::{Placed, Removal, Requested, Spot};
use crate::form::{Feedback, FormPart, PagePanels, Panels};
use crate::given::{Gifts, Given};
use crate::handle::{Address, Handle};
use crate::markup::Enclosure;
use crate::text::Scope;
use crate::{
    Child, Component, ComponentPath, Error, ErrorKind, EventUrls, Head, Language, Markup, Mode, PageContext,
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
    /// What the debug bar's panel shows of the answer (#1394).
    pub(crate) recording: Option<&'a crate::recording::Recording>,
}

/// What a handler, and the application's Ajax listeners (#152), asked the answer for, with its paths read.
#[derive(Default)]
pub(crate) struct Wanted {
    /// The components to render, none within another one, in the order they came; `None` where one was that another
    /// added later holds.
    updates: Vec<Option<Target>>,
    /// Where each of them is in `updates`, by its path's text.
    positions: BTreeMap<String, usize>,
    focus: Option<Target>,
    prepended: Vec<Call>,
    calls: Vec<Call>,
    /// Where the elements of the components rendered go when the page lacks them, by the components' paths (#409).
    places: HashMap<ComponentPath, Place>,
    /// The components asked to leave the page (#1393), whose handles are not looked for yet.
    removing: Vec<Removal>,
    /// The paths of the components whose elements leave the page.
    removals: Vec<ComponentPath>,
}

/// A component the answer renders or focuses.
struct Target {
    path: ComponentPath,
    /// Whether the answer leaves it out when the page has no component at its path, as when an Ajax listener, which
    /// serves every page, added it (#152); else that is an error.
    lenient: bool,
    /// Whether the answer renders it only for the messages it shows (#1528).
    for_messages: bool,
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
        let mut places = HashMap::with_capacity(requested.places.len());
        for placed in &requested.places {
            let (path, place) = place(placed, &|handle| {
                Err(Error::new(
                    ErrorKind::Internal,
                    format!("in the Ajax answer: {handle:?} was not looked for"),
                ))
            })?;
            places.entry(path).or_insert(place);
        }
        let mut wanted = Self {
            prepended: requested.prepended,
            calls: requested.calls,
            places,
            removing: requested.removals,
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
        let text = path.as_str();
        if let Some((len, at)) = self.held(&path) {
            if len == text.len()
                && let Some(held) = &mut self.updates[at]
            {
                held.lenient &= lenient;
            }
            return;
        }
        // The paths within this one start with it and the separator, so they come one after the other.
        let within = format!("{text}{}", ComponentPath::SEPARATOR);
        while let Some((inner, at)) = self
            .positions
            .range::<str, _>((Bound::Included(within.as_str()), Bound::Unbounded))
            .next()
            .filter(|(inner, _)| inner.starts_with(&within))
            .map(|(inner, at)| (inner.clone(), *at))
        {
            self.positions.remove(&inner);
            self.updates[at] = None;
        }
        self.positions.insert(text.to_owned(), self.updates.len());
        self.updates.push(Some(Target {
            path,
            lenient,
            for_messages: false,
        }));
    }

    /// Renders the component at `path` for the messages it shows alone (#1528), unless one added before is it or holds
    /// it, which [`renders`](Self::renders) tells.
    pub(crate) fn add_for_messages(&mut self, path: ComponentPath) {
        if self.renders(&path) {
            return;
        }
        self.add(path, true);
        if let Some(Some(target)) = self.updates.last_mut() {
            target.for_messages = true;
        }
    }

    /// Whether the answer renders the component at `path`, by itself or within another.
    pub(crate) fn renders(&self, path: &ComponentPath) -> bool {
        self.held(path).is_some()
    }

    /// The length of the path of the component to render that is at `path` or holds it, and where it is in `updates`.
    fn held(&self, path: &ComponentPath) -> Option<(usize, usize)> {
        (1..=path.depth()).find_map(|depth| {
            let around = path.prefix(depth);
            Some((around.len(), *self.positions.get(around)?))
        })
    }

    /// The markup ids of the elements that leave the page (#1393), but for those of the components the answer renders
    /// from `root`; development warns of one the page still shows.
    fn removed<S>(&self, root: &dyn Component<S>, state: &S, mode: Mode) -> Result<Vec<String>> {
        let mut ids = Vec::with_capacity(self.removals.len());
        for path in &self.removals {
            let held = self.held(path).is_some();
            if (held || mode == Mode::Development)
                && let Some(visible) = there(root, state, path)?
            {
                if held {
                    continue;
                }
                if visible {
                    tracing::warn!(
                        "the Ajax answer takes `{path}` out of the page, but the state still has it: the next render \
                         around it brings it back"
                    );
                }
            }
            ids.push(path.markup_id());
        }
        Ok(ids)
    }

    /// Puts the element of the component `placed` names where it says, unless a place was asked for before for it;
    /// `find` gives the path of the component that carries a handle.
    pub(crate) fn place(&mut self, placed: &Placed, find: &dyn Fn(Handle) -> Result<ComponentPath>) -> Result<()> {
        let (path, place) = place(placed, find)?;
        self.places.entry(path).or_insert(place);
        Ok(())
    }

    /// Has what `removal` names leave the page (#1393).
    pub(crate) fn removing(&mut self, removal: Removal) {
        self.removing.push(removal);
    }

    /// The components asked to leave the page, for [`remove`](Self::remove) to give back their paths.
    pub(crate) fn take_removing(&mut self) -> Vec<Removal> {
        std::mem::take(&mut self.removing)
    }

    /// Takes the element of the component at `path` out of the page (#1393).
    pub(crate) fn remove(&mut self, path: ComponentPath) {
        if !self.removals.contains(&path) {
            self.removals.push(path);
        }
    }

    /// Moves the focus to the component at `path`, in place of the one asked for before.
    pub(crate) fn focus(&mut self, path: ComponentPath, lenient: bool) {
        self.focus = Some(Target {
            path,
            lenient,
            for_messages: false,
        });
    }

    /// Makes `call` after the others.
    pub(crate) fn call(&mut self, call: Call) {
        self.calls.push(call);
    }

    /// Makes `calls` among the handler's own, each after as many of them as it says; they come in that order.
    pub(crate) fn call_among(&mut self, calls: Vec<(usize, Call)>) {
        for (before, (at, call)) in calls.into_iter().enumerate() {
            self.calls.insert((at + before).min(self.calls.len()), call);
        }
    }

    /// Makes `call` before the updates, after the others made then (#186).
    pub(crate) fn prepend(&mut self, call: Call) {
        self.prepended.push(call);
    }

    /// The paths of the components to render, none within another one, in the order they came.
    pub(crate) fn updates(&self) -> impl Iterator<Item = &ComponentPath> {
        self.updates.iter().flatten().map(|target| &target.path)
    }

    /// The answer, with the components rendered from `root` and `state`, as the page has them now; `None` when the page
    /// renders anew instead, as for an update of a `<bails:enclosure>` at the page's own level in production (#158).
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when a path names no component, unless it is lenient, or one
    /// that writes no element of its own, and in development, one that a `<bails:enclosure>` at the page's own level
    /// shows with; the errors of rendering.
    pub(crate) fn answer<S: Sync>(
        mut self,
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
        let mut labels = BTreeMap::new();
        let rendered: Vec<ComponentPath> = self.updates().cloned().collect();
        let mut panels = Panels::of_page(root, state, (locale.clone(), rendering.page.style()));
        if rendering.lazy.is_none() {
            panels = panels.rendered(&rendered);
        }
        let targets: Vec<&Target> = self.updates.iter().flatten().collect();
        for (target, updated) in targets.iter().zip(update(root, state, &targets, rendering, &panels)) {
            match updated? {
                Updated::Shown(mut found, beside) => {
                    found.place = self.places.remove(&target.path);
                    updates.push(found);
                    labels.extend(beside.labels);
                    for item in beside.head {
                        head.add(item);
                    }
                }
                Updated::Hidden | Updated::Again => {}
                Updated::Page => return Ok(None),
            }
        }
        let focus = match &self.focus {
            Some(target) => focus(root, state, target, rendering.mode)?,
            None => None,
        };
        let removals = self.removed(root, state, rendering.mode)?;
        Ok(Some(AjaxResponse {
            head: head.into_items(),
            prepend: self.prepended,
            updates,
            removals,
            labels,
            focus,
            append: self.calls,
            ..AjaxResponse::default()
        }))
    }
}

/// The path of the component `placed` places, and where its element goes.
fn place(placed: &Placed, find: &dyn Fn(Handle) -> Result<ComponentPath>) -> Result<(ComponentPath, Place)> {
    let at = |spot: &Spot| {
        let path = match &spot.component {
            Address::Path(path) => read(path)?,
            Address::Handle(handle) => find(*handle)?,
        };
        inside(path, spot.inner.as_deref())
    };
    let place = Place {
        into: at(&placed.into)?.markup_id(),
        before: placed
            .before
            .as_ref()
            .map(at)
            .transpose()?
            .map(|before| before.markup_id()),
    };
    Ok((at(&placed.component)?, place))
}

/// Reads a path a handler gave.
pub(crate) fn read(path: &str) -> Result<ComponentPath> {
    ComponentPath::parse(path).map_err(|error| Error::new(ErrorKind::Internal, format!("in the Ajax answer: {error}")))
}

/// The path of the component at `inner` below the one at `path`, or `path` without one.
pub(crate) fn inside(mut path: ComponentPath, inner: Option<&str>) -> Result<ComponentPath> {
    for id in inner
        .into_iter()
        .flat_map(|inner| inner.split(ComponentPath::SEPARATOR))
    {
        path.push(id)
            .map_err(|error| Error::internal("a component inside another has no path", error))?;
    }
    Ok(path)
}

/// What the answer does for a component it updates.
enum Updated {
    /// Its update, with what goes with it.
    Shown(Update, Beside),
    /// Nothing: the page does not show it, because a component or an enclosure around it is hidden, or has no
    /// component there and the target is lenient.
    Hidden,
    /// The page renders anew (#158).
    Page,
    /// Nothing: another target's update holds the component updated in its place (#1113).
    Again,
}

/// The update of the component at each target's path, in the targets' order: of the enclosure that shows with it, or
/// with one on the way to it, in its place (#158), or of the component that holds such a `<bails:enclosure>`.
///
/// A component whose element carries no id (#140), or that writes none of its own, cannot be updated: the page has no
/// element the answer could name. In development that is an error, which says so; in production the nearest component
/// around it that carries one is updated in its place, or the page renders anew when none does, with a warning the
/// first time for each place in a template. A component updated in the place of many targets renders once (#1113).
fn update<S>(
    root: &dyn Component<S>,
    state: &S,
    targets: &[&Target],
    rendering: &Rendering<'_>,
    panels: &dyn PagePanels,
) -> Vec<Result<Updated>> {
    let mut ends: Vec<Option<Result<End>>> = targets.iter().map(|_| None).collect();
    walk(root, state, targets, true, true, &mut |at, reached| {
        ends[at] = Some(reached.and_then(|reached| render(targets[at], reached, state, rendering, panels)));
    });
    let mut arounds: Vec<Target> = Vec::new();
    let mut places: HashMap<ComponentPath, usize> = HashMap::new();
    let mut updated: Vec<Result<Updated>> = Vec::with_capacity(targets.len());
    let mut waiting = Vec::new();
    for (index, (target, end)) in targets.iter().zip(ends).enumerate() {
        match outcome(&target.path, end, rendering.mode) {
            Outcome::Done(done) => updated.push(done),
            Outcome::Around(path) => {
                let place = *places.entry(path).or_insert_with_key(|path| {
                    arounds.push(Target {
                        path: path.clone(),
                        lenient: true,
                        for_messages: false,
                    });
                    arounds.len() - 1
                });
                arounds[place].lenient &= target.lenient;
                waiting.push((index, place));
                updated.push(Ok(Updated::Again));
            }
        }
    }
    if !arounds.is_empty() {
        let around: Vec<&Target> = arounds.iter().collect();
        let mut done: Vec<Option<Result<Updated>>> = update(root, state, &around, rendering, panels)
            .into_iter()
            .map(Some)
            .collect();
        for (index, place) in waiting {
            if let Some(first) = done[place].take() {
                updated[index] = first;
            }
        }
    }
    updated
}

enum Outcome {
    Done(Result<Updated>),
    /// The component around it at this path is updated in its place.
    Around(ComponentPath),
}

/// What comes of the update of the component at `path` whose walk ended at `end`, `None` when the page hides it.
fn outcome(path: &ComponentPath, end: Option<Result<End>>, mode: Mode) -> Outcome {
    let end = match end {
        None => return Outcome::Done(Ok(Updated::Hidden)),
        Some(Err(error)) => return Outcome::Done(Err(error)),
        Some(Ok(end)) => end,
    };
    match end {
        End::Updated(updated) => Outcome::Done(Ok(updated)),
        End::NoId { problem, location } => {
            if mode == Mode::Development {
                return Outcome::Done(Err(Error::new(ErrorKind::Internal, problem)));
            }
            warn_once("update without an id", location, || {
                format!("{problem}; the component around it that carries an id is updated in its place")
            });
            match path.parent() {
                Some(parent) if !parent.is_root() => Outcome::Around(parent),
                _ => Outcome::Done(Ok(Updated::Page)),
            }
        }
        End::Holder { at: 0, enclosure } => Outcome::Done(page_level(path, enclosure, mode)),
        End::Holder { at, .. } => Outcome::Around(ancestor(path, at)),
    }
}

/// What rendering where a walk ended gives.
enum End {
    Updated(Updated),
    /// The component's element carries no id, or it writes none: `problem` says so, for its markup at `location`.
    NoId {
        problem: String,
        location: &'static str,
    },
    /// See [`Reached::Holder`].
    Holder {
        at: usize,
        enclosure: &'static Enclosure,
    },
}

/// Renders where the walk to the component of `target` ended.
fn render<S>(
    target: &Target,
    reached: Reached<'_, S>,
    state: &S,
    rendering: &Rendering<'_>,
    panels: &dyn PagePanels,
) -> Result<End> {
    let path = &target.path;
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
            .with_for_messages(target.for_messages.then_some(path))
            .with_recording(rendering.recording)
    };
    Ok(match reached {
        Reached::Nowhere => End::Updated(Updated::Hidden),
        Reached::Leaf(leaf) => {
            let cx = base(path.parent().unwrap_or_default())
                .at_parent(leaf.scope, leaf.parent, leaf.enabled)
                .in_form(leaf.form, leaf.inner_form)
                .in_limits(leaf.limits)
                .with_given(leaf.given);
            let (html, id, beside) =
                cx.render_update(leaf.id, leaf.component, leaf.markup, (leaf.holder, leaf.parent), state)?;
            let location = leaf.markup.location();
            let problem = match id {
                OwnId::Id(id) => return Ok(End::Updated(Updated::Shown(Update { id, html, place: None }, beside))),
                OwnId::None => format!(
                    "the Ajax answer updates `{path}`, a {} at {location}, whose element carries no id, so the page \
                     cannot find it: give it `.with_markup_id()`, or update a component around it",
                    leaf.component.type_name(),
                ),
                OwnId::NoElement => format!(
                    "the component at `{path}` writes no element of its own, so Ajax cannot update it: update a \
                     component around it, such as a Container ({}, at {location})",
                    leaf.component.type_name(),
                ),
            };
            End::NoId { problem, location }
        }
        Reached::Enclosure(leaf) => {
            let cx = base(ancestor(path, leaf.at))
                .at_parent(leaf.scope, leaf.markup, leaf.enabled)
                .in_form(leaf.form, leaf.inner_form)
                .in_limits(leaf.limits)
                .with_given(leaf.given);
            let (html, id, beside) = cx.render_enclosure_update(leaf.enclosure, leaf.holder, leaf.markup, state)?;
            End::Updated(Updated::Shown(Update { id, html, place: None }, beside))
        }
        Reached::Holder { at, enclosure } => End::Holder { at, enclosure },
    })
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

/// The id of the element to focus for the component at `target`'s path: its own, or that of the control a widget has
/// inside it (#1843); `None` when the page does not show it.
///
/// A component whose element carries no id (#140) cannot be focused: an error in development, which says so; in
/// production nothing is focused, with a warning the first time for each place in a template.
fn focus<S>(root: &dyn Component<S>, state: &S, target: &Target, mode: Mode) -> Result<Option<String>> {
    let path = &target.path;
    let mut found = None;
    let mut problem = None;
    let mut failed = None;
    walk(root, state, &[target], false, false, &mut |_, reached| {
        let reached = reached.unwrap_or_else(|error| {
            failed = Some(error);
            Reached::Nowhere
        });
        if let Reached::Leaf(leaf) = reached
            && crate::configure::visible(leaf.component, path.as_str(), state)
        {
            let own = leaf
                .markup
                .element()
                .filter(|_| leaf.markup.has_tag())
                .and_then(|element| element.attribute("id"));
            // A repeater's row renders into its repeater's markup, and writes its id (#857).
            let carried = std::ptr::eq(leaf.markup, leaf.parent)
                || leaf.markup.is_labelled()
                || leaf.component.has_markup_id()
                || matches!(leaf.component.form_part(), Some(FormPart::Form(_) | FormPart::Field(_)));
            match own {
                Some(id) => found = Some(leaf.component.control_id(unescape(id))),
                None if carried => found = Some(leaf.component.control_id(path.markup_id())),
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
    });
    if let Some(error) = failed {
        return Err(error);
    }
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

/// Whether the component at `path` is visible, `None` when the page has none there.
fn there<S>(root: &dyn Component<S>, state: &S, path: &ComponentPath) -> Result<Option<bool>> {
    let target = Target {
        path: path.clone(),
        lenient: true,
        for_messages: false,
    };
    let mut there = Ok(None);
    walk(root, state, &[&target], false, false, &mut |_, reached| match reached {
        Ok(Reached::Leaf(leaf)) => {
            there = Ok(Some(crate::configure::visible(leaf.component, path.as_str(), state)));
        }
        Ok(_) => {}
        Err(error) => there = Err(error),
    });
    there
}

/// Where a walk to a component ends.
enum Reached<'a, S> {
    /// Nowhere the page shows: a component on the way is hidden, or an enclosure the component sits in, or one on the
    /// way does (#158); or there is no component there and the target is lenient, or a row that is gone (#1866).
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
    /// The limits of the forms around (#1584).
    limits: LimitsAround,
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
    /// The limits of the forms around (#1584).
    limits: LimitsAround,
    /// The values the components around it give it (#287).
    given: Gifts,
}

/// Walks from the page's `root` down to the components at the paths of `targets`, none of which is the root, and calls
/// `found` with each target's index and where its walk ends: the component, or nowhere when the page does not show it.
/// With `enclosing`, it ends at an enclosure on the way that shows with the component, or with one on the way to it
/// (#158). With `giving`, it asks each component on the way for the values it gives the ones inside it (#287), once,
/// from the root down, for the components' render.
///
/// It goes through each component once for all the targets in it, so a list finds its rows in one pass (#1012); `found`
/// hears of the targets in the tree's order, not in their own.
///
/// An error of kind [`Internal`](ErrorKind::Internal) for a target with no component at its path that is not lenient.
fn walk<S>(
    root: &dyn Component<S>,
    state: &S,
    targets: &[&Target],
    enclosing: bool,
    giving: bool,
    found: &mut Found<'_, S>,
) {
    let mut goals = Vec::with_capacity(targets.len());
    for (index, target) in targets.iter().enumerate() {
        let segments: Vec<&str> = target.path.segments().collect();
        if segments.is_empty() {
            found(
                index,
                Err(Error::new(
                    ErrorKind::Internal,
                    "in the Ajax answer: the page itself has no element of its own",
                )),
            );
        } else {
            goals.push(Goal {
                index,
                target,
                segments,
            });
        }
    }
    if goals.is_empty() {
        return;
    }
    let way = Way {
        depth: 0,
        enclosing,
        state,
        scope: Scope::default(),
        enabled: true,
        form: None,
        inner_form: None,
        limits: None,
        given: giving.then(Gifts::new),
    };
    way.down(root, Markup::empty(), &goals.iter().collect::<Vec<_>>(), found);
}

/// Hears where the walk to the target at an index ends.
type Found<'f, S> = dyn FnMut(usize, Result<Reached<'_, S>>) + 'f;

/// A component a walk goes to.
struct Goal<'t> {
    /// Where its target is among those of the walk.
    index: usize,
    target: &'t Target,
    /// The segments of its path.
    segments: Vec<&'t str>,
}

/// The goals at or below each child of the component at `depth`, the child's id first, in the order they came.
fn by_child<'g, 't>(goals: &[&'g Goal<'t>], depth: usize) -> (Vec<&'t str>, Vec<Vec<&'g Goal<'t>>>) {
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut ids = Vec::new();
    let mut groups: Vec<Vec<&Goal<'_>>> = Vec::new();
    for goal in goals {
        let id = goal.segments[depth];
        let place = *places.entry(id).or_insert_with(|| {
            ids.push(id);
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[place].push(*goal);
    }
    (ids, groups)
}

/// Where a walk is: the templates it went through, whether every component on the way is enabled, and the depths of
/// the outermost and the innermost form on the way.
struct Way<'p, S> {
    /// The depth of the component it is at.
    depth: usize,
    /// Whether the walk ends at an enclosure that shows with the component it walks to (#158).
    enclosing: bool,
    state: &'p S,
    scope: Scope,
    enabled: bool,
    form: Option<usize>,
    inner_form: Option<usize>,
    /// The limits of the forms around (#1584).
    limits: LimitsAround,
    /// The values the components on the way give (#287), when the walk asks for them.
    given: Option<Gifts>,
}

impl<S> Clone for Way<'_, S> {
    fn clone(&self) -> Self {
        Self {
            scope: self.scope.clone(),
            given: self.given.clone(),
            ..*self
        }
    }
}

impl<S> Way<'_, S> {
    /// Goes from `component`, at `markup`, down to `goals`, which are not none and are all below it.
    fn down(mut self, component: &dyn Component<S>, markup: &Markup, goals: &[&Goal<'_>], found: &mut Found<'_, S>) {
        let depth = self.depth;
        let Some(first) = goals.first() else { return };
        let at = first.target.path.prefix(depth);
        let configured = crate::configure::configured(component, at, self.state);
        if !configured.is_visible() {
            return nowhere(goals, found);
        }
        self.enabled = self.enabled && configured.is_enabled();
        if let Some(given) = &mut self.given {
            component.provide(self.state, &mut Given::new(given, depth));
        }
        if let Some(FormPart::Form(form)) = component.form_part() {
            self.limits = limits_within(self.limits, form.limits(), depth);
            self.form.get_or_insert(depth);
            self.inner_form = Some(depth);
        }
        let (ids, groups) = by_child(goals, depth);
        let children = crate::configure::asking(markup, at, || component.find_children(markup, self.state, &ids));
        for ((id, goals), child) in ids.iter().zip(groups).zip(children) {
            match child {
                Some(child) => self.clone().child(component, (markup, at), id, &child, goals, found),
                None if goals.iter().any(|goal| !goal.target.lenient) && holds_rows(component, markup, self.state) => {
                    tracing::debug!(
                        "the Ajax answer names the row `{id}` of `{at}`, which is gone, so it leaves the row out"
                    );
                    nowhere(&goals, found);
                }
                None => {
                    for goal in goals {
                        found(goal.index, goal.missing());
                    }
                }
            }
        }
    }

    /// Goes on to `goals`, which are at or below `child`, the child `id` of `component`, at its markup and path `at`.
    fn child(
        mut self,
        component: &dyn Component<S>,
        (markup, at): (&Markup, &str),
        id: &str,
        child: &Child<'_, S>,
        mut goals: Vec<&Goal<'_>>,
        found: &mut Found<'_, S>,
    ) {
        let depth = self.depth;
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
            if self.enclosing {
                // It shows with the component walked to, or with one on the way to it: it renders in its place.
                goals.retain(|goal| {
                    if !enclosure.child().starts_with(&goal.segments[depth..]) {
                        return true;
                    }
                    let reached = if enclosure.element().is_none() {
                        Reached::Holder { at: depth, enclosure }
                    } else {
                        let way = self.clone().before_child();
                        Reached::Enclosure(EnclosureLeaf {
                            enclosure,
                            holder: component,
                            markup,
                            at: depth,
                            enabled: way.enabled,
                            scope: way.scope,
                            form: way.form,
                            inner_form: way.inner_form,
                            limits: way.limits,
                            given: way.given.unwrap_or_default(),
                        })
                    };
                    found(goal.index, Ok(reached));
                    false
                });
            }
            if goals.is_empty() {
                return;
            }
            if !shows(component, at, markup, enclosure, self.state) {
                return nowhere(&goals, found);
            }
        }
        goals.retain(|goal| {
            if goal.segments.len() > depth + 1 {
                return true;
            }
            let way = self.clone().before_child();
            found(
                goal.index,
                Ok(Reached::Leaf(Leaf {
                    id,
                    component: child.component(),
                    markup: child.markup(),
                    holder: component,
                    parent: markup,
                    enabled: way.enabled,
                    scope: way.scope,
                    form: way.form,
                    inner_form: way.inner_form,
                    limits: way.limits,
                    given: way.given.unwrap_or_default(),
                })),
            );
            false
        });
        self.depth += 1;
        self.down(child.component(), child.markup(), &goals, found);
    }

    /// The templates the child sits in, but not the child itself: rendering it goes down to it.
    fn before_child(mut self) -> Self {
        self.scope.pop();
        self
    }
}

impl Goal<'_> {
    /// Where its walk ends when there is no component on the way.
    fn missing<'a, S>(&self) -> Result<Reached<'a, S>> {
        if self.target.lenient {
            return Ok(Reached::Nowhere);
        }
        Err(Error::new(
            ErrorKind::Internal,
            format!(
                "the Ajax answer names `{}`, but there is no component there",
                self.target.path
            ),
        ))
    }
}

/// Whether the children of `component`, at `markup`, are rows the data gives, which another request may have taken away
/// (#1866), as those of a [`ListView`](crate::ListView): the component does not know their ids beforehand, and each has
/// the markup of a row, not one of its own id. So has a component that holds none now, as an empty list.
fn holds_rows<S>(component: &dyn Component<S>, markup: &Markup, state: &S) -> bool {
    if component.child_ids(markup).is_some() {
        return false;
    }
    let mut own = false;
    // The first child tells: the error stops the walk.
    let _ = component.for_each_child(markup, state, &mut |id, child| {
        own = child.markup().id() == id;
        Err(Error::new(ErrorKind::Internal, "seen"))
    });
    !own
}

/// The walk to each of `goals` ends where the page shows nothing.
fn nowhere<S>(goals: &[&Goal<'_>], found: &mut Found<'_, S>) {
    for goal in goals {
        found(goal.index, Ok(Reached::Nowhere));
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

        assert!(wanted.updates.iter().flatten().all(|target| !target.lenient));
    }

    #[test]
    fn a_component_takes_the_place_of_all_those_it_holds_and_of_no_other() {
        assert_eq!(
            outermost(&["list-a:1", "list:1:name", "list1", "list:2", "list", "list:3", "lista"]),
            paths(&["list-a:1", "list1", "list", "lista"])
        );
    }

    #[test]
    fn the_root_asks_for_the_whole_page() {
        let requested = Requested {
            by_handle: Default::default(),
            visits: Vec::new(),
            for_messages: Vec::new(),
            updates: vec!["count".into(), String::new()],
            places: Vec::new(),
            removals: Vec::new(),
            focus: None,
            prepended: Vec::new(),
            calls: Vec::new(),
        };

        assert!(Wanted::read(requested).unwrap().is_none());
    }

    #[test]
    fn a_malformed_path_is_an_internal_error() {
        let requested = Requested {
            by_handle: Default::default(),
            visits: Vec::new(),
            for_messages: Vec::new(),
            updates: vec!["form::name".into()],
            places: Vec::new(),
            removals: Vec::new(),
            focus: None,
            prepended: Vec::new(),
            calls: Vec::new(),
        };

        let error = Wanted::read(requested).err().unwrap();
        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(error.to_string().contains("form::name"), "{error}");
    }
}
