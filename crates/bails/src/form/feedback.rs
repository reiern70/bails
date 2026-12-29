//! Feedback messages, kept with the component they are about, and the [`FeedbackPanel`] that shows them.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::ops::Bound;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::{FormLimits, FormPart, default_message, outside::FormPlace};
use crate::component::{Child, shown};
use crate::components::ComponentExt;
use crate::handle::{Address, Named};
use crate::markup::{Element, ElementKind};
use crate::text::labels::template_of;
use crate::text::{Arg, ArgValue, Scope as TextScope};
use crate::{
    Component, ComponentPath, Constant, Error, ErrorKind, Handle, Language, Markup, RenderContext, Result, Style, Text,
    Texts, configure,
};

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

/// What a [`Message`] says: a string, shown as it is, or a [`Text`], shown in the language of each render (#361). A
/// string and a `Text` turn into one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MessageText {
    /// A string, already in a language.
    Plain(String),
    /// A text of the bundles, looked up at each render that shows it.
    Text(Text),
}

impl MessageText {
    /// The string; `None` for a [`Text`], which has none until a context
    /// [looks it up](crate::RenderContext::message_text).
    pub fn plain(&self) -> Option<&str> {
        match self {
            Self::Plain(text) => Some(text),
            Self::Text(_) => None,
        }
    }
}

impl From<&str> for MessageText {
    fn from(text: &str) -> Self {
        Self::Plain(text.to_owned())
    }
}

impl From<String> for MessageText {
    fn from(text: String) -> Self {
        Self::Plain(text)
    }
}

impl From<&String> for MessageText {
    fn from(text: &String) -> Self {
        Self::Plain(text.clone())
    }
}

impl From<Cow<'_, str>> for MessageText {
    fn from(text: Cow<'_, str>) -> Self {
        Self::Plain(text.into_owned())
    }
}

impl From<Text> for MessageText {
    fn from(text: Text) -> Self {
        Self::Text(text)
    }
}

/// A feedback message: its text, its level, and the path of the component it is about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    path: ComponentPath,
    level: Level,
    text: MessageText,
    /// The component whose texts a [`Text`] is looked up among, the one whose handler added it; `None` for the
    /// application's.
    asker: Asker,
    /// For a message Bails adds itself (#1087), the arguments its [`Text`] takes from other texts; it falls back to
    /// Bails' default wording when the application has no such text.
    #[serde(default)]
    built_in: Option<Vec<(Cow<'static, str>, Naming)>>,
    /// What a [`Text`] said in the language of the handler that added it, for the servers of a rolling deploy that know
    /// strings alone.
    #[serde(skip)]
    wording: Option<String>,
}

/// What an argument of a message Bails adds itself says, looked up by each render that shows it (#1087).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Naming {
    /// The text of the key, for the message's component.
    Text(Cow<'static, str>),
    /// The label of a component: its own, else its text `label`, else its `<bails:label>`, else its id.
    Label {
        own: Option<Text>,
        path: ComponentPath,
        scope: TextScope,
    },
}

/// The argument of a built-in message that tells the template of the component whose label is the argument `name`, when
/// it is not the only one of its name (#1583): not in [`Naming`], whose form every server of a rolling deploy reads.
pub(super) fn template_arg(name: &str) -> String {
    format!("bails-template-of-{name}")
}

/// A message kept in the session for the next page (#278): a string, which every version of Bails reads, and the
/// [`Text`] it is the wording of, which those before #361 pass over.
#[derive(Serialize, Deserialize)]
struct NextPageMessage {
    path: ComponentPath,
    level: Level,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    of: Option<(Text, Option<(ComponentPath, TextScope)>)>,
}

impl Message {
    /// A message of `level` about the component at `path`. A [`Text`] is looked up in the application's bundle; one a
    /// handler adds with its context, as [`EventContext::message`](crate::EventContext::message), is looked up as the
    /// handler's component's.
    pub fn new(path: ComponentPath, level: Level, text: impl Into<MessageText>) -> Self {
        Self {
            path,
            level,
            text: text.into(),
            asker: None,
            built_in: None,
            wording: None,
        }
    }

