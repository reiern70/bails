//! What Bails does with a form's submit, in the order the [module](super) describes.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::future::ready;
use std::sync::{Mutex, OnceLock, PoisonError};

use super::feedback::template_arg;
use super::panel::{AroundParts, KeptParts, Reading};
use super::rules::place_within;
use super::validate::{Later, Named, Spot, characters};
use super::{
    Checking, Field, FormHandler, FormPart, Level, Message, MessageText, Naming, Outcome, Outcomes, Outside, SentTwice,
    Submitter, ValidationError,
};
use crate::component::{Child, below, own_label, shown};
use crate::event::{SentField, SentInput};
use crate::given::{Gifts, Given, SharedGifts, givers};
use crate::hooks::carriers_within;
use crate::markup::TemplateInfo;
use crate::state::encoded_len;
use crate::text::Scope;
use crate::text::labels::id_when_shared;
use crate::{
    Args, BoxFuture, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Markup, PageContext, Result, Text,
};

/// The most characters of a refused field's input its message's `$input` shows; `…` follows when there are more
/// (#379).
pub(crate) const SHOWN_INPUT: usize = 256;

/// The bytes a refused form leaves, of the room its page's state leaves its feedback, for the messages its
/// [`on_error`](super::Form::on_error) handlers add (#379).
const ROOM_FOR_HANDLERS: usize = 2 * 1024;

/// The key of the message of a field whose input the form did not keep, as it held more than the page's state takes
/// (#379).
const INPUT_NOT_KEPT: &str = "input-not-kept";

/// A field or a button of the form, as the page rendered it.
struct Part {
    /// Its path from the form, segment by segment.
    segments: Vec<String>,
    /// The name of its form control: its path from the form, `address:street`, or from the outermost form around a
    /// form inside another, `inner:address:street` (#142).
    name: String,
    /// The templates it sits in, for its texts.
    scope: Scope,
    kind: Kind,
    /// The form it belongs to, by its index in [`Forms::all`]: the submitted form's, `0`, or one inside it (#163).
    form: usize,
    /// For a button, what the components around it give, its own included, as the submit came, which its handler
    /// reads (#230); nothing for a field.
    given: Gifts,
    /// For a field, the same, which its conversion and its checks read (#347); nothing for a button.
    field_given: SharedGifts,
    /// The paths of the [panels](super::FieldPanel) around a field, the outermost first (#948).
    panels: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A field, whether it takes files, which only a submit sends (#186), and the most characters of each of its
    /// values (#379).
    Field {
        files: bool,
        max_length: Option<usize>,
        keeps_input: bool,
        /// Whether it is made of the fields inside it, read before it (#948).
        panel: bool,
    },
    Button {
        validates: bool,
    },
}

/// Why the form reads its input.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// A submit: the input is taken when it passes every check, and the handlers run.
    Submit,
    /// A check as the user types (#186): nothing is taken, and the form's handler of its checks runs.
    Validate,
}

/// A form the submit processes: the one submitted, or one inside it that is not
/// [independent](FormHandler::independent), at any depth (#163).
struct Processed {
    /// Its path from the submitted form, segment by segment: none for the submitted form.
    segments: Vec<String>,
    /// The templates it sits in, for its texts.
    scope: Scope,
    /// The form around it, by its index; none for the submitted form.
    around: Option<usize>,
    /// What the components around it give, its own included, as the submit came, which its handlers read (#230);
    /// nothing kept for the submitted form, whose handlers read what the event's context holds.
    given: Gifts,
}

/// The submitted form, and the forms inside it it processes with it (#163).
struct Forms<'a, S> {
    form: &'a dyn Component<S>,
    markup: &'a Markup,
    handler: &'a dyn FormHandler<S>,
    /// The submitted form's path.
    base: ComponentPath,
    /// The submitted form first, then the forms inside it, in the order of the markup.
    all: Vec<Processed>,
    /// Their indexes, the innermost first and the submitted form last, as Wicket calls its forms' handlers.
    innermost_first: Vec<usize>,
    /// The components it leaves out, with what they hold (#1580).
    left_out: Vec<LeftOut>,
}

struct LeftOut {
    /// Its path from the form, segment by segment.
    segments: Vec<String>,
    /// Whether it shows and is only disabled.
    disabled: bool,
}

