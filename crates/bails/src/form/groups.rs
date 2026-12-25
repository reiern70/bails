//! The groups of inputs placed freely in the markup (#946): a [`RadioGroup`] with a [`Radio`] for each value, and a
//! [`CheckGroup`] with a [`Check`] for each, as Wicket's.

use std::any::Any;
use std::collections::HashSet;
use std::future::ready;
use std::marker::PhantomData;

use super::fields::{control_name, expect_element};
use super::{Checked, Checks, Field, FormPart, INVALID_CLASS, Unchecked, ValidationError};
use crate::ajax::AjaxAttributes;
use crate::component::{below, child_ids_of, child_of, for_each_child_of, shown};
use crate::given::{Gifts, giver, nearest};
use crate::{
    Binding, BoxFuture, Child, Children, Component, ComponentPath, Error, ErrorKind, Given, Markup, PageContext, Place,
    RenderContext, Result, WithChildren,
};

/// The elements a group gives its role, which a table or a list would lose its own to.
const ROLE_ELEMENTS: [&str; 3] = ["div", "fieldset", "span"];

/// The events of its inputs a group's Ajax behavior answers.
const INPUT_EVENTS: [&str; 3] = ["change", "input", "click"];

/// What a group gives the inputs inside it: the values the state holds. `MANY` tells check boxes from radio buttons.
struct Around<T, const MANY: bool>(Vec<T>);

/// What a [`CheckGroup`] gives the [`CheckGroupSelector`]s inside it, whatever its values are.
struct AroundChecks;

/// What an input gives the group around it, which looks for it: its value.
struct Offer<T, const MANY: bool>(T);

/// An input of a group, as the page shows it.
struct Choice<T> {
    /// Its path from the group, which the browser sends.
    key: String,
    value: T,
    enabled: bool,
}

/// One choice of several, as a [`Radio`] for each, anywhere in the group's markup, whose chosen one's value is a `T` in
/// the state, through a lens, as Wicket's `RadioGroup` (#946).
///
/// The group is the field: it is [required](Self::required), gets the messages, `aria-invalid="true"` and the class
/// `bails-invalid`, and the Ajax behaviors ([`on_update`](crate::ComponentExt::on_update),
/// [`on_change`](crate::ComponentExt::on_change)), which answer its radio buttons and no other input in it. Its radio
/// buttons sit at any depth inside it, also in the rows of a [`ListView`](crate::ListView) or a data view, beside
/// other fields. The browser sends the chosen one's path from the group, never its value; a path that is no radio
/// button the page shows is the error `not-a-choice`.
///
/// A `<div>`, a `<fieldset>` or a `<span>` gets `role="radiogroup"`, unless it has a role of its own; another element,
/// as a `<table>`, keeps its meaning.
///
/// ```
/// use bails::{EachChild, Label, ListView, Radio, RadioGroup, lens};
///
/// struct Trip {
///     flight: Option<u32>,
/// }
///
/// // <table bails:id="flights">
/// //   <tr bails:id="rows"><td><input type="radio" bails:id="pick"></td><td bails:id="number"></td></tr>
/// // </table>
/// # fn flights<C: bails::Children<Trip>>(rows: C) -> RadioGroup<impl bails::Binding<Trip, bails::Place, Value = Option<u32>>, C> {
/// // In each row: `pick: Radio::new(Some(number))`.
/// RadioGroup::new(lens!(Trip => flight), rows).required()
/// # }
/// # let _ = Radio::new(Some(7_u32));
/// ```
pub struct RadioGroup<L, C = (), K = Place, W = Unchecked> {
    lens: L,
    children: C,
    required: bool,
    checks: W,
    _kind: PhantomData<fn() -> K>,
}

impl<L, C, K> RadioGroup<L, C, K> {
    /// A group of the place `lens` points at, around `children`, the [`Radio`]s among them or inside them.
    pub fn new(lens: L, children: C) -> Self {
        Self {
            lens,
            children,
            required: false,
            checks: Unchecked,
            _kind: PhantomData,
        }
    }
}

impl<L, C, K, W> RadioGroup<L, C, K, W> {
    /// The same group, which refuses no choice.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same group, which also checks the value with `validator` (#1148), after those it has. The first that fails
    /// gives the field's error. No choice is not checked: whether it may be is what
    /// [`required`](Self::required) says.
    pub fn validator<V>(self, validator: V) -> RadioGroup<L, C, K, Checked<W, V>> {
        RadioGroup {
            lens: self.lens,
            children: self.children,
            required: self.required,
            checks: Checked(self.checks, validator),
            _kind: PhantomData,
        }
    }
}