    /// The message as one Bails adds itself (#1087), whose text takes the arguments `named` too.
    pub(crate) fn built_in(mut self, named: Vec<(Cow<'static, str>, Naming)>) -> Self {
        self.built_in = Some(named);
        self
    }

    /// The warning `key` of Bails about the page.
    pub(crate) fn page_warning(key: &'static str) -> Self {
        Self::new(ComponentPath::root(), Level::Warning, Text::new(key)).built_in(Vec::new())
    }

    /// The message, its [`Text`] looked up as one of the component at `path`, in `scope`.
    pub(crate) fn asked_by(mut self, path: &ComponentPath, scope: &TextScope) -> Self {
        if let MessageText::Text(_) = self.text {
            self.asker = Some((path.clone(), scope.clone()));
        }
        self
    }

    /// The message with `wording`, what its [`Text`] says in the handler's language.
    pub(crate) fn worded(mut self, wording: String) -> Self {
        self.wording = Some(wording);
        self
    }

    /// The message's string, or the wording of its [`Text`] in the handler's language.
    fn plain(&self) -> &str {
        match &self.text {
            MessageText::Plain(text) => text,
            MessageText::Text(text) => self.wording.as_deref().unwrap_or(text.key()),
        }
    }

    /// A message Bails adds itself, as its wording alone, which takes less room (#379).
    pub(crate) fn into_worded(self) -> Self {
        if self.built_in.is_none() || self.wording.is_none() {
            return self;
        }
        Self::new(self.path.clone(), self.level, self.plain())
    }

    /// The message as the session keeps it for the next page.
    pub(crate) fn for_next_page(self) -> serde_json::Result<serde_json::Value> {
        let text = self.plain().to_owned();
        serde_json::to_value(NextPageMessage {
            path: self.path,
            level: self.level,
            text,
            of: match self.text {
                MessageText::Plain(_) => None,
                MessageText::Text(_) if self.built_in.is_some() => None,
                MessageText::Text(text) => Some((text, self.asker)),
            },
        })
    }

    /// The messages of `kept`, the values [`for_next_page`](Self::for_next_page) gave.
    pub(crate) fn of_next_page(kept: Vec<serde_json::Value>) -> Vec<Self> {
        kept.into_iter()
            .filter_map(|value| serde_json::from_value(value).ok())
            .map(|kept: NextPageMessage| {
                let (text, asker) = match kept.of {
                    Some((text, asker)) => (MessageText::Text(text), asker),
                    None => (MessageText::Plain(kept.text), None),
                };
                Self {
                    path: kept.path,
                    level: kept.level,
                    text,
                    asker,
                    built_in: None,
                    wording: None,
                }
            })
            .collect()
    }

    /// The message's text in `language`, its numbers and dates written in `locale`.
    pub(crate) fn text_in(&self, texts: &Texts, language: &Language, locale: &Language) -> Result<String> {
        let text = match &self.text {
            MessageText::Plain(text) => return Ok(text.clone()),
            MessageText::Text(text) => text,
        };
        let root = (ComponentPath::root(), TextScope::default());
        let (path, scope) = self.asker.as_ref().unwrap_or(&root);
        let Some(named) = &self.built_in else {
            return texts.find(language, locale, scope, path, text.key(), Some(text.args()));
        };
        let missing = |what: String| Error::new(ErrorKind::Internal, what);
        let mut args = text.args().clone();
        for (name, naming) in named {
            let value = match naming {
                Naming::Text(key) => texts
                    .try_find(language, locale, scope, path, key, None)?
                    .ok_or_else(|| {
                        missing(format!(
                            "no text `{key}` for `${name}` in the message of the component at `{path}`"
                        ))
                    })?,
                Naming::Label {
                    own: Some(own),
                    path,
                    scope,
                } => texts
                    .try_find(language, locale, scope, path, own.key(), Some(own.args()))?
                    .ok_or_else(|| {
                        missing(format!(
                            "no text `{}` for the label of the component at `{path}`",
                            own.key()
                        ))
                    })?,
                Naming::Label { own: None, path, scope } => {
                    match texts.try_find(language, locale, scope, path, "label", None)? {
                        Some(label) => label,
                        None => {
                            let told = template_arg(name);
                            let written = match text.args().iter().find(|(given, _)| *given == told) {
                                None => texts.written_label(language, locale, scope, path, None)?,
                                Some((_, Arg(ArgValue::Text(id)))) => match template_of(id) {
                                    Some(of) => texts.written_label(language, locale, scope, path, Some(of))?,
                                    None => None,
                                },
                                Some(_) => None,
                            };
                            written.unwrap_or_else(|| path.id().unwrap_or_default().to_owned())
                        }
                    }
                }
            };
            args.set(name.clone(), value);
        }
        if let Some(found) = texts.try_find(language, locale, scope, path, text.key(), Some(&args))? {
            return Ok(found);
        }
        if let Some(warning) = crate::app::pages::default_warning(text.key()) {
            return Ok(warning.to_owned());
        }
        default_message(text.key(), &args)?.ok_or_else(|| {
            missing(format!(
                "no text `{}` for the message of the component at `{path}`, and Bails has no such default message",
                text.key()
            ))
        })
    }

    /// The path of the component the message is about.
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The message's level.
    pub fn level(&self) -> Level {
        self.level
    }

    /// What the message says. [`RenderContext::message_text`](crate::RenderContext::message_text) and the like on the
    /// other contexts give it in a language.
    pub fn text(&self) -> &MessageText {
        &self.text
    }
}

/// Which messages are shown, by their level and by a predicate (#942): those every condition takes, so every message
/// without one. A [`FeedbackPanel`] has one, besides its components.
///
/// ```
/// use bails::ComponentPath;
/// use bails::form::{Level, Message, MessageFilter};
///
/// let filter = MessageFilter::new()
///     .at_least(Level::Warning)
///     .matching(|message| message.text().plain() != Some(""));
///
/// assert!(filter.takes(&Message::new(ComponentPath::root(), Level::Error, "Refused.")));
/// assert!(!filter.takes(&Message::new(ComponentPath::root(), Level::Info, "Saved.")));
/// ```
#[derive(Clone, Default)]
pub struct MessageFilter {
    least: Option<Level>,
    only: Option<Level>,
    predicates: Vec<Predicate>,
}

type Predicate = Arc<dyn Fn(&Message) -> bool + Send + Sync>;

impl MessageFilter {
    /// A filter that takes every message.
    pub fn new() -> Self {
        Self::default()
    }

    /// The filter, taking only the messages of `level` and above: `at_least(Level::Warning)` takes warnings and errors.
    pub fn at_least(mut self, level: Level) -> Self {
        self.least = Some(level);
        self
    }

    /// The filter, taking only the messages of `level`.
    pub fn only(mut self, level: Level) -> Self {
        self.only = Some(level);
        self
    }

    /// The filter, taking only the messages for which `predicate` is `true`; each call adds one.
    pub fn matching(mut self, predicate: impl Fn(&Message) -> bool + Send + Sync + 'static) -> Self {
        self.predicates.push(Arc::new(predicate));
        self
    }

    /// Whether it takes `message`.
    pub fn takes(&self, message: &Message) -> bool {
        self.least.is_none_or(|least| message.level >= least)
            && self.only.is_none_or(|only| message.level == only)
            && self.predicates.iter().all(|predicate| predicate(message))
    }
}

impl fmt::Debug for MessageFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MessageFilter")
            .field("least", &self.least)
            .field("only", &self.only)
            .field("predicates", &self.predicates.len())
            .finish()
    }
}

/// What an event leaves for the page to show next: its messages, and, when a form refused its input, that input,
/// which the fields show again in place of their values.
///
/// It is kept with the version of the page's state the event made, so that version shows them again when it is
/// reloaded, and dropped with the next event. What the event [left for its Ajax answer](Self::left_for_answer) is not
/// kept: only that answer shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Feedback {
    messages: Vec<Message>,
    input: Vec<(ComponentPath, Vec<String>)>,
    #[serde(skip)]
    left: Vec<(String, serde_json::Value)>,
}

/// The feedback as the formats 1 to 3 of the pages' states keep it: each message's text a string.
#[derive(Serialize, Deserialize)]
pub(crate) struct PlainFeedback {
    messages: Vec<(ComponentPath, Level, String)>,
    input: Vec<(ComponentPath, Vec<String>)>,
}

impl From<PlainFeedback> for Feedback {
    fn from(plain: PlainFeedback) -> Self {
        Self {
            messages: plain
                .messages
                .into_iter()
                .map(|(path, level, text)| Message::new(path, level, text))
                .collect(),
            input: plain.input,
            left: Vec::new(),
        }
    }
}

/// The component whose texts a message's is looked up among.
type Asker = Option<(ComponentPath, TextScope)>;

