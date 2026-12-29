//! Texts and languages (#11): [Fluent](https://projectfluent.org) bundles, one per language, read at startup and
//! looked up by component path, as Wicket looks up its resources.
//!
//! The application's [`Texts`] are given to [`AppBuilder::texts`](crate::AppBuilder::texts). Each request is answered
//! in one [`Language`], and components and handlers ask for a text with
//! [`RenderContext::text`](crate::RenderContext::text) and [`EventContext::text`](crate::EventContext::text), with
//! [`Args`] when the text has placeables (`{ $count }`).
//!
//! # Bundles
//!
//! The texts are read at startup by a [`TextsBuilder`], from Fluent sources in memory or from a directory:
//!
//! ```text
//! texts/
//!   en.ftl            the application's texts in English
//!   es.ftl            and in Spanish
//!   en/address.ftl    the English texts of the template address.html
//!   es/address.ftl    and its Spanish ones
//! ```
//!
//! ```no_run
//! # fn main() -> bails::Result<()> {
//! let texts = bails::Texts::builder().dir("texts").default_language("en").build()?;
//! let app = bails::App::builder().texts(texts).build();
//! # Ok(())
//! # }
//! ```
//!
//! The texts can change while the application runs (#246, #255). [`App::reload_texts`](crate::App::reload_texts) reads
//! them again from their sources, and in [`Mode::Development`](crate::Mode::Development) a request does when a `.ftl`
//! file of their directories was added, removed or changed, as Wicket's resource poll reads a changed `.properties`
//! again, so a translator's change shows without a restart. Each request answers with the texts it started with, to its
//! end. The new texts are taken unless they cannot be read, or [`Texts::check`] finds a problem in them that the texts
//! before did not have, such as a key added in one language only; then the texts stay as they were, and in development
//! the problem is logged.
//!
//! An application whose administrator edits its texts lists them with [`Texts::entries`], keeps what they change, and
//! gives it back from a [`TextSource`], or an [`AsyncTextSource`] for a database, that
//! [overrides](TextSource::overrides) the texts it has (#1870). The handler that saved a change has them read again with
//! the [`SharedTexts`] of its request's extensions, whose error says why a change is not taken.
//!
//! A text is a Fluent message, `title = Orders`, or one of its attributes, `email.placeholder`. A template's texts can
//! refer to the application's messages and terms (`{ -brand }`). Placeables are not wrapped in Unicode isolation
//! marks, which would end up in the page's text; `<bdi>` isolates a right-to-left name in HTML.
//!
//! [`Texts::check`], called from a test, finds the keys one language has and another lacks, and the texts the
//! templates use that are missing.
//!
//! # In templates
//!
//! A template writes a text with `<bails:message key="…">`: the text `key` of the component whose markup holds it,
//! escaped. What the element holds only previews the template, and is left out. It goes in `<title>` and
//! `<textarea>` too:
//!
//! ```html
//! <title><bails:message key="title">Orders</bails:message></title>
//! <form bails:id="form"><bails:message key="intro"/> …</form>
//! ```
//!
//! `title`, at the root of the template, is a text of the component the template renders, the page or the panel;
//! `intro` is a text of `form`, so in the template's bundle `form-intro` comes before `intro`.
//!
//! # In code
//!
//! A text with arguments read from the state is a [`Text`], which a model gives a [`Label`](crate::Label) or an
//! attribute, formatted at each render in the page's language (#243):
//!
//! ```
//! # use bails::{Args, ComponentExt, Container, Label, Text};
//! # struct Book { entries: usize, owner: String }
//! let count = Label::text("count", |book: &Book| Args::new().with("count", book.entries));
//! let owner =
//!     Container::empty().set_attribute("title", |book: &Book| Text::new("owner").with("name", book.owner.as_str()));
//! ```
//!
//! A component of the application's own asks for a text with
//! [`RenderContext::text_with`](crate::RenderContext::text_with), and a handler with
//! [`EventContext::text_with`](crate::EventContext::text_with), in the request's language: what a handler keeps in the
//! state so stays in that language, where a `Text` it keeps takes the language of each render.
//!
//! What somebody else reads, as an email a handler or a task sends, takes its reader's language: [`Texts::text_in`]
//! (#1868).
//!
//! An attribute whose value is a text is written `bails:message-` and its name, one each (#242):
//!
//! ```html
//! <img src="logo.png" bails:message-alt="logo">
//! <form bails:id="form"><input type="search" bails:id="query" bails:message-placeholder="hint"
//!     bails:message-title="hint.title"> <button type="button" bails:message-title="help">?</button></form>
//! ```
//!
//! On a plain element, or one with `bails:enclosure`, the text is one of the component whose markup holds it, as a
//! `<bails:message>`'s: `logo` is the template's component's, `help` is `form`'s. On a component's element it is that
//! component's: `hint` is a text of `form:query`, so `form-query-hint` comes before `hint`. It is escaped, written
//! after the element's other attributes, in the page's language, and again by each Ajax update of its component in the
//! request's. The code that writes the same attribute, as
//! [`set_attribute`](crate::RenderContext::set_attribute), wins, as it wins over a value the template wrote.
//!
//! Only the attributes a person reads or hears take a text: `title`, `alt`, `placeholder`, `label`, `abbr`, the
//! `aria-` labels and descriptions, and `value` on an `<input>` of type `submit`, `button` or `reset`, its caption.
//! The `#[template]` macro refuses any other, since a text is never code nor a URL, and the list grows one name at a
//! time, each argued in its issue. It refuses too a key that is not one, and an attribute the element also writes as
//! it is.
//!
//! # Where a text is looked up
//!
//! Besides the application's own bundle, each template can have a bundle of its own, named after its file:
//! `address.html` has the texts of `address`. A panel so brings its own texts, and the page, whose root is a template
//! too, can override them. A text asked for by the component at a path is looked up in the bundles of the templates
//! it sits in, from the page's down to its innermost panel, then in the application's bundle. In each template's
//! bundle, the key is tried first after the component's path from that template's component, its segments joined by
//! `-`, then alone: `form-name-required`, then `required`, for `required` at `form:name`.
//!
//! So a plain key of the page, or of its layout, hides the same key of every panel in it: `title` of `layout.ftl` goes
//! before `title` of `polls.ftl`. In [`Mode::Development`](crate::Mode::Development) that is logged, once, with both
//! templates (#1869). A panel for any page has keys that no page uses for its own, `polls-title`; and a page that words
//! a panel's text on purpose names it after the panel's path, which is not logged.
//!
//! A template that extends a layout (#36) has the texts of its layouts too, after its own, as a Wicket page has those
//! of the pages it extends: `home.html`, which extends `layout.html`, looks a text up in `home`, then in `layout`, for
//! the markup of either file. So a layout can write `<title><bails:message key="title"/></title>` and leave the
//! title to each page's bundle, or give a default in its own.
//!
//! The items of a repeater, such as a [`ListView`](crate::ListView)'s rows, render into their repeater's own markup;
//! their segments, the items' keys, are left out of the path, so `rows-name-label` is the text of every row.
//!
//! The first language with the text wins: the request's, then the application's default one.
//!
//! # The language of a request
//!
//! The request's `Accept-Language` chooses among the application's languages ([`Texts::negotiate`]): `es-PA` takes
//! `es` when there is no `es-PA`, and without a match the request gets the default language. The language a user
//! chose, kept in the session with [`EventContext::set_language`](crate::EventContext::set_language) (#28), comes
//! first; and before it, in an application that keeps the choice in a cookie as well
//! ([`AppBuilder::language_cookie`](crate::AppBuilder::language_cookie), #224), across sessions and hosts, the
//! cookie's, when it names one of the application's languages exactly.
//!
//! # Numbers, amounts and dates
//!
//! A text writes a number or a date in the request's *locale*, its language with the region the user chose or the
//! browser asks for, `es-PA` for `es` (#244): `{ NUMBER($count) }`, `{ NUMBER($price, style: "currency", currency:
//! "USD") }`, `{ DATETIME($day, dateStyle: "long") }`. A decimal and a date given as arguments are written in the
//! locale with no function; an integer or a float is written as it was, unless `NUMBER` writes it, so that a year is
//! never `2,026`. The functions' options are checked when the texts are read. The module [`format`](crate::format)
//! tells them all.
//!
//! # The page's `<html lang>`
//!
//! A page speaks its request's language, so its template cannot say which in `<html lang>`. In an application with
//! texts, Bails writes it (#252): a page whose `<html>` has no `lang` gets the request's language, one of the
//! application's, and `dir="rtl"` too for a language written right to left ([`Language::is_right_to_left`]), unless
//! the tag has a `dir`. A template that writes its own `lang`, as a page that speaks one language only, keeps it; an
//! application without texts gets none. When a handler changes the language, the page renders anew, by Ajax too, so its
//! `lang` follows.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use fluent_syntax::ast;
use serde::{Deserialize, Serialize};
use unic_langid::{CharacterDirection, LanguageIdentifier};

use crate::format::fluent::{FluentDecimal, FluentMoment};
use crate::format::{DateOptions, Day, Moment};
use crate::markup::{Element, HeadPart, Message, MessagePart, Node};
use crate::reread::{Refused, Stamp, confined, stamp};
use crate::{ComponentPath, Error, ErrorKind, Markup, Result};

mod entries;
pub(crate) mod labels;
mod reload;
mod sources;

pub use entries::TextEntry;
pub(crate) use reload::Shelf;
pub use sources::{AsyncTextSource, SharedTexts, SourceText, TextSource};

/// The application's texts, in every language it speaks: Fluent bundles read by a [`TextsBuilder`], at startup, and
/// again when the application reads them again ([`App::reload_texts`](crate::App::reload_texts)).
///
/// The default has no texts at all, so every text is missing.
#[derive(Default)]
pub struct Texts {
    /// The bundles of each language, the default language's first.
    languages: Vec<Bundles>,
    /// What the texts were read from, to read them again (#255); none for the default.
    recipe: Option<Arc<Recipe>>,
    /// What its asynchronous sources gave (#1870); none for the default.
    loaded: Option<Loaded>,
    /// The files read from the recipe's directories, each with its time and size as they were just before it was read.
    files: Files,
    /// The missing texts shown by their keys and logged (#1146), each with its language.
    shown_missing: Mutex<BTreeSet<(String, String)>>,
    /// Whether a template's text that another template's hides is logged (#1869), as in development.
    warns_hidden: bool,
    /// Those logged, each by its template and key, and by the template that hides it.
    hidden: Mutex<BTreeSet<(String, String)>>,
}

/// The arguments every message of a validation has (#9), which a language may leave out.
const ALWAYS_GIVEN: [&str; 2] = ["label", "input"];

/// How many missing texts are logged, so that keys made at run time fill neither the log nor the memory.
const MISSING_LOGGED: usize = 1000;

/// Files, each with its time and size, `None` when it could not be looked at.
pub(crate) type Files = BTreeMap<PathBuf, Option<Stamp>>;

/// The bundles of one language.
struct Bundles {
    language: Language,
    application: Bundle,
    /// The templates' bundles, by the templates' names.
    templates: HashMap<String, Bundle>,
}

/// A Fluent bundle, and the keys of its own sources.
struct Bundle {
    fluent: FluentBundle<Arc<FluentResource>>,
    /// The keys of the bundle's own sources: each message with a value, `title`, and each attribute,
    /// `email.placeholder`. A template's bundle holds the application's messages too, under its own, so its texts can
    /// refer to them; only its own keys are its texts.
    keys: BTreeSet<String>,
}

static NONE: Texts = Texts {
    languages: Vec::new(),
    recipe: None,
    loaded: None,
    files: BTreeMap::new(),
    shown_missing: Mutex::new(BTreeSet::new()),
    warns_hidden: false,
    hidden: Mutex::new(BTreeSet::new()),
};

impl Texts {
    /// Starts reading texts.
    pub fn builder() -> TextsBuilder {
        TextsBuilder::default()
    }

