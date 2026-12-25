//! A label edited in place (#1133), as Wicket's `AjaxEditableLabel`: [`EditableLabel`].

use std::future::ready;
use std::marker::PhantomData;

use super::process::update_field;
use super::{FormPart, STYLE};
use crate::ajax::{CANCEL_EVENT, EDITOR_ATTRIBUTE, EVENT_ATTRIBUTE_PREFIX, SAVE_EVENT};
use crate::component::{ChangeKind, no_such_event};
use crate::components::LabelValue;
use crate::handler::{Awaited, EventHandler};
use crate::{
    Answer, Binding, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Given, Head, Markup, Model, Params,
    Place, RenderContext, ResourceBody, ResourceContext, Result,
};

/// The class of an [`EditableLabel`] while it shows its text.
pub const EDITABLE_LABEL_CLASS: &str = "bails-editable-label";

/// The class an [`EditableLabel`] gets besides while it has no text of its own to show.
pub const EDITABLE_LABEL_EMPTY_CLASS: &str = "bails-editable-label-empty";

/// What an empty label shows unless [`EditableLabel::empty_text`] says otherwise.
const EMPTY_TEXT: &str = "…";

/// The attributes of the editor's element the label keeps; the others are of a form control.
const KEPT_ATTRIBUTES: [&str; 7] = ["id", "class", "style", "title", "lang", "dir", "hidden"];

type TextFn<S> = Box<dyn Fn(&S, &RenderContext<'_>) -> Result<String> + Send + Sync>;
type HandlerFn<S> = Box<dyn EventHandler<S>>;

/// A label that becomes a field when it is clicked, and a label again once the field is left or Enter is pressed, as
/// Wicket's `AjaxEditableLabel`, `AjaxEditableMultiLineLabel` and `AjaxEditableChoiceLabel` (#1133). Escape gives up
/// the change; in a text area Enter starts a line, and Ctrl+Enter saves.
///
/// Its element in the template is the editor's, an `<input>`, a `<textarea>` or a `<select>`. Closed, it renders as a
/// `<button>` that shows the text, which the keyboard reaches; disabled, as a `<span>`. `open` is where the state holds
/// whether it is open. The editor converts and checks its input as in a form; a refused one stays in the editor, with
/// its message, which a [`FeedbackPanel`](super::FeedbackPanel) that [`on_error`](Self::on_error) adds shows. An
/// `aria-label` of the element names the field, and the label together with its text.
///
/// It saves its value itself, so a form around it does not read it. It needs the JavaScript client to be edited.
///
/// ```
/// # use bails::{EditableLabel, Handle, TextField, lens};
/// # #[derive(Default)] struct Person { name: String, editing_name: bool }
/// let feedback = Handle::new(); // Given to the feedback panel.
/// let name = EditableLabel::new(
///     lens!(Person => editing_name),
///     |person: &Person| person.name.clone(),
///     TextField::new(lens!(Person => name)).required(),
/// )
/// .on_error(move |_, cx| cx.add(&feedback));
/// # fn of<C: bails::Component<Person>>(_: C) {}
/// # of(name);
/// ```
pub struct EditableLabel<S, O, C, K = Place> {
    open: O,
    text: TextFn<S>,
    empty_text: Option<TextFn<S>>,
    editor: C,
    on_save: Option<HandlerFn<S>>,
    on_error: Option<HandlerFn<S>>,
    _kind: PhantomData<fn() -> K>,
}

/// What reads `model`'s text.
fn text_of<S, M>(model: M) -> TextFn<S>
where
    M: Model<S> + 'static,
    M::Value: LabelValue,
{
    Box::new(move |state, cx| model.get(state).into_label(cx))
}

impl<S, O, C, K> EditableLabel<S, O, C, K>
where
    O: Binding<S, K, Value = bool>,
{
    /// A label that shows `text`, and `editor` while `open` is true.
    pub fn new<M>(open: O, text: M, editor: C) -> Self
    where
        M: Model<S> + 'static,
        M::Value: LabelValue,
    {
        Self {
            open,
            text: text_of(text),
            empty_text: None,
            editor,
            on_save: None,
            on_error: None,
            _kind: PhantomData,
        }
    }

    fn is_open(&self, state: &S) -> bool {
        self.open.read(state, |open| *open).unwrap_or(false)
    }

    /// Writes the label in place of the editor.
    fn render_label(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let mut text = (self.text)(state, cx)?;
        let empty = text.trim().is_empty();
        if empty {
            text = match &self.empty_text {
                Some(empty) => empty(state, cx)?,
                None => EMPTY_TEXT.to_owned(),
            };
        }
        let enabled = cx.is_enabled();
        if let Some(element) = markup.element() {
            let written = element.attributes().iter().map(|attribute| attribute.name());
            let texts = element.messages().iter().map(|attribute| attribute.name());
            for name in written.chain(texts) {
                let kept = KEPT_ATTRIBUTES.iter().any(|kept| name.eq_ignore_ascii_case(kept))
                    || name.starts_with("data-")
                    || name.starts_with("bails:")
                    || (enabled && name.eq_ignore_ascii_case("type"));
                if !kept {
                    cx.change(name.to_owned().into(), ChangeKind::Remove, true);
                }
            }
            if enabled && let Some(label) = cx.written_text(element, "aria-label")? {
                let named = RenderContext::escape(&format!("{label}: {text}"));
                cx.change("aria-label".into(), ChangeKind::Set(Some(named)), true);
            }
        }
        cx.append_attribute("class", EDITABLE_LABEL_CLASS, " ");
        if empty {
            cx.append_attribute("class", EDITABLE_LABEL_EMPTY_CLASS, " ");
        }
        let name = if enabled { "button" } else { "span" };
        if enabled {
            cx.set_bails_attribute("type", "button");
            let url = cx.event_url("click");
            cx.set_bails_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}click"), &url);
        }
        cx.open_tag_as(markup, name);
        cx.out().text(&text);
        cx.out().markup(if enabled { "</button>" } else { "</span>" });
        Ok(())
    }
}

