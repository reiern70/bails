//! A field made of other fields, with one value (#948), as Wicket's `FormComponentPanel`: [`FieldPanel`].

use std::any::Any;
use std::collections::HashMap;
use std::future::ready;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use super::{Field, FormPart, FormRules, FormSubmitter, INVALID_CLASS, Submitter, ValidationError, Validator};
use crate::ajax::AjaxAttributes;
use crate::component::below;
use crate::{
    Answer, Binding, BoxFuture, Child, Component, Event, EventContext, Given, Head, Markup, PageContext, Params, Place,
    RenderContext, ResourceBody, ResourceContext, Result,
};

/// The elements a panel gives `role="group"`.
const ROLE_ELEMENTS: [&str; 3] = ["div", "fieldset", "span"];

/// A field made of other fields, whose one value is a `T` in the state, through a lens, as Wicket's
/// `FormComponentPanel` (#948): a date of a day, a month and a year, an amount of a number and a currency.
///
/// Its parts, a `P`, are the state of the components inside it: their lenses point into it. The panel makes it of its
/// value when it renders, with `split`, and its value of it when the form reads it, with `join`: each field inside
/// reads, converts and checks its own input first, into the parts; then, when none refused it, the panel joins them, its
/// validators check the value, and it is written into the state. `join` gets what each field makes of empty input when
/// nothing was typed, so a `T` that may be left empty is an `Option`.
///
/// A message of a field inside is that field's; one of the panel, from `join`, a validator or
/// [`required`](Self::required), marks every field inside it as invalid. [`FeedbackPanel::within`] the panel shows both.
/// Each field keeps the input it was sent when the form refuses it.
///
/// [`on_update`](crate::ComponentExt::on_update) and [`on_change`](crate::ComponentExt::on_change) of the panel take
/// the whole value, at a change of any field inside; the panel must be in a form, whose fields the client then sends. A
/// component inside may answer events of its own, with the parts as its state: the value follows them when `join` takes
/// them, else it stays as it was. The components inside hear no announcements.
///
/// [`FeedbackPanel::within`]: super::FeedbackPanel::within
///
/// ```
/// use bails::form::ValidationError;
/// use bails::{FieldPanel, lens};
///
/// struct Amount {
///     number: u32,
///     currency: String,
/// }
///
/// struct Order {
///     price: Amount,
/// }
///
/// #[derive(Clone, Default)]
/// struct Parts {
///     number: Option<u32>,
///     currency: String,
/// }
///
/// # fn price(view: impl bails::Component<Parts>) -> impl bails::Component<Order> {
/// // `view` is the panel's template: a TextField of `lens!(Parts => number)` and a DropDownChoice of the currency.
/// FieldPanel::new(
///     lens!(Order => price),
///     view,
///     |amount: &Amount| Parts {
///         number: Some(amount.number),
///         currency: amount.currency.clone(),
///     },
///     |parts: Parts| {
///         Ok(Amount {
///             number: parts.number.ok_or_else(|| ValidationError::new("required"))?,
///             currency: parts.currency,
///         })
///     },
/// )
/// .required()
/// # }
/// ```
pub struct FieldPanel<L, T, P, C, K = Place> {
    lens: L,
    inner: C,
    split: Split<T, P>,
    join: Join<T, P>,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    _kind: PhantomData<fn() -> K>,
}

type Split<T, P> = Box<dyn Fn(&T) -> P + Send + Sync>;
type Join<T, P> = Box<dyn Fn(P) -> std::result::Result<T, ValidationError> + Send + Sync>;

impl<L, T, P, C, K> FieldPanel<L, T, P, C, K> {
    /// The field of the place `lens` points at, made of the fields in `inner`, its template, whose state `split` makes
    /// of the value and `join` makes the value of, or says why not.
    pub fn new(
        lens: L,
        inner: C,
        split: impl Fn(&T) -> P + Send + Sync + 'static,
        join: impl Fn(P) -> std::result::Result<T, ValidationError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            lens,
            inner,
            split: Box::new(split),
            join: Box::new(join),
            required: false,
            validators: Vec::new(),
            _kind: PhantomData,
        }
    }

    /// The same field, which refuses a submit that brings nothing in any field inside it.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same field, which also checks the value it joined with `validator`, when something was sent.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The parts of the value `state` holds.
    fn parts<S>(&self, state: &S) -> P
    where
        L: Binding<S, K, Value = T>,
        P: Default,
    {
        self.lens.read(state, |value| (self.split)(value)).unwrap_or_default()
    }
}