    /// No texts: what contexts look texts up in until they are given the application's.
    pub(crate) fn none() -> &'static Texts {
        &NONE
    }

    /// The languages the application speaks, the default one first.
    pub fn languages(&self) -> impl Iterator<Item = &Language> {
        self.languages.iter().map(|bundles| &bundles.language)
    }

    /// The default language: the one a request gets when it asks for none of the application's; `None` without
    /// texts.
    pub fn default_language(&self) -> Option<&Language> {
        self.languages().next()
    }

    /// The language to answer a request in, given its `Accept-Language` header, such as `es-PA,es;q=0.9,en;q=0.5`:
    /// the first of the ranges it accepts, by their weights, that one of the application's languages matches, `es`
    /// for `es-PA` too; else the default language. [`Language::default`] without texts.
    pub fn negotiate(&self, accept_language: &str) -> Language {
        let requested = accepted(accept_language);
        let available: Vec<&LanguageIdentifier> = self.languages.iter().map(|bundles| &bundles.language.0).collect();
        negotiate_languages(&requested, &available, available.first(), NegotiationStrategy::Lookup)
            .first()
            .map(|found| Language((**found).clone()))
            .unwrap_or_default()
    }

    /// The language to answer a request in: `chosen`, the one the user chose, kept in the session (#28), when one of
    /// the application's languages matches it, `es` for `es-PA` too; else the one `accept_language` asks for, as
    /// [`negotiate`](Self::negotiate) finds it.
    pub(crate) fn choose(&self, chosen: Option<&Language>, accept_language: &str) -> Language {
        chosen
            .and_then(|chosen| self.speaks(chosen))
            .unwrap_or_else(|| self.negotiate(accept_language))
    }

    /// The language and locale a component finds its texts in: its own (#247), the application's language that
    /// matches it, else the request's `language` and `locale`.
    pub(crate) fn of_component<'a>(
        &self,
        own: Option<&'a ComponentLanguage>,
        language: &'a Language,
        locale: &'a Language,
    ) -> (std::borrow::Cow<'a, Language>, &'a Language) {
        match own {
            Some(ComponentLanguage(own)) => (
                self.speaks(own)
                    .map_or(std::borrow::Cow::Borrowed(own), std::borrow::Cow::Owned),
                own,
            ),
            None => (std::borrow::Cow::Borrowed(language), locale),
        }
    }

    /// The application's language that `language` matches, `es` for `es-PA` too; `None` when it speaks none such.
    pub fn speaks(&self, language: &Language) -> Option<Language> {
        let available: Vec<&LanguageIdentifier> = self.languages.iter().map(|bundles| &bundles.language.0).collect();
        negotiate_languages(&[&language.0], &available, None, NegotiationStrategy::Lookup)
            .first()
            .map(|found| Language((**found).clone()))
    }

    /// The application's text `key` in `language`, with `args`, and [`Args::new`] for none (#1868): for what its reader
    /// asked for in no request, or in somebody else's, as an email, or the row of a report a task writes.
    ///
    /// ```
    /// use bails::{Args, Language, Texts};
    ///
    /// let texts = Texts::builder()
    ///     .add("en", "mail-subject = Your order { $number }")
    ///     .add("es", "mail-subject = Su pedido { $number }")
    ///     .default_language("en")
    ///     .build()
    ///     .unwrap();
    /// let reader = Language::parse("es-PA").unwrap();
    /// let subject = texts.text_in(&reader, "mail-subject", &Args::new().with("number", "A-7"));
    /// assert_eq!(subject.unwrap(), "Su pedido A-7");
    /// ```
    ///
    /// The language is the application's that matches `language`, `es` for `es-PA`, whose numbers and dates are
    /// written as `es-PA` writes them; else the default one. A text missing in it comes from the default language too.
    /// The texts of the templates are not looked up. [`App::texts`](crate::App::texts) gives a task the texts, and
    /// [`EventContext::texts`](crate::EventContext::texts) a handler.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when there is no such text, unless the texts
    /// [show the keys](TextsBuilder::show_missing_keys) of those, or it cannot be formatted with `args`.
    pub fn text_in(&self, language: &Language, key: &str, args: &Args) -> Result<String> {
        let default = self.default_language().unwrap_or(language);
        let (spoken, locale) = match self.speaks(language) {
            Some(spoken) => (spoken, language),
            None => (default.clone(), default),
        };
        let (scope, root) = (Scope::default(), ComponentPath::root());
        self.find(&spoken, locale, &scope, &root, key, Some(args))
    }

    /// Checks that every language has the same keys, in the application's bundle and in each template's, and that
    /// every language has each text a template uses with `<bails:message>` or a `bails:message-…` attribute (#242), or
    /// a choice declared with [`choice_texts!`](crate::choice_texts) shows (#264) or the code names with
    /// [`text_key!`](crate::text_key) (#1708): an error that names the keys each
    /// language lacks, and in which bundle, and the texts missing where they are used. Meant for a test of the
    /// application:
    ///
    /// ```no_run
    /// #[test]
    /// fn every_language_has_the_same_texts() {
    ///     let texts = bails::Texts::builder().dir("texts").default_language("en").build().unwrap();
    ///     texts.check().unwrap();
    /// }
    /// ```
    ///
    /// The templates checked are those of the program the check runs in, such as the test's. A template's text must
    /// be found without the page it sits in: in the template's own bundle, after the path from the template's root
    /// or alone, then in the bundles of the layouts it extends (#36), or in the application's bundle. The texts of
    /// its `<bails:head>`s are the template's component's.
    ///
    /// Each text takes the same arguments in every language (#1871): `{ $owner }` in one alone is an error, as is an
    /// argument of a text a template uses, which gives none. Only `label` and `input`, which every message of a
    /// validation is given, may be in some languages alone. Another language that has no use for one names it
    /// in a selector whose only variant is the default one.
    pub fn check(&self) -> Result<()> {
        self.problems().into_result("")
    }

    /// What [`check`](Self::check) finds.
    pub(crate) fn problems(&self) -> Problems {
        let mut names: BTreeSet<Option<&str>> = BTreeSet::from([None]);
        for bundles in &self.languages {
            names.extend(bundles.templates.keys().map(|name| Some(name.as_str())));
        }
        let no_keys = BTreeSet::new();
        let mut different = Vec::new();
        let mut uneven = Vec::new();
        for name in names {
            let all: BTreeSet<&String> = self
                .languages
                .iter()
                .flat_map(|bundles| bundles.keys(name, &no_keys))
                .collect();
            uneven.extend(all.iter().filter_map(|key| self.uneven(name, key)));
            for bundles in &self.languages {
                let own = bundles.keys(name, &no_keys);
                let missing: Vec<String> = all
                    .iter()
                    .filter(|key| !own.contains(key.as_str()))
                    .map(|key| format!("`{key}`"))
                    .collect();
                if !missing.is_empty() {
                    different.push(format!(
                        "{} lacks, of {}: {}",
                        bundles.language,
                        texts_of(name),
                        missing.join(", ")
                    ));
                }
            }
        }
        let (missing, misplaced, unfilled) = self.missing(
            inventory::iter::<private::TemplateTexts>
                .into_iter()
                .map(|texts| texts.0),
        );
        Problems {
            different,
            missing,
            misplaced,
            uneven,
            unfilled,
            choices: self.missing_choices(inventory::iter::<private::ChoiceTexts>.into_iter()),
            code: self.missing_code(inventory::iter::<private::CodeText>.into_iter()),
        }
    }

    /// What is wrong with the text `key` of the template `name`, or of the application, when it takes an argument in one
    /// language that it does not take in another (#1871): the code gives the same ones in every language, so the one
    /// more is most often a misspelled one, whose text fails to render.
    fn uneven(&self, name: Option<&str>, key: &str) -> Option<String> {
        let taken: Vec<(&Language, BTreeSet<&str>)> = self
            .languages
            .iter()
            .filter_map(|bundles| {
                let bundle = bundles.bundle(name).filter(|bundle| bundle.keys.contains(key))?;
                Some((&bundles.language, bundle.args(key)))
            })
            .collect();
        let all: BTreeSet<&str> = taken
            .iter()
            .flat_map(|(_, args)| args)
            .copied()
            .filter(|arg| !ALWAYS_GIVEN.contains(arg))
            .collect();
        let uneven: Vec<String> = all
            .into_iter()
            .filter_map(|arg| {
                let (with, without): (Vec<_>, Vec<_>) = taken.iter().partition(|(_, args)| args.contains(arg));
                let named = |languages: Vec<&(&Language, _)>| {
                    let names: Vec<String> = languages.iter().map(|(language, _)| language.to_string()).collect();
                    names.join(", ")
                };
                (!without.is_empty()).then(|| format!("`{arg}` in {} and not in {}", named(with), named(without)))
            })
            .collect();
        (!uneven.is_empty()).then(|| format!("`{key}`, of {}, takes {}", texts_of(name), uneven.join(", ")))
    }

    /// The languages in which the text of `message`, the first of `candidates` found, takes arguments, which a template
    /// does not give (#1871): one line each.
    fn unfilled(&self, message: &Message, candidates: &[(Option<&str>, String)]) -> Vec<String> {
        let mut lines = Vec::new();
        for bundles in &self.languages {
            let args = candidates.iter().find_map(|(template, key)| {
                let bundle = bundles.bundle(*template)?;
                bundle.keys.contains(key).then(|| bundle.args(key))
            });
            let args: Vec<String> = args.iter().flatten().map(|arg| format!("`{arg}`")).collect();
            if !args.is_empty() {
                lines.push(format!(
                    "{}: the text `{}` in {} takes {}",
                    message.location(),
                    message.key(),
                    bundles.language,
                    args.join(", ")
                ));
            }
        }
        lines
    }

    /// The texts `templates` use that some language lacks, those that do not place the children of their messages
    /// (#263), and those that take arguments a template does not give, one line each, by template and in the order of
    /// each template.
    fn missing(&self, templates: impl Iterator<Item = &'static Markup>) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut templates: Vec<&'static Markup> = templates.collect();
        templates.sort_by_key(|markup| markup.location());
        let mut found = Vec::new();
        let mut misplaced = Vec::new();
        let mut unfilled = Vec::new();
        for markup in templates {
            let bundles = bundles_of(markup);
            let mut uses = Vec::new();
            head_messages(markup, &mut uses);
            messages(markup, &mut Vec::new(), &mut uses);
            for (prefix, message) in uses {
                let key = message.key();
                let mut candidates = Vec::new();
                for &name in &bundles {
                    if !prefix.is_empty() {
                        candidates.push((Some(name), format!("{prefix}-{key}")));
                    }
                    candidates.push((Some(name), key.to_owned()));
                }
                candidates.push((None, key.to_owned()));
                let (lines, wrong) = if message.parts().is_empty() {
                    (self.unfilled(message, &candidates), &mut unfilled)
                } else {
                    (self.misplaced(message, &candidates), &mut misplaced)
                };
                for line in lines {
                    if !wrong.contains(&line) {
                        wrong.push(line);
                    }
                }
                let no_keys = BTreeSet::new();
                let lacking: Vec<String> = self
                    .languages
                    .iter()
                    .filter(|bundles| {
                        !candidates
                            .iter()
                            .any(|(template, key)| bundles.keys(*template, &no_keys).contains(key))
                    })
                    .map(|bundles| bundles.language.to_string())
                    .collect();
                if lacking.is_empty() && !self.languages.is_empty() {
                    continue;
                }
                let what = if self.languages.is_empty() {
                    "and there are no texts".to_owned()
                } else {
                    format!("missing in {}", lacking.join(", "))
                };
                let tried: Vec<String> = candidates
                    .iter()
                    .map(|(template, key)| match template {
                        Some(name) => format!("`{key}` in `{name}`"),
                        None => format!("`{key}` in the application's texts"),
                    })
                    .collect();
                let line = format!(
                    "{} uses the text `{key}`, {what}; looked for {}",
                    message.location(),
                    tried.join(", ")
                );
                if !found.contains(&line) {
                    found.push(line);
                }
            }
        }
        (found, misplaced, unfilled)
    }

    /// The texts of `declared` choices (#264) that some language has neither in the application's bundle nor, under the
    /// same key, in a template's, one line each, by where they are declared: where they render is not known.
    fn missing_choices(&self, declared: impl Iterator<Item = &'static private::ChoiceTexts>) -> Vec<String> {
        let mut declared: Vec<_> = declared.collect();
        declared.sort_by_key(|texts| texts.location);
        let mut found = Vec::new();
        for texts in declared {
            for key in texts.choices.keys() {
                let key = texts.choices.text_key(key);
                found.extend(self.missing_key(&key, texts.location, |own| own == key));
            }
        }
        found
    }

    /// The texts of `named`, those of [`text_key!`](crate::text_key) (#1708), that some language has in no bundle,
    /// neither under the key nor under it after a component's path, one line each, by where they are named.
    fn missing_code(&self, named: impl Iterator<Item = &'static private::CodeText>) -> Vec<String> {
        let mut named: Vec<_> = named.collect();
        named.sort_by_key(|text| (text.location, text.key));
        named
            .into_iter()
            .filter_map(|text| {
                self.missing_key(text.key, text.location, |own| {
                    own.strip_suffix(text.key)
                        .is_some_and(|path| path.is_empty() || path.ends_with('-'))
                })
            })
            .collect()
    }

    /// The line that says that the text `key`, used at `location`, is missing: when some language has no key that `is`
    /// it in any bundle.
    fn missing_key(&self, key: &str, location: &str, is: impl Fn(&str) -> bool) -> Option<String> {
        let lacking: Vec<String> = self
            .languages
            .iter()
            .filter(|bundles| {
                !std::iter::once(&bundles.application)
                    .chain(bundles.templates.values())
                    .any(|bundle| bundle.keys.iter().any(|own| is(own)))
            })
            .map(|bundles| bundles.language.to_string())
            .collect();
        let what = if self.languages.is_empty() {
            "and there are no texts".to_owned()
        } else if lacking.is_empty() {
            return None;
        } else {
            format!("missing in {}", lacking.join(", "))
        };
        Some(format!("{location} uses the text `{key}`, {what}"))
    }

    /// What is wrong, in each language, with how the text of `message`, the first of `candidates` found, places the
    /// message's children (#263): one line each.
    fn misplaced(&self, message: &Message, candidates: &[(Option<&str>, String)]) -> Vec<String> {
        let args = part_args(message.parts());
        let mut lines = Vec::new();
        for bundles in &self.languages {
            let text = candidates.iter().find_map(|(template, key)| {
                let bundle = bundles.bundle(*template)?;
                bundle.format(key, Some(&args), &bundles.language).transpose()
            });
            let problem = match text {
                None => continue,
                Some(Err(error)) => error.message().to_owned(),
                Some(Ok(text)) => match place(&text, message.parts()) {
                    Ok(_) => continue,
                    Err(problem) => problem,
                },
            };
            lines.push(format!(
                "{}: the text `{}` in {}: {problem}",
                message.location(),
                message.key(),
                bundles.language
            ));
        }
        lines
    }

    /// The text `key` for the component at `path`, in `language`, with `args`, its numbers and dates written in
    /// `locale` (#244); `scope` holds the templates the component sits in. An error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when it cannot be formatted with `args`, or when there is no such text,
    /// unless the texts [show the keys](TextsBuilder::show_missing_keys) of those.
    pub(crate) fn find(
        &self,
        language: &Language,
        locale: &Language,
        scope: &Scope,
        path: &ComponentPath,
        key: &str,
        args: Option<&Args>,
    ) -> Result<String> {
        if let Some(text) = self.try_find(language, locale, scope, path, key, args)? {
            return Ok(text);
        }
        let candidates = scope.candidates(path, key);
        let tried: Vec<String> = candidates
            .iter()
            .map(|(template, key)| match template {
                Some(name) => format!("`{key}` in `{name}`"),
                None => format!("`{key}` in the application's texts"),
            })
            .collect();
        let languages = match self.default_language() {
            Some(default) if default != language => format!("{language} or {default}"),
            _ => language.to_string(),
        };
        let problem = format!(
            "no text `{key}` for the component at `{path}` in {languages}; looked for {}",
            tried.join(", ")
        );
        if self.recipe.as_ref().is_some_and(|recipe| recipe.show_missing) {
            if self.is_first_miss(language, key) {
                tracing::warn!("{problem}; its key is shown in its place");
            }
            return Ok(key.to_owned());
        }
        Err(Error::new(ErrorKind::Internal, problem))
    }

    /// Whether the text `key` is missing in `language` for the first time (#1146), of those that are logged.
    fn is_first_miss(&self, language: &Language, key: &str) -> bool {
        let mut shown = self.shown_missing.lock().unwrap_or_else(PoisonError::into_inner);
        shown.len() < MISSING_LOGGED && shown.insert((language.to_string(), key.to_owned()))
    }

    /// The text `key` for the component at `path`, as [`find`](Self::find) looks it up; `None` when there is no such
    /// text, and an error of kind [`Internal`](crate::ErrorKind::Internal) when `key` is not a key or the text cannot
    /// be formatted with `args`. The forms (#9) fall back to their default messages with it.
    pub(crate) fn try_find(
        &self,
        language: &Language,
        locale: &Language,
        scope: &Scope,
        path: &ComponentPath,
        key: &str,
        args: Option<&Args>,
    ) -> Result<Option<String>> {
        if !is_key(key) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("`{key}` is not the key of a text: a Fluent identifier, with an attribute after a `.`"),
            ));
        }
        let asked = key;
        let candidates = scope.candidates(path, key);
        let requested = self.languages.iter().position(|bundles| bundles.language == *language);
        let order = requested.into_iter().chain((requested != Some(0)).then_some(0));
        for bundles in order.filter_map(|index| self.languages.get(index)) {
            for (template, key) in &candidates {
                let Some(bundle) = bundles.bundle(*template).filter(|bundle| bundle.keys.contains(key)) else {
                    continue;
                };
                let filled = match args.filter(|args| args.has_texts()) {
                    Some(args) => Some(self.fill(language, locale, scope, path, key, args)?),
                    None => None,
                };
                if let Some(text) = bundle.format(key, filled.as_ref().or(args), locale)? {
                    if self.warns_hidden {
                        self.warn_hidden(bundles, scope, &candidates, (*template, key.as_str()), asked);
                    }
                    return Ok(Some(text));
                }
            }
        }
        Ok(None)
    }

    /// The same texts, which log each text of a template that the plain key of another template around it hides
    /// (#1869), when `warns`: what an application in development does.
    pub(crate) fn warning_of_hidden(mut self, warns: bool) -> Self {
        self.warns_hidden = warns;
        self
    }

    /// Logs, once, that the text `asked`, found in `bundles` as the `found` of `candidates`, is not the one of a
    /// template further in, a panel's, since a template around it, the page's or its layout's, has the same key with no
    /// path before it (#1869). Under the path to the component, as `polls-title`, the outer template words the text on
    /// purpose, and nothing is logged.
    fn warn_hidden(
        &self,
        bundles: &Bundles,
        scope: &Scope,
        candidates: &[(Option<&str>, String)],
        found: (Option<&str>, &str),
        asked: &str,
    ) {
        let (Some(outer), true) = (found.0, found.1 == asked) else {
            return;
        };
        let Some(depth) = scope.depth(outer) else {
            return;
        };
        let hidden = candidates.iter().find_map(|(template, key)| {
            let inner = (*template).filter(|inner| *inner != outer)?;
            let further_in = scope.depth(inner).is_some_and(|at| at > depth);
            let has = || {
                bundles
                    .templates
                    .get(inner)
                    .is_some_and(|bundle| bundle.keys.contains(key))
            };
            (further_in && has()).then_some((inner, key))
        });
        let Some((inner, key)) = hidden else {
            return;
        };
        let mut logged = self.hidden.lock().unwrap_or_else(PoisonError::into_inner);
        if logged.len() >= MISSING_LOGGED || !logged.insert((format!("{inner} {key}"), outer.to_owned())) {
            return;
        }
        drop(logged);
        let own_key = candidates
            .iter()
            .find(|(template, key)| *template == Some(outer) && key != asked)
            .map_or(asked, |(_, key)| key.as_str());
        tracing::warn!(
            "the text `{key}` of `{inner}` is not shown: `{outer}`, around it, has a text `{asked}` too, which goes \
             first; give one of the two another key or, to word it in `{outer}` on purpose, name it `{own_key}` there"
        );
    }

    /// `args`, those of the text `outer`, each [`Text`] among them looked up and formatted as `outer` is (#364).
    fn fill(
        &self,
        language: &Language,
        locale: &Language,
        scope: &Scope,
        path: &ComponentPath,
        outer: &str,
        args: &Args,
    ) -> Result<Args> {
        let _level = Nesting::enter().ok_or_else(|| Error::new(ErrorKind::Internal, TOO_DEEP))?;
        let mut filled = args.clone();
        for (name, Arg(value)) in &mut filled.args {
            if let ArgValue::Nested(text) = value {
                let found = self
                    .find(language, locale, scope, path, &text.key, Some(&text.args))
                    .map_err(|error| {
                        Error::new(
                            ErrorKind::Internal,
                            format!(
                                "the argument `{name}` of the text `{outer}` is the text `{}`: {}",
                                text.key,
                                error.message()
                            ),
                        )
                    })?;
                *value = ArgValue::Text(found);
            }
        }
        Ok(filled)
    }
}