/// The feedback as the format 4 of the pages' states keeps it: the messages Bails adds itself are strings.
#[derive(Serialize, Deserialize)]
pub(crate) struct TextFeedback {
    messages: Vec<(ComponentPath, Level, MessageText, Asker)>,
    input: Vec<(ComponentPath, Vec<String>)>,
}

impl From<TextFeedback> for Feedback {
    fn from(kept: TextFeedback) -> Self {
        Self {
            messages: kept
                .messages
                .into_iter()
                .map(|(path, level, text, asker)| Message {
                    asker,
                    ..Message::new(path, level, text)
                })
                .collect(),
            input: kept.input,
            left: Vec::new(),
        }
    }
}

/// The feedback as a format of the pages' states writes it.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum KeptFeedback<'a> {
    Plain(PlainFeedback),
    Texts(TextFeedback),
    Whole(&'a Feedback),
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

    /// The feedback as `format` of the pages' states writes it.
    pub(crate) fn kept_as(&self, format: u8) -> KeptFeedback<'_> {
        if format > 4 {
            return KeptFeedback::Whole(self);
        }
        if format == 4 {
            return KeptFeedback::Texts(TextFeedback {
                messages: self
                    .messages
                    .iter()
                    .map(|message| match message.built_in {
                        Some(_) => (message.path.clone(), message.level, message.plain().into(), None),
                        None => (
                            message.path.clone(),
                            message.level,
                            message.text.clone(),
                            message.asker.clone(),
                        ),
                    })
                    .collect(),
                input: self.input.clone(),
            });
        }
        KeptFeedback::Plain(PlainFeedback {
            messages: self
                .messages
                .iter()
                .map(|message| (message.path.clone(), message.level, message.plain().to_owned()))
                .collect(),
            input: self.input.clone(),
        })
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

    /// The error messages of the component at `path` and of those in it.
    pub(crate) fn errors_in(&self, path: &ComponentPath) -> Vec<Message> {
        self.messages
            .iter()
            .filter(|message| message.level == Level::Error && message.path.prefix(path.depth()) == path.as_str())
            .cloned()
            .collect()
    }

    /// The input kept.
    pub(crate) fn into_input(self) -> Vec<(ComponentPath, Vec<String>)> {
        self.input
    }

    /// Whether there are neither messages nor input.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.input.is_empty()
    }

    /// Adds `message` after the others.
    pub fn push(&mut self, message: Message) {
        self.messages.push(message);
    }

    /// Makes the message at `at`, in the order they were added, one about the component at `path` (#1844).
    pub(crate) fn move_message(&mut self, at: usize, path: ComponentPath) {
        if let Some(message) = self.messages.get_mut(at) {
            message.path = path;
        }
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

    /// Keeps the messages Bails added itself as their wordings alone, which take less room (#379).
    pub(crate) fn word_built_in(&mut self) {
        self.messages = std::mem::take(&mut self.messages)
            .into_iter()
            .map(Message::into_worded)
            .collect();
    }

    /// Gives the messages Bails added itself, read from a version, their wordings again, for the formats before 5.
    pub(crate) fn reword(&mut self, texts: &Texts, language: &Language, locale: &Language) -> Result<()> {
        for message in &mut self.messages {
            if message.built_in.is_some() && message.wording.is_none() {
                message.wording = Some(message.text_in(texts, language, locale)?);
            }
        }
        Ok(())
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
/// A message whose text is a [`Text`] shows in the language of each render (#361), and one that is missing fails it.
///
/// Each message is an item, `<li class="bails-feedback-error">Name is required.</li>`, with its level in its class.
/// At a `<ul>` or an `<ol>`, the items go right into the element; at any other element, into a
/// `<ul class="bails-feedback">` inside it. Without messages the element stays, empty, so an Ajax update (#10) can
/// fill it. [`list_class`](Self::list_class) and [`item_class`](Self::item_class) add classes to those, and
/// [`with_items`](Self::with_items) gives each item a markup of the application's (#1582).
///
/// The paths it filters by go from the panel's parent: `of("name")` shows the messages of the panel's sibling
/// `name`, and `within("form")` those of its sibling `form` and of everything in it; `within_parent()`, in a form,
/// those of the form and of everything in it. A [`Handle`] in place of the path, `of(&email)`, names the component that
/// carries it (#1375), wherever the page has it: of several, the one nearest to the panel. Rendering fails when none
/// does, or two are as near.
///
/// ```
/// use bails::Handle;
/// use bails::form::FeedbackPanel;
///
/// let all = FeedbackPanel::new();
/// // Given to the field and to the form, with `.handle(email)` and `.handle(form)`.
/// let (email, form) = (Handle::new(), Handle::new());
/// let of_the_field = FeedbackPanel::of(&email);
/// let of_the_form = FeedbackPanel::within(&form);
/// let in_the_form = FeedbackPanel::within_parent();
/// let after_a_redirect = FeedbackPanel::next_page();
/// let of_this_page = FeedbackPanel::new().without_next_page();
/// ```
#[derive(Clone, Debug, Default)]
pub struct FeedbackPanel {
    filter: Filter,
    taken: MessageFilter,
    fenced: bool,
    order: Option<Order>,
    max: Option<usize>,
    list_class: Option<Cow<'static, str>>,
    item_class: Option<ItemClass>,
    items: Option<Items>,
}

/// The classes a panel adds to an item, by its message's level.
#[derive(Clone)]
struct ItemClass(Arc<dyn Fn(Level) -> Cow<'static, str> + Send + Sync>);

impl fmt::Debug for ItemClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ItemClass")
    }
}

/// Builds the component of an item, whose element has the classes given.
#[derive(Clone)]
struct Items(Arc<BuildItem>);

type BuildItem = dyn Fn(&FeedbackItem<'_>, String) -> Box<dyn Component<()>> + Send + Sync;

impl fmt::Debug for Items {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Items")
    }
}

/// The element of an item whose component the application gives.
static ITEM: Markup = Markup::new(
    "",
    Element::new("li", &[], ElementKind::Normal),
    &[],
    "an item of a FeedbackPanel",
);

/// A message a [`FeedbackPanel`] shows, for the component [`with_items`](FeedbackPanel::with_items) gives it.
pub struct FeedbackItem<'a> {
    message: &'a Message,
    text: &'a str,
    cx: &'a RenderContext<'a>,
}

