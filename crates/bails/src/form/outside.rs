//! A button outside the form it submits (#1153): its name in the form's fields, and the way to it on the server.

use super::FormPart;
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

/// Writes the name of the button being rendered, which submits the form at `form`, and what ties it to that form.
pub(super) fn write(form: &str, markup: &Markup, cx: &mut RenderContext<'_>) -> Result<()> {
    let refuse = |problem: String| {
        Error::new(
            ErrorKind::Internal,
            format!("the button at {} submits `{form}`, {problem}", markup.location()),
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
}

/// The path of the button outside the form that `event`, a submit, names; `None` for none.
fn named(event: &Event) -> Option<&str> {
    if event.name() != "submit" {
        return None;
    }
    event.form().iter().find_map(|(name, _)| name.strip_prefix(PREFIX))
}

/// The path of the button outside the form that `event` names, when it names one.
pub(crate) fn path(event: &Event) -> Option<ComponentPath> {
    named(event).and_then(|path| ComponentPath::parse(path).ok())
}

/// The button outside the form at `form` that `event` names, in the page of `root`; `None` for none. An error when it
/// is not there, is hidden or disabled, or submits another form.
pub(crate) fn find<'a, S>(
    root: &'a dyn Component<S>,
    state: &S,
    form: &ComponentPath,
    event: &Event,
) -> Result<Option<Outside<'a, S>>> {
    let Some(button) = named(event) else { return Ok(None) };
    let forbidden = |problem: &str| Error::new(ErrorKind::Forbidden, format!("the button at `{button}` {problem}"));
    let path = ComponentPath::parse(button).map_err(|_| forbidden("has no path of a component"))?;
    let segments: Vec<&str> = path.segments().collect();
    let mut walk = Walk {
        path: &path,
        form: form.as_str(),
        scope: Scope::default(),
        given: Gifts::new(),
    };
    let validates = walk
        .down(root, Markup::empty(), &segments, state)
        .ok_or_else(|| forbidden("is hidden or disabled, is no button, or submits another form"))?;
    let Walk { scope, given, .. } = walk;
    Ok(Some(Outside {
        root,
        path,
        scope,
        given,
        validates,
    }))
}

/// The way down to a button, with what it passes.
struct Walk<'w> {
    path: &'w ComponentPath,
    form: &'w str,
    scope: Scope,
    given: Gifts,
}

impl Walk<'_> {
    /// Whether the button at `rest` from `component` has the form check its input; `None` when it is none it may press.
    fn down<S>(&mut self, component: &dyn Component<S>, markup: &Markup, rest: &[&str], state: &S) -> Option<bool> {
        let depth = self.path.depth() - rest.len();
        let here = self.path.prefix(depth);
        if !crate::configure::usable(component, here, state) {
            return None;
        }
        component.provide(state, &mut Given::new(&mut self.given, depth));
        let Some((id, rest)) = rest.split_first() else {
            return match component.form_part() {
                Some(FormPart::Button(button)) if button.form().as_deref() == Some(self.form) => {
                    Some(button.validates())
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