impl<S> Forms<'_, S> {
    /// Marks the form `index` in `flags`, and the forms around it.
    fn mark(&self, flags: &mut [bool], index: usize) {
        let mut at = Some(index);
        while let Some(index) = at {
            flags[index] = true;
            at = self.all[index].around;
        }
    }

    /// The path of the form `index`.
    fn path(&self, index: usize) -> Result<ComponentPath> {
        path_of(&self.base, &self.all[index].segments)
    }

    /// Calls `f` with the handler of the form `index` and the state, the context acting for the form; not at all when
    /// the form is no longer there, as when a handler before changed the tree.
    fn check(
        &self,
        index: usize,
        state: &mut S,
        cx: &mut EventContext<'_>,
        f: &mut dyn FnMut(&dyn FormHandler<S>, &mut S, &mut EventContext<'_>),
    ) -> Result<()> {
        if index == 0 {
            f(self.handler, state, cx);
            return Ok(());
        }
        let path = self.path(index)?;
        let inner = &self.all[index];
        with_part(
            self.form,
            self.markup,
            self.base.as_str(),
            state,
            &inner.segments,
            &mut |component, state| {
                if let Some(FormPart::Form(handler)) = component.form_part() {
                    let outer = cx.enter(path.clone(), inner.scope.clone(), Some(inner.given.clone()));
                    f(handler, state, cx);
                    cx.leave(outer);
                }
            },
        );
        Ok(())
    }

    /// Runs the handler of the form `index` for `press`, as [`check`](Self::check) calls its own.
    async fn run(&self, index: usize, state: &mut S, cx: &mut EventContext<'_>, press: Press) -> Result<()>
    where
        S: Send,
    {
        if index == 0 {
            run_form(self.handler, state, cx, press).await;
            return Ok(());
        }
        let inner = &self.all[index];
        let called = Called {
            path: self.path(index)?,
            scope: &inner.scope,
            given: &inner.given,
            press,
            runs: Runs::Form,
        };
        let at = self.base.as_str().to_owned();
        call_part(self.form, self.markup, at, state, &inner.segments, cx, &called).await;
        Ok(())
    }

    /// Sends `event`, which the form `index` was sent and which was taken, to that form's Ajax behavior; not to the
    /// processed form's, which the dispatch sends it to.
    async fn answer(&self, index: usize, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()>
    where
        S: Send,
    {
        if index == 0 {
            return Ok(());
        }
        let inner = &self.all[index];
        let called = Called {
            path: self.path(index)?,
            scope: &inner.scope,
            given: &inner.given,
            press: Press::Taken,
            runs: Runs::Event(event),
        };
        let at = self.base.as_str().to_owned();
        call_part(self.form, self.markup, at, state, &inner.segments, cx, &called).await;
        Ok(())
    }
}

/// A submit, and what the browser submitted.
pub(crate) struct Sent<'a, S> {
    pub(crate) event: &'a Event,
    /// The button outside the form that pressed it, if one did.
    pub(crate) outside: Option<&'a Outside<'a, S>>,
    /// The path of the form submitted: the processed one, or one inside it, when that one
    /// [takes the submits](FormHandler::takes_inner_submits) of the forms inside it (#1609).
    pub(crate) form: &'a ComponentPath,
}

impl<S> Clone for Sent<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Sent<'_, S> {}

/// An input refused: the component the message is about, its templates, why, and what the field was sent, as its
/// message's `$input` shows it.
struct Refusal {
    path: ComponentPath,
    scope: Scope,
    error: ValidationError,
    input: Option<String>,
    /// The components whose labels its message names, as the error names them.
    labels: Vec<(Spot, ComponentPath, Scope)>,
}

/// What a field was sent, which its form keeps when it refuses the submit, so the field shows it again: the field's
/// path, its templates, for its messages, and the values; none when the field shows empty.
struct Kept {
    path: ComponentPath,
    scope: Scope,
    values: Vec<String>,
}

/// Processes `sent`, a submit, for `form`, whose element is `markup` and whose handler is `handler`, with the forms
/// inside it that are not [independent](FormHandler::independent) (#163); `cx` acts for the form. When the input is
/// refused, `cx` is [rejected](EventContext::reject) and the caller puts the state back.
pub(crate) async fn submit<S: Send + Sync>(
    form: &dyn Component<S>,
    markup: &Markup,
    handler: &dyn FormHandler<S>,
    sent: Sent<'_, S>,
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<()> {
    process(form, markup, handler, sent, state, cx, Purpose::Submit).await
}

/// Processes `event`, the input of a field of a [validating](super::Form::validating) form (#186), for `form`, whose
/// element is `markup` and whose handler is `handler`, as a submit, with the forms inside it, but without its files and
/// taking nothing: the refused fields get their messages, every field keeps its input, `cx` is
/// [rejected](EventContext::reject) so the caller puts the state back, the page is kept, and the form's
/// [`validated`](FormHandler::validated) runs.
pub(crate) async fn validate<S: Send + Sync>(
    form: &dyn Component<S>,
    markup: &Markup,
    handler: &dyn FormHandler<S>,
    event: &Event,
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<()> {
    let path = cx.path().clone();
    let sent = Sent {
        event,
        outside: None,
        form: &path,
    };
    process(form, markup, handler, sent, state, cx, Purpose::Validate).await
}

async fn process<S: Send + Sync>(
    form: &dyn Component<S>,
    markup: &Markup,
    handler: &dyn FormHandler<S>,
    Sent {
        event,
        outside,
        form: submitted,
    }: Sent<'_, S>,
    state: &mut S,
    cx: &mut EventContext<'_>,
    purpose: Purpose,
) -> Result<()> {
    let base = cx.path().clone();
    let form_scope = cx.scope().clone();
    // Its fields are named after their paths from it, or from the outermost form around it (#142); the buttons'
    // handlers find their names so.
    let outermost = cx.in_form(base.depth());
    let mut at: Vec<String> = base.segments().skip(outermost).map(str::to_owned).collect();
    let prefix = at.len();
    let mut forms = Forms {
        form,
        markup,
        handler,
        base: base.clone(),
        all: vec![Processed {
            segments: at.clone(),
            scope: form_scope.clone(),
            around: None,
            given: Gifts::new(),
        }],
        innermost_first: Vec::new(),
        left_out: Vec::new(),
    };
    let mut parts = Vec::new();
    // What the components around the form give, which those inside it add to, as the submit came (#230).
    let mut given = cx.gifts().clone();
    let sent = event.form();
    let unloaded: Vec<&str> = sent.get_all(crate::lazy::LAZY_FIELD).collect();
    let mut way = Way {
        at: &mut at,
        from: outermost,
        root: base.prefix(outermost),
        scope: &form_scope,
        within: 0,
        given: &mut given,
        shared: None,
        unloaded: &unloaded,
        base: base.depth(),
    };
    collect(form, markup, state, &mut way, &mut forms, &mut parts)?;
    forms.innermost_first.push(0);
    for segments in parts
        .iter_mut()
        .map(|part| &mut part.segments)
        .chain(forms.all.iter_mut().map(|form| &mut form.segments))
        .chain(forms.left_out.iter_mut().map(|left| &mut left.segments))
    {
        segments.drain(..prefix);
    }
    // The form submitted, the processed one or one inside it (#1609).
    let own: Vec<&str> = submitted.segments().skip(base.depth()).collect();
    let Some(submitted) = forms.all.iter().position(|form| form.segments == own) else {
        return Err(Error::new(
            ErrorKind::Forbidden,
            format!("the form at `{submitted}` is not one that the form at `{base}` processes"),
        ));
    };
    // The button is the submitted form's own: a button of a form inside it submits that form. A check as the user
    // types has none.
    let button = parts.iter().find(|part| {
        purpose == Purpose::Submit
            && part.form == submitted
            && matches!(part.kind, Kind::Button { .. })
            && sent.get(&part.name).is_some()
    });
    let button = match (outside, button) {
        (Some(button), _) => Some(Pressed {
            root: button.root,
            markup: Markup::empty(),
            base: ComponentPath::root(),
            segments: button.path.segments().map(str::to_owned).collect(),
            scope: button.scope.clone(),
            given: button.given.clone(),
            validates: button.validates,
            event: button.event.clone(),
        }),
        (None, Some(button)) => Some(Pressed {
            root: form,
            markup,
            base: base.clone(),
            segments: button.segments.clone(),
            scope: button.scope.clone(),
            given: button.given.clone(),
            validates: button.kind == Kind::Button { validates: true },
            event: None,
        }),
        (None, None) => None,
    };

    let labels = Labels {
        root: form,
        markup,
        base: &base,
    };
    let mut sent_twice = SentTwice::default();
    forms.check(submitted, state, cx, &mut |handler, _, _| {
        sent_twice = handler.sent_twice();
    })?;
    if purpose == Purpose::Submit && event.is_sent_twice() && sent_twice == SentTwice::Refused {
        // The errors the first submit left stay, with the input it refused.
        let input = cx.keep_errors(&base);
        if input.is_none() {
            let refusal = Refusal {
                path: forms.path(submitted)?,
                scope: forms.all[submitted].scope.clone(),
                error: ValidationError::new("already-sent"),
                input: None,
                labels: Vec::new(),
            };
            let message = message(&labels, state, cx, &refusal)?;
            cx.push_message(message);
        }
        cx.reject(input.unwrap_or_default());
        if let Some(button) = &button {
            press(button, state, cx, Press::Refused).await?;
        }
        let mut refused = vec![false; forms.all.len()];
        forms.mark(&mut refused, submitted);
        for &index in forms.innermost_first.iter().filter(|&&index| refused[index]) {
            forms.run(index, state, cx, Press::Refused).await?;
        }
        return Ok(());
    }

    if let Some(button) = button.as_ref().filter(|button| !button.validates) {
        let Some(takes) = kept_input(button, state) else {
            press(button, state, cx, Press::Taken).await?;
            return forms.answer(submitted, event, state, cx).await;
        };
        let reader = Reader {
            root: form,
            markup,
            base: &base,
            event,
            kept: KeptParts::default(),
        };
        return press_keeping(&reader, &parts, button, &takes, state, cx).await;
    }

    let mut input = Vec::new();
    let mut refusals = Vec::new();
    // The forms with a field refused, in them or in a form inside them, and those with any refusal.
    let mut fields_refused = vec![false; forms.all.len()];
    let mut refused = vec![false; forms.all.len()];
    // A check as the user types leaves out the fields that take files, which only a submit sends.
    let read = |part: &&Part| match part.kind {
        Kind::Field { files, .. } => !files || purpose == Purpose::Submit,
        Kind::Button { .. } => false,
    };
    // What passes the limits of the form submitted, or of the one processed, refuses the submit whatever its fields say
    // (#1584).
    for index in [0, submitted].into_iter().take(if submitted == 0 { 1 } else { 2 }) {
        let mut errors = Vec::new();
        forms.check(index, state, cx, &mut |handler, _, _| {
            errors = handler.limits().refusals(event.brought());
        })?;
        for error in errors {
            refusals.push(Refusal {
                path: forms.path(index)?,
                scope: forms.all[index].scope.clone(),
                error,
                input: None,
                labels: Vec::new(),
            });
            forms.mark(&mut fields_refused, index);
            forms.mark(&mut refused, index);
        }
    }
    let page = cx.page_context();
    let reader = Reader {
        root: form,
        markup,
        base: &base,
        event,
        kept: KeptParts::default(),
    };
    for part in parts.iter().filter(read) {
        if reader.read(part, state, page, &mut input, &mut refusals).await? {
            forms.mark(&mut fields_refused, part.form);
            forms.mark(&mut refused, part.form);
        }
    }
    for part in reader
        .require(parts.iter().filter(read), state, page, &input, &mut refusals)
        .await?
    {
        forms.mark(&mut fields_refused, part.form);
        forms.mark(&mut refused, part.form);
    }
    // From the form it submits; a button outside the form has no path from it.
    let pressed = match (&button, outside) {
        (Some(button), None) => {
            let within = forms.all[submitted].segments.len();
            Some(button.segments[within..].join(&ComponentPath::SEPARATOR.to_string()))
        }
        _ => None,
    };
    // Each form's own checks, once its fields passed, those of the forms inside it too, or those the check names.
    let refused_paths: Vec<ComponentPath> = refusals.iter().map(|refusal| refusal.path.clone()).collect();
    for &index in &forms.innermost_first {
        let all_passed = !fields_refused[index];
        let pressed = pressed.as_deref().filter(|_| index == submitted);
        let mut errors = Vec::new();
        let later = Later::default();
        let of = forms.path(index)?;
        let mut problem = None;
        forms.check(index, state, cx, &mut |handler, state, cx| {
            if !all_passed && !handler.checks_dependents() {
                return;
            }
            let state = &*state;
            let outcomes = FieldOutcomes {
                form,
                markup,
                base: &base,
                state,
                parts: &parts,
                left_out: &forms.left_out,
                refused: &refused_paths,
                of: &of,
                bound: OnceLock::new(),
                problem: Mutex::new(None),
            };
            let checking = Checking::new(&outcomes, all_passed);
            let page = cx.page_context().with_given(cx.gifts()).with_checking(&checking);
            errors = handler.validate_for(pressed, state, &page.with_later(&later));
            problem = outcomes.problem.into_inner().unwrap_or_else(PoisonError::into_inner);
        })?;
        if let Some(problem) = problem {
            return Err(problem);
        }
        if errors.is_empty() {
            for check in later.take() {
                errors.extend(check.await.err());
            }
        }
        let mut errors: Vec<ValidationError> = errors.into_iter().flat_map(ValidationError::split).collect();
        let bound = if errors.iter().any(|error| error.place().is_some()) {
            bound_fields(form, markup, &base, state, &parts)
        } else {
            Vec::new()
        };
        // The errors a type's constraints gave go in the order of the form's fields, those of the form itself last.
        let field = |error: &ValidationError| error.place().and_then(|place| nearest_field(&bound, place));
        for run in errors.chunk_by_mut(|a, b| a.place().is_some() && b.place().is_some()) {
            run.sort_by_key(|error| field(error).unwrap_or(usize::MAX));
        }
        let within = &forms.all[index];
        let at = |relative: &str| -> Result<ComponentPath> {
            let mut segments = within.segments.clone();
            segments.extend(relative.split(ComponentPath::SEPARATOR).map(str::to_owned));
            path_of(&base, &segments).map_err(|_| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "a validator of the form at `{}` names `{relative}`, which is no path",
                        forms.path(index).unwrap_or_else(|_| base.clone())
                    ),
                )
            })
        };
        let named = |spot: &Spot| -> Result<(ComponentPath, Scope)> {
            let path = match spot {
                Spot::Path(relative) => at(relative)?,
                Spot::Handle { handle, near } => {
                    let near = match near {
                        Some(near) => at(near)?,
                        None => forms.path(index)?,
                    };
                    let carriers = carriers_within(form, markup, &base, &*state, *handle)?;
                    if carriers.is_empty() {
                        return Err(Error::new(
                            ErrorKind::Internal,
                            format!(
                                "a validator names a component by a handle that nothing inside the form at `{base}` \
                                 carries: {handle:?}"
                            ),
                        ));
                    }
                    handle.one(&carriers, &near)?
                }
                Spot::Place(place) => match nearest_field(&bound, place) {
                    Some(part) => path_of(&base, &parts[part].segments)?,
                    None => forms.path(index)?,
                },
            };
            let segments: Vec<&str> = path.segments().skip(base.depth()).collect();
            let scope = parts
                .iter()
                .find(|part| part.segments == segments)
                .map_or_else(|| within.scope.clone(), |part| part.scope.clone());
            Ok((path, scope))
        };
        for mut error in errors {
            if let Some(place) = error.place().filter(|place| nearest_field(&bound, place).is_none()) {
                let place = place.to_owned();
                error = error.labelled_by_place(&place);
            }
            let (path, scope) = match error.spot() {
                None => (forms.path(index)?, within.scope.clone()),
                Some(spot) => named(spot)?,
            };
            let mut labels = Vec::new();
            for (_, of) in error.named() {
                if let Named::Label(spot) = of {
                    let (path, scope) = named(spot)?;
                    labels.push((spot.clone(), path, scope));
                }
            }
            refusals.push(Refusal {
                path,
                scope,
                error,
                input: None,
                labels,
            });
            forms.mark(&mut refused, index);
        }
    }

    if purpose == Purpose::Validate {
        for refusal in &refusals {
            let message = message(&labels, state, cx, refusal)?;
            cx.push_message(message);
        }
        // Nothing is taken: the state goes back, and the fields show what they were sent.
        let input = keep(&labels, state, cx, input, &refusals)?;
        cx.reject(input);
        cx.keep_page();
        handler.validated(state, cx).await;
        return Ok(());
    }
    if !refusals.is_empty() {
        for refusal in &refusals {
            let message = message(&labels, state, cx, refusal)?;
            cx.push_message(message);
        }
        let input = keep(&labels, state, cx, input, &refusals)?;
        cx.reject(input);
        if let Some(button) = &button {
            press(button, state, cx, Press::Refused).await?;
        }
        // As Wicket's: the forms that hold a refusal, in them or in a form inside them, the innermost first.
        for &index in forms.innermost_first.iter().filter(|&&index| refused[index]) {
            forms.run(index, state, cx, Press::Refused).await?;
        }
        return Ok(());
    }
    if let Some(button) = &button {
        press(button, state, cx, Press::Taken).await?;
    }
    for &index in &forms.innermost_first {
        forms.run(index, state, cx, Press::Taken).await?;
    }
    forms.answer(submitted, event, state, cx).await
}

