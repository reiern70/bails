//! The writing aids of the rich text editor (#422): a proofreader of the application's, which the editor asks through
//! the server about the text's blocks and whose issues it underlines; the suggesters offering what to mention after a
//! character, such as `@` or `#`, or what completes the word before the cursor on Ctrl+Space; and the mentions the
//! server reads in a text.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use bails::{BoxFuture, Result};
use scraper::Selector;
use serde::Serialize;

use super::parse::parse;
use super::{MENTION_CLASS, mention_id, mention_name};

/// The most texts the editor asks a proofreader about in a request, by default.
pub const MOST_PROOFREAD_TEXTS: usize = 100;
/// The most characters of the texts of a request, in all, by default: the editor asks about 6000 at most, but for a block longer
/// alone.
pub const MOST_PROOFREAD_CHARACTERS: usize = 20_000;
/// The longest query of a suggester, in characters, as the editor asks.
pub const MOST_SUGGEST_QUERY: usize = 50;
/// The most items a suggester answers, those the editor shows.
pub const MOST_SUGGESTIONS: usize = 10;
/// The most replacements of an issue the editor is told.
const MOST_REPLACEMENTS: usize = 10;
/// The most characters of a message, of a replacement, of a rule, of a label or a detail the editor is told.
const LONGEST_SAID: usize = 500;

/// What an issue a [proofreader](RichTextProofreader) found is, which the editor underlines in a color of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RichTextIssueKind {
    /// A word spelled wrong.
    Spelling,
    /// A mistake of grammar.
    Grammar,
    /// One of style.
    Style,
}

/// What a [proofreader](RichTextProofreader) found in a text: where it is, what it is, what the proofreader says of it
/// and what may take its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextIssue {
    /// Where it is in the text, in bytes, as a `str` is sliced: an issue not on the text's characters is dropped.
    pub range: Range<usize>,
    /// What it is.
    pub kind: RichTextIssueKind,
    /// What is wrong, as the proofreader says it.
    pub message: Option<String>,
    /// What may take its place, the best first; an empty one offers to delete it.
    pub replacements: Vec<String>,
    /// The rule that found it: ignoring an issue ignores those of its rule and its text.
    pub rule: Option<String>,
}

impl RichTextIssue {
    /// An issue of `kind` over `range`, with nothing said and no replacement.
    pub fn new(range: Range<usize>, kind: RichTextIssueKind) -> Self {
        Self {
            range,
            kind,
            message: None,
            replacements: Vec::new(),
            rule: None,
        }
    }

    /// A word spelled wrong over `range`, with what may take its place.
    pub fn spelling<I: Into<String>>(range: Range<usize>, replacements: impl IntoIterator<Item = I>) -> Self {
        Self::new(range, RichTextIssueKind::Spelling).replacements(replacements)
    }

    /// The same, with what is wrong.
    #[must_use]
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// The same, with what may take its place.
    #[must_use]
    pub fn replacements<I: Into<String>>(mut self, replacements: impl IntoIterator<Item = I>) -> Self {
        self.replacements = replacements.into_iter().map(Into::into).collect();
        self
    }

    /// The same, with the rule that found it.
    #[must_use]
    pub fn rule(mut self, rule: impl Into<String>) -> Self {
        self.rule = Some(rule.into());
        self
    }

    /// The issue as the editor takes it, where it is in the UTF-16 code units of `text` as the browser counts them;
    /// none for an issue not on the characters of the text.
    pub(super) fn sent(&self, text: &str) -> Option<SentIssue> {
        let Range { start, end } = self.range;
        if start >= end || end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            return None;
        }
        let from = utf16_len(&text[..start]);
        Some(SentIssue {
            from,
            to: from + utf16_len(&text[start..end]),
            kind: self.kind,
            message: self.message.as_deref().map(said),
            replacements: self
                .replacements
                .iter()
                .take(MOST_REPLACEMENTS)
                .map(|replacement| said(replacement))
                .collect(),
            rule: self.rule.as_deref().map(said),
        })
    }
}