impl fmt::Debug for Texts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let languages: Vec<String> = self
            .languages
            .iter()
            .map(|bundles| {
                let mut templates: Vec<&str> = bundles.templates.keys().map(String::as_str).collect();
                templates.sort_unstable();
                format!("{} {templates:?}", bundles.language)
            })
            .collect();
        f.debug_struct("Texts").field("languages", &languages).finish()
    }
}

/// The problems [`Texts::check`] finds: the keys some languages lack, and the texts the templates use that are missing,
/// one line each.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Problems {
    different: Vec<String>,
    missing: Vec<String>,
    /// The texts that do not place the children of their messages (#263).
    misplaced: Vec<String>,
    /// The texts that take an argument in one language and not in another (#1871).
    uneven: Vec<String>,
    /// The texts the templates use that take arguments (#1871).
    unfilled: Vec<String>,
    /// The texts of the choices declared with `choice_texts!` that are missing (#264).
    choices: Vec<String>,
    /// The texts named with `text_key!` that are missing (#1708).
    code: Vec<String>,
}

impl Problems {
    /// The problems of these that `before` did not have.
    pub(crate) fn since(self, before: &Problems) -> Problems {
        let new = |mut lines: Vec<String>, before: &[String]| {
            lines.retain(|line| !before.contains(line));
            lines
        };
        Problems {
            different: new(self.different, &before.different),
            missing: new(self.missing, &before.missing),
            misplaced: new(self.misplaced, &before.misplaced),
            uneven: new(self.uneven, &before.uneven),
            unfilled: new(self.unfilled, &before.unfilled),
            choices: new(self.choices, &before.choices),
            code: new(self.code, &before.code),
        }
    }

    /// `Ok` without problems; else an error of kind [`Internal`](ErrorKind::Internal) that lists them, after
    /// `intro`.
    pub(crate) fn into_result(self, intro: &str) -> Result<()> {
        let mut report = Vec::new();
        if !self.different.is_empty() {
            report.push(format!(
                "the languages have different texts:\n{}",
                self.different.join("\n")
            ));
        }
        if !self.missing.is_empty() {
            report.push(format!(
                "the templates use texts that are missing:\n{}",
                self.missing.join("\n")
            ));
        }
        if !self.misplaced.is_empty() {
            report.push(format!(
                "the templates' texts do not place their children:\n{}",
                self.misplaced.join("\n")
            ));
        }
        if !self.uneven.is_empty() {
            report.push(format!(
                "the languages' texts take different arguments:\n{}",
                self.uneven.join("\n")
            ));
        }
        if !self.unfilled.is_empty() {
            report.push(format!(
                "the templates use texts that take arguments, which only code gives:\n{}",
                self.unfilled.join("\n")
            ));
        }
        if !self.choices.is_empty() {
            report.push(format!("the choices' texts are missing:\n{}", self.choices.join("\n")));
        }
        if !self.code.is_empty() {
            report.push(format!(
                "the code uses texts that are missing:\n{}",
                self.code.join("\n")
            ));
        }
        if report.is_empty() {
            Ok(())
        } else {
            Err(Error::new(ErrorKind::Internal, format!("{intro}{}", report.join("\n"))))
        }
    }
}

/// The texts of the application, or of the template `name`, as a problem names them.
fn texts_of(name: Option<&str>) -> String {
    match name {
        None => "the application's texts".to_owned(),
        Some(name) => format!("the texts of `{name}`"),
    }
}

impl Bundles {
    /// The application's bundle (`None`), or the template `name`'s.
    fn bundle(&self, name: Option<&str>) -> Option<&Bundle> {
        match name {
            None => Some(&self.application),
            Some(name) => self.templates.get(name),
        }
    }

    /// The keys of the application's bundle (`None`) or of the template `name`'s; `none` when there is no such
    /// bundle.
    fn keys<'a>(&'a self, name: Option<&str>, none: &'a BTreeSet<String>) -> &'a BTreeSet<String> {
        self.bundle(name).map_or(none, |bundle| &bundle.keys)
    }
}

impl Bundle {
    /// A bundle of `language` with the messages of `inherited`, under the messages of `own`, under those of `changes`;
    /// the problems it finds, a message defined twice in `own` or in one source of `changes`, go to `problems`. The
    /// messages inherited are texts of the bundle too when `built_in`.
    fn new(
        language: &Language,
        inherited: &[Arc<FluentResource>],
        built_in: bool,
        [own, changes]: [&Resources<'_>; 2],
        problems: &mut Vec<String>,
    ) -> Self {
        let mut fluent = FluentBundle::new_concurrent(vec![language.0.clone()]);
        fluent.set_use_isolating(false);
        crate::format::fluent::add_functions(&mut fluent);
        for resource in inherited {
            fluent.add_resource_overriding(Arc::clone(resource));
        }
        // Fluent's bundles keep messages and terms by one name: `-brand` and `brand` are the same entry.
        let mut names: HashMap<&str, String> = inherited
            .iter()
            .flat_map(|resource| resource.entries())
            .filter_map(entry_name)
            .collect();
        let mut keys = BTreeSet::new();
        let mut own_names = HashSet::new();
        let sources = own.iter().map(|source| (source, false));
        for ((resource, origin), changes) in sources.chain(changes.iter().map(|source| (source, true))) {
            // A change goes over a message of any source, but its own does not define one twice.
            let mut its_names = HashSet::new();
            crate::format::fluent::check(resource.as_ref(), origin, problems);
            for entry in resource.entries() {
                let Some((name, id)) = entry_name(entry) else {
                    continue;
                };
                keys.extend(entry_keys(entry));
                let new = own_names.insert(name);
                if !its_names.insert(name) || !(new || changes) {
                    problems.push(format!("{origin}: `{name}` is defined twice, as a message or a term"));
                } else if let Some(other) = names.insert(name, id.clone())
                    && other != id
                {
                    problems.push(format!(
                        "{origin}: `{id}` would hide the application's `{other}`: a message and a term cannot share a \
                         name"
                    ));
                }
            }
            fluent.add_resource_overriding(Arc::clone(resource));
        }
        if built_in {
            for entry in inherited.iter().flat_map(|resource| resource.entries()) {
                if entry_name(entry).is_some_and(|(name, _)| !own_names.contains(name)) {
                    keys.extend(entry_keys(entry));
                }
            }
        }
        Self { fluent, keys }
    }

    /// The text `key`, formatted with `args`, its numbers and dates written in `locale` (#244); `None` when the
    /// bundle's own sources do not have it.
    fn format(&self, key: &str, args: Option<&Args>, locale: &Language) -> Result<Option<String>> {
        if !self.keys.contains(key) {
            return Ok(None);
        }
        let Some(pattern) = self.pattern(key) else {
            return Ok(None);
        };
        let args = args.map(Args::to_fluent);
        let mut errors = Vec::new();
        let (text, problems) = crate::format::fluent::writing(locale, || {
            self.fluent
                .format_pattern(pattern, args.as_ref(), &mut errors)
                .into_owned()
        });
        if errors.is_empty() && problems.is_empty() {
            Ok(Some(text))
        } else {
            let errors: Vec<String> = errors.iter().map(ToString::to_string).chain(problems).collect();
            Err(Error::new(
                ErrorKind::Internal,
                format!("cannot format the text `{key}`: {}", errors.join("; ")),
            ))
        }
    }
}

/// The keys of a message: `title` when it has a value, and `title.hint` for each attribute; none for a term.
fn entry_keys(entry: &ast::Entry<&str>) -> Vec<String> {
    let ast::Entry::Message(message) = entry else {
        return Vec::new();
    };
    let name = message.id.name;
    let value = message.value.is_some().then(|| name.to_owned());
    let attributes = message.attributes.iter();
    value
        .into_iter()
        .chain(attributes.map(|attribute| format!("{name}.{}", attribute.id.name)))
        .collect()
}

/// The name of a message or a term, `brand` of both `brand` and `-brand`, and its id, `-brand` for a term.
fn entry_name<'r>(entry: &ast::Entry<&'r str>) -> Option<(&'r str, String)> {
    match entry {
        ast::Entry::Message(message) => Some((message.id.name, message.id.name.to_owned())),
        ast::Entry::Term(term) => Some((term.id.name, format!("-{}", term.id.name))),
        _ => None,
    }
}

/// Whether `key` can name a text: a Fluent identifier, `[a-zA-Z][a-zA-Z0-9_-]*`, with an attribute after a `.`.
fn is_key(key: &str) -> bool {
    let identifier = |text: &str| {
        text.bytes().next().is_some_and(|first| first.is_ascii_alphabetic())
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    };
    match key.split_once('.') {
        Some((id, attribute)) => identifier(id) && identifier(attribute),
        None => identifier(key),
    }
}

/// The language ranges of an `Accept-Language` header, by their weights, the heaviest first; those weighed 0, `*`
/// and those that are not languages are left out.
fn accepted(header: &str) -> Vec<LanguageIdentifier> {
    let mut ranges: Vec<(f32, usize, LanguageIdentifier)> = header
        .split(',')
        .enumerate()
        .filter_map(|(at, range)| {
            let mut parts = range.split(';');
            let tag = parts.next()?.trim();
            let weight = match parts.find_map(|part| {
                let part = part.trim();
                part.strip_prefix("q=").or_else(|| part.strip_prefix("Q="))
            }) {
                Some(weight) => weight.trim().parse::<f32>().ok()?,
                None => 1.0,
            };
            if tag == "*" || weight <= 0.0 || weight.is_nan() {
                return None;
            }
            Some((weight, at, tag.parse().ok()?))
        })
        .collect();
    ranges.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    ranges.into_iter().map(|(_, _, language)| language).collect()
}

/// Reads [`Texts`]: Fluent sources in memory or in a directory, and the default language.
///
/// Problems, such as a file that cannot be read or a source that does not parse, are reported together by
/// [`build`](Self::build).
#[derive(Default)]
pub struct TextsBuilder {
    recipe: Recipe,
}

/// What texts are read from, in the order the builder was given it, to read them again (#255).
#[derive(Default)]
struct Recipe {
    default: Option<String>,
    /// Whether a missing text shows its key (#1146).
    show_missing: bool,
    steps: Vec<Step>,
}

/// A source the builder was given, a directory of sources, or a source of the application's own.
enum Step {
    Source(Source),
    Dir(PathBuf),
    Own(Box<dyn TextSource>),
    Async(Box<dyn AsyncTextSource>),
}

/// What the asynchronous sources of a recipe gave when they were last read, in their order.
type Loaded = Arc<Vec<Vec<SourceText>>>;

/// A Fluent source, for the application's bundle or a template's.
#[derive(Clone)]
struct Source {
    language: String,
    template: Option<String>,
    /// Where it comes from, for the problems found in it: a file, or what was added.
    origin: String,
    ftl: String,
    layer: Layer,
}

/// Which texts a source's go over.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    /// None: they are Bails' own, under the application's.
    BuiltIn,
    /// Those of Bails' own.
    Application,
    /// Every other's (#1870).
    Change,
}

impl Layer {
    fn of(overrides: bool) -> Self {
        if overrides { Self::Change } else { Self::Application }
    }
}

impl TextsBuilder {
    /// Adds the Fluent source `ftl` to the application's texts in `language`, such as
    /// `include_str!("../texts/en.ftl")`.
    pub fn add(mut self, language: &str, ftl: impl Into<String>) -> Self {
        self.recipe.steps.push(Step::Source(Source {
            language: language.to_owned(),
            template: None,
            origin: format!("the texts added in {language}"),
            ftl: ftl.into(),
            layer: Layer::Application,
        }));
        self
    }

    /// Adds `ftl`, texts of Bails' own in `language`, under the application's: a message it defines too is its own
    /// (#258).
    pub(crate) fn add_built_in(mut self, language: &str, ftl: &str) -> Self {
        self.recipe.steps.push(Step::Source(Source {
            language: language.to_owned(),
            template: None,
            origin: format!("Bails' texts in {language}"),
            ftl: ftl.to_owned(),
            layer: Layer::BuiltIn,
        }));
        self
    }

    /// Adds the Fluent source `ftl` to the texts of the template `template` in `language`: `address` for
    /// `address.html`.
    pub fn add_template(mut self, template: &str, language: &str, ftl: impl Into<String>) -> Self {
        self.recipe.steps.push(Step::Source(Source {
            language: language.to_owned(),
            template: Some(template.to_owned()),
            origin: format!("the texts of `{template}` added in {language}"),
            ftl: ftl.into(),
            layer: Layer::Application,
        }));
        self
    }