impl FeedbackItem<'_> {
    /// The message.
    pub fn message(&self) -> &Message {
        self.message
    }

    /// The message's level.
    pub fn level(&self) -> Level {
        self.message.level
    }

    /// The message's text, in the language of the page: plain text, which a [`Label`](crate::Label) escapes.
    pub fn text(&self) -> &str {
        self.text
    }

    /// The path of the component the message is about.
    pub fn path(&self) -> &ComponentPath {
        &self.message.path
    }

    /// The id of the element of the component the message is about, for a link to it, as
    /// [`RenderContext::element_id`] gives it: a field's and a form's element has it, others when they are given one.
    /// `None` when the page has no component there, as for a message kept from the page before.
    pub fn element_id(&self) -> Option<String> {
        self.cx.element_id(&self.message.path)
    }
}

/// The order a panel shows its messages in.
#[derive(Clone)]
struct Order(Arc<Compare>);

type Compare = dyn Fn(&Message, &Message) -> Ordering + Send + Sync;

impl fmt::Debug for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Order")
    }
}

#[derive(Clone, Debug, Default)]
enum Filter {
    #[default]
    All,
    Page,
    NextPage,
    Of(Address),
    Within(Address),
}

impl FeedbackPanel {
    /// A panel that shows every message of the page.
    pub fn new() -> Self {
        Self::default()
    }

    /// A panel that shows the messages of the component at `path`, from the panel's parent: a sibling, `name`, or a
    /// component in one, `address:street`; or those of the component that carries a [`Handle`] (#1375).
    pub fn of(path: impl Named) -> Self {
        Self {
            filter: Filter::Of(path.address()),
            ..Self::default()
        }
    }

    /// A panel that shows the messages of the component at `path`, from the panel's parent, and of every component
    /// in it: `within("form")` for a form's; or of the component that carries a [`Handle`] (#1375), and those in it.
    pub fn within(path: impl Named) -> Self {
        Self {
            filter: Filter::Within(path.address()),
            ..Self::default()
        }
    }

    /// A panel that shows the messages of its parent and of every component in it: in a form, the form's.
    pub fn within_parent() -> Self {
        Self {
            filter: Filter::Within(Address::Path(String::new())),
            ..Self::default()
        }
    }