/// What became of the fields of a form whose validators run (#1580).
struct FieldOutcomes<'a, S> {
    form: &'a dyn Component<S>,
    markup: &'a Markup,
    base: &'a ComponentPath,
    state: &'a S,
    parts: &'a [Part],
    left_out: &'a [LeftOut],
    /// The paths of the refusals of the fields, and of the forms past their limits.
    refused: &'a [ComponentPath],
    /// The path of the form whose validators run.
    of: &'a ComponentPath,
    /// The fields there are, hidden ones too, with the places they are bound to, once asked for.
    bound: OnceLock<Vec<(String, ComponentPath)>>,
    /// Why a field could not be looked for, which fails the submit.
    problem: Mutex<Option<Error>>,
}

impl<S: Sync> FieldOutcomes<'_, S> {
    /// What became of the field at `path`, or of those inside it.
    fn at(&self, path: &ComponentPath) -> Result<Option<Outcome>> {
        let mut outcome = None;
        for part in self.parts.iter().filter(|part| matches!(part.kind, Kind::Field { .. })) {
            let field = path_of(self.base, &part.segments)?;
            if !field.is_within(path) {
                continue;
            }
            // A panel around it that has no value to take, as another field inside is refused, does not write its own.
            let panels: Vec<ComponentPath> = part
                .panels
                .iter()
                .filter_map(|at| ComponentPath::parse(at).ok())
                .collect();
            let refused = self.refused.iter().any(|refused| {
                refused.is_within(&field)
                    || field.is_within(refused)
                    || panels.iter().any(|panel| refused.is_within(panel))
            });
            if refused {
                return Ok(Some(Outcome::Refused));
            }
            outcome = Some(Outcome::Passed);
        }
        if outcome.is_some() {
            return Ok(outcome);
        }
        for left in self.left_out {
            let at = path_of(self.base, &left.segments)?;
            if at.is_within(path) || path.is_within(&at) {
                let left = if left.disabled {
                    Outcome::Disabled
                } else {
                    Outcome::LeftOut
                };
                outcome = Some(outcome.map_or(left, |outcome: Outcome| outcome.min(left)));
            }
        }
        Ok(outcome)
    }

    fn find(&self, spot: &Spot) -> Result<Option<Outcome>> {
        let below = |relative: &str| {
            ComponentPath::parse(&below(self.of.as_str(), relative)).map_err(|_| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "a validator of the form at `{}` depends on `{relative}`, which is no path",
                        self.of
                    ),
                )
            })
        };
        let paths = match spot {
            Spot::Path(relative) => vec![below(relative)?],
            Spot::Handle { handle, near } => {
                let near = match near {
                    Some(near) => below(near)?,
                    None => self.of.clone(),
                };
                let carriers = carriers_within(self.form, self.markup, self.base, self.state, *handle)?;
                if carriers.is_empty() {
                    return Ok(None);
                }
                vec![handle.one(&carriers, &near)?]
            }
            Spot::Place(place) => self.bound_to(place)?,
        };
        let mut outcome = None;
        for path in &paths {
            // One the tree got as the fields wrote their input was not there to be read.
            let of = self
                .at(path)?
                .or(matches!(spot, Spot::Place(_)).then_some(Outcome::LeftOut));
            outcome = match (outcome, of) {
                (Some(one), Some(other)) => Some(std::cmp::min(one, other)),
                (one, other) => one.or(other),
            };
        }
        Ok(outcome)
    }

    /// The paths of the fields bound to `place` or to places inside it, else to the nearest place around it.
    fn bound_to(&self, place: &str) -> Result<Vec<ComponentPath>> {
        let bound = match self.bound.get() {
            Some(bound) => bound,
            None => {
                let mut bound = Vec::new();
                find_bound(self.form, self.markup, self.state, &mut self.base.clone(), &mut bound)?;
                self.bound.get_or_init(|| bound)
            }
        };
        let paths = |is: &dyn Fn(&str) -> bool| -> Vec<ComponentPath> {
            let bound = bound.iter().filter(|(own, _)| is(own));
            bound.map(|(_, path)| path.clone()).collect()
        };
        let inside = paths(&|own| place_within(own, place).is_some());
        if !inside.is_empty() {
            return Ok(inside);
        }
        let around = bound.iter().map(|(own, _)| own.as_str());
        let nearest = around
            .filter(|own| !own.is_empty() && place_within(place, own).is_some())
            .max_by_key(|own| own.len());
        Ok(nearest.map_or_else(Vec::new, |nearest| paths(&|own| own == nearest)))
    }
}

