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
//! # The page's `<html lang>`
//!
//! A page speaks its request's language, so its template cannot say which in `<html lang>`. In an application with
//! texts, Bails writes it (#252): a page whose `<html>` has no `lang` gets the request's language, one of the
//! application's, and `dir="rtl"` too for a language written right to left ([`Language::is_right_to_left`]), unless
//! the tag has a `dir`. A template that writes its own `lang`, as a page that speaks one language only, keeps it; an
//! application without texts gets none. When a handler changes the language, the page renders anew, by Ajax too, so its
//! `lang` follows.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use fluent_syntax::ast;
use serde::{Deserialize, Serialize};
use unic_langid::{CharacterDirection, LanguageIdentifier};

use crate::markup::{Element, HeadPart, Message, Node};
use crate::reread::{Refused, Stamp, confined, stamp};
use crate::{ComponentPath, Error, ErrorKind, Markup, Result};

mod reload;

pub(crate) use reload::Shelf;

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
    /// The files read from the recipe's directories, each with its time and size as they were just before it was read.
    files: Files,
}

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
    files: BTreeMap::new(),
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

    /// The application's language that `language` matches, `es` for `es-PA` too; `None` when it speaks none such.
    pub fn speaks(&self, language: &Language) -> Option<Language> {
        let available: Vec<&LanguageIdentifier> = self.languages.iter().map(|bundles| &bundles.language.0).collect();
        negotiate_languages(&[&language.0], &available, None, NegotiationStrategy::Lookup)
            .first()
            .map(|found| Language((**found).clone()))
    }

    /// Checks that every language has the same keys, in the application's bundle and in each template's, and that
    /// every language has each text a template uses with `<bails:message>` or a `bails:message-…` attribute (#242): an error that names the keys each
    /// language lacks, and in which bundle, and the texts missing where a template uses them. Meant for a test of
    /// the application:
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
        for name in names {
            let all: BTreeSet<&String> = self
                .languages
                .iter()
                .flat_map(|bundles| bundles.keys(name, &no_keys))
                .collect();
            for bundles in &self.languages {
                let own = bundles.keys(name, &no_keys);
                let missing: Vec<String> = all
                    .iter()
                    .filter(|key| !own.contains(key.as_str()))
                    .map(|key| format!("`{key}`"))
                    .collect();
                if !missing.is_empty() {
                    let bundle = match name {
                        None => "the application's texts".to_owned(),
                        Some(name) => format!("the texts of `{name}`"),
                    };
                    different.push(format!(
                        "{} lacks, of {bundle}: {}",
                        bundles.language,
                        missing.join(", ")
                    ));
                }
            }
        }
        let missing = self.missing(
            inventory::iter::<private::TemplateTexts>
                .into_iter()
                .map(|texts| texts.0),
        );
        Problems { different, missing }
    }

    /// The texts `templates` use that some language lacks, one line each, by template and in the order of each
    /// template.
    fn missing(&self, templates: impl Iterator<Item = &'static Markup>) -> Vec<String> {
        let mut templates: Vec<&'static Markup> = templates.collect();
        templates.sort_by_key(|markup| markup.location());
        let mut found = Vec::new();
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
        found
    }

    /// The text `key` for the component at `path`, in `language`, with `args`; `scope` holds the templates the
    /// component sits in. An error of kind [`Internal`](crate::ErrorKind::Internal) when there is no such text, or
    /// it cannot be formatted with `args`.
    pub(crate) fn find(
        &self,
        language: &Language,
        scope: &Scope,
        path: &ComponentPath,
        key: &str,
        args: Option<&Args>,
    ) -> Result<String> {
        if let Some(text) = self.try_find(language, scope, path, key, args)? {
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
        Err(Error::new(
            ErrorKind::Internal,
            format!(
                "no text `{key}` for the component at `{path}` in {languages}; looked for {}",
                tried.join(", ")
            ),
        ))
    }

    /// The text `key` for the component at `path`, as [`find`](Self::find) looks it up; `None` when there is no such
    /// text, and an error of kind [`Internal`](crate::ErrorKind::Internal) when `key` is not a key or the text cannot
    /// be formatted with `args`. The forms (#9) fall back to their default messages with it.
    pub(crate) fn try_find(
        &self,
        language: &Language,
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
        let candidates = scope.candidates(path, key);
        let requested = self.languages.iter().position(|bundles| bundles.language == *language);
        let order = requested.into_iter().chain((requested != Some(0)).then_some(0));
        for bundles in order.filter_map(|index| self.languages.get(index)) {
            for (template, key) in &candidates {
                let bundle = match template {
                    Some(name) => bundles.templates.get(*name),
                    None => Some(&bundles.application),
                };
                if let Some(text) = bundle.map(|bundle| bundle.format(key, args)).transpose()?.flatten() {
                    return Ok(Some(text));
                }
            }
        }
        Ok(None)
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
}

impl Problems {
    /// The problems of these that `before` did not have.
    pub(crate) fn since(self, before: &Problems) -> Problems {
        Problems {
            different: self
                .different
                .into_iter()
                .filter(|line| !before.different.contains(line))
                .collect(),
            missing: self
                .missing
                .into_iter()
                .filter(|line| !before.missing.contains(line))
                .collect(),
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
        if report.is_empty() {
            Ok(())
        } else {
            Err(Error::new(ErrorKind::Internal, format!("{intro}{}", report.join("\n"))))
        }
    }
}

impl Bundles {
    /// The keys of the application's bundle (`None`) or of the template `name`'s; `none` when there is no such
    /// bundle.
    fn keys<'a>(&'a self, name: Option<&str>, none: &'a BTreeSet<String>) -> &'a BTreeSet<String> {
        match name {
            None => &self.application.keys,
            Some(name) => self.templates.get(name).map_or(none, |bundle| &bundle.keys),
        }
    }
}

impl Bundle {
    /// A bundle of `language` with the messages of `inherited`, under the messages of `own`; the problems it finds,
    /// a message defined twice in `own`, go to `problems`.
    fn new(
        language: &Language,
        inherited: &[Arc<FluentResource>],
        own: &[(Arc<FluentResource>, &str)],
        problems: &mut Vec<String>,
    ) -> Self {
        let mut fluent = FluentBundle::new_concurrent(vec![language.0.clone()]);
        fluent.set_use_isolating(false);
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
        for (resource, origin) in own {
            for entry in resource.entries() {
                let Some((name, id)) = entry_name(entry) else {
                    continue;
                };
                if let ast::Entry::Message(message) = entry {
                    if message.value.is_some() {
                        keys.insert(name.to_owned());
                    }
                    for attribute in &message.attributes {
                        keys.insert(format!("{name}.{}", attribute.id.name));
                    }
                }
                if !own_names.insert(name) {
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
        Self { fluent, keys }
    }

    /// The text `key`, formatted with `args`; `None` when the bundle's own sources do not have it.
    fn format(&self, key: &str, args: Option<&Args>) -> Result<Option<String>> {
        if !self.keys.contains(key) {
            return Ok(None);
        }
        let (id, attribute) = key
            .split_once('.')
            .map_or((key, None), |(id, attribute)| (id, Some(attribute)));
        let Some(message) = self.fluent.get_message(id) else {
            return Ok(None);
        };
        let pattern = match attribute {
            Some(attribute) => message.get_attribute(attribute).map(|attribute| attribute.value()),
            None => message.value(),
        };
        let Some(pattern) = pattern else {
            return Ok(None);
        };
        let args = args.map(Args::to_fluent);
        let mut errors = Vec::new();
        let text = self.fluent.format_pattern(pattern, args.as_ref(), &mut errors);
        if errors.is_empty() {
            Ok(Some(text.into_owned()))
        } else {
            let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
            Err(Error::new(
                ErrorKind::Internal,
                format!("cannot format the text `{key}`: {}", errors.join("; ")),
            ))
        }
    }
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
    steps: Vec<Step>,
}

/// A source the builder was given, or a directory of sources.
enum Step {
    Source(Source),
    Dir(PathBuf),
}

/// A Fluent source, for the application's bundle or a template's.
#[derive(Clone)]
struct Source {
    language: String,
    template: Option<String>,
    /// Where it comes from, for the problems found in it: a file, or what was added.
    origin: String,
    ftl: String,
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

    /// Answers requests that ask for none of the application's languages in `language`; needed when there are texts
    /// in more than one language.
    pub fn default_language(mut self, language: &str) -> Self {
        self.recipe.default = Some(language.to_owned());
        self
    }

    /// The texts; an error of kind [`Internal`](ErrorKind::Internal) that lists every problem found: a file that
    /// cannot be read, a name that is not a language, a source that does not parse, a message defined twice in a
    /// bundle, or a default language missing or without texts.
    pub fn build(self) -> Result<Texts> {
        Arc::new(self.recipe).read()
    }
}

impl Recipe {
    /// The texts of the recipe: its sources, and those of its directories as they are now.
    fn read(self: Arc<Self>) -> Result<Texts> {
        let mut problems = Vec::new();
        let mut files = Files::new();
        let mut read = Vec::new();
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
                            })),
                            Err(problem) => problems.push(problem),
                        }
                    }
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
            let mut application = Vec::new();
            let mut templates: BTreeMap<&str, Vec<(Arc<FluentResource>, &str)>> = BTreeMap::new();
            for source in sources {
                let Some(resource) = parse(source, &mut problems) else {
                    continue;
                };
                match &source.template {
                    None => application.push((resource, source.origin.as_str())),
                    Some(template) => templates
                        .entry(template.as_str())
                        .or_default()
                        .push((resource, source.origin.as_str())),
                }
            }
            let inherited: Vec<Arc<FluentResource>> =
                application.iter().map(|(resource, _)| Arc::clone(resource)).collect();
            let templates = templates
                .into_iter()
                .map(|(name, own)| (name.to_owned(), Bundle::new(&language, &inherited, &own, &mut problems)))
                .collect();
            let application = Bundle::new(&language, &[], &application, &mut problems);
            languages.push(Bundles {
                language,
                application,
                templates,
            });
        }

        if !problems.is_empty() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("cannot read the texts:\n{}", problems.join("\n")),
            ));
        }
        if let Some(default) = default
            && let Some(at) = languages.iter().position(|bundles| bundles.language == default)
        {
            languages[..=at].rotate_right(1);
        }
        Ok(Texts {
            languages,
            recipe: Some(self),
            files,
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

/// A language, as BCP 47 names it: `en`, `es-PA`, `pt-BR`. The default is `und`, no language in particular.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Language(LanguageIdentifier);

impl Language {
    /// Reads a language such as `es-PA`; `None` when it is not one.
    pub fn parse(text: &str) -> Option<Self> {
        text.parse().ok().map(Self)
    }

    /// Whether the language is written right to left: Arabic, Hebrew, Persian, Urdu, a language in the Arabic or the
    /// Hebrew script (`az-Arab`)… A page answered in it gets `dir="rtl"` on its `<html>` (#252).
    pub fn is_right_to_left(&self) -> bool {
        self.0.character_direction() == CharacterDirection::RTL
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

    fn to_fluent(&self) -> FluentArgs<'_> {
        let mut args = FluentArgs::with_capacity(self.args.len());
        for (name, Arg(value)) in &self.args {
            match value {
                ArgValue::Text(text) => args.set(name.as_ref(), text.as_str()),
                ArgValue::Number(number) => args.set(name.as_ref(), *number),
            }
        }
        args
    }
}

/// The value of an argument: text, or a number, by which a text chooses its plural form (`[one]`, `[other]`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Arg(pub(crate) ArgValue);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum ArgValue {
    Text(String),
    Number(f64),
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
/// - **A missing text** fails the render, in every mode, as `RenderContext::text` does, and so does a key that is not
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
#[derive(Clone, Debug, Default)]
pub(crate) struct Scope {
    /// The templates the component sits in, from the page's down: each template's name and the depth of the
    /// component that renders it.
    owners: Vec<(&'static str, usize)>,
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
            .extend(bundles_of(template).into_iter().map(|name| (name, depth)));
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
                .extend(bundles_of(child).into_iter().map(|name| (name, depth)));
        }
        self.push(std::ptr::eq(parent, child));
    }

    /// Where the text `key` of the component at `path` is looked for, in order: in the bundle of each template the
    /// component sits in, from the page's down, the key after the component's path from that template's component,
    /// then the key alone; then in the application's bundle (`None`), the key alone. The segments of a repeater's
    /// items are left out of the paths.
    pub(crate) fn candidates(&self, path: &ComponentPath, key: &str) -> Vec<(Option<&'static str>, String)> {
        let segments: Vec<&str> = path.segments().collect();
        let mut found = Vec::new();
        for &(template, depth) in &self.owners {
            let prefix: Vec<&str> = segments
                .iter()
                .enumerate()
                .skip(depth)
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
            Node::Text(_) | Node::Nonce => {}
        }
    }
}

/// What the code of the `#[template]` macro names: not part of the API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;

    pub use super::private::TemplateTexts;
}