    /// A panel that shows the messages kept for the next page the browser shows alone (#278), and takes them.
    pub fn next_page() -> Self {
        Self {
            filter: Filter::NextPage,
            ..Self::default()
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

    /// The panel, showing only its messages of `level` and above (#942): `at_least(Level::Warning)` shows warnings and
    /// errors.
    ///
    /// ```
    /// use bails::Handle;
    /// use bails::form::{FeedbackPanel, Level};
    ///
    /// let form = Handle::new(); // Given to the form.
    /// let problems = FeedbackPanel::within(&form).at_least(Level::Warning);
    /// let errors = FeedbackPanel::new().only(Level::Error);
    /// let short = FeedbackPanel::new().matching(|message| message.text().plain().is_none_or(|text| text.len() < 80));
    /// ```
    pub fn at_least(mut self, level: Level) -> Self {
        self.taken = self.taken.at_least(level);
        self
    }

    /// The panel, showing only its messages of `level` (#942).
    pub fn only(mut self, level: Level) -> Self {
        self.taken = self.taken.only(level);
        self
    }

    /// The panel, showing only its messages for which `predicate` is `true` (#942); each call adds one. A
    /// [fenced](Self::fenced) panel around it asks `predicate` too, to show the others.
    pub fn matching(mut self, predicate: impl Fn(&Message) -> bool + Send + Sync + 'static) -> Self {
        self.taken = self.taken.matching(predicate);
        self
    }

    /// The panel, leaving out the messages another visible panel shows already, when that one shows the messages of
    /// fewer components, all among this one's (#949): the panel of a whole form leaves those about a fieldset to the
    /// fieldset's own panel, and shows the others. In an Ajax answer, only the panels the answer renders count, as the
    /// others do not show the event's messages. The messages kept for the next page are never left out.
    ///
    /// ```
    /// use bails::Handle;
    /// use bails::form::FeedbackPanel;
    ///
    /// let form = Handle::new(); // Given to the form.
    /// let of_the_form = FeedbackPanel::within(&form).fenced();
    /// ```
    pub fn fenced(mut self) -> Self {
        self.fenced = true;
        self
    }

    /// The panel, showing only the first `max` of the messages it would show (#1161), in its [order](Self::ordered_by).
    /// A [fenced](Self::fenced) panel around it shows those it leaves out, and one left out that was kept for the next
    /// page stays kept.
    ///
    /// ```
    /// use bails::form::FeedbackPanel;
    ///
    /// let worst = FeedbackPanel::new().errors_first().max_messages(3);
    /// ```
    pub fn max_messages(mut self, max: usize) -> Self {
        self.max = Some(max);
        self
    }

    /// The panel, showing its messages in the order of `compare` (#1161), in place of the one they were added in, which
    /// those equal to it keep.
    pub fn ordered_by(mut self, compare: impl Fn(&Message, &Message) -> Ordering + Send + Sync + 'static) -> Self {
        self.order = Some(Order(Arc::new(compare)));
        self
    }

    /// The panel, showing its errors first, then its warnings, its successes and its information (#1161).
    pub fn errors_first(self) -> Self {
        self.ordered_by(|one, other| other.level.cmp(&one.level))
    }

    /// The panel, whose list has the classes `class` too, besides `bails-feedback` or those the template gives the
    /// `<ul>` or `<ol>` the panel is at (#1582).
    pub fn list_class(mut self, class: impl Into<Cow<'static, str>>) -> Self {
        self.list_class = Some(class.into());
        self
    }

    /// The panel, whose items have the classes `class` gives for the level of their message too, besides
    /// `bails-feedback-<level>` (#1582); an empty string adds none.
    ///
    /// ```
    /// use bails::form::{FeedbackPanel, Level};
    ///
    /// let panel = FeedbackPanel::new().list_class("list-unstyled").item_class(|level| match level {
    ///     Level::Error => "alert alert-danger",
    ///     Level::Warning => "alert alert-warning",
    ///     Level::Success => "alert alert-success",
    ///     Level::Info => "alert alert-info",
    /// });
    /// ```
    pub fn item_class<C: Into<Cow<'static, str>>>(
        mut self,
        class: impl Fn(Level) -> C + Send + Sync + 'static,
    ) -> Self {
        self.item_class = Some(ItemClass(Arc::new(move |level| class(level).into())));
        self
    }

    /// The panel, showing each message with the component `item` builds for it (#1582), such as the struct of a template
    /// or of a `<bails:fragment>`, in place of its text alone. The component renders at the item's `<li>`, which keeps
    /// its classes.
    ///
    /// The items exist only while the panel renders: they have no state, and neither they nor the components in them
    /// take events.
    ///
    /// ```
    /// use bails::form::FeedbackPanel;
    /// use bails::{Constant, Label};
    ///
    /// let panel = FeedbackPanel::new()
    ///     .with_items(|item| Label::new(Constant(format!("{}: {}", item.level().name(), item.text()))));
    /// ```
    pub fn with_items<C: Component<()> + 'static>(
        mut self,
        item: impl Fn(&FeedbackItem<'_>) -> C + Send + Sync + 'static,
    ) -> Self {
        self.items = Some(Items(Arc::new(move |of, class| {
            Box::new(item(of).append_attribute("class", Constant(class), " "))
        })));
        self
    }

    /// The classes of an item whose message is of `level`.
    fn classes_of(&self, level: Level) -> String {
        let mut classes = format!("bails-feedback-{}", level.name());
        if let Some(ItemClass(class)) = &self.item_class {
            push_class(&mut classes, &class(level));
        }
        classes
    }

    /// The components whose messages the panel shows, when it is at `path`, its element at `location`; `None` for one that
    /// shows only those kept for the next page. `find` gives the path of the component that carries a handle.
    fn scope(
        &self,
        path: &ComponentPath,
        location: &str,
        find: &dyn Fn(&Handle) -> Result<ComponentPath>,
    ) -> Result<Option<Scope>> {
        let (component, deep) = match &self.filter {
            Filter::All | Filter::Page => return Ok(Some(Scope::page())),
            Filter::NextPage => return Ok(None),
            Filter::Of(component) => (component, false),
            Filter::Within(component) => (component, true),
        };
        let target = match component {
            Address::Handle(handle) => find(handle)?,
            Address::Path(relative) => {
                let mut target = path.parent().unwrap_or_default();
                for segment in relative
                    .split(ComponentPath::SEPARATOR)
                    .filter(|_| !relative.is_empty())
                {
                    target.push(segment).map_err(|error| {
                        Error::new(
                            ErrorKind::Internal,
                            format!(
                                "the FeedbackPanel at {location} filters by `{relative}`, which is no path: {error}"
                            ),
                        )
                    })?;
                }
                target
            }
        };
        Ok(Some(Scope { target, deep }))
    }

    /// What the panel shows when it is at `path` in `page`; `None` also for one that names no component, the panel's own
    /// error when it renders.
    fn shown_at(&self, path: &ComponentPath, page: &dyn PagePanels) -> Option<Shown> {
        let find = |handle: &Handle| handle.one(&page.carriers(*handle)?, path);
        let scope = self.scope(path, "", &find).ok().flatten()?;
        Some(Shown {
            scope,
            panel: self.clone(),
        })
    }

    /// Whether the panel names its component by a handle, which may be anywhere in the page.
    fn is_by_handle(&self) -> bool {
        matches!(
            self.filter,
            Filter::Of(Address::Handle(_)) | Filter::Within(Address::Handle(_))
        )
    }

    /// Puts `messages` in the panel's order, and leaves out those past its most.
    fn limit<M>(&self, messages: &mut Vec<M>, message: fn(&M) -> &Message) {
        if let Some(Order(compare)) = &self.order {
            messages.sort_by(|one, other| compare(message(one), message(other)));
        }
        messages.truncate(self.max.unwrap_or(usize::MAX));
    }

    /// The messages of the page's feedback the panel shows, before its order and its most.
    fn messages(&self, cx: &RenderContext<'_>, markup: &Markup) -> Result<Vec<Message>> {
        let Some(scope) = self.scope(cx.path(), markup.location(), &|handle| cx.path_of(handle))? else {
            return Ok(Vec::new());
        };
        let held: Vec<&Message> = cx
            .feedback()
            .messages()
            .iter()
            .filter(|message| scope.holds(&message.path))
            .collect();
        let mut fenced_off = vec![false; held.len()];
        if self.fenced
            && held.iter().any(|message| self.taken.takes(message))
            && let Some(panels) = cx.panels()
        {
            let mut inner = panels.shown(&held)?;
            inner.retain(|inner| inner.scope.is_inside(&scope));
            fenced_off = shown_by(inner, &held, &[]);
        }
        Ok(held
            .into_iter()
            .zip(fenced_off)
            .filter(|(message, fenced_off)| !fenced_off && self.taken.takes(message))
            .map(|(message, _)| message.clone())
            .collect())
    }
}

/// Adds `class` to `classes`, unless it is empty.
fn push_class(classes: &mut String, class: &str) {
    if !class.is_empty() {
        classes.push(' ');
        classes.push_str(class);
    }
}

/// The components whose messages a panel shows: the one at `target`, and with `deep` every one in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Scope {
    target: ComponentPath,
    deep: bool,
}

impl Scope {
    fn page() -> Self {
        Self {
            target: ComponentPath::root(),
            deep: true,
        }
    }

    fn holds(&self, path: &ComponentPath) -> bool {
        if self.deep {
            path.is_within(&self.target)
        } else {
            *path == self.target
        }
    }

    /// Whether it holds fewer components than `outer`, all among `outer`'s.
    fn is_inside(&self, outer: &Scope) -> bool {
        self != outer && outer.deep && outer.holds(&self.target)
    }
}

/// What a visible panel shows: the messages of its scope its filter takes, the first of them in its order when it has
/// a most.
pub(crate) struct Shown {
    scope: Scope,
    panel: FeedbackPanel,
}

impl Shown {
    fn holds(&self, message: &Message) -> bool {
        self.scope.holds(&message.path) && self.panel.taken.takes(message)
    }
}

/// Whether one of `panels` shows each of `messages`, the page's, when those `kept` for the next page are shown before
/// them.
pub(crate) fn shown_by(mut panels: Vec<Shown>, messages: &[&Message], kept: &[Message]) -> Vec<bool> {
    // A panel's fence leaves out what the panels inside it show, so those come first.
    panels.sort_by_key(|panel| std::cmp::Reverse((panel.scope.target.depth(), !panel.scope.deep)));
    let mut by_panel: Vec<(&Scope, Vec<bool>)> = Vec::with_capacity(panels.len());
    for Shown { scope, panel } in &panels {
        let held = messages.iter().enumerate().filter(|(index, message)| {
            scope.holds(&message.path)
                && panel.taken.takes(message)
                && !(panel.fenced
                    && by_panel
                        .iter()
                        .any(|(inner, shown)| shown[*index] && inner.is_inside(scope)))
        });
        let before = kept
            .iter()
            .filter(|message| matches!(panel.filter, Filter::All) && panel.taken.takes(message));
        let mut held: Vec<(Option<usize>, &Message)> = before
            .map(|message| (None, message))
            .chain(held.map(|(index, message)| (Some(index), *message)))
            .collect();
        panel.limit(&mut held, |(_, message)| message);
        let mut shown = vec![false; messages.len()];
        for index in held.into_iter().filter_map(|(index, _)| index) {
            shown[index] = true;
        }
        by_panel.push((scope, shown));
    }
    (0..messages.len())
        .map(|index| by_panel.iter().any(|(_, shown)| shown[index]))
        .collect()
}