impl<S, O, C, K> EditableLabel<S, O, C, K> {
    /// The same label, which shows `text` while it has none of its own, in place of `…`.
    pub fn empty_text<M>(mut self, text: M) -> Self
    where
        M: Model<S> + 'static,
        M::Value: LabelValue,
    {
        self.empty_text = Some(text_of(text));
        self
    }

    /// Runs `handler` once the editor wrote its value into the state, as Wicket's `onSubmit`: it
    /// [adds](EventContext::add) the other components that show the value.
    pub fn on_save(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_save = Some(Box::new(handler));
        self
    }

    /// [`on_save`](Self::on_save) with a handler that gives a future (#1318): see [`handler`](crate::handler).
    pub fn on_save_async<F>(mut self, handler: F) -> Self
    where
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.on_save = Some(Box::new(Awaited(handler)));
        self
    }

    /// Runs `handler` when the editor refused its input, once its message was added, as Wicket's `onError`: it adds
    /// the components that show the message. What it changes in the state is dropped with the input.
    pub fn on_error(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_error = Some(Box::new(handler));
        self
    }

    /// [`on_error`](Self::on_error) with a handler that gives a future (#1318): see [`handler`](crate::handler).
    pub fn on_error_async<F>(mut self, handler: F) -> Self
    where
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    {
        self.on_error = Some(Box::new(Awaited(handler)));
        self
    }
}

impl<S, O, C, K> Component<S> for EditableLabel<S, O, C, K>
where
    S: Send,
    O: Binding<S, K, Value = bool>,
    C: Component<S>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        super::fields::expect_element(markup, &["input", "textarea", "select"], "an EditableLabel")?;
        if !(cx.is_enabled() && self.is_open(state)) {
            return self.render_label(markup, state, cx);
        }
        cx.set_bails_attribute(EDITOR_ATTRIBUTE, "");
        for event in [SAVE_EVENT, CANCEL_EVENT] {
            let url = cx.event_url(event);
            cx.set_bails_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{event}"), &url);
        }
        self.editor.render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.editor.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.editor.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.editor.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<crate::form::MessageText> {
        self.editor.field_label(state)
    }

    fn configure(&self, state: &S, configure: &mut crate::configure::Configure) {
        self.editor.configure(state, configure);
    }

    fn loaders(&self, state: &S, loads: &mut crate::load::Loads<'_>) {
        self.editor.loaders(state, loads);
    }

    fn hears_presence(&self) -> bool {
        self.editor.hears_presence()
    }

    fn deaf() -> bool {
        C::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.editor.is_deaf()
    }

    fn loadless() -> bool {
        C::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.editor.is_loadless()
    }

    fn handleless() -> bool {
        C::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.editor.is_handleless()
    }

    fn carries(&self, handle: crate::Handle) -> bool {
        self.editor.carries(handle)
    }

    fn timers(&self) -> usize {
        self.editor.timers()
    }

    fn presence(&self, state: &S, presence: crate::hooks::Presence, cx: &mut crate::hooks::HookContext<'_>) {
        self.editor.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: crate::hooks::Stage, cx: &mut RenderContext<'_>) {
        self.editor.rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.editor.placeholder()
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let own = cx.path().as_str().to_owned();
        let open = self.is_open(state);
        match event.name() {
            "click" if !open => {
                self.open.write(state, true);
                cx.add_self();
                cx.focus_path(&own);
            }
            CANCEL_EVENT => {
                self.open.write(state, false);
                cx.add_self();
            }
            // A save sent again, once the first closed the editor, changes nothing.
            SAVE_EVENT if !open => cx.add_self(),
            SAVE_EVENT => {
                return Box::pin(async move {
                    let Some(FormPart::Field(field)) = self.editor.form_part() else {
                        return Err(Error::new(
                            ErrorKind::Internal,
                            format!("the editor of the EditableLabel at `{own}` is no field"),
                        ));
                    };
                    let saved = update_field(&self.editor, field, event, state, cx).await?;
                    cx.add_self();
                    if saved {
                        self.open.write(state, false);
                    }
                    let handler = if saved { &self.on_save } else { &self.on_error };
                    if let Some(handler) = handler {
                        handler.handle(state, cx).await;
                    }
                    Ok(())
                });
            }
            _ if open => return self.editor.on_event(event, state, cx),
            _ => return Box::pin(ready(Err(no_such_event(event)))),
        }
        Box::pin(ready(Ok(())))
    }

    fn on_announcement(&self, announcement: &mut crate::Announcement<'_, S>) {
        self.editor.on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.editor.on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        self.editor.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        self.editor.head(state, head)
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        self.editor.provide(state, given);
    }
}