mod private {
    use crate::Markup;

    /// A template that uses texts, registered by the code of the `#[template]` macro: its root markup.
    pub struct TemplateTexts(pub(super) &'static Markup);

    impl TemplateTexts {
        /// The template whose root markup is `markup`.
        pub const fn new(markup: &'static Markup) -> Self {
            Self(markup)
        }
    }

    inventory::collect!(TemplateTexts);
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
        texts.find(&lang(language), &Scope::at(0), &ComponentPath::root(), key, args)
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

        let street = texts.find(&lang("es"), &in_panel(), &path, "label", None).unwrap();
        assert_eq!(street, "Calle");
        let title = texts.find(&lang("en"), &in_panel(), &path, "title", None).unwrap();
        assert_eq!(title, "The address of Bails");
        let greeting = texts.find(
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
            .find(&lang("es"), &in_panel(), &path("form:address:street"), "hint", None)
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
            texts.missing([&ORDER, &NOTHING].into_iter()),
            [
                "templates/order.html:1:5 uses the text `title`, missing in es; looked for `title` in `order`, \
                 `title` in the application's texts",
                "templates/order.html:3:1 uses the text `hint`, missing in en, es; looked for `hint` in `order`, \
                 `hint` in the application's texts",
            ],
            "found in the template's bundle after the path or alone, or in the application's; each use once"
        );
        let none = Texts::default().missing([&ORDER].into_iter());
        assert_eq!(none.len(), 3);
        assert_eq!(
            none[1],
            "templates/order.html:2:20 uses the text `intro`, and there are no texts; looked for `form-intro` in \
             `order`, `intro` in `order`, `intro` in the application's texts"
        );
        assert!(texts.missing([&NOTHING].into_iter()).is_empty());
    }
}