    /// Reads the texts in `dir` when the texts are built: the application's in `<language>.ftl`, such as `en.ftl`,
    /// and those of the template `<template>.html` in `<language>/<template>.ftl`. Other files and hidden ones are left
    /// alone. A file is read only when it is inside the directory, symbolic links resolved, and holds at most 4 MiB of
    /// UTF-8; any other is a problem [`build`](Self::build) reports.
    ///
    /// The directory is read again when the application's texts are ([`App::reload_texts`](crate::App::reload_texts)),
    /// and, in [`Mode::Development`](crate::Mode::Development), when one of its `.ftl` files changes (#255).
    pub fn dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.recipe.steps.push(Step::Dir(dir.as_ref().to_owned()));
        self
    }

    /// Reads the texts of `source` when the texts are built and each time they are read again (#246). One that
    /// [overrides](TextSource::overrides) changes the texts of the others (#1870). A source of at
    /// most 4 MiB, of a template whose name is letters, digits, `-` and `_`, is taken; any other is a problem
    /// [`build`](Self::build) reports.
    pub fn source(mut self, source: impl TextSource) -> Self {
        self.recipe.steps.push(Step::Own(Box::new(source)));
        self
    }

    /// Reads the texts of `source`, by waiting for them, when the texts are built, with
    /// [`build_async`](Self::build_async), and each time [`SharedTexts::reload`] reads them again (#1870). They are
    /// taken as those of a [`source`](Self::source).
    pub fn async_source(mut self, source: impl AsyncTextSource) -> Self {
        self.recipe.steps.push(Step::Async(Box::new(source)));
        self
    }

    /// Answers requests that ask for none of the application's languages in `language`; needed when there are texts
    /// in more than one language.
    pub fn default_language(mut self, language: &str) -> Self {
        self.recipe.default = Some(language.to_owned());
        self
    }

    /// Shows the key of a missing text in its place, `order-title`, and logs the miss once for each key and language, at
    /// `WARN` (#1146), instead of failing the render, as by default, in every mode. A text that cannot be formatted
    /// with its arguments still fails it, and [`Texts::check`] still finds the missing texts the templates use.
    pub fn show_missing_keys(mut self, show: bool) -> Self {
        self.recipe.show_missing = show;
        self
    }

    /// The texts; an error of kind [`Internal`](ErrorKind::Internal) that lists every problem found: a file that
    /// cannot be read, a name that is not a language, a source that does not parse, a message defined twice in a
    /// bundle, or a default language missing or without texts. An [`async_source`](Self::async_source) is one too:
    /// [`build_async`](Self::build_async) reads it.
    pub fn build(self) -> Result<Texts> {
        let waits = self.recipe.steps.iter().find_map(|step| match step {
            Step::Async(source) => Some(source.name()),
            _ => None,
        });
        if let Some(name) = waits {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("cannot read the texts:\n{name}: an asynchronous source is read with `build_async`"),
            ));
        }
        Arc::new(self.recipe).read(Loaded::default())
    }

    /// The texts, as [`build`](Self::build) gives them, those of the [`async_source`](Self::async_source)s too.
    pub async fn build_async(self) -> Result<Texts> {
        let recipe = Arc::new(self.recipe);
        let loaded = recipe.load().await?;
        recipe.read(loaded)
    }
}

impl Recipe {
    /// What its asynchronous sources give now; an error that lists those that cannot be read.
    async fn load(&self) -> Result<Loaded> {
        let mut loaded = Vec::new();
        let mut problems = Vec::new();
        for step in &self.steps {
            if let Step::Async(source) = step {
                match source.read().await {
                    Ok(texts) => loaded.push(texts),
                    Err(error) => problems.push(format!("{}: {error}", source.name())),
                }
            }
        }
        if problems.is_empty() {
            Ok(Arc::new(loaded))
        } else {
            Err(unreadable(&problems))
        }
    }

    /// The texts of the recipe: its sources, those of its directories as they are now, and `loaded`, those its
    /// asynchronous sources gave.
    fn read(self: Arc<Self>, loaded: Loaded) -> Result<Texts> {
        let mut problems = Vec::new();
        let mut files = Files::new();
        let mut read = Vec::new();
        let mut waited = loaded.iter();
        for step in &self.steps {
            match step {
                Step::Source(source) => read.push(Cow::Borrowed(source)),
                Step::Dir(dir) => {
                    for (file, language, template) in ftl_files(dir, &mut problems) {
                        // Looked at before it is read, so that a change while it is read is seen the next time.
                        files.insert(file.clone(), stamp(&file));
                        match read_ftl(&file, dir) {
                            Ok(ftl) => read.push(Cow::Owned(Source {
                                language,
                                template,
                                origin: file.display().to_string(),
                                ftl,
                                layer: Layer::Application,
                            })),
                            Err(problem) => problems.push(problem),
                        }
                    }
                }
                Step::Own(source) => {
                    let given = own_sources(source.as_ref(), &mut problems);
                    let layer = Layer::of(source.overrides());
                    read.extend(checked(&source.name(), layer, given, &mut problems).map(Cow::Owned));
                }
                Step::Async(source) => {
                    let given = waited.next().cloned().unwrap_or_default();
                    let layer = Layer::of(source.overrides());
                    read.extend(checked(&source.name(), layer, given, &mut problems).map(Cow::Owned));
                }
            }
        }
        let mut by_language: Vec<(Language, Vec<&Source>)> = Vec::new();
        for source in &read {
            let Some(language) = Language::parse(&source.language) else {
                problems.push(format!("{}: `{}` is not a language", source.origin, source.language));
                continue;
            };
            match by_language.iter_mut().find(|(known, _)| *known == language) {
                Some((_, sources)) => sources.push(source),
                None => by_language.push((language, vec![source])),
            }
        }
        let default = match &self.default {
            Some(text) => match Language::parse(text) {
                Some(language) if by_language.iter().any(|(known, _)| *known == language) => Some(language),
                Some(language) => {
                    problems.push(format!("the default language, {language}, has no texts"));
                    None
                }
                None => {
                    problems.push(format!("the default language, `{text}`, is not a language"));
                    None
                }
            },
            None if by_language.len() > 1 => {
                problems.push("there are texts in several languages, and no default language".to_owned());
                None
            }
            None => by_language.first().map(|(language, _)| language.clone()),
        };

        let mut languages = Vec::new();
        for (language, sources) in by_language {
            let mut built_in = Vec::new();
            let mut application = Vec::new();
            let mut application_changes = Vec::new();
            let mut templates: BTreeMap<&str, [Resources<'_>; 2]> = BTreeMap::new();
            for source in sources {
                let Some(resource) = parse(source, &mut problems) else {
                    continue;
                };
                let changes = source.layer == Layer::Change;
                match &source.template {
                    None if source.layer == Layer::BuiltIn => built_in.push(resource),
                    None if changes => application_changes.push((resource, source.origin.as_str())),
                    None => application.push((resource, source.origin.as_str())),
                    Some(template) => templates.entry(template.as_str()).or_default()[usize::from(changes)]
                        .push((resource, source.origin.as_str())),
                }
            }
            let application_changes = completed(application_changes, &built_in, &application);
            let inherited: Vec<Arc<FluentResource>> = built_in
                .iter()
                .chain(
                    application
                        .iter()
                        .chain(&application_changes)
                        .map(|(resource, _)| resource),
                )
                .map(Arc::clone)
                .collect();
            let templates = templates
                .into_iter()
                .map(|(name, [own, changes])| {
                    let changes = completed(changes, &[], &own);
                    (
                        name.to_owned(),
                        Bundle::new(&language, &inherited, false, [&own, &changes], &mut problems),
                    )
                })
                .collect();
            let application = Bundle::new(
                &language,
                &built_in,
                true,
                [&application, &application_changes],
                &mut problems,
            );
            languages.push(Bundles {
                language,
                application,
                templates,
            });
        }

        if !problems.is_empty() {
            return Err(unreadable(&problems));
        }
        if let Some(default) = default
            && let Some(at) = languages.iter().position(|bundles| bundles.language == default)
        {
            languages[..=at].rotate_right(1);
        }
        Ok(Texts {
            languages,
            recipe: Some(self),
            loaded: Some(loaded),
            files,
            shown_missing: Mutex::default(),
            warns_hidden: false,
            hidden: Mutex::default(),
        })
    }

    /// Whether the recipe reads a directory.
    fn reads_dirs(&self) -> bool {
        self.steps.iter().any(|step| matches!(step, Step::Dir(_)))
    }

    /// The Fluent files of the recipe's directories as they are now, each with its time and size.
    fn files(&self) -> Files {
        let mut problems = Vec::new();
        let mut files = Files::new();
        for step in &self.steps {
            if let Step::Dir(dir) = step {
                for (file, _, _) in ftl_files(dir, &mut problems) {
                    let stamp = stamp(&file);
                    files.insert(file, stamp);
                }
            }
        }
        files
    }
}

/// The error of texts that cannot be read, which lists `problems`.
fn unreadable(problems: &[String]) -> Error {
    Error::new(
        ErrorKind::Internal,
        format!("cannot read the texts:\n{}", problems.join("\n")),
    )
}

/// Fluent sources, each with where it comes from.
type Resources<'r> = Vec<(Arc<FluentResource>, &'r str)>;

/// The sources `changes`, in their order, each with what it leaves out of the messages it changes (#1870): those of
/// `built_in`, of `own` over them, and of the changes before it.
fn completed<'r>(changes: Resources<'r>, built_in: &[Arc<FluentResource>], own: &Resources<'r>) -> Resources<'r> {
    let mut completed: Resources<'r> = Vec::new();
    for (change, origin) in changes {
        let under = own.iter().chain(&completed).map(|(resource, _)| resource);
        let change = sources::over(change, built_in.iter().chain(under));
        completed.push((change, origin));
    }
    completed
}

/// The most a file of texts may hold: 4 MiB.
const LIMIT: u64 = 4 * 1024 * 1024;

/// What the Fluent file `file` of the directory `dir` holds; a problem when it is not a file of at most [`LIMIT`] bytes
/// of UTF-8 whose canonical path, symbolic links resolved, is inside the directory's (#255).
fn read_ftl(file: &Path, dir: &Path) -> std::result::Result<String, String> {
    let shown = file.display();
    match confined(file, dir, LIMIT) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| format!("cannot read {shown}: it is not UTF-8")),
        Err(Refused::Outside) => Err(format!(
            "{shown} is outside the texts' directory, {}, through a symbolic link, so it is not read",
            dir.display()
        )),
        Err(Refused::Because(why)) => Err(format!("cannot read {shown}: {why}")),
    }
}

/// The Fluent files of `dir`, in the order of their names, each with its language and its template: the application's
/// in `<language>.ftl`, and those of the template `<template>.html` in `<language>/<template>.ftl`. Other files and
/// hidden ones are left out. A folder that cannot be read has none, and is a problem.
fn ftl_files(dir: &Path, problems: &mut Vec<String>) -> Vec<(PathBuf, String, Option<String>)> {
    let mut found = Vec::new();
    for path in list(dir, problems) {
        let Some(name) = visible_name(&path) else {
            continue;
        };
        if path.is_dir() {
            for file in list(&path, problems) {
                if let Some(template) =
                    visible_name(&file).and_then(|name| name.strip_suffix(".ftl").map(str::to_owned))
                    && file.is_file()
                {
                    found.push((file, name.clone(), Some(template)));
                }
            }
        } else if let Some(language) = name.strip_suffix(".ftl")
            && path.is_file()
        {
            found.push((path.clone(), language.to_owned(), None));
        }
    }
    found
}

/// The sources of the application's `source` (#246).
fn own_sources(source: &dyn TextSource, problems: &mut Vec<String>) -> Vec<SourceText> {
    let name = source.name();
    let mut given = Vec::new();
    let languages = match source.languages() {
        Ok(languages) => languages,
        Err(error) => {
            problems.push(format!("{name}: {error}"));
            return given;
        }
    };
    for language in &languages {
        match source.application(language) {
            Ok(Some(ftl)) => given.push(SourceText::new(None, language, ftl)),
            Ok(None) => {}
            Err(error) => problems.push(format!("{name}/{language}.ftl: {error}")),
        }
        match source.templates(language) {
            Ok(templates) => given.extend(
                templates
                    .into_iter()
                    .map(|(template, ftl)| SourceText::new(Some(&template), language, ftl)),
            ),
            Err(error) => problems.push(format!("{name}/{language}: {error}")),
        }
    }
    given
}

/// The texts `given` by the source `name`, each named as a file of a directory would be, but those of a template with
/// no name of one, or too long, which are problems.
fn checked(
    name: &str,
    layer: Layer,
    given: Vec<SourceText>,
    problems: &mut Vec<String>,
) -> impl Iterator<Item = Source> {
    let mut found = Vec::new();
    for SourceText {
        template,
        language,
        ftl,
    } in given
    {
        let origin = match &template {
            Some(template) => format!("{name}/{language}/{template}.ftl"),
            None => format!("{name}/{language}.ftl"),
        };
        if template.as_deref().is_some_and(|template| !is_template_name(template)) {
            problems.push(format!("{origin}: not the name of a template"));
        } else if ftl.len() as u64 > LIMIT {
            problems.push(format!("{origin}: more than 4 MiB"));
        } else {
            found.push(Source {
                language,
                template,
                origin,
                ftl,
                layer,
            });
        }
    }
    found.into_iter()
}

/// Whether `name` can be a template's: letters, digits, `-` and `_`, at most 128.
fn is_template_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// The entries of `dir`, in the order of their names; none, and a problem, when it cannot be read.
fn list(dir: &Path, problems: &mut Vec<String>) -> Vec<PathBuf> {
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            let mut paths: Vec<PathBuf> = entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .collect();
            paths.sort();
            paths
        }
        Err(error) => {
            problems.push(format!("cannot read {}: {error}", dir.display()));
            Vec::new()
        }
    }
}

/// The file name of `path`, unless it is hidden (`.git`) or not UTF-8.
fn visible_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    (!name.starts_with('.')).then(|| name.to_owned())
}

/// The resource of `source`; `None`, and its problems, when it does not parse.
fn parse(source: &Source, problems: &mut Vec<String>) -> Option<Arc<FluentResource>> {
    match FluentResource::try_new(source.ftl.clone()) {
        Ok(resource) => Some(Arc::new(resource)),
        Err((_, errors)) => {
            for error in errors {
                let (line, column) = line_column(&source.ftl, error.pos.start);
                problems.push(format!("{}, line {line}, column {column}: {error}", source.origin));
            }
            None
        }
    }
}

/// The line and column, from 1, of the byte `offset` of `text`.
fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
    (line, column)
}

/// The language of a component and of those inside it (#247), given by [`ComponentExt::language`](crate::ComponentExt::language).
pub(crate) struct ComponentLanguage(pub(crate) Language);

/// A language, as BCP 47 names it: `en`, `es-PA`, `pt-BR`. The default is `und`, no language in particular.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Language(LanguageIdentifier);

impl Language {
    /// Reads a language such as `es-PA`; `None` when it is not one.
    pub fn parse(text: &str) -> Option<Self> {
        text.parse().ok().map(Self)
    }

    /// The tag forms in other languages are named with (#245): language, script and region, `es-PA`.
    pub(crate) fn form_tag(&self) -> String {
        let mut tag = self.0.language.as_str().to_owned();
        if let Some(script) = self.0.script {
            tag.push('-');
            tag.push_str(script.as_str());
        }
        if let Some(region) = self.0.region {
            tag.push('-');
            tag.push_str(region.as_str());
        }
        tag
    }

    /// Whether the language is written right to left: Arabic, Hebrew, Persian, Urdu, a language in the Arabic or the
    /// Hebrew script (`az-Arab`)… A page answered in it gets `dir="rtl"` on its `<html>` (#252).
    pub fn is_right_to_left(&self) -> bool {
        self.0.character_direction() == CharacterDirection::RTL
    }

    /// The first day of the week where the language is spoken, as its region counts it (#244): 0 for Sunday to 6 for
    /// Saturday, as a date picker's options and JavaScript's `getDay` count. Sunday in `en-US` and `es-PA`, Monday in
    /// `es`, `fr` and `de`; Monday, ISO 8601's, for a language whose region is not known, and without the feature
    /// `formats`.
    pub fn first_day_of_week(&self) -> u8 {
        crate::format::first_day_of_week(self)
    }

    /// Whether the language's region tells the time on a clock of 12 hours, 2:30 PM, rather than of 24, 14:30 (#244):
    /// `en-US`'s and `es-PA`'s do, `es`'s, `fr`'s and `de`'s do not. A clock of 24 hours, ISO 8601's, without the
    /// feature `formats`.
    pub fn uses_12_hours(&self) -> bool {
        crate::format::uses_12_hours(self)
    }