/// What a panel gives the components inside it: that they are, at the depth it gives it at.
pub(crate) struct AroundParts;

/// The parts of the panels a form reads, by the panels' paths, while the fields inside them write into them.
pub(crate) type KeptParts = Mutex<HashMap<String, Parts>>;

/// The parts of one panel.
pub(crate) struct Parts {
    value: Box<dyn Any + Send>,
    /// Whether a field inside was sent something.
    sent: bool,
}

/// What a field being read needs to find the parts it writes into.
#[derive(Clone, Copy)]
pub(crate) struct Reading<'r> {
    pub(crate) kept: &'r KeptParts,
    /// The paths of the panels around the field, the outermost first.
    pub(crate) around: &'r [String],
}

/// Takes the parts of the panel at `path` from `kept`.
fn take<P: Any>(kept: &KeptParts, path: &str) -> Option<(P, bool)> {
    let parts = kept.lock().unwrap_or_else(PoisonError::into_inner).remove(path)?;
    let value = parts.value.downcast::<P>().ok()?;
    Some((*value, parts.sent))
}

/// Writes the parts of a panel into the state around it.
trait Joins<S, P>: Send + Sync {
    fn join(&self, parts: P, state: &mut S) -> std::result::Result<(), ValidationError>;
}

impl<S, L, T, P, C, K> Joins<S, P> for FieldPanel<L, T, P, C, K>
where
    L: Binding<S, K, Value = T>,
    P: Send + Sync,
    C: Send + Sync,
{
    fn join(&self, parts: P, state: &mut S) -> std::result::Result<(), ValidationError> {
        self.lens.write(state, (self.join)(parts)?);
        Ok(())
    }
}

impl<S, L, T, P, C, K> Component<S> for FieldPanel<L, T, P, C, K>
where
    S: Send,
    L: Binding<S, K, Value = T>,
    P: Clone + Default + Send + Sync + 'static,
    C: Component<P>,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some(element) = markup.element()
            && element.attribute("role").is_none()
            && ROLE_ELEMENTS.iter().any(|name| element.is(name))
        {
            cx.set_attribute("role", "group");
        }
        if cx.is_invalid_within() {
            cx.set_attribute("aria-invalid", "true");
            cx.append_attribute("class", INVALID_CLASS, " ");
        }
        // The value is that of all the fields inside, not of the one that changed.
        for event in ["change", "input"] {
            cx.default_ajax_attributes(event, AjaxAttributes::new().form_fields());
        }
        self.inner.render(markup, &self.parts(state), cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        let parts = Arc::new(self.parts(state));
        let child = self.inner.child(markup, &parts, id)?;
        Some(Inside::child_of(child, parts, self))
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        let parts = Arc::new(self.parts(state));
        self.inner
            .find_children(markup, &parts, ids)
            .into_iter()
            .map(|child| Some(Inside::child_of(child?, parts.clone(), self)))
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let parts = Arc::new(self.parts(state));
        self.inner.for_each_child(markup, &parts, &mut |id, child| {
            visit(id, Inside::child_of(child, parts.clone(), self))
        })
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner.child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let parts = Arc::new(self.parts(state));
        self.inner.for_each_closed_child(markup, &parts, &mut |id, child| {
            visit(id, Inside::child_of(child, parts.clone(), self))
        })
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(&self.parts(state), head)
    }

    /// A label of the panel is of the first field inside it, when its template tells which it is.
    fn control_id(&self, id: String) -> String {
        let mut first = None;
        let _ = self
            .inner
            .for_each_child(Markup::empty(), &P::default(), &mut |child_id, child| {
                let component = child.component();
                if first.is_none() && matches!(component.form_part(), Some(FormPart::Field(_))) {
                    let own = child.markup().element().and_then(|element| element.attribute("id"));
                    let own = own.map_or_else(|| below(&id, child_id), str::to_owned);
                    first = Some(component.control_id(own));
                }
                Ok(())
            });
        first.unwrap_or(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        given.give(AroundParts);
        // The fields inside are of the parts: a rule of the state around is of none of them.
        FormRules::hide(given);
        self.inner.provide(&self.parts(state), given);
    }
}