impl<S: Sync> Outcomes for FieldOutcomes<'_, S> {
    fn of(&self, spot: &Spot) -> Option<Outcome> {
        self.find(spot).unwrap_or_else(|error| {
            let mut problem = self.problem.lock().unwrap_or_else(PoisonError::into_inner);
            problem.get_or_insert(error);
            None
        })
    }
}

/// Adds to `bound` the fields inside `component`, at `path`, hidden ones too, with the places they are bound to.
fn find_bound<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &mut ComponentPath,
    bound: &mut Vec<(String, ComponentPath)>,
) -> Result<()> {
    if let Some(FormPart::Field(field)) = component.form_part() {
        bound.extend(field.bound_to(state).map(|place| (place, path.clone())));
    }
    let _asked = crate::configure::mark(markup, path.as_str());
    component.for_each_child(markup, state, &mut |id, child| {
        let len = path.as_str().len();
        path.push(id)
            .map_err(|error| Error::internal("a child's id makes no path", error))?;
        let walked = find_bound(child.component(), child.markup(), state, path, bound);
        path.truncate(len);
        walked
    })
}

/// The fields of `parts`, by their index, with the places of the state they are bound to (#1587).
fn bound_fields<S>(
    form: &dyn Component<S>,
    markup: &Markup,
    base: &ComponentPath,
    state: &mut S,
    parts: &[Part],
) -> Vec<(String, usize)> {
    let mut bound = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let place = with_part(
            form,
            markup,
            base.as_str(),
            state,
            &part.segments,
            &mut |component, state| match component.form_part() {
                Some(FormPart::Field(field)) => field.bound_to(state),
                _ => None,
            },
        );
        bound.extend(place.flatten().map(|place| (place, index)));
    }
    bound
}

/// The first of the fields `bound` to `place`, else to the nearest place around it (#1587).
fn nearest_field(bound: &[(String, usize)], place: &str) -> Option<usize> {
    let around = bound
        .iter()
        .filter(|(own, _)| !own.is_empty() && place_within(place, own).is_some());
    around
        .min_by_key(|(own, _)| Reverse(own.len()))
        .map(|(_, index)| *index)
}

/// What reads the fields inside `root`, a form or a [panel](super::FieldPanel), one after the other.
struct Reader<'a, S> {
    root: &'a dyn Component<S>,
    markup: &'a Markup,
    /// The path of `root`.
    base: &'a ComponentPath,
    event: &'a Event,
    /// The parts of the panels, until each joins its own (#948).
    kept: KeptParts,
}

impl<S: Send> Reader<'_, S> {
    /// Has the field `part` convert, check and write what the event brings under its name; keeps its input in `input`,
    /// and adds why not to `refusals` when it refuses it. Whether it did. A panel with a field inside refused is not
    /// asked: it has no value to make of it.
    async fn read(
        &self,
        part: &Part,
        state: &mut S,
        page: PageContext<'_>,
        input: &mut Vec<Kept>,
        refusals: &mut Vec<Refusal>,
    ) -> Result<bool> {
        let Kind::Field {
            max_length,
            keeps_input,
            panel,
            ..
        } = part.kind
        else {
            return Ok(false);
        };
        let path = path_of(self.base, &part.segments)?;
        if panel && refusals.iter().any(|refusal| refusal.path.is_within(&path)) {
            return Ok(false);
        }
        let values: Vec<String> = self.event.form().get_all(&part.name).map(str::to_owned).collect();
        let (result, keep) = match (self.event.refused_file(&part.name), too_long(&values, max_length)) {
            // A file the application refused as it came (#66).
            (Some(error), _) => (Some(Err(error.clone())), true),
            // Input longer than the field takes, which it neither converts nor keeps (#379).
            (None, Some(error)) => (Some(Err(error)), false),
            (None, None) => {
                let cx = page.for_field(&path, self.event.files()).with_reading(Reading {
                    kept: &self.kept,
                    around: &part.panels,
                });
                let later = Later::default();
                let cx = cx
                    .with_given(part.field_given.as_deref().unwrap_or_default())
                    .with_later(&later);
                let at = self.base.to_string();
                let mut result = update(self.root, self.markup, at, state, &part.segments, &values, &cx).await;
                if let Some(Ok(())) = result {
                    for check in later.take() {
                        if let Err(error) = check.await {
                            result = Some(Err(error));
                            break;
                        }
                    }
                }
                (result, true)
            }
        };
        let refused = if let Some(Err(error)) = result {
            let shown = if keeps_input {
                shown_input(&values)
            } else {
                String::new()
            };
            refusals.extend(error.split().into_iter().map(|error| Refusal {
                path: path.clone(),
                scope: part.scope.clone(),
                error,
                input: Some(shown.clone()),
                labels: Vec::new(),
            }));
            true
        } else {
            false
        };
        if !panel {
            input.push(Kept {
                path,
                scope: part.scope.clone(),
                values: if keep && keeps_input { values } else { Vec::new() },
            });
        }
        Ok(refused)
    }

    /// Asks again, as required, the fields of `parts` that a rule of the state requires now that each wrote its input
    /// (#1155), and adds those that have none to `refusals`, in the order of `parts`; gives them.
    async fn require<'p>(
        &self,
        parts: impl Iterator<Item = &'p Part> + Clone,
        state: &mut S,
        page: PageContext<'_>,
        input: &[Kept],
        refusals: &mut Vec<Refusal>,
    ) -> Result<Vec<&'p Part>> {
        let mut missing = Vec::new();
        let at = self.base.to_string();
        for part in parts.clone() {
            let Kind::Field { panel, .. } = part.kind else {
                continue;
            };
            let required = with_part(
                self.root,
                self.markup,
                &at,
                state,
                &part.segments,
                &mut |component, state| component.is_required(state),
            );
            if required != Some(true) {
                continue;
            }
            let path = path_of(self.base, &part.segments)?;
            if refusals.iter().any(|refusal| refusal.path.is_within(&path)) {
                continue;
            }
            let error = if panel {
                // Its value was made of the fields inside it, which it does not read again.
                let mut inside = input.iter().filter(|kept| kept.path.is_within(&path)).peekable();
                let none = inside.peek().is_some()
                    && inside.all(|kept| kept.values.iter().all(|value| value.trim().is_empty()));
                none.then(ValidationError::required)
            } else {
                let values: Vec<String> = self.event.form().get_all(&part.name).map(str::to_owned).collect();
                // Its validators that await did so already.
                let later = Later::default();
                let cx = page
                    .for_field(&path, self.event.files())
                    .with_reading(Reading {
                        kept: &self.kept,
                        around: &part.panels,
                    })
                    .with_given(part.field_given.as_deref().unwrap_or_default())
                    .with_later(&later)
                    .requiring();
                let segments = &part.segments;
                let result = update(self.root, self.markup, at.clone(), state, segments, &values, &cx).await;
                result.and_then(std::result::Result::err)
            };
            if let Some(error) = error {
                refusals.push(Refusal {
                    path,
                    scope: part.scope.clone(),
                    error,
                    input: Some(String::new()),
                    labels: Vec::new(),
                });
                missing.push(part);
            }
        }
        if !missing.is_empty() {
            let mut places = Vec::new();
            for part in parts {
                places.push(path_of(self.base, &part.segments)?);
            }
            sort_refusals(refusals, &places);
        }
        Ok(missing)
    }
}