impl<L, C, K, W> WithChildren for RadioGroup<L, C, K, W> {
    type Children = C;
}

/// The methods of [`Component`] that hand the children on, the same in both groups.
macro_rules! holds_children {
    () => {
        fn deaf() -> bool {
            <C as Children<S>>::all_deaf()
        }

        fn is_deaf(&self) -> bool {
            <C as Children<S>>::all_deaf()
        }

        fn loadless() -> bool {
            <C as Children<S>>::all_loadless()
        }

        fn is_loadless(&self) -> bool {
            <C as Children<S>>::all_loadless()
        }

        fn handleless() -> bool {
            <C as Children<S>>::all_handleless()
        }

        fn is_handleless(&self) -> bool {
            <C as Children<S>>::all_handleless()
        }

        fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
            child_of(markup, &self.children, id)
        }

        fn for_each_child(
            &self,
            markup: &Markup,
            _state: &S,
            visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
        ) -> Result<()> {
            for_each_child_of(markup, &self.children, visit)
        }

        fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
            child_ids_of(markup)
        }

        fn form_part(&self) -> Option<FormPart<'_, S>> {
            Some(FormPart::Field(self))
        }
    };
}

impl<S, L, C, T, K, W> Component<S> for RadioGroup<L, C, K, W>
where
    L: Binding<S, K, Value = T>,
    C: Children<S>,
    T: Clone + PartialEq + Send + Sync + 'static,
    W: Checks<T>,
{
    holds_children!();

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        mark_group(markup, cx, "radio", "radiogroup", self.required || cx.is_required())?;
        cx.render_element(markup, &self.children, state)
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        let held = self.lens.read(state, T::clone);
        given.give(Around::<T, false>(Vec::from_iter(held)));
    }
}

impl<S, L, C, T, K, W> Field<S> for RadioGroup<L, C, K, W>
where
    L: Binding<S, K, Value = T>,
    C: Children<S>,
    T: Clone + PartialEq + Send + Sync + 'static,
    W: Checks<T>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state, cx)))
    }
}

impl<L, C, K, W> RadioGroup<L, C, K, W> {
    /// Writes the value of the radio button the first of `input` names into `state`.
    fn choose<S, T>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = T>,
        C: Children<S>,
        T: Clone + PartialEq + Send + Sync + 'static,
        W: Checks<T>,
    {
        let sent = input.first();
        if sent.is_none() && !(self.required || cx.is_required()) {
            return Ok(());
        }
        let held = self.lens.read(state, T::clone);
        let is_held = |choice: &Choice<T>| held.as_ref() == Some(&choice.value);
        let mut choices = choices::<S, T, false>(self, state, cx).into_iter();
        let Some(sent) = sent else {
            // The browser sends no disabled radio button, chosen before it was disabled.
            return if choices.any(|choice| !choice.enabled && is_held(&choice)) {
                Ok(())
            } else {
                Err(ValidationError::required())
            };
        };
        let choice = choices
            .find(|choice| choice.key == *sent)
            .filter(|choice| choice.enabled || is_held(choice))
            .ok_or_else(|| ValidationError::new("not-a-choice"))?;
        self.checks.check(&choice.value, cx)?;
        self.lens.write(state, choice.value);
        Ok(())
    }
}

/// Several choices, as a [`Check`] for each, anywhere in the group's markup, whose checked ones' values are a
/// collection of `T`s in the state, through a lens, as Wicket's `CheckGroup` (#946): a `Vec<T>`, or any collection made
/// from its items and read by reference, as a `BTreeSet<T>`.
///
/// It is a field as a [`RadioGroup`] is, with `role="group"`. It writes the values of the check boxes the browser sent,
/// in the order of the markup, and those of the disabled ones the state holds; a value the state holds that no check
/// box of the page shows, as one of another page of a table, is gone from it, as in Wicket.
///
/// ```
/// use bails::{Check, CheckGroup, lens};
///
/// struct Inbox {
///     chosen: Vec<u32>,
/// }
///
/// // In each row: `pick: Check::new(id)`.
/// # fn mails<C: bails::Children<Inbox>>(rows: C) -> CheckGroup<impl bails::Binding<Inbox, bails::Place, Value = Vec<u32>>, C> {
/// CheckGroup::new(lens!(Inbox => chosen), rows)
/// # }
/// # let _ = Check::new(7_u32);
/// ```
pub struct CheckGroup<L, C = (), K = Place, W = Unchecked> {
    lens: L,
    children: C,
    required: bool,
    checks: W,
    _kind: PhantomData<fn() -> K>,
}