impl<S, L, T, P, C, K> Field<S> for FieldPanel<L, T, P, C, K>
where
    L: Binding<S, K, Value = T>,
    P: Clone + Default + Send + Sync + 'static,
    C: Component<P>,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    /// Joins the parts the fields inside wrote, which the form read before it; the panel has no input of its own.
    fn update<'a>(
        &'a self,
        _input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let read = cx
            .field_path()
            .zip(cx.reading())
            .and_then(|(path, reading)| take::<P>(reading.kept, path.as_str()));
        Box::pin(ready(match read {
            // No field inside can be typed into: the value stays.
            None => Ok(()),
            Some((_, false)) if self.required => Err(ValidationError::required()),
            Some((parts, sent)) => (self.join)(parts).and_then(|value| {
                if sent {
                    for validator in &self.validators {
                        validator.validate_in(&value, cx)?;
                    }
                }
                self.lens.write(state, value);
                Ok(())
            }),
        }))
    }
}

/// A component inside a panel, whose state is the parts, as one of the state around the panel.
struct Inside<'a, S, P> {
    child: Child<'a, P>,
    parts: Arc<P>,
    panel: &'a dyn Joins<S, P>,
}

impl<'a, S: Send, P: Clone + Send + Sync + 'static> Inside<'a, S, P> {
    fn child_of(child: Child<'a, P>, parts: Arc<P>, panel: &'a dyn Joins<S, P>) -> Child<'a, S> {
        let markup = child.markup();
        Child::owned(Box::new(Inside { child, parts, panel }), markup)
    }

    fn field(&self) -> Option<&dyn Field<P>> {
        match self.child.component().form_part() {
            Some(FormPart::Field(field)) => Some(field),
            _ => None,
        }
    }
}

impl<S: Send, P: Clone + Send + Sync + 'static> Component<S> for Inside<'_, S, P> {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.child.component().render(markup, &self.parts, cx)
    }

    fn is_visible(&self, _state: &S) -> bool {
        self.child.component().is_visible(&self.parts)
    }

    fn is_enabled(&self, _state: &S) -> bool {
        self.child.component().is_enabled(&self.parts)
    }

    fn is_required(&self, _state: &S) -> bool {
        self.child.component().is_required(&self.parts)
    }

    fn field_label(&self, _state: &S) -> Option<crate::form::MessageText> {
        self.child.component().field_label(&self.parts)
    }

    fn form_submitter(&self, event: &str) -> Option<FormSubmitter<'_, S>> {
        let submitter = self.child.component().form_submitter(event)?;
        Some(FormSubmitter::new(SubmitterInside(submitter, self)))
    }

    fn configure(&self, _state: &S, configure: &mut crate::configure::Configure) {
        self.child.component().configure(&self.parts, configure);
    }

    fn loaders(&self, _state: &S, loads: &mut crate::load::Loads<'_>) {
        self.child.component().loaders(&self.parts, loads);
    }

    fn hears_presence(&self) -> bool {
        self.child.component().hears_presence()
    }

    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn presence(&self, _state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.child.component().presence(&self.parts, presence, cx);
    }

    fn rendering(&self, _state: &S, stage: crate::hooks::Stage, cx: &mut RenderContext<'_>) {
        self.child.component().rendering(&self.parts, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.child.component().placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.child.component().is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        self.child.component().has_markup_id()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.child.component().carries(handle)
    }

    fn timers(&self) -> usize {
        self.child.component().timers()
    }

    fn control_id(&self, id: String) -> String {
        self.child.component().control_id(id)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        let child = self.child.component().child(markup, &self.parts, id)?;
        Some(Inside::child_of(child, self.parts.clone(), self.panel))
    }

    fn find_children<'a>(&'a self, markup: &'a Markup, _state: &S, ids: &[&str]) -> Vec<Option<Child<'a, S>>> {
        self.child
            .component()
            .find_children(markup, &self.parts, ids)
            .into_iter()
            .map(|child| Some(Inside::child_of(child?, self.parts.clone(), self.panel)))
            .collect()
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.child
            .component()
            .for_each_child(markup, &self.parts, &mut |id, child| {
                visit(id, Inside::child_of(child, self.parts.clone(), self.panel))
            })
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.child.component().child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.child
            .component()
            .for_each_closed_child(markup, &self.parts, &mut |id, child| {
                visit(id, Inside::child_of(child, self.parts.clone(), self.panel))
            })
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let mut parts = P::clone(&self.parts);
        Box::pin(async move {
            self.child.component().on_event(event, &mut parts, cx).await?;
            if !cx.is_rejected() {
                let _ = self.panel.join(parts, state);
            }
            Ok(())
        })
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        _state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        let mut parts = P::clone(&self.parts);
        Box::pin(async move { self.child.component().on_resource(name, params, &mut parts, cx).await })
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        self.child.component().resource_body(name)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        self.child.component().head(&self.parts, head)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.field().map(|_| FormPart::Field(self as &dyn Field<S>))
    }

    fn type_name(&self) -> &'static str {
        self.child.component().type_name()
    }

    fn provide(&self, _state: &S, given: &mut Given<'_>) {
        self.child.component().provide(&self.parts, given);
    }
}