/// `messages` without those one of `panels` shows, of the page's `feedback` when those `kept` for the next page are
/// shown before them.
pub(crate) fn no_panel_shows(
    panels: Vec<Shown>,
    mut messages: Vec<Message>,
    feedback: &Feedback,
    kept: &[Message],
) -> Vec<Message> {
    let of_page: Vec<&Message> = feedback.messages().iter().collect();
    // One that is not among the page's was not counted to any panel's most.
    messages.retain(|message| of_page.contains(&message) || !panels.iter().any(|panel| panel.holds(message)));
    let shown = shown_by(panels, &of_page, kept);
    messages.retain(|message| {
        !of_page
            .iter()
            .zip(&shown)
            .any(|(of_page, shown)| *shown && *of_page == message)
    });
    messages
}

/// The messages an event left, as a component that shows some of them sees them before its Ajax answer renders
/// (#1528): see [`EventContext::add_self_for_messages`](crate::EventContext::add_self_for_messages).
pub struct EventMessages<'a> {
    messages: &'a [Message],
    path: &'a ComponentPath,
    page: &'a dyn PagePanels,
}

/// Gives those of the messages an event left that a component shows.
pub(crate) type MessagesOf = Box<dyn Fn(&EventMessages<'_>) -> Result<Vec<Message>> + Send + Sync>;

impl<'a> EventMessages<'a> {
    /// The messages of the event, in order, the errors of the input a form refused too.
    pub fn messages(&self) -> &'a [Message] {
        self.messages
    }

    /// The path of the component that asked.
    pub fn path(&self) -> &'a ComponentPath {
        self.path
    }

    /// The path of the component that carries `handle`, nearest to the one that asked, as
    /// [`RenderContext::path_of`](crate::RenderContext::path_of) finds it while that one renders.
    pub fn path_of(&self, handle: &Handle) -> Result<ComponentPath> {
        handle.one(&self.page.carriers(*handle)?, self.path)
    }
}

/// Whether the component at `path` shows, as `of` tells, some message of `feedback` that no panel of `page` does, when
/// those `kept` for the next page are shown before them (#1528).
pub(crate) fn has_messages(
    page: &dyn PagePanels,
    path: &ComponentPath,
    of: &MessagesOf,
    feedback: &Feedback,
    kept: &[Message],
) -> Result<bool> {
    let messages = of(&EventMessages {
        messages: feedback.messages(),
        path,
        page,
    })?;
    Ok(!messages.is_empty() && !no_panel_shows(page.all()?, messages, feedback, kept).is_empty())
}

/// Finds the feedback panels a page shows, for a [fenced](FeedbackPanel::fenced) one (#949) and for what shows the
/// messages no panel does (#1211), and the components a [handle](crate::Handle) names while the page renders (#1376).
pub(crate) trait PagePanels: Sync {
    /// What the visible panels show whose scopes may hold one of `messages`.
    fn shown(&self, messages: &[&Message]) -> Result<Vec<Shown>>;

    /// What all the visible panels show, wherever they are.
    fn all(&self) -> Result<Vec<Shown>>;

    /// Where the form at `path` is (#1153); `None` when the page has no form there.
    fn form(&self, path: &ComponentPath) -> Option<FormPlace>;

    /// The paths of the components of the whole page that carry `handle`, also when an Ajax answer renders a part of
    /// it. The page is walked once for each handle.
    fn carriers(&self, handle: Handle) -> Result<Arc<[ComponentPath]>>;

    /// The paths of those of [`carriers`](Self::carriers) nearest to `sender`, looked for from there outwards (#1747).
    fn carriers_near(&self, handle: Handle, sender: &ComponentPath) -> Result<Arc<[ComponentPath]>>;

    /// As [`carriers`](Self::carriers), the components held back by a closed one too (#1714); walked at each call.
    fn closed_carriers(&self, handle: Handle) -> Result<Vec<ComponentPath>>;

    /// The id the element of the component at `path` has: the template's, or the component's markup id; `None` when the
    /// page has no component there.
    fn element_id(&self, path: &ComponentPath) -> Option<String>;
}

/// The id of the element of the component at `rest` from `component`, on the way to the one at `path`.
fn id_at<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    path: &ComponentPath,
    rest: &[&str],
    state: &S,
) -> Option<String> {
    let here = path.prefix(path.depth() - rest.len());
    let Some((id, rest)) = rest.split_first() else {
        return Some(id_of(markup, here));
    };
    let child = configure::asking(markup, here, || component.child(markup, state, id))?;
    id_at(child.component(), child.markup(), path, rest, state)
}

/// The form at `rest` from `component`, on the way to the one at `path`, inside the `<form>` of the id `outermost`.
fn form_at<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    path: &ComponentPath,
    rest: &[&str],
    state: &S,
    outermost: Option<String>,
    limits: FormLimits,
) -> Option<FormPlace> {
    let here = path.prefix(path.depth() - rest.len());
    let own = match component.form_part() {
        Some(FormPart::Form(form)) => Some(form.limits()),
        _ => None,
    };
    let is_form = own.is_some();
    let limits = own.unwrap_or_default().or_larger(limits);
    let Some((id, rest)) = rest.split_first() else {
        return is_form.then(|| FormPlace {
            inner: outermost.is_some(),
            limits,
            id: outermost.unwrap_or_else(|| id_of(markup, here)),
        });
    };
    let outermost = outermost.or_else(|| is_form.then(|| id_of(markup, here)));
    let child = configure::asking(markup, here, || component.child(markup, state, id))?;
    form_at(child.component(), child.markup(), path, rest, state, outermost, limits)
}

/// The id of the element of `markup`, that of the component at `path`.
fn id_of(markup: &Markup, path: &str) -> String {
    let own = markup.element().and_then(|element| element.attribute("id"));
    own.map_or_else(
        || [ComponentPath::MARKUP_ID_PREFIX, path].concat(),
        crate::component::unescape,
    )
}