impl<L, C, K> CheckGroup<L, C, K> {
    /// A group of the collection `lens` points at, around `children`, the [`Check`]s among them or inside them.
    pub fn new(lens: L, children: C) -> Self {
        Self {
            lens,
            children,
            required: false,
            checks: Unchecked,
            _kind: PhantomData,
        }
    }
}

impl<L, C, K, W> CheckGroup<L, C, K, W> {
    /// The same group, of which one check box at least must be checked.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same group, which also checks the values with `validator` (#1148), after those it has. The first that fails
    /// gives the field's error. No choice at all is not checked: whether it may be is
    /// what [`required`](Self::required) says; [`Count`](super::Count) checks how many there are.
    pub fn validator<V>(self, validator: V) -> CheckGroup<L, C, K, Checked<W, V>> {
        CheckGroup {
            lens: self.lens,
            children: self.children,
            required: self.required,
            checks: Checked(self.checks, validator),
            _kind: PhantomData,
        }
    }
}

impl<L, C, K, W> WithChildren for CheckGroup<L, C, K, W> {
    type Children = C;
}

impl<S, L, C, V, T, K, W> Component<S> for CheckGroup<L, C, K, W>
where
    L: Binding<S, K, Value = V>,
    C: Children<S>,
    V: FromIterator<T>,
    for<'v> &'v V: IntoIterator<Item = &'v T>,
    T: Clone + PartialEq + Send + Sync + 'static,
    W: Checks<V>,
{
    holds_children!();

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        mark_group(markup, cx, "checkbox", "group", false)?;
        // What a selector finds the group and its check boxes by.
        let path = cx.path().to_string();
        let name = cx.name_of(cx.path());
        cx.set_bails_attribute("data-bails-check-group", &path);
        cx.set_bails_attribute("data-bails-check-name", &name);
        cx.render_element(markup, &self.children, state)
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        given.give(Around::<T, true>(self.held(state)));
        given.give(AroundChecks);
    }
}

impl<S, L, C, V, T, K, W> Field<S> for CheckGroup<L, C, K, W>
where
    L: Binding<S, K, Value = V>,
    C: Children<S>,
    V: FromIterator<T>,
    for<'v> &'v V: IntoIterator<Item = &'v T>,
    T: Clone + PartialEq + Send + Sync + 'static,
    W: Checks<V>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.choose(input, state, cx)))
    }
}

impl<L, C, K, W> CheckGroup<L, C, K, W> {
    /// The values `state` holds.
    fn held<S, V, T>(&self, state: &S) -> Vec<T>
    where
        L: Binding<S, K, Value = V>,
        for<'v> &'v V: IntoIterator<Item = &'v T>,
        T: Clone,
    {
        self.lens
            .read(state, |held| held.into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Writes the values of the check boxes `input` names into `state`.
    fn choose<S, V, T>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = V>,
        C: Children<S>,
        V: FromIterator<T>,
        for<'v> &'v V: IntoIterator<Item = &'v T>,
        T: Clone + PartialEq + Send + Sync + 'static,
        W: Checks<V>,
    {
        let held = self.held(state);
        let mut sent: HashSet<&str> = input.iter().map(String::as_str).collect();
        let mut taken = Vec::new();
        for choice in choices::<S, T, true>(self, state, cx) {
            let takes = if choice.enabled {
                sent.remove(choice.key.as_str())
            } else {
                let is_held = held.contains(&choice.value);
                if is_held {
                    sent.remove(choice.key.as_str());
                }
                is_held
            };
            if takes {
                taken.push(choice.value);
            }
        }
        if !sent.is_empty() {
            return Err(ValidationError::new("not-a-choice"));
        }
        if taken.is_empty() && (self.required || cx.is_required()) {
            return Err(ValidationError::required());
        }
        let none = taken.is_empty();
        let taken: V = taken.into_iter().collect();
        if !none {
            self.checks.check(&taken, cx)?;
        }
        self.lens.write(state, taken);
        Ok(())
    }
}

/// A radio button of a [`RadioGroup`] of `T`s, with the value the group takes when it is chosen, as Wicket's `Radio`
/// (#946): an `<input type="radio">` anywhere inside the group.
///
/// One that is disabled cannot be chosen, and stays chosen when the state holds its value.
pub struct Radio<T>(T);

impl<T> Radio<T> {
    /// The radio button of `value`.
    pub fn new(value: T) -> Self {
        Self(value)
    }
}

/// A check box of a [`CheckGroup`] of `T`s, with the value the group holds while it is checked, as Wicket's `Check`
/// (#946): an `<input type="checkbox">` anywhere inside the group.
///
/// One that is disabled stays as it is.
pub struct Check<T>(T);

impl<T> Check<T> {
    /// The check box of `value`.
    pub fn new(value: T) -> Self {
        Self(value)
    }
}

impl<S, T: Clone + PartialEq + Send + Sync + 'static> Component<S> for Radio<T> {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        render_input::<T, false>(markup, cx, &self.0, ("a Radio", "a RadioGroup", "radio"))
    }

    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        given.give(Offer::<T, false>(self.0.clone()));
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

impl<S, T: Clone + PartialEq + Send + Sync + 'static> Component<S> for Check<T> {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        render_input::<T, true>(markup, cx, &self.0, ("a Check", "a CheckGroup", "checkbox"))
    }

    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        given.give(Offer::<T, true>(self.0.clone()));
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