/// What a component inside a panel submits a form with, its state the parts (#1154).
struct SubmitterInside<'a, S, P>(FormSubmitter<'a, P>, &'a Inside<'a, S, P>);

impl<S: Send, P: Clone + Send + Sync + 'static> Submitter<S> for SubmitterInside<'_, S, P> {
    fn validates(&self) -> bool {
        self.0.validates()
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        self.0.kept_input()
    }

    fn form(&self) -> Option<String> {
        self.0.form()
    }

    fn form_handle(&self) -> Option<crate::Handle> {
        self.0.form_handle()
    }

    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let mut parts = P::clone(&self.1.parts);
            self.0.submit(&mut parts, cx).await;
            if !cx.is_rejected() {
                let _ = self.1.panel.join(parts, state);
            }
        })
    }

    fn refuse<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let mut parts = P::clone(&self.1.parts);
            self.0.refuse(&mut parts, cx).await;
            if !cx.is_rejected() {
                let _ = self.1.panel.join(parts, state);
            }
        })
    }
}

/// A field inside a panel: it writes into the parts the form keeps while it reads the panel.
impl<S: Send, P: Clone + Send + Sync + 'static> Field<S> for Inside<'_, S, P> {
    fn always_required(&self) -> bool {
        self.field().is_some_and(Field::always_required)
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        _state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(async move {
            let Some((field, reading)) = self.field().zip(cx.reading()) else {
                return Ok(());
            };
            let Some((panel, around)) = reading.around.split_first() else {
                return Ok(());
            };
            let (mut parts, sent) = take::<P>(reading.kept, panel).unwrap_or_else(|| (P::clone(&self.parts), false));
            let inner = cx.with_reading(Reading { around, ..reading });
            let result = field.update(input, &mut parts, &inner).await;
            let parts = Parts {
                value: Box::new(parts),
                sent: sent || input.iter().any(|value| !value.trim().is_empty()),
            };
            let mut kept = reading.kept.lock().unwrap_or_else(PoisonError::into_inner);
            kept.insert(panel.clone(), parts);
            result
        })
    }

    fn takes_files(&self) -> bool {
        self.field().is_some_and(Field::takes_files)
    }

    fn max_length(&self) -> Option<usize> {
        self.field().and_then(Field::max_length)
    }

    fn keeps_input(&self) -> bool {
        self.field().is_none_or(Field::keeps_input)
    }
}