    /// The locale a request in this language writes its numbers and dates in (#244): this language with the region of
    /// `chosen`, the language the user chose, when it is this one with a region; else with the region of the first
    /// range of `accept_language` of this language that names one; else this language alone, as it is when it names a
    /// region already. See [`format`](crate::format).
    pub(crate) fn locale(&self, chosen: Option<&Language>, accept_language: &str) -> Language {
        if self.0.region.is_some() {
            return self.clone();
        }
        let same = |other: &LanguageIdentifier| {
            other.language == self.0.language && (self.0.script.is_none() || other.script == self.0.script)
        };
        let region = chosen
            .map(|chosen| &chosen.0)
            .filter(|chosen| same(chosen))
            .and_then(|chosen| chosen.region)
            .or_else(|| {
                accepted(accept_language)
                    .into_iter()
                    .filter(|range| same(range))
                    .find_map(|range| range.region)
            });
        match region {
            Some(region) => {
                let mut locale = self.0.clone();
                locale.region = Some(region);
                Language(locale)
            }
            None => self.clone(),
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The arguments of a text, its Fluent variables: `Args::new().with("count", 3)` for `{ $count }`.
///
/// They can be kept in a page's state, in a [`Text`] (#243).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Args {
    args: Vec<(Cow<'static, str>, Arg)>,
}

impl Args {
    /// No arguments.
    pub fn new() -> Self {
        Self::default()
    }

    /// The arguments with `name` set to `value`.
    pub fn with(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) -> Self {
        self.set(name, value);
        self
    }

    /// Sets `name` to `value`, in place of the value it had.
    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) {
        let name = name.into();
        let value = value.into();
        match self.args.iter_mut().find(|(n, _)| *n == name) {
            Some((_, old)) => *old = value,
            None => self.args.push((name, value)),
        }
    }

    /// Each argument's name and value, in the order they were first set.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Arg)> {
        self.args.iter().map(|(name, value)| (name.as_ref(), value))
    }

    /// Puts what `write` gives in place of each moment, those of the texts among the arguments too.
    #[cfg(feature = "chrono")]
    pub(crate) fn write_moments(&mut self, write: &dyn Fn(chrono::DateTime<chrono::Utc>) -> Arg) {
        for (_, arg) in &mut self.args {
            match &mut arg.0 {
                ArgValue::Instant(text) => {
                    // One of a year of more than four digits does not read back, and stays as it is.
                    if let Ok(moment) = chrono::DateTime::parse_from_rfc3339(text) {
                        *arg = write(moment.with_timezone(&chrono::Utc));
                    }
                }
                ArgValue::Nested(text) => text.args.write_moments(write),
                _ => {}
            }
        }
    }

    fn has_texts(&self) -> bool {
        self.args
            .iter()
            .any(|(_, Arg(value))| matches!(value, ArgValue::Nested(_)))
    }

    fn to_fluent(&self) -> FluentArgs<'_> {
        let mut args = FluentArgs::with_capacity(self.args.len());
        for (name, Arg(value)) in &self.args {
            match value {
                ArgValue::Text(text) | ArgValue::Instant(text) => args.set(name.as_ref(), text.as_str()),
                // `Texts::fill` put the texts in their places.
                ArgValue::Nested(text) => args.set(name.as_ref(), text.key()),
                ArgValue::Number(number) => args.set(name.as_ref(), *number),
                ArgValue::Decimal(text) => args.set(
                    name.as_ref(),
                    FluentValue::Custom(Box::new(FluentDecimal {
                        text: text.clone(),
                        options: None,
                    })),
                ),
                ArgValue::Moment(text) => match Moment::parse(text) {
                    Some(moment) => args.set(
                        name.as_ref(),
                        FluentValue::Custom(Box::new(FluentMoment {
                            moment,
                            options: DateOptions::default(),
                        })),
                    ),
                    // Only an `Arg`'s constructors make a moment, which they check: one that reads back.
                    None => args.set(name.as_ref(), text.as_str()),
                },
            }
        }
        args
    }
}

/// The value of an argument: text; a number, an integer or a float, by which a text chooses its plural form (`[one]`,
/// `[other]`); an exact decimal; a date, or a date and a time (#244); or another [`Text`] (#364). The text writes a
/// decimal and a date in the request's locale; a number as it is, or in the locale with `NUMBER`: see
/// [`format`](crate::format).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Arg(pub(crate) ArgValue);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ArgValue {
    Text(String),
    Number(f64),
    /// An exact decimal, as text: `-1234.50`.
    Decimal(String),
    /// A date, `2026-12-31`, or a date and a time, `2026-12-31T14:30:05`, as ISO 8601 writes them.
    Moment(String),
    /// A text looked up as the one it is an argument of (#364).
    Nested(#[serde(with = "nested")] Box<Text>),
    /// A moment in UTC, `2026-12-31T14:30:00Z`, as RFC 3339 writes it (#1543).
    Instant(String),
}

/// The most texts one in another, as arguments, below the outermost one.
const MAX_NESTED: usize = 8;

const TOO_DEEP: &str = "a text has more than 8 levels of texts as arguments";

thread_local! {
    static NESTED: Cell<usize> = const { Cell::new(0) };
}

/// A level of texts in texts being read, written or formatted on this thread, until it is dropped.
struct Nesting;

impl Nesting {
    /// Goes down a level; `None` below [`MAX_NESTED`].
    fn enter() -> Option<Self> {
        let level = NESTED.get();
        (level < MAX_NESTED).then(|| {
            NESTED.set(level + 1);
            Self
        })
    }
}

impl Drop for Nesting {
    fn drop(&mut self) {
        NESTED.set(NESTED.get() - 1);
    }
}

/// Writes and reads a nested text, no deeper than [`MAX_NESTED`]: what is kept is never too deep to read back.
mod nested {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

    use super::{Nesting, TOO_DEEP, Text};

    pub(super) fn serialize<S: Serializer>(text: &Text, serializer: S) -> Result<S::Ok, S::Error> {
        let _level = Nesting::enter().ok_or_else(|| ser::Error::custom(TOO_DEEP))?;
        text.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Box<Text>, D::Error> {
        let _level = Nesting::enter().ok_or_else(|| de::Error::custom(TOO_DEEP))?;
        Text::deserialize(deserializer).map(Box::new)
    }
}

impl Arg {
    /// The exact decimal `text`, `1234.50` or `-7`, with no exponent nor group separators; `None` when it is not one,
    /// or has more than 64 digits. A `rust_decimal::Decimal` is one too, with the feature `decimal`.
    pub fn decimal(text: &str) -> Option<Self> {
        crate::format::is_decimal(text).then(|| Self(ArgValue::Decimal(text.to_owned())))
    }

    /// The day `day` of the month `month`, 1 to 12, of `year`; `None` when there is no such day. A `chrono::NaiveDate`
    /// is one too, with the feature `chrono`.
    pub fn date(year: i32, month: u8, day: u8) -> Option<Self> {
        Day::new(year, month, day).map(|day| Self(ArgValue::Moment(Moment::Date(day).iso())))
    }

    /// The time `hour`:`minute`:`second` of the day `day` of the month `month` of `year`, with no time zone; `None`
    /// when there is no such day or time. A `chrono::NaiveDateTime` is one too, with the feature `chrono`.
    pub fn date_time(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<Self> {
        crate::format::DateTime::new(year, month, day, hour, minute, second)
            .map(|moment| Self(ArgValue::Moment(moment.moment().iso())))
    }
}

#[cfg(feature = "decimal")]
impl From<rust_decimal::Decimal> for Arg {
    fn from(number: rust_decimal::Decimal) -> Self {
        Self(ArgValue::Decimal(number.to_string()))
    }
}

#[cfg(feature = "decimal")]
impl From<&rust_decimal::Decimal> for Arg {
    fn from(number: &rust_decimal::Decimal) -> Self {
        Self::from(*number)
    }
}

#[cfg(feature = "chrono")]
impl From<chrono::NaiveDate> for Arg {
    fn from(date: chrono::NaiveDate) -> Self {
        Self(ArgValue::Moment(crate::format::Date::from(date).moment().iso()))
    }
}

/// A time on a clock of 24 hours, `14:30`, as HTML writes it, in every locale.
#[cfg(feature = "chrono")]
impl From<chrono::NaiveTime> for Arg {
    fn from(time: chrono::NaiveTime) -> Self {
        Self(ArgValue::Text(crate::form::Convert::to_input(&time)))
    }
}

#[cfg(feature = "chrono")]
impl From<chrono::NaiveDateTime> for Arg {
    fn from(moment: chrono::NaiveDateTime) -> Self {
        Self(ArgValue::Moment(crate::format::DateTime::from(moment).moment().iso()))
    }
}

#[cfg(feature = "chrono")]
impl Arg {
    /// The date and the time of `moment` in `zone`, any `chrono::TimeZone` (#1872): the text writes them in its locale, or
    /// as `DATETIME` says, as those of a `chrono::NaiveDateTime`. See
    /// [`format::DateTime::in_zone`](crate::format::DateTime::in_zone).
    pub fn in_zone<M: chrono::TimeZone, Z: chrono::TimeZone>(moment: chrono::DateTime<M>, zone: &Z) -> Self {
        crate::format::local(moment, zone).into()
    }
}

/// A moment in UTC, `2026-12-31T14:30:00Z`, as RFC 3339 writes it, in every locale: this argument knows no time zone,
/// and [`Arg::in_zone`] is given one. A
/// field that has one writes the moments of its validators' errors on its own clock, with
/// [`ValidationError::with_moments`](crate::form::ValidationError::with_moments).
#[cfg(feature = "chrono")]
impl From<chrono::DateTime<chrono::Utc>> for Arg {
    fn from(moment: chrono::DateTime<chrono::Utc>) -> Self {
        Self(ArgValue::Instant(crate::form::Convert::to_input(&moment)))
    }
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self(ArgValue::Text(text.to_owned()))
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self(ArgValue::Text(text))
    }
}

impl From<&String> for Arg {
    fn from(text: &String) -> Self {
        Self(ArgValue::Text(text.clone()))
    }
}

impl From<Text> for Arg {
    fn from(text: Text) -> Self {
        Self(ArgValue::Nested(Box::new(text)))
    }
}

impl From<f64> for Arg {
    fn from(number: f64) -> Self {
        Self(ArgValue::Number(number))
    }
}

macro_rules! number_args {
    ($($number:ty),*) => {
        $(
            impl From<$number> for Arg {
                fn from(number: $number) -> Self {
                    Self(ArgValue::Number(number as f64))
                }
            }
        )*
    };
}

number_args!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32);

/// A text of the application's and the templates' bundles, with its arguments, not yet in any language (#243): what a
/// [model](crate::Model) gives a [`Label`](crate::Label) or an attribute to show, looked up and formatted at each
/// render, in the page's language, as Wicket's `StringResourceModel` is at each of its renders.
///
/// ```
/// use bails::{Args, ComponentExt, Label, Link, Text};
/// # struct Book { entries: Vec<String>, owner: String }
///
/// // `count = { $count -> [one] One entry *[other] { $count } entries }`, in each language.
/// let count = Label::text("count", |book: &Book| Args::new().with("count", book.entries.len()));
/// // The same, with a closure that gives the text.
/// let count = Label::new(|book: &Book| Text::new("count").with("count", book.entries.len()));
/// // In an attribute that people read: `remove.title = Remove { $owner }'s entries`.
/// let remove = Link::new(|book: &mut Book, _cx| book.entries.clear())
///     .set_attribute("title", |book: &Book| Text::new("remove.title").with("owner", book.owner.as_str()));
/// ```
///
/// - **Where it is looked up**: as [`RenderContext::text`](crate::RenderContext::text) looks up a text of the
///   component being rendered: the label's, or the component whose attribute it is; see the [module](self).
/// - **In the language of each render**: a handler that changes the language, an Ajax update in another one, show it
///   in that language. A handler that keeps a `Text` in the page's state, rather than the text it reads in the
///   request's language, keeps no language: it can be serialized, and shows in the language of each render.
/// - **Escaped**: the text and its arguments are text, never HTML, and are escaped once as the body of an element or
///   the value of an attribute: an argument with `<`, `&` or `"` shows as it is. Unicode isolation marks are not
///   written, as for every text: in an element's body `<bdi>` isolates a right-to-left argument; in an attribute
///   nothing does.
/// - **A text in a text** (#364): an argument can be a `Text`, `Text::new("heard").with("what", Text::new("a-page"))`,
///   looked up for the same component, in the same language, and given to the outer one as text; 8 levels at most.
/// - **A missing text** fails the render, in every mode, as `RenderContext::text` does, unless the application
///   [shows its key](TextsBuilder::show_missing_keys), and so does a key that is not
///   one, or arguments the text cannot be formatted with. [`Texts::check`] finds the texts a template uses, but not
///   those the code names: render each page that shows one in each language in a test.
/// - **Only into attributes people read or hear**: a text in an attribute ([`ComponentExt::set_attribute`]) goes only
///   into those that `bails:message-…` takes in a template (#242), as `title`, `alt`, `placeholder` or `aria-label`,
///   never into one that holds code or a URL; a plain string goes into any, as it always did.
///
/// It has no [`Display`](fmt::Display): it has no text until a render gives it a language.
///
/// [`ComponentExt::set_attribute`]: crate::ComponentExt::set_attribute
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    key: Cow<'static, str>,
    args: Args,
}

impl Text {
    /// The text `key`, a Fluent message, `count`, or one of its attributes, `remove.title`, without arguments. A key
    /// that is not one fails the render that shows it.
    pub fn new(key: impl Into<Cow<'static, str>>) -> Self {
        Self {
            key: key.into(),
            args: Args::new(),
        }
    }

    /// The same text with the argument `name` set to `value`: `{ $count }`.
    pub fn with(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) -> Self {
        self.args.set(name, value);
        self
    }

    /// The same text with `args`, in place of the arguments it had.
    pub fn with_args(mut self, args: Args) -> Self {
        self.args = args;
        self
    }

    /// The key of the text.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The arguments of the text.
    pub fn args(&self) -> &Args {
        &self.args
    }
}

/// Where on the page a text is looked up: the templates the component sits in, and which segments of its path are
/// items of a repeater. Contexts keep it while they walk the tree, down and up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Scope {
    /// The templates the component sits in, from the page's down: each template's name and the depth of the
    /// component that renders it.
    owners: Vec<(Cow<'static, str>, usize)>,
    /// For each segment of the path, from the page down: whether it is an item of a repeater.
    items: Vec<bool>,
}

impl Scope {
    /// The scope of a component at `depth` whose way down is not known: no templates, and no items.
    pub(crate) fn at(depth: usize) -> Self {
        Self {
            owners: Vec::new(),
            items: vec![false; depth],
        }
    }

    /// Goes down one segment, to a child; `item` when the child is an item of a repeater.
    pub(crate) fn push(&mut self, item: bool) {
        self.items.push(item);
    }

    /// Goes back up one segment.
    pub(crate) fn pop(&mut self) {
        self.items.pop();
    }

    /// The component at the current depth starts rendering a template's body: `template` is its root markup. A
    /// template that extends layouts (#36) brings their bundles too, after its own, so its texts override theirs.
    pub(crate) fn enter(&mut self, template: &Markup) {
        let depth = self.items.len();
        self.owners
            .extend(bundles_of(template).into_iter().map(|name| (name.into(), depth)));
    }

    /// The template entered last with `template` as its root markup is rendered.
    pub(crate) fn leave(&mut self, template: &Markup) {
        let count = bundles_of(template).len();
        self.owners.truncate(self.owners.len().saturating_sub(count));
    }

