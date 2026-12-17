//! Feedback messages, kept with the component they are about, and the [`FeedbackPanel`] that shows them.

use serde::{Deserialize, Serialize};

use crate::{Component, ComponentPath, Error, ErrorKind, Markup, RenderContext, Result};

/// How much a [`Message`] matters; a [`FeedbackPanel`] gives its item the class `bails-feedback-<level>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    /// Information: "3 rows were imported."
    Info,
    /// Something worked: "Saved."
    Success,
    /// Something the user should look at: "The date is in the past."
    Warning,
    /// Something failed or was refused, as a field's input: "Name is required." A field with an error message is
    /// marked invalid.
    Error,
}

impl Level {
    /// The level's name, in the classes of a [`FeedbackPanel`]'s items: `info`, `success`, `warning`, `error`.
    pub fn name(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Success => "success",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

/// The key the messages kept for the next page the browser shows are left under (#278).
pub(crate) const NEXT_PAGE_MESSAGES: &str = "bails-messages";

/// A feedback message: its text, its level, and the path of the component it is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    path: ComponentPath,
    level: Level,
    text: String,
}

impl Message {
    /// A message of `level` about the component at `path`.
    pub fn new(path: ComponentPath, level: Level, text: impl Into<String>) -> Self {
        Self {
            path,
            level,
            text: text.into(),
        }
    }

    /// The path of the component the message is about.
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The message's level.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The message's text, as it is shown, escaped.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// What an event leaves for the page to show next: its messages, and, when a form refused its input, that input,
/// which the fields show again in place of their values.
///
/// It is kept with the version of the page's state the event made, so that version shows them again when it is
/// reloaded, and dropped with the next event. What the event [left for its Ajax answer](Self::left_for_answer) is not
/// kept: only that answer shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feedback {
    messages: Vec<Message>,
    input: Vec<(ComponentPath, Vec<String>)>,
    #[serde(skip)]
    left: Vec<(String, serde_json::Value)>,
}

static NONE: Feedback = Feedback {
    messages: Vec::new(),
    input: Vec::new(),
    left: Vec::new(),
};

impl Feedback {
    /// No messages and no input.
    pub fn new() -> Self {
        Self::default()
    }

    /// No messages and no input, for a context that has no feedback to show.
    pub(crate) fn none() -> &'static Feedback {
        &NONE
    }

    /// The messages, in the order they were added.
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// The input the field at `path` was sent when its form refused it; `None` when there is none.
    pub fn input(&self, path: &ComponentPath) -> Option<&[String]> {
        self.input
            .iter()
            .find(|(field, _)| field == path)
            .map(|(_, values)| values.as_slice())
    }

    /// Whether the component at `path` has an error message.
    pub fn is_invalid(&self, path: &ComponentPath) -> bool {
        self.messages
            .iter()
            .any(|message| message.level == Level::Error && message.path == *path)
    }

    /// Whether there are neither messages nor input.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.input.is_empty()
    }

    /// Adds `message` after the others.
    pub fn push(&mut self, message: Message) {
        self.messages.push(message);
    }

    /// Keeps `input`, the values each field was sent, by the fields' paths, in place of the input kept before.
    pub fn set_input(&mut self, input: Vec<(ComponentPath, Vec<String>)>) {
        self.input = input;
    }

    /// The values the event left under `key` for the components its Ajax answer renders, in the order it left them:
    /// see [`EventContext::leave_for_answer`](crate::EventContext::leave_for_answer).
    pub fn left_for_answer<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a serde_json::Value> {
        self.left
            .iter()
            .filter(move |(left, _)| left == key)
            .map(|(_, value)| value)
    }

    /// Whether there are neither messages nor values left for the Ajax answer.
    pub(crate) fn tells_nothing(&self) -> bool {
        self.messages.is_empty() && self.left.is_empty()
    }

    /// Leaves `value` under `key` for the components the Ajax answer renders.
    pub(crate) fn leave(&mut self, key: String, value: serde_json::Value) {
        self.left.push((key, value));
    }

    /// Drops the values of the input kept, so its fields show empty (#379); whether there were any.
    pub(crate) fn drop_input(&mut self) -> bool {
        let mut dropped = false;
        for (_, values) in &mut self.input {
            dropped |= !values.is_empty();
            values.clear();
        }
        dropped
    }
}

