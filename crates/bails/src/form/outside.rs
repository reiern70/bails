//! A button outside the form it submits (#1153): its name in the form's fields, and the way to it on the server.

use std::borrow::Cow;

use super::FormPart;
use crate::ajax::{AjaxAttributes, EVENT_ATTRIBUTE_PREFIX};
use crate::component::shown;
use crate::given::{Gifts, Given};
use crate::text::Scope;
use crate::{Component, ComponentPath, Error, ErrorKind, Event, Markup, RenderContext, Result};

/// What the name of a button outside its form starts with, before its path from the page's root: no component's id
/// holds it, so no field of the form has such a name.
const PREFIX: char = '~';

/// Where a form is in the page, for a button outside it.
pub(crate) struct FormPlace {
    /// The id of the `<form>` the browser submits, the outermost one.
    pub(crate) id: String,
    /// Whether the form is inside that one.
    pub(crate) inner: bool,
}

/// The form at `form`, which the component being rendered submits, and where it is.
fn place_of(form: &str, markup: &Markup, cx: &RenderContext<'_>) -> Result<(ComponentPath, FormPlace)> {
    let refuse = |problem: String| {
        Error::new(
            ErrorKind::Internal,
            format!("the component at {} submits `{form}`, {problem}", markup.location()),
        )
    };
    let path = ComponentPath::parse(form).map_err(|error| refuse(format!("which is no path: {error}")))?;
    let place = match cx.panels() {
        Some(page) => page
            .form(&path)
            .ok_or_else(|| refuse("but the page shows no form there".to_owned()))?,
        None => FormPlace {
            id: path.markup_id(),
            inner: false,
        },
    };
    Ok((path, place))
}

/// Has `events` of the component being rendered submit the form at `form`, or without one the form around it, or
/// itself when it is one, `own` (#1154).
pub(crate) fn write_submits(
    form: Option<&str>,
    own: bool,
    events: &[Cow<'static, str>],
    markup: &Markup,
    cx: &mut RenderContext<'_>,
) -> Result<()> {
    let around = match form {
        Some(form) => form.to_owned(),
        None if own => cx.path().to_string(),
        None => match cx.around_form() {
            Some(form) => form.to_string(),
            None => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the component at {} submits the form around it, but there is none",
                        markup.location()
                    ),
                ));
            }
        },
    };
    let (path, place) = place_of(&around, markup, cx)?;
    let url = cx.event_url_at(&path, "submit");
    let name = format!("{PREFIX}{}", cx.path());
    for event in events {
        let mut attributes = AjaxAttributes::new();
        attributes.submits = Some(place.id.clone());
        attributes.params.push((name.clone(), event.to_string()));
        cx.default_ajax_attributes(event.clone(), attributes);
        cx.set_bails_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{event}"), &url);
    }
    Ok(())
}

/// Writes the name of the button being rendered, which submits the form at `form`, and what ties it to that form.
pub(super) fn write(form: &str, markup: &Markup, cx: &mut RenderContext<'_>) -> Result<()> {
    let (path, place) = place_of(form, markup, cx)?;
    let name = format!("{PREFIX}{}", cx.path());
    cx.set_bails_attribute("name", &name);
    cx.set_bails_attribute("form", &place.id);
    if place.inner {
        let action = cx.event_url_at(&path, "submit");
        cx.set_bails_attribute("formaction", &action);
    } else {
        cx.remove_bails_attribute("formaction");
    }
    Ok(())
}

/// A button outside the form a submit is of, which pressed it: found, visible and enabled.
pub(crate) struct Outside<'a, S> {
    /// The page's root, which the button is in.
    pub(super) root: &'a dyn Component<S>,
    pub(super) path: ComponentPath,
    pub(super) scope: Scope,
    pub(super) given: Gifts,
    pub(super) validates: bool,
    /// The event of a component that is no button, whose [behavior](Component::form_submitter) submits the form.
    pub(super) event: Option<String>,
}

/// The path of the button outside the form that `event`, a submit, names, with its value; `None` for none.
fn named(event: &Event) -> Option<(&str, &str)> {
    if event.name() != "submit" {
        return None;
    }
    event
        .form()
        .iter()
        .find_map(|(name, value)| Some((name.strip_prefix(PREFIX)?, value)))
}

/// The path of the button outside the form that `event` names, when it names one.
pub(crate) fn path(event: &Event) -> Option<ComponentPath> {
    named(event).and_then(|(path, _)| ComponentPath::parse(path).ok())
}

/// The button outside the form at `form` that `event` names, in the page of `root`; `None` for none. An error when it
/// is not there, is hidden or disabled, or submits another form.
pub(crate) fn find<'a, S>(
    root: &'a dyn Component<S>,
    state: &S,
    form: &ComponentPath,
    event: &Event,
) -> Result<Option<Outside<'a, S>>> {
    let Some((button, fired)) = named(event) else {
        return Ok(None);
    };
    let forbidden = |problem: &str| Error::new(ErrorKind::Forbidden, format!("the button at `{button}` {problem}"));
    let path = ComponentPath::parse(button).map_err(|_| forbidden("has no path of a component"))?;
    let segments: Vec<&str> = path.segments().collect();
    let mut walk = Walk {
        path: &path,
        form: form.as_str(),
        fired,
        around: None,
        scope: Scope::default(),
        given: Gifts::new(),
    };
    let (validates, behaves) = walk
        .down(root, Markup::empty(), &segments, state)
        .ok_or_else(|| forbidden("is hidden or disabled, is no button, or submits another form"))?;
    let Walk { scope, given, .. } = walk;
    Ok(Some(Outside {
        root,
        path,
        scope,
        given,
        validates,
        event: behaves.then(|| fired.to_owned()),
    }))
}

/// The way down to a button, with what it passes.
struct Walk<'w> {
    path: &'w ComponentPath,
    form: &'w str,
    /// The event the component fired, should it be no button.
    fired: &'w str,
    /// The depth of the innermost form passed.
    around: Option<usize>,
    scope: Scope,
    given: Gifts,
}

impl Walk<'_> {
    /// Whether the button at `rest` from `component` has the form check its input, and whether it is a
    /// [behavior](Component::form_submitter) instead; `None` when it is none it may press.
    fn down<S>(
        &mut self,
        component: &dyn Component<S>,
        markup: &Markup,
        rest: &[&str],
        state: &S,
    ) -> Option<(bool, bool)> {
        let depth = self.path.depth() - rest.len();
        let here = self.path.prefix(depth);
        if !crate::configure::usable(component, here, state) {
            return None;
        }
        component.provide(state, &mut Given::new(&mut self.given, depth));
        let part = component.form_part();
        if matches!(part, Some(FormPart::Form(_))) {
            self.around = Some(depth);
        }
        let Some((id, rest)) = rest.split_first() else {
            if let Some(behavior) = component.form_submitter(self.fired) {
                let around = self.around.map(|depth| self.path.prefix(depth));
                return (behavior.form().as_deref().or(around) == Some(self.form))
                    .then(|| (behavior.validates(), true));
            }
            return match part {
                Some(FormPart::Button(button)) if button.form().as_deref() == Some(self.form) => {
                    Some((button.validates(), false))
                }
                _ => None,
            };
        };
        let child = crate::configure::asking(markup, here, || component.child(markup, state, id))?;
        if !shown(component, here, markup, child.markup(), state) {
            return None;
        }
        self.scope.down(markup, child.markup());
        self.down(child.component(), child.markup(), rest, state)
    }
}