/// The components that carry a handle nearest to the one that asked for it.
type NearestCarriers = HashMap<(Handle, ComponentPath), Arc<[ComponentPath]>>;

/// The feedback panels of the page at `root`, built with `state`.
pub(crate) struct Panels<'a, S> {
    root: &'a dyn Component<S>,
    state: &'a S,
    /// The language and the style of the page's templates (#245).
    look: (Language, Option<Style>),
    /// The components the Ajax answer renders; `None` when the whole page shows the messages.
    rendered: Option<Rendered<'a>>,
    /// The components that carry the handles asked for so far.
    carriers: Mutex<HashMap<Handle, Arc<[ComponentPath]>>>,
    /// Those nearest to a component that asked for them.
    nearest: Mutex<NearestCarriers>,
}

impl<'a, S: Sync> Panels<'a, S> {
    pub(crate) fn of_page(root: &'a dyn Component<S>, state: &'a S, look: (Language, Option<Style>)) -> Self {
        Self {
            root,
            state,
            look,
            rendered: None,
            carriers: Mutex::default(),
            nearest: Mutex::default(),
        }
    }

    /// Only those the Ajax answer renders, at or below `paths`.
    pub(crate) fn rendered(mut self, paths: &'a [ComponentPath]) -> Self {
        self.rendered = Some(Rendered(paths.iter().map(ComponentPath::as_str).collect()));
        self
    }

    /// Adds to `panels` those of the panels that are children of `component`, at `path`, then of the components on the
    /// way to the messages `about`: the scope of a panel that names no handle is its parent or below it, so no other one
    /// holds them. Those that name one are left to [`walk_all`](Self::walk_all).
    fn walk(
        &self,
        component: &dyn Component<S>,
        markup: &Markup,
        path: &ComponentPath,
        about: &[&ComponentPath],
        panels: &mut Vec<Shown>,
    ) -> Result<()> {
        let state = self.state;
        let (ids, groups) = by_child(about, path.depth());
        let children = configure::asking(markup, path.as_str(), || component.find_children(markup, state, &ids));
        let mut rows = false;
        for ((id, about), child) in ids.iter().zip(groups).zip(children) {
            let Some(child) = child else { continue };
            rows |= std::ptr::eq(markup, child.markup());
            let Ok(at) = path.child(id) else { continue };
            if configure::visible(child.component(), at.as_str(), state)
                && shown(component, path.as_str(), markup, child.markup(), state)
            {
                self.walk(child.component(), child.markup(), &at, &about, panels)?;
            }
        }
        // A repeater's children are its rows, which need not all be built.
        if rows {
            return Ok(());
        }
        let mut add = |id: &str, child: &Child<'_, S>| {
            if let Some(panel) = child.component().feedback_panel()
                && !panel.is_by_handle()
                && let Ok(at) = path.child(id)
                && configure::visible(child.component(), at.as_str(), state)
                && shown(component, path.as_str(), markup, child.markup(), state)
            {
                panels.extend(panel.shown_at(&at, self));
            }
        };
        configure::asking(markup, path.as_str(), || match &self.rendered {
            Some(rendered) if !rendered.holds(path) => {
                let ids = rendered.toward(path, true);
                for (id, child) in ids.iter().zip(component.find_children(markup, state, &ids)) {
                    if let Some(child) = child {
                        add(id, &child);
                    }
                }
                Ok(())
            }
            _ => component.for_each_child(markup, state, &mut |id, child| {
                add(id, &child);
                Ok(())
            }),
        })
    }

    /// Adds to `panels` every visible panel in `component`, at `path`, that `counts`; in an Ajax answer, only those it
    /// renders.
    fn walk_all(
        &self,
        component: &dyn Component<S>,
        markup: &Markup,
        path: &ComponentPath,
        counts: fn(&FeedbackPanel) -> bool,
        panels: &mut Vec<Shown>,
    ) -> Result<()> {
        let state = self.state;
        let mut visit = |id: &str, child: Child<'_, S>| {
            let Ok(at) = path.child(id) else { return Ok(()) };
            if !configure::visible(child.component(), at.as_str(), state)
                || !shown(component, path.as_str(), markup, child.markup(), state)
            {
                return Ok(());
            }
            match child.component().feedback_panel() {
                Some(panel) => {
                    if counts(panel) && self.renders(&at) {
                        panels.extend(panel.shown_at(&at, self));
                    }
                    Ok(())
                }
                None => self.walk_all(child.component(), child.markup(), &at, counts, panels),
            }
        };
        configure::asking(markup, path.as_str(), || match &self.rendered {
            Some(rendered) if !rendered.holds(path) => {
                let ids = rendered.toward(path, false);
                for (id, child) in ids.iter().zip(component.find_children(markup, state, &ids)) {
                    if let Some(child) = child {
                        visit(id, child)?;
                    }
                }
                Ok(())
            }
            _ => component.for_each_child(markup, state, &mut visit),
        })
    }

    /// Whether the component at `path` renders: in an Ajax answer, when it or one around it is updated.
    fn renders(&self, path: &ComponentPath) -> bool {
        self.rendered.as_ref().is_none_or(|rendered| rendered.holds(path))
    }
}

/// The ids of the children at `depth` the paths go through, with the paths through each, in the order they came.
fn by_child<'p>(about: &[&'p ComponentPath], depth: usize) -> (Vec<&'p str>, Vec<Vec<&'p ComponentPath>>) {
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut ids = Vec::new();
    let mut groups: Vec<Vec<&ComponentPath>> = Vec::new();
    for about in about {
        let Some(id) = about.segments().nth(depth) else {
            continue;
        };
        let place = *places.entry(id).or_insert_with(|| {
            ids.push(id);
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[place].push(*about);
    }
    (ids, groups)
}

/// The paths of the components an Ajax answer renders, sorted so that none is looked for over them all (#1113).
struct Rendered<'a>(BTreeSet<&'a str>);

impl<'a> Rendered<'a> {
    fn holds(&self, path: &ComponentPath) -> bool {
        (0..=path.depth()).any(|depth| self.0.contains(path.prefix(depth)))
    }

    /// The ids of the children of the component at `path` that are one of them, or with `own` false hold one, once.
    fn toward(&self, path: &ComponentPath, own: bool) -> Vec<&'a str> {
        let within = if path.is_root() {
            String::new()
        } else {
            format!("{path}{}", ComponentPath::SEPARATOR)
        };
        let mut seen = HashSet::new();
        self.0
            .range::<str, _>((Bound::Included(within.as_str()), Bound::Unbounded))
            .take_while(|at| at.starts_with(&within))
            .filter_map(|at| {
                let rest = &at[within.len()..];
                let (id, deeper) = rest
                    .split_once(ComponentPath::SEPARATOR)
                    .map_or((rest, false), |(id, _)| (id, true));
                (!id.is_empty() && !(own && deeper) && seen.insert(id)).then_some(id)
            })
            .collect()
    }
}

