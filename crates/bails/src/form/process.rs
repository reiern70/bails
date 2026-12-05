//! What Bails does with a form's submit, in the order the [module](super) describes.

use std::future::ready;

use super::{Field, FormHandler, FormPart, Level, ValidationError, default_message};
use crate::text::Scope;
use crate::{BoxFuture, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Markup, PageContext, Result};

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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Field,
    Button { validates: bool },
}

/// An input refused: the component the message is about, its templates, why, and what the field was sent.
struct Refusal {
    path: ComponentPath,
    scope: Scope,
    error: ValidationError,
    input: Option<String>,
}

/// Processes `event`, a submit, for `form`, whose element is `markup` and whose handler is `handler`; `cx` acts for
/// the form. When the input is refused, `cx` is [rejected](EventContext::reject) and the caller puts the state back.
pub(crate) async fn submit<S: Send + Sync>(
    form: &dyn Component<S>,
    markup: &Markup,
    handler: &dyn FormHandler<S>,
    event: &Event,
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<()> {
    let base = cx.path().clone();
    let form_scope = cx.scope().clone();
    let mut parts = Vec::new();
    // Its fields are named after their paths from it, or from the outermost form around it (#142); the buttons'
    // handlers find their names so.
    let outermost = cx.in_form(base.depth());
    let mut at: Vec<String> = base.segments().skip(outermost).map(str::to_owned).collect();
    let prefix = at.len();
    collect(form, markup, state, &mut at, &form_scope, &mut parts)?;
    for part in &mut parts {
        part.segments.drain(..prefix);
    }
    let sent = event.form();
    let button = parts
        .iter()
        .find(|part| matches!(part.kind, Kind::Button { .. }) && sent.get(&part.name).is_some());

    if let Some(button) = button.filter(|button| button.kind == Kind::Button { validates: false }) {
        return press(form, markup, button, &base, state, cx);
    }

    let mut input = Vec::new();
    let mut refusals = Vec::new();
    let page = cx.page_context();
    for part in parts.iter().filter(|part| part.kind == Kind::Field) {
        let values: Vec<String> = sent.get_all(&part.name).map(str::to_owned).collect();
        let path = path_of(&base, &part.segments)?;
        let result = match event.refused_file(&part.name) {
            // A file the application refused as it came (#66).
            Some(error) => Some(Err(error.clone())),
            None => update(form, markup, state, &part.segments, &values, &page.for_field(&path)).await,
        };
        if let Some(Err(error)) = result {
            refusals.push(Refusal {
                path: path.clone(),
                scope: part.scope.clone(),
                error,
                input: Some(values.join(", ")),
            });
        }
        input.push((path, values));
    }
    if refusals.is_empty() {
        for error in handler.validate(state) {
            let (path, scope) = match error.path() {
                None => (base.clone(), form_scope.clone()),
                Some(relative) => {
                    let segments: Vec<String> = relative.split(ComponentPath::SEPARATOR).map(str::to_owned).collect();
                    let path = path_of(&base, &segments).map_err(|_| {
                        Error::new(
                            ErrorKind::Internal,
                            format!("a validator of the form at `{base}` names `{relative}`, which is no path"),
                        )
                    })?;
                    let scope = parts
                        .iter()
                        .find(|part| part.segments == segments)
                        .map_or_else(|| form_scope.clone(), |part| part.scope.clone());
                    (path, scope)
                }
            };
            refusals.push(Refusal {
                path,
                scope,
                error,
                input: None,
            });
        }
    }

    if !refusals.is_empty() {
        for refusal in refusals {
            let text = message(cx, &refusal)?;
            cx.message_for(refusal.path, Level::Error, text);
        }
        cx.reject(input);
        handler.refuse(state, cx);
        return Ok(());
    }
    if let Some(button) = button {
        press(form, markup, button, &base, state, cx)?;
    }
    handler.submit(state, cx);
    Ok(())
}

/// Has `field`, the component the event acts for, take the input `event` brings under its name, as an Ajax behavior
/// that updates the field does (#64): it converts, checks and writes it, as on a submit. Whether it took it; when not,
/// the field's error message is added, and `cx` is [rejected](EventContext::reject) with the input, which the field
/// shows again.
pub(crate) async fn update_field<S: Send>(
    field: &dyn Field<S>,
    event: &Event,
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<bool> {
    let name = cx.field_name();
    let values: Vec<String> = event.form().get_all(&name).map(str::to_owned).collect();
    let result = match event.refused_file(&name) {
        Some(error) => Err(error.clone()),
        None => {
            let path = cx.path().clone();
            let page = cx.page_context();
            field.update(&values, state, &page.for_field(&path)).await
        }
    };
    let Err(error) = result else {
        return Ok(true);
    };
    let path = cx.path().clone();
    let refusal = Refusal {
        path: path.clone(),
        scope: cx.scope().clone(),
        error,
        input: Some(values.join(", ")),
    };
    let text = message(cx, &refusal)?;
    cx.message_for(path.clone(), Level::Error, text);
    cx.reject(vec![(path, values)]);
    Ok(false)
}

/// Collects the visible and enabled fields and buttons in `component`, whose element is `markup`, `at` the path from
/// the form, in the templates of `scope`. A form inside is left out, with what it holds.
fn collect<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    at: &mut Vec<String>,
    scope: &Scope,
    parts: &mut Vec<Part>,
) -> Result<()> {
    component.for_each_child(markup, state, &mut |id, child| {
        let inner = child.component();
        if !inner.is_visible(state) || !inner.is_enabled(state) {
            return Ok(());
        }
        let kind = match inner.form_part() {
            Some(FormPart::Form(_)) => return Ok(()),
            Some(FormPart::Field(_)) => Some(Kind::Field),
            Some(FormPart::Button(button)) => Some(Kind::Button {
                validates: button.validates(),
            }),
            None => None,
        };
        at.push(id.to_owned());
        let mut scope = scope.clone();
        scope.down(markup, child.markup());
        if let Some(kind) = kind {
            parts.push(Part {
                segments: at.clone(),
                name: at.join(":"),
                scope: scope.clone(),
                kind,
            });
        }
        let result = collect(inner, child.markup(), state, at, &scope, parts);
        at.pop();
        result
    })
}

/// Finds the component at `segments` from `component`, whose element is `markup`, and calls `f` with it and the
/// state, which it may change; `None` when there is no such component, as when the state changed the tree.
fn with_part<S, R>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &mut S,
    segments: &[String],
    f: &mut dyn FnMut(&dyn Component<S>, &mut S) -> R,
) -> Option<R> {
    match segments.split_first() {
        None => Some(f(component, state)),
        Some((id, rest)) => {
            let child = component.child(markup, state, id)?;
            with_part(child.component(), child.markup(), state, rest, f)
        }
    }
}