    /// Goes down from a component whose element is `parent` to its child, whose element is `child`, the way an event
    /// is dispatched: the child sits in a template the parent renders when the two are in different templates, and
    /// it is an item of a repeater when it renders into its parent's own markup.
    pub(crate) fn down(&mut self, parent: &Markup, child: &Markup) {
        if !same_template(parent, child) {
            let depth = self.items.len();
            self.owners
                .extend(bundles_of(child).into_iter().map(|name| (name.into(), depth)));
        }
        self.push(std::ptr::eq(parent, child));
    }

    /// The depth of the first component, from the page down, that renders the template `name` or one that extends it.
    fn depth(&self, name: &str) -> Option<usize> {
        self.owners
            .iter()
            .find(|(owner, _)| owner == name)
            .map(|(_, depth)| *depth)
    }

    /// Where the text `key` of the component at `path` is looked for, in order: in the bundle of each template the
    /// component sits in, from the page's down, the key after the component's path from that template's component,
    /// then the key alone; then in the application's bundle (`None`), the key alone. The segments of a repeater's
    /// items are left out of the paths.
    pub(crate) fn candidates(&self, path: &ComponentPath, key: &str) -> Vec<(Option<&str>, String)> {
        let segments: Vec<&str> = path.segments().collect();
        let mut found = Vec::new();
        for (template, depth) in &self.owners {
            let template = template.as_ref();
            let prefix: Vec<&str> = segments
                .iter()
                .enumerate()
                .skip(*depth)
                .filter(|&(index, _)| !self.items.get(index).copied().unwrap_or(false))
                .map(|(_, segment)| *segment)
                .collect();
            if !prefix.is_empty() {
                found.push((Some(template), format!("{}-{key}", prefix.join("-"))));
            }
            found.push((Some(template), key.to_owned()));
        }
        found.push((None, key.to_owned()));
        found
    }
}

/// Whether two markups are of the same template, as rendering enters a template's bundles: of the same
/// [`TemplateInfo`](crate::markup::TemplateInfo), a `static` the `#[template]` macro writes once for each template and
/// once for each of its fragments (#157), so its address tells them apart, a fragment from the template it is written
/// in too (a `const` could be copied for each use, and two of its addresses differ); else, by their files.
fn same_template(a: &Markup, b: &Markup) -> bool {
    match (a.template(), b.template()) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        _ => a.template_file() == b.template_file(),
    }
}

/// The template of a markup's location: `templates/address.html` of `templates/address.html:3:5`.
fn template(location: &'static str) -> &'static str {
    crate::markup::file_of(location)
}

/// The name of a template's bundle: its file's name without the extension, `address` of `templates/address.html`.
fn name(location: &'static str) -> &'static str {
    let file = template(location).rsplit(['/', '\\']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The bundles of the template `markup` belongs to, where its texts are looked up: the template's own, then those of
/// the layouts it extends, from the one it names out (#36).
fn bundles_of(markup: &Markup) -> Vec<&'static str> {
    match markup.template() {
        Some(template) => template.files().map(name).collect(),
        None => vec![name(markup.template_file())],
    }
}

/// The `<bails:message>`s of what the `<bails:head>`s of the template whose root is `markup` add to the page (#36):
/// texts of the template's component.
fn head_messages(markup: &'static Markup, found: &mut Vec<(String, &'static Message)>) {
    for part in markup.head() {
        if let HeadPart::Markup { body, .. } = part {
            for node in *body {
                match node {
                    Node::Message(message) => found.push((String::new(), message)),
                    Node::MessageAttribute(attribute) => found.push((String::new(), attribute.message())),
                    _ => {}
                }
            }
        }
    }
}

/// The `<bails:message>`s of `markup` and of the markup nested in it, each with the path to the component whose markup
/// holds it, its ids joined by `-`: the key's prefix in the template's bundle. `ids` holds the ids down to `markup`.
fn messages(markup: &'static Markup, ids: &mut Vec<&'static str>, found: &mut Vec<(String, &'static Message)>) {
    body_messages(markup.body(), ids, found);
}

/// The `<bails:message>`s and `bails:message-…` attributes (#242) of `body`, as [`messages`] finds them: those of its
/// enclosures (#158), and of their elements, are the texts of the component whose markup holds them; those of a
/// component's element, the component's.
fn body_messages(body: &'static [Node], ids: &mut Vec<&'static str>, found: &mut Vec<(String, &'static Message)>) {
    let attributes = |element: Option<&'static Element>, ids: &[&str], found: &mut Vec<(String, &'static Message)>| {
        for attribute in element.map(Element::messages).unwrap_or_default() {
            found.push((ids.join("-"), attribute.message()));
        }
    };
    for node in body {
        match node {
            Node::Message(message) => found.push((ids.join("-"), message)),
            Node::MessageAttribute(attribute) => found.push((ids.join("-"), attribute.message())),
            Node::Child(child) => {
                ids.push(child.id());
                attributes(child.element(), ids, found);
                messages(child, ids, found);
                ids.pop();
            }
            Node::Enclosure(enclosure) => {
                attributes(enclosure.element(), ids, found);
                body_messages(enclosure.body(), ids, found);
            }
            Node::LabelName(name) => body_messages(name.body(), ids, found),
            Node::Text(_)
            | Node::PathAttribute(_)
            | Node::PageAttribute(_)
            | Node::LabelFor(_)
            | Node::LabelText(_)
            | Node::Nonce
            | Node::Body
            | Node::HeadItems(_) => {}
        }
    }
}

/// The first of the private-use characters that stand for the children of a message as its text is formatted (#263).
const PART: u32 = 0xF_0000;

/// A piece of a message's text with its children placed (#263).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Placed<'t> {
    /// Text, to be escaped.
    Text(&'t str),
    /// The child at this index.
    Part(usize),
}

/// The arguments that stand for `parts`, the children of a message (#263), in its text: each a private-use character.
pub(crate) fn part_args(parts: &[MessagePart]) -> Args {
    let mut args = Args::new();
    for (index, part) in parts.iter().enumerate() {
        let mark = u32::try_from(index).ok().and_then(|index| char::from_u32(PART + index));
        args.set(part.name(), mark.map(String::from).unwrap_or_default());
    }
    args
}

/// `text`, formatted with [`part_args`], cut where it places `parts` (#263); the error says which child it places
/// never, or twice.
pub(crate) fn place<'t>(text: &'t str, parts: &[MessagePart]) -> std::result::Result<Vec<Placed<'t>>, String> {
    let mut placed = Vec::new();
    let mut seen = vec![0_usize; parts.len()];
    let mut start = 0;
    for (at, character) in text.char_indices() {
        let index = (character as u32)
            .checked_sub(PART)
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < parts.len());
        let Some(index) = index else {
            continue;
        };
        if start < at {
            placed.push(Placed::Text(&text[start..at]));
        }
        placed.push(Placed::Part(index));
        seen[index] += 1;
        start = at + character.len_utf8();
    }
    if start < text.len() {
        placed.push(Placed::Text(&text[start..]));
    }
    for (part, seen) in parts.iter().zip(seen) {
        let name = part.name();
        match seen {
            1 => {}
            0 => {
                return Err(format!(
                    "the text does not place the child `{name}`: it needs `{{ ${name} }}`"
                ));
            }
            _ => {
                return Err(format!(
                    "the text places the child `{name}` {seen} times, and a child renders once"
                ));
            }
        }
    }
    Ok(placed)
}

/// The key of a text the code uses (#1708), a `&'static str`, which [`Texts::check`](crate::Texts::check) then looks
/// for, as it does for those of the templates: an error when a language has it in no bundle, neither under the key nor
/// under it after a component's path, `form-count` for `count`.
///
/// ```standalone_crate
/// use bails::{Args, Label, text_key};
///
/// struct Book {
///     entries: usize,
/// }
///
/// let count = Label::text(text_key!("count"), |book: &Book| Args::new().with("count", book.entries));
/// # let _ = count;
/// ```
///
/// Which component asks for the text is not known, so a key that only another component's bundle has is not found
/// missing.
#[macro_export]
macro_rules! text_key {
    ($key:literal) => {{
        $crate::text::__private::inventory::submit! {
            $crate::text::__private::CodeText::new($key, ::std::concat!(::std::file!(), ":", ::std::line!()))
        }
        $key
    }};
}

/// What the code of the `#[template]` macro names: not part of the API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;

    pub use super::private::{ChoiceTexts, CodeText, TemplateLabels, TemplateTexts};
}

mod private {
    use crate::Markup;
    use crate::form::TextChoices;