/// An issue as the editor takes it.
#[derive(Debug, Serialize)]
pub(super) struct SentIssue {
    from: usize,
    to: usize,
    kind: RichTextIssueKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    replacements: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rule: Option<String>,
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// A text the editor is told, as long as it may be.
fn said(text: &str) -> String {
    text.chars().take(LONGEST_SAID).collect()
}

/// Checks the spelling, the grammar and the style of the texts of a [rich text
/// editor](super::RichTextEditor::proofreader), which underlines what it finds and offers its replacements: a service,
/// such as LanguageTool, or a dictionary of the application's. The editor asks it through the server, so that the
/// address of a service and its keys stay there.
///
/// A function of the texts and their language is one:
///
/// ```
/// use antilia_widgets::rich_text::RichTextIssue;
///
/// let proofreader = |texts: &[String], _language: Option<&str>| {
///     texts
///         .iter()
///         .map(|text| {
///             text.match_indices("teh")
///                 .map(|(at, word)| RichTextIssue::spelling(at..at + word.len(), ["the"]))
///                 .collect()
///         })
///         .collect::<Vec<Vec<_>>>()
/// };
/// # let _: &dyn antilia_widgets::rich_text::RichTextProofreader = &proofreader;
/// ```
pub trait RichTextProofreader: Send + Sync + 'static {
    /// The issues of each text, in the order of the texts: the blocks of an editor that changed, a paragraph each for
    /// example, from the browser, the user's; their language a tag of BCP 47, or none for the proofreader to find.
    fn check<'a>(
        &'a self,
        texts: &'a [String],
        language: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Vec<Vec<RichTextIssue>>>>;
}

impl<F> RichTextProofreader for F
where
    F: Fn(&[String], Option<&str>) -> Vec<Vec<RichTextIssue>> + Send + Sync + 'static,
{
    fn check<'a>(
        &'a self,
        texts: &'a [String],
        language: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Vec<Vec<RichTextIssue>>>> {
        Box::pin(std::future::ready(Ok(self(texts, language))))
    }
}

/// What choosing an item of a [suggester](RichTextSuggester) inserts into the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RichTextSuggestionInsert {
    /// A mention, `<span class="antilia-mention" data-mention="people" data-id="ada">@Ada Lovelace</span>`, which
    /// keeps the item's id: in an editor of HTML with the feature
    /// [`Mention`](super::RichTextFeature::Mention); its text otherwise.
    Mention,
    /// The text of the item.
    Text,
}

/// An item a [suggester](RichTextSuggester) offers for what the user types: someone to mention, a word to complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextSuggestion {
    /// What a mention keeps, `data-id`: letters, digits and `_ . @ : + -`, as the cleaning of the HTML keeps them; an
    /// item of another id is left out.
    pub id: String,
    /// What the list shows, and a mention after the character of its suggester.
    pub label: String,
    /// More, shown after the label: an e-mail address, a description.
    pub detail: Option<String>,
    /// What a completion inserts; its label if none.
    pub text: Option<String>,
}

impl RichTextSuggestion {
    /// An item of an id and a label.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            text: None,
        }
    }

    /// The same, with more shown after its label.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The same, with what a completion inserts.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// The item as the editor takes it; none for one of an id the cleaning would not keep, or of no label.
    pub(super) fn sent(&self) -> Option<SentSuggestion> {
        (mention_id(&self.id) && !self.label.trim().is_empty()).then(|| SentSuggestion {
            id: self.id.clone(),
            label: said(&self.label),
            detail: self.detail.as_deref().map(said),
            text: self.text.as_deref().map(said),
        })
    }
}

/// An item as the editor takes it.
#[derive(Debug, Serialize)]
pub(super) struct SentSuggestion {
    id: String,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

/// What finds the items of a [suggester](RichTextSuggester) for a query: the user's, after its character or the word
/// before the cursor, at most [`MOST_SUGGEST_QUERY`] characters; at most `max` items, the best first.
///
/// A function of the query and the most items is one.
pub trait RichTextSuggestions: Send + Sync + 'static {
    /// The items for `query`, the best first.
    fn suggest<'a>(&'a self, query: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<RichTextSuggestion>>>;
}

impl<F> RichTextSuggestions for F
where
    F: Fn(&str, usize) -> Vec<RichTextSuggestion> + Send + Sync + 'static,
{
    fn suggest<'a>(&'a self, query: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<RichTextSuggestion>>> {
        Box::pin(std::future::ready(Ok(self(query, max))))
    }
}

/// Offers items for what the user types in a [rich text editor](super::RichTextEditor::suggester), from the server:
/// those to mention after a character, `@` or `#`, or the words completing the one before the cursor on Ctrl+Space.
///
/// ```
/// use antilia_widgets::rich_text::{RichTextSuggester, RichTextSuggestion};
///
/// let people = RichTextSuggester::mentions("people", '@', |query: &str, max: usize| {
///     ["Ada Lovelace", "Alan Turing"]
///         .into_iter()
///         .filter(|name| name.to_lowercase().starts_with(&query.to_lowercase()))
///         .take(max)
///         .map(|name| RichTextSuggestion::new(name.replace(' ', "."), name))
///         .collect()
/// });
/// let terms = RichTextSuggester::words("terms", ["Bails", "Tiptap"]);
/// # let _ = (people, terms);
/// ```
#[derive(Clone)]
pub struct RichTextSuggester {
    name: Cow<'static, str>,
    trigger: Option<char>,
    insert: RichTextSuggestionInsert,
    source: Arc<dyn RichTextSuggestions>,
}

