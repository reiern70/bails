//! The question a row's action asks in the table's overlay before it runs (#594).

use std::borrow::Cow;

use bails::{Args, HtmlWriter, RenderContext, Result};

use super::link_event;
use crate::look::{Look, Part};

/// The action that runs the row's action the table asks about.
pub const CONFIRM_ACTION: &str = "_antilia-confirm";

/// The action that closes the table's question; Escape sends it too.
pub const CANCEL_ACTION: &str = "_antilia-close-overlay";

/// What the arguments of a question's texts are read with.
type ArgsFn<R> = dyn Fn(&R) -> Args + Send + Sync;

/// The question a row's action asks before it runs ([`AntiliaTable::confirm`](super::AntiliaTable::confirm)).
pub struct Confirmation<R> {
    title: Cow<'static, str>,
    question: Cow<'static, str>,
    args: Option<Box<ArgsFn<R>>>,
    over_page: bool,
}

impl<R> Confirmation<R> {
    /// A question over the table, its title and its text those of the keys `title` and `question`.
    pub fn new(title: impl Into<Cow<'static, str>>, question: impl Into<Cow<'static, str>>) -> Self {
        Self {
            title: title.into(),
            question: question.into(),
            args: None,
            over_page: false,
        }
    }

    /// The same, whose texts take the arguments `args` reads from the row.
    pub fn args(mut self, args: impl Fn(&R) -> Args + Send + Sync + 'static) -> Self {
        self.args = Some(Box::new(args));
        self
    }

    /// The same, asked over the whole page.
    pub fn over_page(mut self) -> Self {
        self.over_page = true;
        self
    }

    /// Writes the overlay of the question about `row`, the table's caption.
    pub(crate) fn write(&self, id: &str, row: &R, look: &Look, cx: &mut RenderContext<'_>) -> Result<()> {
        let args = self.args.as_ref().map(|args| args(row)).unwrap_or_default();
        let title = cx.text_with(&self.title, &args)?;
        let question = cx.text_with(&self.question, &args)?;
        let buttons = [
            (
                CANCEL_ACTION,
                cx.text("antilia-table-cancel")?,
                &[Part::TABLE_BUTTON][..],
            ),
            (
                CONFIRM_ACTION,
                cx.text("antilia-table-confirm")?,
                &[Part::TABLE_BUTTON, Part::TABLE_BUTTON_PRIMARY][..],
            ),
        ]
        .map(|(action, label, parts)| (action, label, parts, cx.link_url(&link_event(action, None))));
        let labelled = format!("{id}-question");
        let out = cx.out();
        open(out, look, self.over_page, false);
        out.attribute("aria-labelledby", &labelled);
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL]));
        out.markup("><div");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_HEADER]));
        out.markup("><span");
        out.attribute("id", &labelled);
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_TITLE]));
        out.markup(">");
        out.text(&title);
        out.markup("</span></div><div");
        out.attribute("class", &look.classes(&[Part::FLOATING_PANEL_BODY]));
        out.markup("><p");
        out.attribute("class", &look.classes(&[Part::TABLE_CONFIRMATION_QUESTION]));
        out.markup(">");
        out.text(&question);
        out.markup("</p><div");
        out.attribute("class", &look.classes(&[Part::TABLE_OVERLAY_BUTTONS]));
        out.markup(">");
        for (action, label, parts, url) in &buttons {
            out.markup("<a role=\"button\"");
            out.attribute("class", &look.classes(parts));
            out.attribute("href", url);
            out.attribute("data-dt-action", action);
            out.markup(">");
            out.text(label);
            out.markup("</a>");
        }
        out.markup("</div></div></div></div></caption>");
        Ok(())
    }
}

/// Writes the overlay of a table that asks nothing: hidden and empty.
pub(crate) fn write_closed(look: &Look, cx: &mut RenderContext<'_>) {
    let out = cx.out();
    open(out, look, false, true);
    out.markup("><div></div></div></caption>");
}

/// Writes the overlay up to the start tag of its window, which is left open for more attributes.
fn open(out: &mut HtmlWriter, look: &Look, over_page: bool, hidden: bool) {
    let mut overlay = vec![Part::TABLE_OVERLAY];
    if over_page {
        overlay.push(Part::TABLE_OVERLAY_OVER_ROWS);
    }
    out.markup("<caption");
    out.attribute("class", &look.classes(&overlay));
    out.attribute("data-dt-close", CANCEL_ACTION);
    if hidden {
        out.attribute("hidden", "");
    }
    out.markup("><div");
    out.attribute("class", &look.classes(&[Part::TABLE_OVERLAY_VEIL]));
    out.markup("></div><div");
    out.attribute("class", &look.classes(&[Part::TABLE_OVERLAY_WINDOW]));
    out.markup(r#" role="dialog" aria-modal="true""#);
}