    /// A template that uses texts, registered by the code of the `#[template]` macro: its root markup.
    pub struct TemplateTexts(pub(super) &'static Markup);

    impl TemplateTexts {
        /// The template whose root markup is `markup`.
        pub const fn new(markup: &'static Markup) -> Self {
            Self(markup)
        }
    }

    inventory::collect!(TemplateTexts);

    /// A template with labels, whose messages find the names of its fields in it (#1583), registered by the code of the
    /// `#[template]` macro: its root markup.
    pub struct TemplateLabels {
        pub(super) root: &'static Markup,
        pub(super) id: &'static str,
    }

    impl TemplateLabels {
        /// The template whose root markup is `root`, which `id` tells from every other of the program.
        pub const fn new(root: &'static Markup, id: &'static str) -> Self {
            Self { root, id }
        }
    }

    inventory::collect!(TemplateLabels);

    /// The choices shown by their texts (#264), registered by the code of [`choice_texts!`](crate::choice_texts), with
    /// the file and line that declare them.
    pub struct ChoiceTexts {
        pub(super) choices: &'static TextChoices,
        pub(super) location: &'static str,
    }

    impl ChoiceTexts {
        /// The choices `choices`, declared at `location`.
        pub const fn new(choices: &'static TextChoices, location: &'static str) -> Self {
            Self { choices, location }
        }
    }

    inventory::collect!(ChoiceTexts);

    /// A text the code uses (#1708), registered by [`text_key!`](crate::text_key), with the file and line that do.
    pub struct CodeText {
        pub(super) key: &'static str,
        pub(super) location: &'static str,
    }

    impl CodeText {
        /// The text `key`, used at `location`.
        pub const fn new(key: &'static str, location: &'static str) -> Self {
            Self { key, location }
        }
    }

    inventory::collect!(CodeText);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::{Element, ElementKind, TemplateInfo};

    #[test]
    fn a_template_is_named_after_its_file() {
        assert_eq!(template("templates/address.html:3:5"), "templates/address.html");
        assert_eq!(template("templates/address.html"), "templates/address.html");
        assert_eq!(template(r"C:\app\address.html:12:1"), r"C:\app\address.html");
        assert_eq!(name("templates/address.html:3:5"), "address");
        assert_eq!(name("address.html"), "address");
        assert_eq!(name(r"..\panels\date.picker.html:1:1"), "date.picker");
        assert_eq!(name(""), "");
    }

    fn path(text: &str) -> ComponentPath {
        ComponentPath::parse(text).unwrap()
    }

    fn markup(location: &'static str) -> &'static Markup {
        Box::leak(Box::new(Markup::root(&[], location)))
    }

    #[test]
    fn without_templates_a_text_is_looked_up_in_the_application_s_bundle() {
        let scope = Scope::at(2);

        assert_eq!(
            scope.candidates(&path("form:name"), "required"),
            [(None, "required".to_owned())]
        );
    }

    #[test]
    fn a_text_is_looked_up_from_the_page_s_template_down_then_in_the_application_s_bundle() {
        // A page whose template holds a form with an address panel, which holds the field `street`.
        let mut scope = Scope::default();
        scope.enter(markup("templates/order.html"));
        scope.push(false);
        scope.push(false);
        scope.enter(markup("templates/address.html"));
        scope.push(false);

        let found = scope.candidates(&path("form:address:street"), "required");
        let expected = [
            (Some("order"), "form-address-street-required"),
            (Some("order"), "required"),
            (Some("address"), "street-required"),
            (Some("address"), "required"),
            (None, "required"),
        ];
        assert_eq!(found, expected.map(|(template, key)| (template, key.to_owned())));

        scope.pop();
        scope.leave(markup("templates/address.html"));
        assert_eq!(
            scope.candidates(&path("form:address"), "title.placeholder"),
            [
                (Some("order"), "form-address-title.placeholder".to_owned()),
                (Some("order"), "title.placeholder".to_owned()),
                (None, "title.placeholder".to_owned()),
            ]
        );
    }

    #[test]
    fn the_items_of_a_repeater_are_left_out_of_the_keys() {
        let mut scope = Scope::default();
        scope.enter(markup("people.html"));
        scope.push(false);
        scope.push(true);
        scope.push(false);

        assert_eq!(
            scope.candidates(&path("people:7:name"), "label")[0],
            (Some("people"), "people-name-label".to_owned())
        );
    }

    #[test]
    fn going_down_as_an_event_does_finds_the_same_templates_as_rendering() {
        let form = markup("templates/order.html:2:1");
        let panel = markup("templates/order.html:5:3");
        let street = markup("templates/address.html:1:1");

        let mut scope = Scope::default();
        scope.down(Markup::empty(), form);
        scope.down(form, panel);
        scope.down(panel, street);
        scope.down(street, street);

        let found = scope.candidates(&path("form:address:street:3"), "label");
        assert_eq!(found[0], (Some("order"), "form-address-street-label".to_owned()));
        assert_eq!(found[2], (Some("address"), "street-label".to_owned()));
        assert_eq!(found.len(), 5);
    }

    #[test]
    fn arguments_keep_their_order_and_take_new_values() {
        let mut args = Args::new().with("name", "Ana").with("count", 3);
        args.set("name", String::from("Eva"));

        let found: Vec<(&str, &Arg)> = args.iter().collect();
        assert_eq!(found, [("name", &Arg::from("Eva")), ("count", &Arg::from(3.0))]);
    }

    #[test]
    fn languages_are_read_as_bcp_47_names() {
        assert_eq!(Language::parse("es-pa").unwrap().to_string(), "es-PA");
        assert_eq!(Language::default().to_string(), "und");
        assert_eq!(Language::parse("not a language"), None);
    }

    #[test]
    fn the_tag_of_the_forms_in_a_language_is_its_language_script_and_region() {
        let tag = |text: &str| Language::parse(text).unwrap().form_tag();
        assert_eq!(tag("es-pa"), "es-PA");
        assert_eq!(tag("ZH-hant-tw"), "zh-Hant-TW");
        assert_eq!(tag("ca-ES-valencia"), "ca-ES");
        assert_eq!(tag("es-419"), "es-419");
        assert_eq!(Language::default().form_tag(), "und");
    }

    // The bundles.

    const EN: &str = "
-brand = Bails
title = Orders of { -brand }
items =
    { $count ->
        [one] One item
       *[other] { $count } items
    }
greeting = Hello, { $name }!
email = Email
    .placeholder = you@example.com
only-english = Only in English
";

    const ES: &str = "
-brand = Bails
title = Pedidos de { -brand }
items =
    { $count ->
        [one] Un artículo
       *[other] { $count } artículos
    }
greeting = ¡Hola, { $name }!
email = Correo
    .placeholder = usted@ejemplo.com
";

    const ADDRESS_EN: &str = "
street-label = Street
label = Address
title = The address of { -brand }
";

    const ADDRESS_ES: &str = "
street-label = Calle
label = Dirección
title = La dirección de { -brand }
";

    fn texts() -> Texts {
        Texts::builder()
            .add("en", EN)
            .add("es", ES)
            .add_template("address", "en", ADDRESS_EN)
            .add_template("address", "es", ADDRESS_ES)
            .default_language("en")
            .build()
            .unwrap()
    }

    static HOME: TemplateInfo = TemplateInfo::new(
        "templates/home.html",
        &["templates/admin.html", "templates/base.html"],
        &[],
    );
    static HOME_MENU: Markup = Markup::new(
        "menu",
        Element::new("nav", &[], ElementKind::Normal),
        &[],
        "templates/base.html:3:1",
    )
    .of(&HOME);
    static HOME_BODY: [Node; 1] = [Node::Child(&HOME_MENU)];
    static HOME_ROOT: Markup = Markup::root(&HOME_BODY, "templates/home.html").of(&HOME);

    #[test]
    fn a_template_that_extends_layouts_looks_its_texts_up_in_theirs_after_its_own() {
        let expected = [
            (Some("home"), "menu-title"),
            (Some("home"), "title"),
            (Some("admin"), "menu-title"),
            (Some("admin"), "title"),
            (Some("base"), "menu-title"),
            (Some("base"), "title"),
            (None, "title"),
        ]
        .map(|(template, key)| (template, key.to_owned()));
        let mut scope = Scope::default();
        scope.enter(&HOME_ROOT);
        scope.push(false);

        assert_eq!(scope.candidates(&path("menu"), "title"), expected);

        scope.pop();
        scope.leave(&HOME_ROOT);
        assert!(scope.owners.is_empty());

        // An event goes down to the layout's menu: it belongs to the page's template.
        scope.down(Markup::empty(), &HOME_MENU);
        assert_eq!(scope.candidates(&path("menu"), "title"), expected);
    }

    fn lang(text: &str) -> Language {
        Language::parse(text).unwrap()
    }

    /// The scope of a component inside the panel `address`, at `form:address:street`.
    fn in_panel() -> Scope {
        let mut scope = Scope::default();
        scope.enter(markup("templates/order.html"));
        scope.push(false);
        scope.push(false);
        scope.enter(markup("templates/address.html"));
        scope.push(false);
        scope
    }

    fn text(texts: &Texts, language: &str, key: &str, args: Option<&Args>) -> Result<String> {
        text_in(texts, language, language, key, args)
    }

    /// The text `key` in `language`, its numbers and dates written in `locale` (#244).
    fn text_in(texts: &Texts, language: &str, locale: &str, key: &str, args: Option<&Args>) -> Result<String> {
        texts.find(
            &lang(language),
            &lang(locale),
            &Scope::at(0),
            &ComponentPath::root(),
            key,
            args,
        )
    }

    #[test]
    fn a_text_is_found_in_the_request_s_language() {
        let texts = texts();

        assert_eq!(text(&texts, "en", "title", None).unwrap(), "Orders of Bails");
        assert_eq!(text(&texts, "es", "title", None).unwrap(), "Pedidos de Bails");
        assert_eq!(
            text(&texts, "es", "email.placeholder", None).unwrap(),
            "usted@ejemplo.com"
        );
    }

    #[test]
    fn a_text_missing_in_a_language_comes_from_the_default_one() {
        let texts = texts();

        assert_eq!(text(&texts, "es", "only-english", None).unwrap(), "Only in English");
        assert_eq!(text(&texts, "fr", "title", None).unwrap(), "Orders of Bails");
    }

    #[test]
    fn arguments_fill_placeables_and_choose_plural_forms() {
        let texts = texts();
        let items =
            |language: &str, count: u32| text(&texts, language, "items", Some(&Args::new().with("count", count)));

        assert_eq!(items("en", 1).unwrap(), "One item");
        assert_eq!(items("en", 3).unwrap(), "3 items");
        assert_eq!(items("es", 1).unwrap(), "Un artículo");
        assert_eq!(items("es", 0).unwrap(), "0 artículos");
        let greeting = text(&texts, "es", "greeting", Some(&Args::new().with("name", "Ana"))).unwrap();
        assert_eq!(greeting, "¡Hola, Ana!", "placeables are not wrapped in isolation marks");
    }

    #[test]
    fn a_missing_text_shows_its_key_when_the_texts_say_so() {
        let built = |show| {
            let texts = Texts::builder().add("en", "title = Orders\ncount = { $n } orders");
            texts.show_missing_keys(show).build().unwrap()
        };
        assert!(text(&built(false), "en", "hint", None).is_err());

        let texts = built(true);
        assert_eq!(text(&texts, "en", "title", None).unwrap(), "Orders");
        assert_eq!(text(&texts, "en", "hint.label", None).unwrap(), "hint.label");
        assert!(text(&texts, "en", "<b>", None).is_err(), "it is not a key");
        assert!(text(&texts, "en", "count", None).is_err(), "it cannot be formatted");
        assert!(!texts.is_first_miss(&lang("en"), "hint.label"), "it was logged");
        assert!(texts.is_first_miss(&lang("es"), "hint.label"));
        for made in 0..2 * MISSING_LOGGED {
            texts.is_first_miss(&lang("en"), &format!("made-{made}"));
        }
        assert_eq!(texts.shown_missing.lock().unwrap().len(), MISSING_LOGGED);
        let again = Arc::clone(texts.recipe.as_ref().unwrap())
            .read(Loaded::default())
            .unwrap();
        assert_eq!(text(&again, "en", "hint", None).unwrap(), "hint", "read again");
    }

    #[test]
    fn a_missing_argument_is_an_error() {
        let error = text(&texts(), "en", "greeting", None).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(
            error.message().starts_with("cannot format the text `greeting`: "),
            "{error}"
        );
    }

    #[test]
    fn a_template_s_texts_come_before_the_application_s_and_can_refer_to_its_terms() {
        let texts = texts();
        let path = path("form:address:street");

        let street = texts
            .find(&lang("es"), &lang("es"), &in_panel(), &path, "label", None)
            .unwrap();
        assert_eq!(street, "Calle");
        let title = texts
            .find(&lang("en"), &lang("en"), &in_panel(), &path, "title", None)
            .unwrap();
        assert_eq!(title, "The address of Bails");
        let greeting = texts.find(
            &lang("es"),
            &lang("es"),
            &in_panel(),
            &path,
            "greeting",
            Some(&Args::new().with("name", "Eva")),
        );
        assert_eq!(greeting.unwrap(), "¡Hola, Eva!", "the application's text");
        assert_eq!(
            text(&texts, "en", "title", None).unwrap(),
            "Orders of Bails",
            "a template's texts are its own"
        );
        let error = text(&texts, "en", "street-label", None).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal);
    }

    #[test]
    fn a_missing_text_names_the_keys_looked_for() {
        let error = texts()
            .find(
                &lang("es"),
                &lang("es"),
                &in_panel(),
                &path("form:address:street"),
                "hint",
                None,
            )
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert_eq!(
            error.message(),
            "no text `hint` for the component at `form:address:street` in es or en; looked for \
             `form-address-street-hint` in `order`, `hint` in `order`, `street-hint` in `address`, `hint` in \
             `address`, `hint` in the application's texts"
        );
    }

    #[test]
    fn a_key_is_a_fluent_identifier_with_an_attribute() {
        assert!(is_key("title"));
        assert!(is_key("form-name_2.placeholder"));
        for bad in ["", "2nd", "-brand", "title.", ".placeholder", "a.b.c", "na me"] {
            assert!(!is_key(bad), "{bad}");
        }
        let error = text(&texts(), "en", "-brand", None).unwrap_err();
        assert!(error.message().contains("is not the key of a text"), "{error}");
    }

    #[test]
    fn the_default_texts_have_no_language_and_no_texts() {
        let texts = Texts::default();

        assert_eq!(texts.default_language(), None);
        assert_eq!(texts.negotiate("es"), Language::default());
        let error = texts
            .find(
                &Language::default(),
                &Language::default(),
                &Scope::at(0),
                &ComponentPath::root(),
                "title",
                None,
            )
            .unwrap_err();
        assert_eq!(
            error.message(),
            "no text `title` for the component at `` in und; looked for `title` in the application's texts"
        );
    }

    #[test]
    fn the_default_language_comes_first() {
        let texts = Texts::builder()
            .add("es", "a = a")
            .add("en", "a = a")
            .add("fr", "a = a")
            .default_language("fr")
            .build()
            .unwrap();

        let languages: Vec<String> = texts.languages().map(ToString::to_string).collect();
        assert_eq!(languages, ["fr", "es", "en"]);
        assert_eq!(texts.default_language(), Some(&lang("fr")));
        let one = Texts::builder().add("es-pa", "a = a").build().unwrap();
        assert_eq!(
            one.default_language(),
            Some(&lang("es-PA")),
            "one language is the default"
        );
    }

    #[test]
    fn the_request_s_language_is_negotiated_from_accept_language() {
        let texts = Texts::builder()
            .add("en", "a = a")
            .add("es", "a = a")
            .add("pt-BR", "a = a")
            .default_language("en")
            .build()
            .unwrap();
        let negotiate = |header: &str| texts.negotiate(header).to_string();

        assert_eq!(negotiate("es"), "es");
        assert_eq!(negotiate("es-PA,es;q=0.9,en;q=0.5"), "es");
        assert_eq!(negotiate("fr-FR, de;q=0.8"), "en", "no match: the default");
        assert_eq!(negotiate("fr;q=0.9, es;q=0.4, en;q=0.5"), "en", "by weight");
        assert_eq!(negotiate("pt"), "pt-BR");
        assert_eq!(negotiate("es;q=0, pt-BR"), "pt-BR", "weighed 0: not accepted");
        assert_eq!(negotiate(""), "en");
        assert_eq!(negotiate("*"), "en");
        assert_eq!(negotiate("not a language, es"), "es");
    }

    #[test]
    fn accept_language_is_read_by_weight_then_order() {
        let found: Vec<String> = accepted("de;q=0.5, fr, es-PA;q=0.9, en;Q=0.5, it;q=x, *;q=0.1, nl;q=0")
            .iter()
            .map(ToString::to_string)
            .collect();

        assert_eq!(found, ["fr", "es-PA", "de", "en"]);
    }

    #[test]
    fn the_check_finds_the_keys_a_language_lacks() {
        let error = texts().check().unwrap_err();

        assert_eq!(
            error.message(),
            "the languages have different texts:\nes lacks, of the application's texts: `only-english`"
        );

        let texts = Texts::builder()
            .add("en", "a = A\nb = B\n    .title = T")
            .add("es", "a = A\nb =\n    .title = T\nc = C")
            .add_template("panel", "en", "x = X")
            .default_language("en")
            .build()
            .unwrap();
        assert_eq!(
            texts.check().unwrap_err().message(),
            "the languages have different texts:\n\
             en lacks, of the application's texts: `c`\n\
             es lacks, of the application's texts: `b`\n\
             es lacks, of the texts of `panel`: `x`"
        );
        assert!(
            Texts::builder()
                .add("en", EN)
                .add("de", EN)
                .default_language("en")
                .build()
                .unwrap()
                .check()
                .is_ok()
        );
        assert!(Texts::default().check().is_ok());
    }

    #[test]
    fn every_problem_of_the_sources_is_reported_at_once() {
        let error = Texts::builder()
            .add("en", "a = A\nb = { $x\n")
            .add("en", "a = Again\n-t = T\n-t = U")
            .add("es", "a = A")
            .add("not a language", "a = A")
            .add_template("panel", "es", "a = A\na = B")
            .build()
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        let message = error.message();
        assert!(message.starts_with("cannot read the texts:\n"), "{message}");
        for problem in [
            "the texts added in not a language: `not a language` is not a language",
            "there are texts in several languages, and no default language",
            "the texts added in en, line 3, column 1: ",
            "the texts of `panel` added in es: `a` is defined twice",
        ] {
            assert!(message.contains(problem), "{problem} in {message}");
        }
        let twice = Texts::builder()
            .add("en", "a = A\n-t = T")
            .add("en", "a = Again\n-t = T")
            .build()
            .unwrap_err();
        assert!(
            twice.message().contains("the texts added in en: `a` is defined twice"),
            "{twice}"
        );
        assert!(
            twice.message().contains("the texts added in en: `t` is defined twice"),
            "{twice}"
        );
    }

    #[test]
    fn a_message_and_a_term_cannot_share_a_name() {
        let same = Texts::builder()
            .add("en", "brand = B\n-brand = Bails")
            .build()
            .unwrap_err();
        assert!(
            same.message()
                .ends_with("`brand` is defined twice, as a message or a term"),
            "{same}"
        );

        let hidden = Texts::builder()
            .add("en", "-brand = Bails\ntitle = T")
            .add_template("panel", "en", "brand = { -brand }\ntitle = Panel")
            .build()
            .unwrap_err();
        assert!(
            hidden.message().ends_with(
                "the texts of `panel` added in en: `brand` would hide the application's `-brand`: a message and a \
                 term cannot share a name"
            ),
            "{hidden}"
        );
    }

    #[test]
    fn the_default_language_must_have_texts() {
        let unknown = Texts::builder()
            .add("en", "a = A")
            .default_language("fr")
            .build()
            .unwrap_err();
        assert!(
            unknown.message().ends_with("the default language, fr, has no texts"),
            "{unknown}"
        );

        let bad = Texts::builder()
            .add("en", "a = A")
            .default_language("?")
            .build()
            .unwrap_err();
        assert!(
            bad.message().ends_with("the default language, `?`, is not a language"),
            "{bad}"
        );
    }

    #[test]
    fn a_line_and_column_count_characters() {
        assert_eq!(line_column("ab\ncñd", 6), (2, 3));
        assert_eq!(line_column("ab", 0), (1, 1));
        assert_eq!(line_column("añ", 2), (1, 2), "inside a character");
        assert_eq!(line_column("ab", 99), (1, 3));
    }

    // The texts the templates use.

    static FORM_BODY: [Node; 2] = [
        Node::Message(Message::new("intro", "templates/order.html:2:20")),
        Node::Text(" "),
    ];
    static FORM: Markup = Markup::new(
        "form",
        Element::new("form", &[], ElementKind::Normal),
        &FORM_BODY,
        "templates/order.html:2:1",
    );
    static ORDER_BODY: [Node; 4] = [
        Node::Message(Message::new("title", "templates/order.html:1:5")),
        Node::Child(&FORM),
        Node::Message(Message::new("hint", "templates/order.html:3:1")),
        Node::Message(Message::new("hint", "templates/order.html:3:1")),
    ];
    static ORDER: Markup = Markup::root(&ORDER_BODY, "templates/order.html");
    static EMPTY_BODY: [Node; 1] = [Node::Text("<p>Nothing</p>")];
    static NOTHING: Markup = Markup::root(&EMPTY_BODY, "templates/nothing.html");

    #[test]
    fn the_messages_of_a_template_are_found_with_the_path_to_their_component() {
        let mut found = Vec::new();
        messages(&ORDER, &mut Vec::new(), &mut found);

        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|(prefix, message)| (prefix.as_str(), message.key()))
            .collect();
        assert_eq!(found, [("", "title"), ("form", "intro"), ("", "hint"), ("", "hint")]);
    }

    #[test]
    fn the_check_finds_the_texts_a_template_uses_that_are_missing() {
        let texts = Texts::builder()
            .add("en", "title = Orders")
            .add("es", "other = Otro")
            .add_template("order", "en", "form-intro = Fill it in")
            .add_template("order", "es", "intro = Llénelo")
            .default_language("en")
            .build()
            .unwrap();

        assert_eq!(
            texts.missing([&ORDER, &NOTHING].into_iter()).0,
            [
                "templates/order.html:1:5 uses the text `title`, missing in es; looked for `title` in `order`, \
                 `title` in the application's texts",
                "templates/order.html:3:1 uses the text `hint`, missing in en, es; looked for `hint` in `order`, \
                 `hint` in the application's texts",
            ],
            "found in the template's bundle after the path or alone, or in the application's; each use once"
        );
        let none = Texts::default().missing([&ORDER].into_iter()).0;
        assert_eq!(none.len(), 3);
        assert_eq!(
            none[1],
            "templates/order.html:2:20 uses the text `intro`, and there are no texts; looked for `form-intro` in \
             `order`, `intro` in `order`, `intro` in the application's texts"
        );
        assert!(texts.missing([&NOTHING].into_iter()).0.is_empty());
    }

