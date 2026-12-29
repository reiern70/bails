//! The application's texts listed one by one, for a page where somebody edits them (#1870): each with its pattern, as
//! Fluent writes it, and the arguments it takes.

use std::collections::BTreeSet;
use std::fmt;

use fluent_syntax::{ast, serializer};

use super::{Bundle, Language, Texts};

/// A text of the application's, in one language, as [`Texts::entries`] lists it.
#[derive(Clone, Copy)]
pub struct TextEntry<'t> {
    language: &'t Language,
    template: Option<&'t str>,
    key: &'t str,
    bundle: &'t Bundle,
}

impl Texts {
    /// Every text in every language (#1870), those of [`form_texts`](crate::form::FormTextsExt::form_texts) and of the
    /// widgets among them: what a page where somebody edits the texts shows. The languages come with the default one
    /// first; in each, the application's texts come before the templates', by the names of those, and by their keys.
    ///
    /// ```
    /// let texts = bails::Texts::builder()
    ///     .add("en", "rooms = { $count } rooms of { $owner }")
    ///     .build()
    ///     .unwrap();
    /// let rooms = texts.entries().next().unwrap();
    /// assert_eq!(rooms.key(), "rooms");
    /// assert_eq!(rooms.pattern(), "{ $count } rooms of { $owner }");
    /// assert_eq!(rooms.args().into_iter().collect::<Vec<_>>(), ["count", "owner"]);
    /// ```
    ///
    /// The terms, as `-brand`, are not texts, and are not listed.
    pub fn entries(&self) -> impl Iterator<Item = TextEntry<'_>> {
        self.languages.iter().flat_map(|bundles| {
            let mut templates: Vec<_> = bundles.templates.iter().collect();
            templates.sort_by_key(|(name, _)| name.as_str());
            std::iter::once((None, &bundles.application))
                .chain(
                    templates
                        .into_iter()
                        .map(|(name, bundle)| (Some(name.as_str()), bundle)),
                )
                .flat_map(move |(template, bundle)| {
                    bundle.keys.iter().map(move |key| TextEntry {
                        language: &bundles.language,
                        template,
                        key,
                        bundle,
                    })
                })
        })
    }
}

impl<'t> TextEntry<'t> {
    /// The language it is in.
    pub fn language(&self) -> &'t Language {
        self.language
    }

    /// The template whose text it is, `address` for `address.html`; `None` for the application's.
    pub fn template(&self) -> Option<&'t str> {
        self.template
    }

    /// Its key, a message's, `title`, or one of its attributes', `email.placeholder`.
    pub fn key(&self) -> &'t str {
        self.key
    }

    /// Its pattern, as Fluent writes it after the `=`: `{ $count } rooms`. That of several lines starts with a new one.
    /// [`SourceText::text`](super::SourceText::text) takes it back.
    pub fn pattern(&self) -> String {
        let Some(pattern) = self.bundle.pattern(self.key) else {
            return String::new();
        };
        let several_lines = pattern.elements.iter().any(|element| match element {
            ast::PatternElement::TextElement { value } => value.contains('\n'),
            ast::PatternElement::Placeable { .. } => false,
        });
        let message = ast::Entry::Message(ast::Message {
            id: ast::Identifier { name: "x" },
            value: Some(pattern.clone()),
            attributes: Vec::new(),
            comment: None,
        });
        let written = serializer::serialize(&ast::Resource { body: vec![message] });
        let pattern = written.strip_prefix("x =").unwrap_or(&written).trim_end_matches('\n');
        // The lines of a selector may start anywhere; those of a text keep the spaces they have more than the others.
        let start: &[char] = if several_lines { &[' '] } else { &[' ', '\n'] };
        pattern.trim_start_matches(start).to_owned()
    }

    /// The names of the arguments it takes, `count` for `{ $count }`, those of the messages it refers to too.
    pub fn args(&self) -> BTreeSet<&'t str> {
        self.bundle.args(self.key)
    }
}

impl fmt::Debug for TextEntry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextEntry")
            .field("language", &self.language.to_string())
            .field("template", &self.template)
            .field("key", &self.key)
            .field("pattern", &self.pattern())
            .finish()
    }
}

impl Bundle {
    /// The pattern of the text `key`; `None` when the bundle has none.
    pub(super) fn pattern(&self, key: &str) -> Option<&ast::Pattern<&str>> {
        let (id, attribute) = key
            .split_once('.')
            .map_or((key, None), |(id, attribute)| (id, Some(attribute)));
        let message = self.fluent.get_message(id)?;
        match attribute {
            Some(attribute) => message.get_attribute(attribute).map(|attribute| attribute.value()),
            None => message.value(),
        }
    }