/// Puts `refusals` in the order of `places`, the paths of the form's fields; compiled once for every form (#1256).
fn sort_refusals(refusals: &mut [Refusal], places: &[ComponentPath]) {
    refusals.sort_by_key(|refusal| places.iter().position(|path| *path == refusal.path));
}

/// The paths of the fields the form takes before the handler of `button` runs; `None` when the button does not keep the
/// input (#1383).
fn kept_input<S>(button: &Pressed<'_, S>, state: &mut S) -> Option<Vec<String>> {
    let at = button.base.as_str();
    with_part(
        button.root,
        button.markup,
        at,
        state,
        &button.segments,
        &mut |component, _| match (&button.event, component.form_part()) {
            (Some(event), _) => component.form_submitter(event)?.kept_input(),
            (None, Some(FormPart::Button(button))) => button.kept_input(),
            _ => None,
        },
    )
    .flatten()
}

/// Takes the fields at `takes`, then runs the handler of `button`, which skips validation and keeps the input of the
/// fields of `parts`, the form's, which `reader` reads (#1383).
async fn press_keeping<S: Send>(
    reader: &Reader<'_, S>,
    parts: &[Part],
    button: &Pressed<'_, S>,
    takes: &[String],
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<()> {
    let labels = Labels {
        root: reader.root,
        markup: reader.markup,
        base: reader.base,
    };
    let mut sent = SentInput {
        form: reader.base.clone(),
        first: None,
        fields: Vec::new(),
    };
    let mut input = Vec::new();
    let mut too_long_ones = Vec::new();
    let mut fields = Vec::new();
    for part in parts {
        let Kind::Field {
            max_length,
            keeps_input,
            panel,
            ..
        } = part.kind
        else {
            continue;
        };
        let path = path_of(reader.base, &part.segments)?;
        fields.push((part, path.clone()));
        if panel {
            continue;
        }
        let values: Vec<String> = reader.event.form().get_all(&part.name).map(str::to_owned).collect();
        let error = too_long(&values, max_length);
        sent.fields.push(SentField {
            path: path.clone(),
            name: part.name.clone(),
            readable: error.is_none(),
            keeps_input,
            taken: false,
        });
        input.push(Kept {
            path: path.clone(),
            scope: part.scope.clone(),
            values: if keeps_input && error.is_none() {
                values
            } else {
                Vec::new()
            },
        });
        too_long_ones.extend(error.map(|error| Refusal {
            path,
            scope: part.scope.clone(),
            error,
            input: None,
            labels: Vec::new(),
        }));
    }

    let pressed = path_of(&button.base, &button.segments)?;
    let mut targets = Vec::new();
    for take in takes {
        let mut target = sent.find(&pressed, take).ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                format!(
                    "the button at `{pressed}` takes the input of `{take}`, but the form at `{}` has no such field, \
                     visible and enabled",
                    reader.base
                ),
            )
        })?;
        // The value of a panel is made of all its fields.
        let around = fields
            .iter()
            .filter(|(_, path)| path.is_within(&target))
            .find_map(|(part, _)| part.panels.first())
            .and_then(|panel| ComponentPath::parse(panel).ok());
        if let Some(panel) = around.filter(|panel| target.is_within(panel)) {
            target = panel;
        }
        targets.push(target);
    }
    let is_taken = |path: &ComponentPath| targets.iter().any(|target| path.is_within(target));
    let taken: Vec<&Part> = fields
        .iter()
        .filter(|(_, path)| is_taken(path))
        .map(|(part, _)| *part)
        .collect();
    let mut refusals = Vec::new();
    if !taken.is_empty() {
        let mut read = Vec::new();
        let page = cx.page_context();
        for part in &taken {
            reader.read(part, state, page, &mut read, &mut refusals).await?;
        }
        reader
            .require(taken.iter().copied(), state, page, &read, &mut refusals)
            .await?;
    }
    too_long_ones.retain(|refusal| !is_taken(&refusal.path));
    if !refusals.is_empty() {
        refusals.append(&mut too_long_ones);
        for refusal in &refusals {
            let message = message(&labels, state, cx, refusal)?;
            cx.push_message(message);
        }
        let input = keep(&labels, state, cx, input, &refusals)?;
        cx.reject(input);
        return press(button, state, cx, Press::Refused).await;
    }

    for field in &mut sent.fields {
        field.taken = is_taken(&field.path);
    }
    cx.set_sent(sent);
    press(button, state, cx, Press::Taken).await?;
    // The handler may have removed fields, as a line's.
    crate::configure::forget();
    let mut left = Vec::new();
    for field in cx.take_sent() {
        let segments: Vec<String> = field
            .path
            .segments()
            .skip(reader.base.depth())
            .map(str::to_owned)
            .collect();
        let at = reader.base.as_str();
        let is_there = with_part(reader.root, reader.markup, at, state, &segments, &mut |_, _| ()).is_some();
        if is_there && !is_taken(&field.path) {
            left.push(field.path);
        }
    }
    input.retain(|field| left.contains(&field.path));
    too_long_ones.retain(|refusal| left.contains(&refusal.path));
    for refusal in &too_long_ones {
        let message = message(&labels, state, cx, refusal)?;
        cx.push_message(message);
    }
    let input = keep(&labels, state, cx, input, &too_long_ones)?;
    cx.show_sent(input);
    Ok(())
}

/// The handler of no form, for the walk of a [panel](super::FieldPanel) read on its own.
struct NoForm;

impl<S> FormHandler<S> for NoForm {
    fn validate(&self, _state: &S, _cx: &PageContext<'_>) -> Vec<ValidationError> {
        Vec::new()
    }

    fn submit<'a>(&'a self, _state: &'a mut S, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }
}