impl RichTextSuggester {
    /// A suggester of mentions after `trigger` at the start of a word, named `name`, the kind its mentions keep,
    /// `data-mention`: letters, digits, `_` and `-`.
    ///
    /// # Panics
    ///
    /// For another name, or a trigger that is a letter, a digit or a blank.
    pub fn mentions(name: impl Into<Cow<'static, str>>, trigger: char, source: impl RichTextSuggestions) -> Self {
        assert!(
            !trigger.is_alphanumeric() && !trigger.is_whitespace() && !trigger.is_control(),
            "a suggester's trigger is no letter, digit or blank, not `{trigger}`"
        );
        Self::named(name, Some(trigger), RichTextSuggestionInsert::Mention, Arc::new(source))
    }

    /// A suggester completing the word before the cursor on Ctrl+Space, inserting the text of the item chosen.
    ///
    /// # Panics
    ///
    /// For a name of other than letters, digits, `_` and `-`.
    pub fn completions(name: impl Into<Cow<'static, str>>, source: impl RichTextSuggestions) -> Self {
        Self::named(name, None, RichTextSuggestionInsert::Text, Arc::new(source))
    }

    /// A suggester completing the word before the cursor from `words`, those starting with it whatever the case, in
    /// their order.
    ///
    /// # Panics
    ///
    /// For a name of other than letters, digits, `_` and `-`.
    pub fn words<W: Into<String>>(name: impl Into<Cow<'static, str>>, words: impl IntoIterator<Item = W>) -> Self {
        let words: Vec<String> = words.into_iter().map(Into::into).collect();
        Self::completions(name, move |query: &str, max: usize| {
            let start = query.to_lowercase();
            words
                .iter()
                .enumerate()
                .filter(|(_, word)| word.to_lowercase().starts_with(&start))
                .take(max)
                .map(|(index, word)| RichTextSuggestion::new(index.to_string(), word.clone()))
                .collect()
        })
    }

    fn named(
        name: impl Into<Cow<'static, str>>,
        trigger: Option<char>,
        insert: RichTextSuggestionInsert,
        source: Arc<dyn RichTextSuggestions>,
    ) -> Self {
        let name = name.into();
        assert!(
            mention_name(&name),
            "a suggester's name is of letters, digits, `_` and `-`, not `{name}`"
        );
        Self {
            name,
            trigger,
            insert,
            source,
        }
    }

    /// The same, inserting `insert` as an item is chosen.
    #[must_use]
    pub fn insert(mut self, insert: RichTextSuggestionInsert) -> Self {
        self.insert = insert;
        self
    }

    /// Its name, the kind of its mentions.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The character starting its queries; none for a completion on Ctrl+Space.
    pub fn trigger(&self) -> Option<char> {
        self.trigger
    }

    /// What choosing an item inserts.
    pub fn inserts(&self) -> RichTextSuggestionInsert {
        self.insert
    }

    /// The items for `query`, at most `max`.
    pub fn suggest<'a>(&'a self, query: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<RichTextSuggestion>>> {
        self.source.suggest(query, max)
    }
}

impl fmt::Debug for RichTextSuggester {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RichTextSuggester")
            .field("name", &self.name)
            .field("trigger", &self.trigger)
            .field("insert", &self.insert)
            .finish_non_exhaustive()
    }
}

/// A mention in a text as the editor writes it,
/// `<span class="antilia-mention" data-mention="people" data-id="ada">@Ada Lovelace</span>`: the name of its
/// suggester, the id of the item and its text. The text comes from the browser: a page acting on its mentions, telling
/// those mentioned for example, checks each id again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RichTextMention {
    /// The name of the suggester, `people`.
    pub kind: String,
    /// The id of the item mentioned.
    pub id: String,
    /// The text of the mention, `@Ada Lovelace`.
    pub label: String,
}

impl RichTextMention {
    /// The mentions of `html`, in their order: those of a text cleaned as the editor's, whose kind and id the cleaning
    /// keeps.
    pub fn of(html: &str) -> Vec<Self> {
        if !html.contains(MENTION_CLASS) {
            return Vec::new();
        }
        let fragment = parse(html).html;
        let Ok(spans) = Selector::parse("span[data-mention][data-id]") else {
            return Vec::new();
        };
        fragment
            .select(&spans)
            .filter(|span| span.value().classes().any(|class| class == MENTION_CLASS))
            .filter_map(|span| {
                let kind = span.value().attr("data-mention")?;
                let id = span.value().attr("data-id")?;
                (mention_name(kind) && mention_id(id)).then(|| Self {
                    kind: kind.to_owned(),
                    id: id.to_owned(),
                    label: span.text().collect(),
                })
            })
            .collect()
    }
}