/// A check box that checks or unchecks every enabled [`Check`] of a [`CheckGroup`], as Wicket's `CheckGroupSelector`
/// (#1004): an `<input type="checkbox">` inside the group, or outside it.
///
/// It is no field: it sends no value, and the state knows nothing of it. The client checks it while all of them are
/// checked, after an Ajax update too, and shows it neither checked nor unchecked while some are. A change of it is one
/// event of one of the check boxes it changed, so the group's [`on_update`](crate::ComponentExt::on_update) answers
/// once for them all.
///
/// It is disabled without JavaScript, and while the group has no enabled check box.
///
/// ```
/// use bails::CheckGroupSelector;
///
/// let inside_the_group = CheckGroupSelector::new();
/// let beside_the_group = CheckGroupSelector::of("mails");
/// ```
#[derive(Clone, Debug, Default)]
pub struct CheckGroupSelector {
    /// The group's path from the parent; `None` for the group around.
    group: Option<String>,
}

impl CheckGroupSelector {
    /// The selector of the group around it.
    pub fn new() -> Self {
        Self::default()
    }

    /// The selector of the group at `path`, from the selector's parent: a sibling, `mails`, or a component in one,
    /// `form:mails`.
    pub fn of(path: impl Into<String>) -> Self {
        Self {
            group: Some(path.into()),
        }
    }

    /// The path of its group.
    fn path(&self, markup: &Markup, cx: &RenderContext<'_>) -> Result<ComponentPath> {
        let Some(relative) = &self.group else {
            return cx.giver::<AroundChecks>().ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!("a CheckGroupSelector at {} is inside no CheckGroup", markup.location()),
                )
            });
        };
        let mut path = cx.path().parent().unwrap_or_default();
        for segment in relative.split(ComponentPath::SEPARATOR) {
            path.push(segment).map_err(|error| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the CheckGroupSelector at {} names `{relative}`, which is no path: {error}",
                        markup.location()
                    ),
                )
            })?;
        }
        Ok(path)
    }
}