    #[test]
    fn the_check_finds_an_argument_a_language_or_a_template_does_not_give() {
        let texts = |en: &str, es: &str| {
            Texts::builder()
                .add("en", en)
                .add("es", es)
                .add_template("order", "en", "intro = Fill it in\nhint = A name")
                .add_template("order", "es", "intro = Llénelo\nhint = Un nombre")
                .default_language("en")
                .build()
                .unwrap()
        };
        let uneven = |en: &str, es: &str| texts(en, es).problems().uneven;
        assert_eq!(
            uneven(
                "title = Rooms of { $owner }\nmail = { $a }\n    .hint = { $b } { $c }",
                "title = Salas\nmail = { $a }\n    .hint = { $c } { $d }",
            ),
            [
                "`mail.hint`, of the application's texts, takes `b` in en and not in es, `d` in es and not in en",
                "`title`, of the application's texts, takes `owner` in en and not in es",
            ]
        );
        // In another order, in a selector or a function, or in one that says it has no use for it.
        assert_eq!(
            uneven(
                "title = { $a } { NUMBER($b) }",
                "title =\n    { $b ->\n        [one] { $a }\n       *[other] x\n    }"
            ),
            [""; 0]
        );
        assert_eq!(
            uneven("title = { $a }", "title =\n    { $a ->\n       *[other] x\n    }"),
            [""; 0]
        );
        // Every message of a validation is given its field's label and input.
        assert_eq!(
            uneven("taken = { $label } is taken: { $input }", "taken = Ya existe"),
            [""; 0]
        );
        // One that a language lacks is told once, as lacking.
        assert_eq!(uneven("title = { $a }", "other = x"), [""; 0]);

        // The template gives none, whatever the languages agree on.
        let both = texts("title = Rooms of { $owner }", "title = Salas de { $owner }");
        assert_eq!(
            both.missing([&ORDER].into_iter()).2,
            [
                "templates/order.html:1:5: the text `title` in en takes `owner`",
                "templates/order.html:1:5: the text `title` in es takes `owner`",
            ]
        );
    }

    /// The texts of #244's tests: numbers and dates in four languages.
    fn formats() -> Texts {
        let ftl = |items: &str, total: &str, due: &str| {
            format!(
                "items = {items}\nplain = #{{ $count }}\ntotal = {total}\nprice = {{ NUMBER($price, style: \"currency\", \
                 currency: \"EUR\") }}\ndue = {due}\nday = {{ $day }}\nwhen = {{ $when }}\nat = {{ DATETIME($when, \
                 timeStyle: \"short\") }}\nshare = {{ NUMBER($share, style: \"percent\") }}\nscore = {{ NUMBER($n, \
                 minimumFractionDigits: 1) ->\n [one] one\n *[other] {{ NUMBER($n, minimumFractionDigits: 1) }}\n}}\n\
                 rank = {{ NUMBER($n, type: \"ordinal\") ->\n [one] {{ $n }}st\n [two] {{ $n }}nd\n [few] {{ $n }}rd\n *[other] {{ $n }}th\n}}\n\
                 amount = {{ $total ->\n [one] one\n *[other] {{ $total }}\n}}\n"
            )
        };
        Texts::builder()
            .add(
                "en",
                ftl(
                    "{ NUMBER($count) } items",
                    "Total: { $total }",
                    "Due on { DATETIME($day, dateStyle: \"long\") }",
                ),
            )
            .add(
                "es",
                ftl(
                    "{ NUMBER($count) } artículos",
                    "Total: { $total }",
                    "Vence el { DATETIME($day, dateStyle: \"long\") }",
                ),
            )
            .add(
                "fr",
                ftl(
                    "{ NUMBER($count) } articles",
                    "Total : { $total }",
                    "Échéance le { DATETIME($day, dateStyle: \"long\") }",
                ),
            )
            .add(
                "de",
                ftl(
                    "{ NUMBER($count) } Artikel",
                    "Summe: { $total }",
                    "Fällig am { DATETIME($day, dateStyle: \"long\") }",
                ),
            )
            .default_language("en")
            .build()
            .unwrap()
    }

    #[cfg(feature = "formats")]
    #[test]
    fn number_and_datetime_write_in_the_locale_and_plain_numbers_stay_as_they_were() {
        let texts = formats();
        let args = Args::new()
            .with("count", 1234)
            .with("total", Arg::decimal("1234.50").unwrap())
            .with("price", 1234.5)
            .with("day", Arg::date(2026, 12, 31).unwrap())
            .with("when", Arg::date_time(2026, 12, 31, 14, 30, 0).unwrap())
            .with("share", 0.25);
        let all = |language: &str, locale: &str| -> Vec<String> {
            ["items", "plain", "total", "price", "due", "day", "when", "at", "share"]
                .into_iter()
                .map(|key| text_in(&texts, language, locale, key, Some(&args)).unwrap())
                .collect()
        };

        assert_eq!(
            all("en", "en"),
            [
                "1,234 items",
                "#1234",
                "Total: 1,234.50",
                "€1,234.50",
                "Due on December 31, 2026",
                "12/31/2026",
                "12/31/2026, 2:30\u{202f}PM",
                "2:30\u{202f}PM",
                "25%"
            ]
        );
        assert_eq!(
            all("es", "es"),
            [
                "1234 artículos",
                "#1234",
                "Total: 1234,50",
                "1234,50\u{a0}€",
                "Vence el 31 de diciembre de 2026",
                "31/12/2026",
                "31/12/2026, 14:30",
                "14:30",
                "25\u{a0}%"
            ]
        );
        assert_eq!(
            all("es", "es-PA"),
            [
                "1,234 artículos",
                "#1234",
                "Total: 1,234.50",
                "€1,234.50",
                "Vence el 31 de diciembre de 2026",
                "12/31/2026",
                "12/31/2026, 2:30\u{202f}p.\u{202f}m.",
                "2:30\u{202f}p.\u{202f}m.",
                "25%"
            ]
        );
        assert_eq!(
            all("fr", "fr"),
            [
                "1\u{202f}234 articles",
                "#1234",
                "Total : 1\u{202f}234,50",
                "1\u{202f}234,50\u{a0}€",
                "Échéance le 31 décembre 2026",
                "31/12/2026",
                "31/12/2026 14:30",
                "14:30",
                "25\u{a0}%"
            ]
        );
        assert_eq!(
            all("de", "de"),
            [
                "1.234 Artikel",
                "#1234",
                "Summe: 1.234,50",
                "1.234,50\u{a0}€",
                "Fällig am 31. Dezember 2026",
                "31.12.2026",
                "31.12.2026, 14:30",
                "14:30",
                "25\u{a0}%"
            ]
        );
    }

    #[test]
    fn number_s_options_choose_the_plural_form_and_a_decimal_takes_the_default_one() {
        let texts = formats();
        let text = |key: &str, args: Args| text_in(&texts, "en", "en", key, Some(&args)).unwrap();

        assert_eq!(
            text("score", Args::new().with("n", 2)),
            if cfg!(feature = "formats") { "2.0" } else { "2" }
        );
        assert_eq!(
            text("score", Args::new().with("n", 1)),
            if cfg!(feature = "formats") { "1.0" } else { "1" },
            "1.0 is `other` in English, as 1 with a digit after the point"
        );
        assert_eq!(text("rank", Args::new().with("n", 2)), "2nd");
        assert_eq!(text("rank", Args::new().with("n", 23)), "23rd");
        assert_eq!(text("rank", Args::new().with("n", 21)), "21st");
        assert_eq!(text("rank", Args::new().with("n", 11)), "11th");
        assert_eq!(
            text("amount", Args::new().with("total", Arg::decimal("1").unwrap())),
            "1",
            "a decimal chooses no plural form: the default variant"
        );
    }

    #[test]
    fn a_function_bails_has_not_or_an_option_that_is_not_one_is_a_problem_of_the_texts() {
        let problems = |ftl: &str| {
            Texts::builder()
                .add("en", ftl)
                .build()
                .map(|_| String::new())
                .unwrap_or_else(|error| error.message().to_owned())
        };

        assert_eq!(
            problems("ok = { NUMBER($a, minimumFractionDigits: 2) } { DATETIME($b, dateStyle: \"short\") }"),
            ""
        );
        let unknown = problems("price = { NUMBER($a, minimumFractionDigit: 2) }");
        assert!(
            unknown.contains("en: `price`: `NUMBER`: `NUMBER` has no option `minimumFractionDigit`"),
            "{unknown}"
        );
        assert!(problems("x = { UPPER($a) }").contains("`UPPER` is not a function of Bails' texts"));
        assert!(problems("x = { DATETIME($a, timeStyle: \"long\") }").contains("names a time zone"));
        assert!(problems("x = { DATETIME(5) }").contains("`DATETIME` is given a number, not a date"));
        assert!(problems("x = { NUMBER(\"5\") }").contains("`NUMBER` is given a text"));
        assert!(problems("x = { NUMBER($a, $b) }").contains("`NUMBER` takes one value, and is given 2"));
        assert!(
            problems("x = { NUMBER($a, style: \"currency\") }").contains("needs a `currency`"),
            "checked together"
        );
        assert!(
            problems("x = Total\n    .title = { $n ->\n        [one] { NUMBER($n, useGrouping: \"no\") }\n       *[other] x\n    }")
                .contains("`x`: `NUMBER`: `useGrouping` is \"no\""),
            "in attributes and variants too"
        );
        assert!(problems("-brand = { NUMBER($a, style: \"money\") }").contains("`-brand`: `NUMBER`"));
    }

    #[test]
    fn a_value_number_or_datetime_cannot_write_fails_the_text() {
        let texts = Texts::builder()
            .add(
                "en",
                "n = { NUMBER($a) }\nd = { DATETIME($a) }\nt = { DATETIME($a, timeStyle: \"short\") }",
            )
            .build()
            .unwrap();
        let error = |key: &str, args: Args| {
            text_in(&texts, "en", "en", key, Some(&args))
                .unwrap_err()
                .message()
                .to_owned()
        };

        assert!(error("n", Args::new().with("a", "many")).contains("`NUMBER`: its value is not a number"));
        assert!(error("d", Args::new().with("a", 5)).contains("`DATETIME`: its value is not a date"));
        assert!(error("n", Args::new()).contains("Unknown variable: $a"));
        assert!(
            error("t", Args::new().with("a", Arg::date(2026, 12, 31).unwrap())).contains("a date has no time"),
            "a date has no time to show"
        );
        assert!(
            text_in(
                &texts,
                "en",
                "en",
                "t",
                Some(&Args::new().with("a", Arg::date_time(2026, 1, 1, 9, 5, 0).unwrap()))
            )
            .is_ok()
        );
    }

    #[test]
    fn decimals_and_dates_are_kept_exact_in_a_page_s_state() {
        let args = Args::new()
            .with("name", "Eva")
            .with("count", 3)
            .with("total", Arg::decimal("12345678901234567890.123456789").unwrap())
            .with("day", Arg::date(2026, 12, 31).unwrap())
            .with("when", Arg::date_time(2026, 12, 31, 14, 30, 5).unwrap());

        let bytes = postcard::to_allocvec(&args).unwrap();
        assert_eq!(postcard::from_bytes::<Args>(&bytes).unwrap(), args);
        let json = serde_json::to_string(&args).unwrap();
        assert!(json.contains("\"12345678901234567890.123456789\""), "{json}");
        assert_eq!(serde_json::from_str::<Args>(&json).unwrap(), args);

        assert!(Arg::decimal("1e3").is_none());
        assert!(Arg::date(2026, 2, 29).is_none());
        assert!(Arg::date_time(2026, 12, 31, 14, 60, 0).is_none());
    }

    #[cfg(all(feature = "chrono", feature = "decimal"))]
    #[test]
    fn a_rust_decimal_and_chrono_s_dates_are_arguments() {
        use chrono::{NaiveDate, NaiveDateTime};
        let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let when: NaiveDateTime = day.and_hms_nano_opt(14, 30, 5, 250_000_000).unwrap();

        assert_eq!(Arg::from(day), Arg::date(2026, 12, 31).unwrap());
        assert_eq!(
            Arg::from(rust_decimal::Decimal::new(12_350, 2)),
            Arg::decimal("123.50").unwrap()
        );
        assert_eq!(
            Arg::from(when),
            Arg(ArgValue::Moment("2026-12-31T14:30:05.25".to_owned()))
        );
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn a_moment_is_an_argument_in_utc_until_a_field_writes_it() {
        use chrono::{DateTime, Utc};
        let args = |moment: DateTime<Utc>| {
            Args::new()
                .with("at", moment)
                .with("inner", Text::new("inner").with("at", moment))
        };
        let moment: DateTime<Utc> = "2026-12-31T15:30:00+01:00".parse().unwrap();
        let mut written = args(moment);
        assert_eq!(
            written.args[0].1,
            Arg(ArgValue::Instant("2026-12-31T14:30:00Z".to_owned()))
        );

        written.write_moments(&|at| at.naive_utc().into());
        let naive = moment.naive_utc();
        assert_eq!(
            written,
            Args::new()
                .with("at", naive)
                .with("inner", Text::new("inner").with("at", naive))
        );

        let mut far = args(DateTime::<Utc>::MAX_UTC);
        far.write_moments(&|_| unreachable!());
        assert_eq!(far, args(DateTime::<Utc>::MAX_UTC));
    }

    #[cfg(all(feature = "chrono", feature = "formats"))]
    #[test]
    fn a_moment_in_a_zone_is_written_in_the_locale() {
        use chrono::{FixedOffset, TimeZone, Utc};
        let texts = Texts::builder()
            .add("es", "at = { $at }\nday = { DATETIME($at, dateStyle: \"long\") }")
            .build()
            .unwrap();
        let moment = Utc.with_ymd_and_hms(2027, 1, 1, 2, 30, 0).unwrap();
        let args = Args::new().with("at", Arg::in_zone(moment, &FixedOffset::west_opt(5 * 3600).unwrap()));
        let read = |key: &str| texts.text_in(&lang("es-ES"), key, &args).unwrap();
        assert_eq!(read("at"), "31/12/2026, 21:30");
        assert_eq!(read("day"), "31 de diciembre de 2026");
    }

    #[test]
    fn the_locale_is_the_language_with_the_region_chosen_or_asked_for() {
        let locale = |language: &str, chosen: Option<&str>, accept: &str| {
            lang(language).locale(chosen.map(lang).as_ref(), accept).to_string()
        };

        assert_eq!(locale("es", None, "es-PA,es;q=0.9,en;q=0.5"), "es-PA");
        assert_eq!(
            locale("es", None, "en-US, es-MX;q=0.5, es-AR;q=0.8"),
            "es-AR",
            "by weight"
        );
        assert_eq!(locale("es", None, "es, en-US"), "es", "no region for Spanish");
        assert_eq!(locale("es", Some("es-PA"), "es-ES"), "es-PA", "the user's choice first");
        assert_eq!(locale("es", Some("es"), "es-MX"), "es-MX");
        assert_eq!(
            locale("es", Some("fr-CA"), "es-CO"),
            "es-CO",
            "a choice of another language"
        );
        assert_eq!(
            locale("pt-BR", None, "pt-PT"),
            "pt-BR",
            "a language with a region keeps it"
        );
        assert_eq!(locale("en", None, ""), "en");
        assert_eq!(locale("und", None, "es-PA"), "und", "an application without texts");
    }
}