/// Has `field`, the component the event acts for, take the input `event` brings under its name, as an Ajax behavior
/// that updates the field does (#64): it converts, checks and writes it, as on a submit, after the fields inside it when
/// it is a [panel](super::FieldPanel) (#948). Whether it took it; when not, the error messages are added, the state goes
/// back to what it was, and the fields show the input again. `component` is the field's.
pub async fn update_field<S: Send>(
    component: &dyn Component<S>,
    field: &dyn Field<S>,
    event: &Event,
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<bool> {
    let base = cx.path().clone();
    let markup = cx.take_field_markup();
    let markup = markup.as_ref().unwrap_or(Markup::empty());
    let from = cx.names_from();
    let mut at: Vec<String> = base.segments().skip(from).map(str::to_owned).collect();
    let own = at.len();
    let mut given = cx.gifts().clone();
    let panel = givers::<AroundParts>(&given).last() == Some(base.depth());
    let mut parts = Vec::new();
    if panel {
        let scope = cx.scope().clone();
        let unloaded: Vec<&str> = event.form().get_all(crate::lazy::LAZY_FIELD).collect();
        let mut forms = Forms {
            form: component,
            markup,
            handler: &NoForm,
            base: base.clone(),
            all: vec![Processed {
                segments: Vec::new(),
                scope: scope.clone(),
                around: None,
                given: Gifts::new(),
            }],
            innermost_first: Vec::new(),
            left_out: Vec::new(),
        };
        let mut way = Way {
            at: &mut at,
            from,
            root: base.prefix(from),
            scope: &scope,
            within: 0,
            given: &mut given,
            shared: None,
            unloaded: &unloaded,
            base: base.depth(),
        };
        collect(component, markup, state, &mut way, &mut forms, &mut parts)?;
        // Files go with a submit alone.
        parts.retain(|part| matches!(part.kind, Kind::Field { files: false, .. }));
        for part in &mut parts {
            part.segments.drain(..own);
        }
    }
    parts.push(Part {
        segments: Vec::new(),
        name: at.join(":"),
        scope: cx.scope().clone(),
        kind: Kind::Field {
            files: field.takes_files(),
            max_length: field.max_length(),
            keeps_input: field.keeps_input(),
            panel,
        },
        form: 0,
        given: Gifts::new(),
        field_given: (!given.is_empty()).then(|| given.into()),
        panels: Vec::new(),
    });
    let mut input = Vec::new();
    let mut refusals = Vec::new();
    {
        let reader = Reader {
            root: component,
            markup,
            base: &base,
            event,
            kept: KeptParts::default(),
        };
        let page = cx.page_context();
        for part in &parts {
            reader.read(part, state, page, &mut input, &mut refusals).await?;
        }
        reader.require(parts.iter(), state, page, &input, &mut refusals).await?;
    }
    if refusals.is_empty() {
        return Ok(true);
    }
    let labels = Labels {
        root: component,
        markup,
        base: &base,
    };
    for refusal in &refusals {
        let message = message(&labels, state, cx, refusal)?;
        cx.push_message(message);
    }
    let input = keep(&labels, state, cx, input, &refusals)?;
    cx.reject(input);
    Ok(false)
}

/// Where [`collect`] is in the form: the path from the form, the templates, the form the parts belong to, and what the
/// components around give (#230).
struct Way<'w> {
    at: &'w mut Vec<String>,
    /// The depth of the path `at` starts at.
    from: usize,
    /// The path down to that depth, as text.
    root: &'w str,
    scope: &'w Scope,
    within: usize,
    given: &'w mut Gifts,
    /// What [`share`](Self::share) made of `given`, if it did.
    shared: SharedGifts,
    /// The names of the lazy panels whose content had not loaded (#779).
    unloaded: &'w [&'w str],
    /// The depth of the component the walk started at: a panel around it reads nothing now (#948).
    base: usize,
}

impl Way<'_> {
    /// What the components around give, shared by the fields that ask here (#347).
    fn share(&mut self) -> SharedGifts {
        if self.shared.is_none() && !self.given.is_empty() {
            self.shared = Some(self.given.as_slice().into());
        }
        self.shared.clone()
    }
}

/// Collects the visible and enabled fields and buttons in `component`, whose element is `markup`, `way.at` the path
/// from the form, in the templates of `way.scope`, as parts of the form `way.within`. A visible and enabled form
/// inside, unless it is [independent](FormHandler::independent), is noted in `forms` and its parts are collected as its
/// own (#163); an independent one is left out, with what it holds. Each component collected is asked for the values it
/// gives, which a button and a form inside keep for their handlers (#230).
fn collect<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    way: &mut Way<'_>,
    forms: &mut Forms<'_, S>,
    parts: &mut Vec<Part>,
) -> Result<()> {
    let here = way.at.iter().fold(way.root.to_owned(), |path, id| below(&path, id));
    crate::configure::asking(markup, &here, || {
        component.for_each_child(markup, state, &mut |id, child| {
            let inner = child.component();
            let at = below(&here, id);
            let shows = shown(component, &here, markup, child.markup(), state);
            let leave_out = |forms: &mut Forms<'_, S>, around: &[String], disabled| {
                let segments = around.iter().cloned().chain([id.to_owned()]).collect();
                forms.left_out.push(LeftOut { segments, disabled });
            };
            if !shows || !crate::configure::usable(inner, &at, state) {
                let disabled = shows && crate::configure::visible(inner, &at, state);
                leave_out(forms, way.at, disabled);
                return Ok(());
            }
            if inner.is_lazy() && !way.unloaded.is_empty() && {
                let name = way
                    .at
                    .iter()
                    .map(String::as_str)
                    .chain([id])
                    .collect::<Vec<_>>()
                    .join(":");
                way.unloaded.contains(&name.as_str())
            } {
                leave_out(forms, way.at, false);
                return Ok(());
            }
            let (kind, is_form) = match inner.form_part() {
                Some(FormPart::Form(handler)) if handler.independent() => {
                    leave_out(forms, way.at, false);
                    return Ok(());
                }
                Some(FormPart::Form(_)) => (None, true),
                Some(FormPart::Field(field)) => (
                    Some(Kind::Field {
                        files: field.takes_files(),
                        max_length: field.max_length(),
                        keeps_input: field.keeps_input(),
                        panel: false,
                    }),
                    false,
                ),
                // One that submits another form is none of this one's, though it is inside it (#1153).
                Some(FormPart::Button(button)) if button.form().is_some() || button.form_handle().is_some() => {
                    (None, false)
                }
                Some(FormPart::Button(button)) => (
                    Some(Kind::Button {
                        validates: button.validates(),
                    }),
                    false,
                ),
                None => (None, false),
            };
            way.at.push(id.to_owned());
            let mut scope = way.scope.clone();
            scope.down(markup, child.markup());
            let around = way.given.len();
            inner.provide(state, &mut Given::new(way.given, way.from + way.at.len()));
            let depth = way.from + way.at.len();
            // A component that gives nothing leaves what is given inside it as it is around it.
            let gives = way.given.len() > around;
            let field_given = match kind {
                Some(Kind::Field { .. }) if gives => Some(way.given.as_slice().into()),
                Some(Kind::Field { .. }) => way.share(),
                _ => None,
            };
            let mut panels: Vec<usize> = match kind {
                Some(Kind::Field { .. }) => givers::<AroundParts>(way.given)
                    .filter(|&panel| panel >= way.base)
                    .collect(),
                _ => Vec::new(),
            };
            let is_panel = panels.last() == Some(&depth);
            if is_panel {
                panels.pop();
            }
            let mut part = kind.map(|kind| Part {
                segments: way.at.clone(),
                name: way.at.join(":"),
                scope: scope.clone(),
                kind: match kind {
                    Kind::Field {
                        files,
                        max_length,
                        keeps_input,
                        ..
                    } => Kind::Field {
                        files,
                        max_length,
                        keeps_input,
                        panel: is_panel,
                    },
                    button => button,
                },
                form: way.within,
                given: match kind {
                    Kind::Button { .. } => way.given.clone(),
                    Kind::Field { .. } => Gifts::new(),
                },
                field_given: field_given.clone(),
                panels: panels
                    .iter()
                    .map(|&panel| {
                        let inside = way.at.iter().take(panel - way.from);
                        inside.fold(way.root.to_owned(), |path, id| below(&path, id))
                    })
                    .collect(),
            });
            if !is_panel {
                parts.extend(part.take());
            }
            let mut holder = way.within;
            if is_form {
                forms.all.push(Processed {
                    segments: way.at.clone(),
                    scope: scope.clone(),
                    around: Some(way.within),
                    given: way.given.clone(),
                });
                holder = forms.all.len() - 1;
            }
            let mut inside = Way {
                at: &mut *way.at,
                from: way.from,
                root: way.root,
                scope: &scope,
                within: holder,
                given: &mut *way.given,
                shared: if gives { field_given } else { way.shared.clone() },
                unloaded: way.unloaded,
                base: way.base,
            };
            let result = collect(inner, child.markup(), state, &mut inside, forms, parts);
            // A panel joins what the fields inside it read (#948).
            parts.extend(part);
            if is_form {
                forms.innermost_first.push(holder);
            }
            way.given.truncate(around);
            way.at.pop();
            result
        })
    })
}