impl<S> Component<S> for CheckGroupSelector {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        expect_element(markup, &["input"], "a CheckGroupSelector")?;
        let path = self.path(markup, cx)?;
        cx.set_bails_attribute("type", "checkbox");
        cx.remove_attribute("name");
        cx.remove_attribute("checked");
        // The browser would restore what it showed when the user comes back, before the client knows.
        cx.set_attribute("autocomplete", "off");
        // The client enables it.
        cx.set_flag("disabled");
        if cx.is_enabled() {
            cx.set_bails_attribute("data-bails-selects", path.as_str());
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

/// Sets the attributes of a group's element, whose inputs are of the type `kind`.
fn mark_group(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    kind: &str,
    role: &'static str,
    required: bool,
) -> Result<()> {
    let name = control_name(cx, markup)?;
    if let Some(element) = markup.element()
        && ROLE_ELEMENTS.iter().any(|name| element.is(name))
    {
        if element.attribute("role").is_none() {
            cx.set_attribute("role", role);
        }
        if required {
            cx.set_attribute("aria-required", "true");
        }
    }
    if cx.is_invalid() {
        cx.set_attribute("aria-invalid", "true");
        cx.append_attribute("class", INVALID_CLASS, " ");
    }
    // The change of another field inside the group is not the group's.
    let own = format!("input[type=\"{kind}\"][name=\"{name}\"]");
    for event in INPUT_EVENTS {
        cx.default_ajax_attributes(event, AjaxAttributes::new().child_selector(own.as_str()));
    }
    Ok(())
}

/// Writes the input of `value`, `what`, of the `group` around it, of the type `kind`.
fn render_input<T: PartialEq + Any + Send + Sync, const MANY: bool>(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    value: &T,
    (what, group, kind): (&str, &str, &str),
) -> Result<()> {
    expect_element(markup, &["input"], what)?;
    let around = cx.giver::<Around<T, MANY>>().zip(cx.given::<Around<T, MANY>>());
    let Some((path, around)) = around else {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "{what} at {} is inside no {} of {}",
                markup.location(),
                group.trim_start_matches("a "),
                std::any::type_name::<T>()
            ),
        ));
    };
    let held = around.0.contains(value);
    let key = key_of(cx.path(), path.depth());
    let checked = match cx.input_of(&path) {
        None => held,
        Some(input) if cx.is_enabled() => input.contains(&key),
        // The browser sends no disabled input: it stays as the state has it, unless another radio button was chosen.
        Some(input) => held && (MANY || input.is_empty()),
    };
    let name = cx.name_of(&path);
    cx.set_bails_attribute("type", kind);
    cx.set_bails_attribute("name", &name);
    cx.set_bails_attribute("value", &key);
    if checked {
        cx.set_flag("checked");
    } else {
        cx.remove_attribute("checked");
    }
    if !cx.is_enabled() {
        cx.set_flag("disabled");
    }
    cx.open_tag(markup);
    cx.close_tag(markup);
    Ok(())
}

/// The path of the component at `path` from the one `depth` segments deep around it.
fn key_of(path: &ComponentPath, depth: usize) -> String {
    path.segments().skip(depth).collect::<Vec<_>>().join(":")
}

/// The inputs of `group` the page shows, in the order of the markup: the walk of the components inside it, of which
/// each is asked for the value it offers, as each is asked for what it gives when it renders.
fn choices<S, T, const MANY: bool>(group: &dyn Component<S>, state: &S, cx: &PageContext<'_>) -> Vec<Choice<T>>
where
    T: Clone + Any + Send + Sync,
{
    let (Some(path), Some(markup)) = (cx.field_path(), cx.field_markup()) else {
        return Vec::new();
    };
    let mut walk = Walk {
        root: path.as_str(),
        gifts: Gifts::new(),
        found: Vec::new(),
    };
    walk.down::<S, MANY>(group, markup, state, "", 0, true);
    walk.found
}

/// The walk [`choices`] makes.
struct Walk<'w, T> {
    /// The group's path.
    root: &'w str,
    gifts: Gifts,
    found: Vec<Choice<T>>,
}

impl<T: Clone + Any + Send + Sync> Walk<'_, T> {
    /// Looks for inputs in `component`, whose element is `markup` and whose path from the group is `key`, `depth`
    /// segments long; `enabled` says whether it and all around it are.
    fn down<S, const MANY: bool>(
        &mut self,
        component: &dyn Component<S>,
        markup: &Markup,
        state: &S,
        key: &str,
        depth: usize,
        enabled: bool,
    ) {
        let here = if key.is_empty() {
            self.root.to_owned()
        } else {
            below(self.root, key)
        };
        // A walk that meets an error, as a view's key that is no path segment, has failed the page's render already.
        let _ = crate::configure::asking(markup, &here, || {
            component.for_each_child(markup, state, &mut |id, child| {
                let inner = child.component();
                let configured = crate::configure::configured(inner, &below(&here, id), state);
                if !configured.is_visible() || !shown(component, &here, markup, child.markup(), state) {
                    return Ok(());
                }
                let enabled = enabled && configured.is_enabled();
                let depth = depth + 1;
                let key = below(key, id);
                let around = self.gifts.len();
                inner.provide(state, &mut Given::new(&mut self.gifts, depth));
                let own = &self.gifts[around..];
                // The inputs of a group of the same values inside this one are its own.
                if giver::<Around<T, MANY>>(own).is_none() {
                    if let Some(Offer(value)) = nearest::<Offer<T, MANY>>(own) {
                        self.found.push(Choice {
                            key: key.clone(),
                            value: value.clone(),
                            enabled,
                        });
                    }
                    self.down::<S, MANY>(inner, child.markup(), state, &key, depth, enabled);
                }
                self.gifts.truncate(around);
                Ok(())
            })
        });
    }
}