/// Shows feedback messages: all of the page's, or those of one component, or of a component and the components in
/// it.
///
/// One that shows all of them shows first the messages handlers kept for the next page the browser shows
/// ([`EventContext::message_on_next_page`](crate::EventContext::message_on_next_page), #278), and takes them: once
/// shown they are gone. [`without_next_page`](Self::without_next_page) leaves them out, and
/// [`next_page`](Self::next_page) shows them alone. A panel of a component's messages never shows them.
///
/// Each message is an item, `<li class="bails-feedback-error">Name is required.</li>`, with its level in its class.
/// At a `<ul>` or an `<ol>`, the items go right into the element; at any other element, into a
/// `<ul class="bails-feedback">` inside it. Without messages the element stays, empty, so an Ajax update (#10) can
/// fill it.
///
/// The paths it filters by go from the panel's parent: `of("name")` shows the messages of the panel's sibling
/// `name`, and `within("form")` those of its sibling `form` and of everything in it; `within_parent()`, in a form,
/// those of the form and of everything in it.
///
/// ```
/// use bails::form::FeedbackPanel;
///
/// let all = FeedbackPanel::new();
/// let next_to_the_field = FeedbackPanel::of("email");
/// let of_the_form = FeedbackPanel::within("form");
/// let in_the_form = FeedbackPanel::within_parent();
/// let after_a_redirect = FeedbackPanel::next_page();
/// let of_this_page = FeedbackPanel::new().without_next_page();
/// ```
#[derive(Clone, Debug, Default)]
pub struct FeedbackPanel {
    filter: Filter,
}

#[derive(Clone, Debug, Default)]
enum Filter {
    #[default]
    All,
    Page,
    NextPage,
    Of(String),
    Within(String),
}

impl FeedbackPanel {
    /// A panel that shows every message of the page.
    pub fn new() -> Self {
        Self::default()
    }

    /// A panel that shows the messages of the component at `path`, from the panel's parent: a sibling, `name`, or a
    /// component in one, `address:street`.
    pub fn of(path: impl Into<String>) -> Self {
        Self {
            filter: Filter::Of(path.into()),
        }
    }

    /// A panel that shows the messages of the component at `path`, from the panel's parent, and of every component
    /// in it: `within("form")` for a form's.
    pub fn within(path: impl Into<String>) -> Self {
        Self {
            filter: Filter::Within(path.into()),
        }
    }

    /// A panel that shows the messages of its parent and of every component in it: in a form, the form's.
    pub fn within_parent() -> Self {
        Self {
            filter: Filter::Within(String::new()),
        }
    }

    /// A panel that shows the messages kept for the next page the browser shows alone (#278), and takes them.
    pub fn next_page() -> Self {
        Self {
            filter: Filter::NextPage,
        }
    }

    /// The panel, which shows every message of the page, without those kept for the next page the browser shows
    /// (#278): they stay kept for a panel that shows them. A panel of a component's messages shows none of them
    /// anyway.
    pub fn without_next_page(mut self) -> Self {
        if matches!(self.filter, Filter::All) {
            self.filter = Filter::Page;
        }
        self
    }

    /// The path of the component the filter names, from the panel's parent; the parent for the empty path.
    fn target(&self, cx: &RenderContext<'_>, relative: &str, markup: &Markup) -> Result<ComponentPath> {
        let mut path = cx.path().parent().unwrap_or_default();
        for segment in relative
            .split(ComponentPath::SEPARATOR)
            .filter(|_| !relative.is_empty())
        {
            path.push(segment).map_err(|error| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the FeedbackPanel at {} filters by `{relative}`, which is no path: {error}",
                        markup.location()
                    ),
                )
            })?;
        }
        Ok(path)
    }
}

impl<S> Component<S> for FeedbackPanel {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let element = markup.element();
        if !markup.has_body() {
            let name = element.map_or("", |element| element.name());
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a FeedbackPanel needs an element with a body, but <{name}> at {} has none",
                    markup.location()
                ),
            ));
        }
        let shown: Vec<Message> = match &self.filter {
            Filter::All => {
                let mut shown = cx.next_page_messages();
                shown.extend_from_slice(cx.feedback().messages());
                shown
            }
            Filter::Page => cx.feedback().messages().to_vec(),
            Filter::NextPage => cx.next_page_messages(),
            Filter::Of(relative) => {
                let target = self.target(cx, relative, markup)?;
                let messages = cx.feedback().messages().iter();
                messages.filter(|message| message.path == target).cloned().collect()
            }
            Filter::Within(relative) => {
                let target = self.target(cx, relative, markup)?;
                let messages = cx.feedback().messages().iter();
                messages
                    .filter(|message| message.path.is_within(&target))
                    .cloned()
                    .collect()
            }
        };
        let list = element.is_some_and(|element| element.is("ul") || element.is("ol"));
        cx.open_tag(markup);
        if !shown.is_empty() {
            let out = cx.out();
            if !list {
                out.markup("<ul class=\"bails-feedback\">");
            }
            for message in &shown {
                out.markup("<li");
                out.attribute("class", &format!("bails-feedback-{}", message.level.name()));
                out.markup(">");
                out.text(&message.text);
                out.markup("</li>");
            }
            if !list {
                out.markup("</ul>");
            }
        }
        cx.close_tag(markup);
        Ok(())
    }

    /// A form's answer renders it again with the messages of its submit (#140).
    fn has_markup_id(&self) -> bool {
        true
    }
}