    /// The names of the arguments the text `key` takes, those of the messages it refers to too: a term takes none.
    pub(super) fn args(&self, key: &str) -> BTreeSet<&str> {
        let mut args = BTreeSet::new();
        let mut seen = BTreeSet::from([key.to_owned()]);
        let mut left = vec![key.to_owned()];
        while let Some(key) = left.pop() {
            let Some(pattern) = self.pattern(&key) else {
                continue;
            };
            each_inline(pattern, &mut |inline| match inline {
                ast::InlineExpression::VariableReference { id } => {
                    args.insert(id.name);
                }
                ast::InlineExpression::MessageReference { id, attribute } => {
                    let key = match attribute {
                        Some(attribute) => format!("{}.{}", id.name, attribute.name),
                        None => id.name.to_owned(),
                    };
                    if seen.insert(key.clone()) {
                        left.push(key);
                    }
                }
                _ => {}
            });
        }
        args
    }
}

/// Runs `visit` with each expression in line of `pattern`, those of its selectors, its variants and its functions' values
/// too.
fn each_inline<'p>(pattern: &'p ast::Pattern<&'p str>, visit: &mut impl FnMut(&'p ast::InlineExpression<&'p str>)) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            in_expression(expression, visit);
        }
    }
}

fn in_expression<'p>(
    expression: &'p ast::Expression<&'p str>,
    visit: &mut impl FnMut(&'p ast::InlineExpression<&'p str>),
) {
    match expression {
        ast::Expression::Inline(inline) => in_inline(inline, visit),
        ast::Expression::Select { selector, variants } => {
            in_inline(selector, visit);
            for variant in variants {
                each_inline(&variant.value, visit);
            }
        }
    }
}

fn in_inline<'p>(
    inline: &'p ast::InlineExpression<&'p str>,
    visit: &mut impl FnMut(&'p ast::InlineExpression<&'p str>),
) {
    visit(inline);
    match inline {
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            for argument in &arguments.positional {
                in_inline(argument, visit);
            }
        }
        ast::InlineExpression::Placeable { expression } => in_expression(expression, visit),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SourceText;

    /// The patterns of `ftl`'s texts, by their keys.
    fn patterns(ftl: &str) -> Vec<(String, String)> {
        let texts = Texts::builder().add("en", ftl).build().unwrap();
        texts
            .entries()
            .map(|entry| (entry.key().to_owned(), entry.pattern()))
            .collect()
    }

    #[test]
    fn a_pattern_reads_back_as_it_was() {
        let ftl = "\
count =
    { $count ->
        [one] One room
       *[other] { $count } rooms
    }
email = Your { -brand } { \"{\" }email
    .placeholder = ana@example.com
    .title =
        One line
          a deeper one

        the last
quoted = {\"  \"}after
-brand = Bails
";
        let before = patterns(ftl);
        let keys: Vec<&str> = before.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["count", "email", "email.placeholder", "email.title", "quoted"]);
        assert!(before[0].1.starts_with("{ $count ->"), "{}", before[0].1);
        assert_eq!(before[2].1, "ana@example.com");

        for (key, pattern) in &before {
            // As a browser's form sends it.
            for sent in [pattern.clone(), pattern.replace('\n', "\r\n")] {
                let written = SourceText::text(None, "en", key, &sent).unwrap();
                let after = patterns(&format!("{}\n-brand = Bails\n", written.ftl()));
                assert_eq!(after, [(key.clone(), pattern.clone())]);
            }
        }
    }

    #[test]
    fn a_pattern_defines_no_other_message() {
        let written =
            SourceText::text(None, "en", "title", "Halls\nowner = Eve\r\n-brand = Eve\n# no comment").unwrap();
        let read = patterns(written.ftl());
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].0, "title");
        for key in ["", "a b", "title = x\nowner", "-brand", "title.a.b"] {
            assert!(SourceText::text(None, "en", key, "Halls").is_err(), "{key}");
        }
    }

    #[test]
    fn the_arguments_of_a_text_are_those_of_its_selectors_functions_and_messages() {
        let texts = Texts::builder()
            .add(
                "en",
                "\
all = { $kind ->
    [a] { NUMBER($price) }
   *[b] { other } { part.title } { -brand(case: \"x\") }
  }
other = { $owner } { again }
again = { other }
part = x
    .title = { $title }
-brand = { $case }
",
            )
            .build();
        // Fluent refuses a message that refers to itself only as it is written.
        let texts = texts.unwrap();
        let all = texts.entries().find(|entry| entry.key() == "all").unwrap();
        assert_eq!(
            all.args().into_iter().collect::<Vec<_>>(),
            ["kind", "owner", "price", "title"]
        );
    }
}
