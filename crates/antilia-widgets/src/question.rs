//! A question before an action, on any component (#1858): what a click on a link, a button or a form's submit does waits
//! until the user confirms it in a dialog.
//!
//! ```
//! use antilia_widgets::{ConfirmExt, Question};
//! use bails::{Link, Text};
//!
//! struct Board {
//!     shapes: Vec<String>,
//! }
//!
//! let clear = Link::new(|board: &mut Board, _| board.shapes.clear()).confirm(
//!     Question::new(|board: &Board| Text::new("clear-question").with("count", board.shapes.len()))
//!         .title(|_: &Board| Text::new("clear-title"))
//!         .buttons(|_: &Board| Text::new("clear"), |_: &Board| Text::new("keep"))
//!         .danger(),
//! );
//! # let _ = clear;
//! ```
//!
//! The page keeps nothing of the question, and the server hears of no click the user did not confirm: the module
//! `question.js` holds the click, asks in a dialog of the browser's with the classes of the look around, and clicks
//! again. It asks the user, and checks nothing: a handler that must not run checks in the handler. **Without
//! JavaScript nothing asks**, and the click does what it does; an action that has to be asked for there too is a
//! [`Dialog`](crate::Dialog), or a table's [`Confirmation`](crate::table::Confirmation).
//!
//! It belongs on what is clicked: on a form's submit button, which Enter in a field presses too, and not on the form.
//!
//! In a test, `bails_test`'s `click` is a click confirmed.

use bails::behavior::{Behavior, Tag};
use bails::components::LabelValue;
use bails::{Component, ComponentExt, Decorated, Head, Model, RenderContext, Result};
use serde_json::json;

use crate::look::{Look, Part};
use crate::{assets, modules};

/// The attribute of an element that asks first: its question as JSON.
const QUESTION_ATTRIBUTE: &str = "data-antilia-question";

/// The style sheet of the questions.
pub(crate) static QUESTION_CSS: bails::asset::Asset = bails::asset::Asset::new(
    "widgets/question.css",
    "text/css; charset=utf-8",
    include_bytes!("question.css"),
);

type TextOf<S> = Box<dyn Fn(&S, &RenderContext<'_>) -> Result<String> + Send + Sync>;

fn text_of<S, M>(text: M) -> TextOf<S>
where
    M: Model<S> + 'static,
    M::Value: LabelValue,
{
    Box::new(move |state, cx| text.get(state).into_label(cx))
}

/// What a component asks before its click goes, with [`ConfirmExt::confirm`]: see the [module](self).
pub struct Question<S> {
    title: Option<TextOf<S>>,
    message: TextOf<S>,
    buttons: Option<[TextOf<S>; 2]>,
    danger: bool,
}

impl<S> Question<S> {
    /// The question `message`, without a title: a string or a [`Text`](bails::Text), read from the state. Its buttons
    /// are the widget texts `antilia-question-confirm` and `antilia-question-cancel`, «Confirm» and «Cancel» in
    /// English.
    pub fn new<M>(message: M) -> Self
    where
        M: Model<S> + 'static,
        M::Value: LabelValue,
    {
        Self {
            title: None,
            message: text_of(message),
            buttons: None,
            danger: false,
        }
    }

    /// The same question, with the title `title`, as [`new`](Self::new)'s message.
    pub fn title<M>(mut self, title: M) -> Self
    where
        M: Model<S> + 'static,
        M::Value: LabelValue,
    {
        self.title = Some(text_of(title));
        self
    }

    /// The same question, whose buttons say `confirm`, which does the action, and `cancel`, which leaves it.
    pub fn buttons<Y, N>(mut self, confirm: Y, cancel: N) -> Self
    where
        Y: Model<S> + 'static,
        Y::Value: LabelValue,
        N: Model<S> + 'static,
        N::Value: LabelValue,
    {
        self.buttons = Some([text_of(confirm), text_of(cancel)]);
        self
    }

    /// The same question, whose confirming button has the color of what cannot be undone.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

impl<S> Behavior<S> for Question<S> {
    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::QUESTION_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::DIALOG_CSS,
            &assets::BUTTON_CSS,
            &QUESTION_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn tag(&self, state: &S, tag: &mut Tag<'_, '_>) -> Result<()> {
        let cx = tag.context();
        if !cx.is_enabled() {
            return Ok(());
        }
        let title = self.title.as_ref().map(|title| title(state, cx)).transpose()?;
        let (confirm, cancel) = match &self.buttons {
            Some([confirm, cancel]) => (confirm(state, cx)?, cancel(state, cx)?),
            None => (
                cx.text("antilia-question-confirm")?,
                cx.text("antilia-question-cancel")?,
            ),
        };
        let look = Look::around(cx);
        let button = |part: Part| look.classes(&[Part::BUTTON, part, Part::BUTTON_SMALL]);
        let question = json!({
            "title": title.unwrap_or_default(),
            "message": (self.message)(state, cx)?,
            "confirm": confirm,
            "cancel": cancel,
            "classes": {
                "theme": look.classes(&[Part::DIALOG_THEME]),
                "overlay": look.classes(&[Part::DIALOG_OVERLAY]),
                "dialog": format!("{} modal-dialog-sized", look.classes(&[Part::DIALOG, Part::DIALOG_SMALL])),
                "content": look.classes(&[Part::DIALOG_CONTENT]),
                "header": look.classes(&[Part::DIALOG_HEADER]),
                "title": look.classes(&[Part::DIALOG_TITLE]),
                "body": look.classes(&[Part::DIALOG_BODY]),
                "footer": look.classes(&[Part::DIALOG_FOOTER]),
                "confirm": button(if self.danger { Part::BUTTON_DANGER } else { Part::BUTTON_PRIMARY }),
                "cancel": button(Part::BUTTON_SECONDARY),
                "label": look.classes(&[Part::BUTTON_LABEL]),
            },
        });
        tag.set(QUESTION_ATTRIBUTE, &question.to_string());
        Ok(())
    }
}

impl<S> std::fmt::Debug for Question<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Question").finish_non_exhaustive()
    }
}

/// Has any component ask before its click goes (#1858).
pub trait ConfirmExt<S>: Component<S> + Sized {
    /// The same component, whose click, a link's, a button's or a submit's, goes once the user confirmed `question`:
    /// see [`Question`].
    fn confirm(self, question: Question<S>) -> Decorated<S, Self, true>
    where
        S: 'static,
    {
        self.with_behavior(question)
    }
}

impl<S, C: Component<S>> ConfirmExt<S> for C {}