impl<S: Sync> PagePanels for Panels<'_, S> {
    fn shown(&self, messages: &[&Message]) -> Result<Vec<Shown>> {
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        let about: Vec<&ComponentPath> = messages.iter().map(|message| message.path()).collect();
        let mut panels = Vec::new();
        let root = ComponentPath::root();
        self.walk(self.root, Markup::empty(), &root, &about, &mut panels)?;
        self.walk_all(
            self.root,
            Markup::empty(),
            &root,
            FeedbackPanel::is_by_handle,
            &mut panels,
        )?;
        Ok(panels)
    }

    fn all(&self) -> Result<Vec<Shown>> {
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        let mut panels = Vec::new();
        self.walk_all(
            self.root,
            Markup::empty(),
            &ComponentPath::root(),
            |_| true,
            &mut panels,
        )?;
        Ok(panels)
    }

    fn form(&self, path: &ComponentPath) -> Option<FormPlace> {
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        let segments: Vec<&str> = path.segments().collect();
        form_at(
            self.root,
            Markup::empty(),
            path,
            &segments,
            self.state,
            None,
            FormLimits::default(),
        )
    }

    fn carriers(&self, handle: Handle) -> Result<Arc<[ComponentPath]>> {
        let known = || self.carriers.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known().get(&handle) {
            return Ok(found.clone());
        }
        // The walk runs the application's code, so the lock is not held meanwhile.
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        let found: Arc<[ComponentPath]> = crate::hooks::carriers_of(self.root, self.state, handle)?.into();
        known().insert(handle, found.clone());
        Ok(found)
    }

    fn carriers_near(&self, handle: Handle, sender: &ComponentPath) -> Result<Arc<[ComponentPath]>> {
        let known = || self.nearest.lock().unwrap_or_else(PoisonError::into_inner);
        let asked = (handle, sender.clone());
        if let Some(found) = known().get(&asked) {
            return Ok(found.clone());
        }
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        let found: Arc<[ComponentPath]> = crate::hooks::nearest_carriers(self.root, self.state, handle, sender)?.into();
        known().insert(asked, found.clone());
        Ok(found)
    }

    fn closed_carriers(&self, handle: Handle) -> Result<Vec<ComponentPath>> {
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        crate::hooks::closed_carriers_of(self.root, self.state, handle)
    }

    fn element_id(&self, path: &ComponentPath) -> Option<String> {
        let _chosen = crate::markup::choosing(&self.look.0, self.look.1.as_ref());
        let segments: Vec<&str> = path.segments().collect();
        id_at(self.root, Markup::empty(), path, &segments, self.state)
    }
}

impl<S> Component<S> for FeedbackPanel {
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
        let kept = match &self.filter {
            Filter::All | Filter::NextPage => cx.kept_messages(),
            Filter::Page | Filter::Of(_) | Filter::Within(_) => Vec::new(),
        };
        let (kept, not_taken): (Vec<_>, Vec<_>) = kept
            .into_iter()
            .partition(|(_, message)| message.as_ref().is_some_and(|message| self.taken.takes(message)));
        let mut shown: Vec<(Option<usize>, Message)> = kept
            .into_iter()
            .filter_map(|(place, message)| Some((Some(place), message?)))
            .chain(self.messages(cx, markup)?.into_iter().map(|message| (None, message)))
            .collect();
        self.limit(&mut shown, |(_, message)| message);
        // Those past the panel's most stay kept.
        let taken: Vec<usize> = not_taken
            .iter()
            .map(|(place, _)| *place)
            .chain(shown.iter().filter_map(|(place, _)| *place))
            .collect();
        cx.take_kept_messages(&taken);
        let shown: Vec<Message> = shown.into_iter().map(|(_, message)| message).collect();
        let list = element.is_some_and(|element| element.is("ul") || element.is("ol"));
        let mut texts = Vec::with_capacity(shown.len());
        for message in &shown {
            texts.push(cx.message_text(message)?);
        }
        if list && let Some(class) = self.list_class.as_deref().filter(|class| !class.is_empty()) {
            cx.append_attribute("class", class, " ");
        }
        cx.open_tag(markup);
        if !shown.is_empty() {
            if !list {
                let mut classes = "bails-feedback".to_owned();
                push_class(&mut classes, self.list_class.as_deref().unwrap_or_default());
                let out = cx.out();
                out.markup("<ul");
                out.attribute("class", &classes);
                out.markup(">");
            }
            for (index, (message, text)) in shown.iter().zip(&texts).enumerate() {
                let classes = self.classes_of(message.level);
                if let Some(Items(build)) = &self.items {
                    let item = build(&FeedbackItem { message, text, cx }, classes);
                    cx.render_child(&index.to_string(), &item, &ITEM, &())?;
                    continue;
                }
                let out = cx.out();
                out.markup("<li");
                out.attribute("class", &classes);
                out.markup(">");
                out.text(text);
                out.markup("</li>");
            }
            if !list {
                cx.out().markup("</ul>");
            }
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        Some(self)
    }

    /// A form's answer renders it again with the messages of its submit (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_message_for_the_next_page_reads_in_the_versions_before_and_after_texts() {
        let path = ComponentPath::parse("form").unwrap();
        let text = Text::new("thanks").with("name", "Ana");
        let message = Message::new(path.clone(), Level::Success, text.clone()).asked_by(&path, &TextScope::at(1));

        let kept = message.clone().worded("Thanks, Ana!".into()).for_next_page().unwrap();

        // What the versions before read.
        assert_eq!(
            (&kept["path"], &kept["level"], &kept["text"]),
            (&json!("form"), &json!("Success"), &json!("Thanks, Ana!"))
        );
        assert_eq!(Message::of_next_page(vec![kept]), [message]);

        // What they write, as a string is written still.
        let old = json!({"path": "form", "level": "Info", "text": "Saved."});
        let saved = Message::new(path, Level::Info, "Saved.");
        assert_eq!(saved.clone().for_next_page().unwrap(), old);
        assert_eq!(Message::of_next_page(vec![old]), [saved]);
    }
}