/// The error `too-long`, with `$max`, when one of `values` has more than `max` characters, a CRLF counting as one, as
/// a browser's `maxlength` counts a line break (#379); none without a `max`.
pub(crate) fn too_long(values: &[String], max: Option<usize>) -> Option<ValidationError> {
    let max = max?;
    // A text of no more bytes than `max` has no more characters; only a longer one is counted.
    values
        .iter()
        .any(|value| value.len() > max && characters(value) > max)
        .then(|| ValidationError::new("too-long").with("max", max))
}

/// What a refused field was sent, as its message's `$input` shows it: its values, separated by commas, at most
/// [`SHOWN_INPUT`] characters of them, and `…` when there are more (#379).
fn shown_input(values: &[String]) -> String {
    let mut shown = String::new();
    let mut left = SHOWN_INPUT;
    for (index, value) in values.iter().enumerate() {
        let separator = if index == 0 { "" } else { ", " };
        for c in separator.chars().chain(value.chars()) {
            if left == 0 {
                shown.push('…');
                return shown;
            }
            shown.push(c);
            left -= 1;
        }
    }
    shown
}

/// The input a refused form keeps, by the fields' paths, within the room the page's state leaves its feedback, less
/// [`ROOM_FOR_HANDLERS`] (#379). When the input with the messages takes more, fields drop their input, so they show
/// empty, until it fits: first the fields with an error among `refusals`, then the others, each of which gets the
/// message `input-not-kept`; in each, the one sent the most bytes first, and of those sent as many, the last in the
/// form first, so the form keeps its first fields, and the same submit always keeps the same.
fn keep<S>(
    labels: &Labels<'_, S>,
    state: &mut S,
    cx: &mut EventContext<'_>,
    mut kept: Vec<Kept>,
    refusals: &[Refusal],
) -> Result<Vec<(ComponentPath, Vec<String>)>> {
    if let Some(room) = cx.room() {
        let room = room.saturating_sub(ROOM_FOR_HANDLERS);
        let sizes: Vec<usize> = kept
            .iter()
            .map(|field| encoded_len(&(&field.path, &field.values)))
            .collect();
        // The messages, the input's entries and their count, as the feedback encodes them.
        let input = encoded_len(&kept.len()) + sizes.iter().sum::<usize>();
        let mut size = encoded_len(cx.messages()) + input;
        if size > room {
            // The messages' wordings take less than their texts: they stay in this language before input goes.
            cx.word_built_in();
            size = encoded_len(cx.messages()) + input;
        }
        if size > room {
            let refused = |field: &Kept| refusals.iter().any(|refusal| refusal.path == field.path);
            for at in drop_order(&kept, refusals) {
                if size <= room {
                    break;
                }
                let field = &mut kept[at];
                field.values.clear();
                size = size - sizes[at] + encoded_len(&(&field.path, &field.values));
                if !refused(field) {
                    let refusal = Refusal {
                        path: field.path.clone(),
                        scope: field.scope.clone(),
                        error: ValidationError::new(INPUT_NOT_KEPT),
                        input: None,
                        labels: Vec::new(),
                    };
                    let message = message(labels, state, cx, &refusal)?.into_worded();
                    // A message more may take a byte more for the count of the messages.
                    size += encoded_len(&message) + 1;
                    cx.push_message(message);
                }
            }
        }
    }
    Ok(kept.into_iter().map(|field| (field.path, field.values)).collect())
}

/// The fields of `kept` with input, in the order they drop it when it takes too much room: see [`keep`].
fn drop_order(kept: &[Kept], refusals: &[Refusal]) -> Vec<usize> {
    let refused = |field: &Kept| refusals.iter().any(|refusal| refusal.path == field.path);
    let sent = |field: &Kept| field.values.iter().map(String::len).sum::<usize>();
    let mut order: Vec<usize> = (0..kept.len()).filter(|&at| !kept[at].values.is_empty()).collect();
    order.sort_by_key(|&at| (!refused(&kept[at]), Reverse(sent(&kept[at])), Reverse(at)));
    order
}

/// Finds the component at `segments` from `component`, whose element is `markup` and whose path is `at`, and calls
/// `f` with it and the state, which it may change; `None` when there is no such component, as when the state changed
/// the tree.
fn with_part<S, R>(
    component: &dyn Component<S>,
    markup: &Markup,
    at: &str,
    state: &mut S,
    segments: &[String],
    f: &mut dyn FnMut(&dyn Component<S>, &mut S) -> R,
) -> Option<R> {
    match segments.split_first() {
        None => Some(f(component, state)),
        Some((id, rest)) => {
            let child = crate::configure::asking(markup, at, || component.child(markup, state, id))?;
            with_part(child.component(), child.markup(), &below(at, id), state, rest, f)
        }
    }
}

/// Finds the field at `segments` from `component`, whose element is `markup` and whose path is `at`, and has it
/// convert, check and write `values` into the state, with the request's context `cx`; `None` when there is no such
/// component, as when the state changed the tree.
fn update<'a, S: Send>(
    component: &'a dyn Component<S>,
    markup: &'a Markup,
    at: String,
    state: &'a mut S,
    segments: &'a [String],
    values: &'a [String],
    cx: &'a PageContext<'_>,
) -> BoxFuture<'a, Option<std::result::Result<(), ValidationError>>> {
    match segments.split_first() {
        None => match component.form_part() {
            Some(FormPart::Field(field)) => {
                Box::pin(async move { Some(field.update(values, state, &cx.in_markup(markup)).await) })
            }
            _ => Box::pin(ready(Some(Ok(())))),
        },
        Some((id, rest)) => match crate::configure::asking(markup, &at, || component.child(markup, state, id)) {
            Some(child) => {
                let at = below(&at, id);
                Box::pin(async move { update(child.component(), child.markup(), at, state, rest, values, cx).await })
            }
            None => Box::pin(ready(None)),
        },
    }
}

/// What became of the submit of a button.
#[derive(Clone, Copy)]
enum Press {
    Taken,
    Refused,
}

/// The button a submit pressed, at `segments` from `root`, whose element is `markup` and whose path is `base`: the form,
/// or the page's root for a button outside it (#1153).
struct Pressed<'a, S> {
    root: &'a dyn Component<S>,
    markup: &'a Markup,
    base: ComponentPath,
    segments: Vec<String>,
    scope: Scope,
    given: Gifts,
    validates: bool,
    /// The event whose [behavior](Component::form_submitter) presses it (#1154); `None` for a button.
    event: Option<String>,
}

/// Runs the handler of `button` for `press`, the context acting for it.
async fn press<S: Send>(button: &Pressed<'_, S>, state: &mut S, cx: &mut EventContext<'_>, press: Press) -> Result<()> {
    let called = Called {
        path: path_of(&button.base, &button.segments)?,
        scope: &button.scope,
        given: &button.given,
        press,
        runs: match &button.event {
            Some(event) => Runs::Behavior(event),
            None => Runs::Button,
        },
    };
    let at = button.base.as_str().to_owned();
    call_part(button.root, button.markup, at, state, &button.segments, cx, &called).await;
    Ok(())
}