/// Finds the field at `segments` from `component`, whose element is `markup`, and has it convert, check and write
/// `values` into the state, with the request's context `cx`; `None` when there is no such component, as when the
/// state changed the tree.
fn update<'a, S: Send + Sync>(
    component: &'a dyn Component<S>,
    markup: &'a Markup,
    state: &'a mut S,
    segments: &'a [String],
    values: &'a [String],
    cx: &'a PageContext<'_>,
) -> BoxFuture<'a, Option<std::result::Result<(), ValidationError>>> {
    match segments.split_first() {
        None => match component.form_part() {
            Some(FormPart::Field(field)) => Box::pin(async move { Some(field.update(values, state, cx).await) }),
            _ => Box::pin(ready(Some(Ok(())))),
        },
        Some((id, rest)) => match component.child(markup, state, id) {
            Some(child) => {
                Box::pin(async move { update(child.component(), child.markup(), state, rest, values, cx).await })
            }
            None => Box::pin(ready(None)),
        },
    }
}

/// Runs the handler of `button`, the context acting for it.
fn press<S>(
    form: &dyn Component<S>,
    markup: &Markup,
    button: &Part,
    base: &ComponentPath,
    state: &mut S,
    cx: &mut EventContext<'_>,
) -> Result<()> {
    let path = path_of(base, &button.segments)?;
    with_part(form, markup, state, &button.segments, &mut |component, state| {
        if let Some(FormPart::Button(submitter)) = component.form_part() {
            let outer = cx.enter(path.clone(), button.scope.clone());
            submitter.submit(state, cx);
            cx.leave(outer);
        }
    });
    Ok(())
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

/// The text of `refusal`'s message, looked up for the component it is about.
fn message(cx: &mut EventContext<'_>, refusal: &Refusal) -> Result<String> {
    let outer = cx.enter(refusal.path.clone(), refusal.scope.clone());
    let text = text_of(cx, refusal);
    cx.leave(outer);
    text
}

fn text_of(cx: &EventContext<'_>, refusal: &Refusal) -> Result<String> {
    if let Some(text) = refusal.error.literal() {
        return Ok(text.to_owned());
    }
    let key = refusal.error.key().unwrap_or_default();
    let mut args = refusal.error.args().clone();
    let has = |name: &str| refusal.error.args().iter().any(|(given, _)| given == name);
    if !has("label") {
        let label = match cx.find_text("label", None)? {
            Some(label) => label,
            None => refusal.path.id().unwrap_or_default().to_owned(),
        };
        args.set("label", label);
    }
    if let Some(input) = refusal.input.as_ref().filter(|_| !has("input")) {
        args.set("input", input.as_str());
    }
    if let Some(text) = cx.find_text(key, Some(&args))? {
        return Ok(text);
    }
    default_message(key, &args)?.ok_or_else(|| {
        Error::new(
            ErrorKind::Internal,
            format!(
                "no text `{key}` for the message of the component at `{}`, and Bails has no such default message",
                refusal.path
            ),
        )
    })
}