/// A handler of a part of a form to run, and what the context acts for meanwhile.
struct Called<'a> {
    path: ComponentPath,
    scope: &'a Scope,
    given: &'a Gifts,
    press: Press,
    runs: Runs<'a>,
}

/// Whose handler runs.
enum Runs<'a> {
    Form,
    Button,
    /// The [behavior](Component::form_submitter) of this event (#1154).
    Behavior(&'a str),
    /// The component's own answer to this event.
    Event(&'a Event),
}

/// Finds the component at `segments` from `component`, as [`with_part`] does, and runs the handler `called` names;
/// nothing when there is none, as when the state changed the tree.
fn call_part<'a, S: Send>(
    component: &'a dyn Component<S>,
    markup: &'a Markup,
    at: String,
    state: &'a mut S,
    segments: &'a [String],
    cx: &'a mut EventContext<'_>,
    called: &'a Called<'a>,
) -> BoxFuture<'a, ()> {
    let Some((id, rest)) = segments.split_first() else {
        return Box::pin(async move {
            let outer = cx.enter(called.path.clone(), called.scope.clone(), Some(called.given.clone()));
            match (&called.runs, component.form_part()) {
                (Runs::Form, Some(FormPart::Form(form))) => run_form(form, state, cx, called.press).await,
                (Runs::Button, Some(FormPart::Button(button))) => run_button(button, state, cx, called.press).await,
                (Runs::Behavior(event), _) => {
                    if let Some(behavior) = component.form_submitter(event) {
                        run_button(&*behavior, state, cx, called.press).await;
                    }
                }
                (Runs::Event(event), _) => {
                    if let Err(error) = component.on_event(event, state, cx).await {
                        cx.fail(error);
                    }
                }
                _ => {}
            }
            cx.leave(outer);
        });
    };
    match crate::configure::asking(markup, &at, || component.child(markup, state, id)) {
        Some(child) => {
            let at = below(&at, id);
            Box::pin(async move { call_part(child.component(), child.markup(), at, state, rest, cx, called).await })
        }
        None => Box::pin(ready(())),
    }
}

async fn run_form<S>(form: &dyn FormHandler<S>, state: &mut S, cx: &mut EventContext<'_>, press: Press) {
    match press {
        Press::Taken => form.submit(state, cx).await,
        Press::Refused => form.refuse(state, cx).await,
    }
}

async fn run_button<S>(button: &dyn Submitter<S>, state: &mut S, cx: &mut EventContext<'_>, press: Press) {
    match press {
        Press::Taken => button.submit(state, cx).await,
        Press::Refused => button.refuse(state, cx).await,
    }
}

/// The path of the component at `segments` from the form at `base`.
fn path_of(base: &ComponentPath, segments: &[String]) -> Result<ComponentPath> {
    let mut path = base.clone();
    for segment in segments {
        path.push(segment)
            .map_err(|error| Error::new(ErrorKind::Internal, error.to_string()))?;
    }
    Ok(path)
}

/// What finds the fields inside `root`, a form or a field at `base`, for their own labels (#1382).
struct Labels<'a, S> {
    root: &'a dyn Component<S>,
    markup: &'a Markup,
    base: &'a ComponentPath,
}

impl<S> Labels<'_, S> {
    /// The own [label](Component::field_label) of the component at `path`, and the template it is written in; `None` for
    /// what it has not, or when it is not there.
    fn own(&self, state: &S, path: &ComponentPath) -> (Option<MessageText>, Option<&'static TemplateInfo>) {
        if !path.is_within(self.base) {
            return (None, None);
        }
        let segments: Vec<&str> = path.segments().skip(self.base.depth()).collect();
        let root = Child::borrowed(self.root, self.markup);
        own_label(root, self.base.as_str(), &segments, state, &mut Scope::default()).unwrap_or_default()
    }
}

/// `refusal`'s message, looked up for the component it is about by each render that shows it (#1087).
fn message<S>(labels: &Labels<'_, S>, state: &mut S, cx: &EventContext<'_>, refusal: &Refusal) -> Result<Message> {
    let error = &refusal.error;
    if let Some(text) = error.literal() {
        return Ok(Message::new(refusal.path.clone(), Level::Error, text));
    }
    let mut args = error.args().clone();
    let mut named = Vec::new();
    let has = |name: &str| error.args().iter().any(|(given, _)| given == name);
    let mut label = |args: &mut Args, name: Cow<'static, str>, path: &ComponentPath, scope: &Scope| {
        let (own, template) = labels.own(state, path);
        let own = match own {
            Some(MessageText::Plain(label)) => {
                args.set(name, label);
                return;
            }
            Some(MessageText::Text(text)) => Some(text),
            None => {
                if let Some(id) = template.and_then(|template| id_when_shared(scope, path, template)) {
                    args.set(template_arg(&name), id);
                }
                None
            }
        };
        let (path, scope) = (path.clone(), scope.clone());
        named.push((name, Naming::Label { own, path, scope }));
    };
    if !has("label") && !error.named().iter().any(|(name, _)| name == "label") {
        label(&mut args, "label".into(), &refusal.path, &refusal.scope);
    }
    let mut texts = Vec::new();
    for (name, of) in error.named() {
        match of {
            Named::Text(key) => texts.push((name.clone(), Naming::Text(key.clone()))),
            Named::Label(spot) => match (refusal.labels.iter().find(|(named, ..)| named == spot), spot) {
                (Some((_, path, scope)), _) => label(&mut args, name.clone(), path, scope),
                // A field's own error names no component but its own: the path is as it is.
                (None, Spot::Path(path) | Spot::Place(path)) => args.set(name.clone(), path.as_str()),
                (None, Spot::Handle { .. }) => {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!(
                            "the message of the component at `{}` gives `${name}` the label of another component by its \
                             handle, which only a form's validator can",
                            refusal.path
                        ),
                    ));
                }
            },
        }
    }
    named.append(&mut texts);
    if let Some(input) = refusal.input.as_ref().filter(|_| !has("input")) {
        args.set("input", input.as_str());
    }
    let text = Text::new(error.key().unwrap_or_default().to_owned()).with_args(args);
    let message = Message::new(refusal.path.clone(), Level::Error, text)
        .asked_by(&refusal.path, &refusal.scope)
        .built_in(named);
    let wording = cx.message_text(&message)?;
    Ok(message.worded(wording))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn input_is_too_long_with_a_value_of_more_characters_than_the_most_a_crlf_counting_as_one() {
        let error = too_long(&texts(&["abc", "abcdef"]), Some(5)).unwrap();
        assert_eq!(error.key(), Some("too-long"));
        let max = crate::text::Arg::from(5_usize);
        assert!(error.args().iter().any(|(name, arg)| name == "max" && *arg == max));
        assert!(too_long(&texts(&["abcde", ""]), Some(5)).is_none());
        // Characters, not bytes: five of two bytes each.
        assert!(too_long(&texts(&["ñññññ"]), Some(5)).is_none());
        assert!(too_long(&texts(&["a\r\nb\r\nc"]), Some(5)).is_none());
        assert!(too_long(&texts(&["a\r\nb\r\ncd"]), Some(5)).is_some());
        assert!(too_long(&texts(&["a\nb\nc\rd"]), Some(6)).is_some());
        assert!(too_long(&texts(&[&"x".repeat(100_000)]), None).is_none());
        assert!(too_long(&texts(&["x"]), Some(0)).is_some());
    }

    #[test]
    fn a_messages_input_shows_the_values_separated_by_commas_and_at_most_so_many_characters() {
        assert_eq!(shown_input(&texts(&[])), "");
        assert_eq!(shown_input(&texts(&["a", "b"])), "a, b");
        let at_most = "é".repeat(SHOWN_INPUT);
        assert_eq!(shown_input(&texts(&[&at_most])), at_most);
        assert_eq!(
            shown_input(&texts(&[&"é".repeat(SHOWN_INPUT + 1)])),
            format!("{at_most}…")
        );
        let first = "x".repeat(SHOWN_INPUT - 1);
        assert_eq!(shown_input(&texts(&[&first, "y"])), format!("{first},…"));
    }
}
