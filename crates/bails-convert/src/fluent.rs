//! Turns a text of a `.properties` file into a pattern of Fluent.

use fluent_syntax::parser;

use crate::properties::{Chars, Entry, Place};
use crate::{Note, names};

/// A part of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    /// Characters as they are.
    Text(String),
    /// An argument, by its name.
    Argument(String),
    /// What is left for a person, shown as it was.
    Left(String),
}

/// The text of `entry` as the pattern that follows the `=` of a Fluent message, and what a person has to look at.
pub fn pattern(entry: &Entry) -> (String, Vec<Note>) {
    let mut notes = Vec::new();
    let mut note = |(line, column): Place, message: String| notes.push(Note { line, column, message });
    let text = without_returns(&entry.text);
    if let Some((_, place)) = text.iter().find(|(c, _)| *c == char::REPLACEMENT_CHARACTER) {
        note(
            *place,
            "a character is lost here, `\u{fffd}`, in the file itself or as a `\\ud83d` without its `\\ude00`: write it again".to_owned(),
        );
    }
    if let Some(place) = markup(&text) {
        note(
            place,
            "a text holds no markup in Bails, which shows it as it is written: put the tags in the template".to_owned(),
        );
    }
    let parts = parts(&text, names::own(&entry.key).map(|(_, own)| own), &mut note);
    let (pattern, cut) = write(&parts);
    if cut {
        let place = text.last().map_or(entry.place, |(_, place)| *place);
        note(
            place,
            "the white space at its end is left out: write `{\" \"}` there if the text needs it".to_owned(),
        );
    }
    if let Some(why) = names::unused(&entry.key) {
        // What else there is to say of it does not matter then.
        let (line, column) = entry.place;
        let message = format!("`{}`: {why}", entry.key);
        notes = vec![Note { line, column, message }];
    }
    notes.sort_by_key(|note| (note.line, note.column));
    (pattern, notes)
}

/// `text` with `\n` for each end of a line, and a space for each other control character but the tab.
fn without_returns(text: &Chars) -> Chars {
    let mut out: Chars = Vec::with_capacity(text.len());
    for (at, &(c, place)) in text.iter().enumerate() {
        match c {
            '\r' if text.get(at + 1).is_some_and(|(next, _)| *next == '\n') => {}
            '\r' => out.push(('\n', place)),
            '\n' | '\t' => out.push((c, place)),
            c if c.is_control() => out.push((' ', place)),
            c => out.push((c, place)),
        }
    }
    out
}

/// Where the first tag or reference of HTML in `text` is.
fn markup(text: &[(char, Place)]) -> Option<Place> {
    let char = |at: usize| text.get(at).map(|(c, _)| *c);
    let after = |at: usize| text[at..].iter().map(|(c, _)| *c);
    (0..text.len()).find_map(|at| {
        let found = match char(at)? {
            '<' => {
                let name = at + 1 + usize::from(char(at + 1) == Some('/'));
                char(name).is_some_and(|c| c.is_ascii_alphabetic() || c == '!') && after(name).any(|c| c == '>')
            }
            '&' => {
                let name = after(at + 1).take_while(|c| c.is_ascii_alphanumeric() || *c == '#');
                let end = at + 1 + name.count();
                end > at + 1 && char(end) == Some(';')
            }
            _ => false,
        };
        found.then_some(text[at].1)
    })
}

/// The end of the `{…}` that starts at `at`: the place in `text` of its last `}`.
fn closing(text: &[(char, Place)], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (end, (c, _)) in text.iter().enumerate().skip(at) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(end);
                }
            }
            _ => {}
        }
    }
    None
}

/// The number, and what follows its comma, of the argument of `MessageFormat` that starts at `at`: `{0}` or
/// `{0,date,short}`, and where it ends.
fn numbered(text: &[(char, Place)], at: usize) -> Option<(String, Option<String>, usize)> {
    if text[at].0 != '{' || (at > 0 && text[at - 1].0 == '$') {
        return None;
    }
    let end = closing(text, at)?;
    let inside: String = text[at + 1..end].iter().map(|(c, _)| *c).collect();
    let (number, format) = match inside.split_once(',') {
        Some((number, format)) => (number, Some(format.to_owned())),
        None => (inside.as_str(), None),
    };
    let number = number.trim();
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| (number.to_owned(), format, end))
}

fn parts(text: &[(char, Place)], own: Option<&names::Own>, note: &mut impl FnMut(Place, String)) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let is_format = (0..text.len()).any(|at| numbered(text, at).is_some());
    let char = |at: usize| text.get(at).map(|(c, _)| *c);
    let mut quoted = false;
    let mut told: Vec<String> = Vec::new();
    let mut at = 0;
    while let Some(&(c, place)) = text.get(at) {
        if c == '$' && char(at + 1) == Some('$') && char(at + 2) == Some('{') {
            // `$${name}` is `${name}` itself.
            let end = text[at..]
                .iter()
                .position(|(c, _)| *c == '}')
                .map_or(at + 2, |end| at + end);
            plain.extend(text[at + 1..=end].iter().map(|(c, _)| *c));
            at = end + 1;
        } else if c == '$' && char(at + 1) == Some('{') {
            let Some(end) = text[at..].iter().position(|(c, _)| *c == '}').map(|end| at + end) else {
                note(place, "a `${` without its `}`".to_owned());
                plain.push(c);
                at += 1;
                continue;
            };
            let name: String = text[at + 2..end].iter().map(|(c, _)| *c).collect();
            parts.push(Part::Text(std::mem::take(&mut plain)));
            parts.push(argument(&name, own, place, &mut told, note));
            at = end + 1;
        } else if let Some((number, format, end)) = numbered(text, at) {
            parts.push(Part::Text(std::mem::take(&mut plain)));
            let argument = format!("arg{number}");
            let kind = format
                .as_deref()
                .map(|format| format.split(',').next().unwrap_or(format).trim());
            match kind {
                None => {
                    if !told.contains(&argument) {
                        note(
                            place,
                            format!("`{{{number}}}` is `${argument}`: name it for what it is, here and in the code"),
                        );
                    }
                    parts.push(Part::Argument(argument.clone()));
                }
                Some(kind @ ("number" | "date" | "time")) => {
                    let format: String = text[at..=end].iter().map(|(c, _)| *c).collect();
                    let function = if kind == "number" { "NUMBER" } else { "DATETIME" };
                    note(
                        place,
                        format!(
                            "`{format}` is `${argument}` without its format: write it with `{function}(${argument}, …)`, \
                             and name it for what it is"
                        ),
                    );
                    parts.push(Part::Argument(argument.clone()));
                }
                Some(kind) => {
                    let what = if kind == "choice" {
                        "a `ChoiceFormat` is a selector in Fluent, `{ $count -> … }`".to_owned()
                    } else {
                        format!("Bails has no format `{kind}`")
                    };
                    note(
                        place,
                        format!("{what}: write it by hand, until then the text shows it as it was"),
                    );
                    parts.push(Part::Left(text[at..=end].iter().map(|(c, _)| *c).collect()));
                }
            }
            told.push(argument);
            at = end + 1;
        } else if is_format && c == '\'' {
            if char(at + 1) == Some('\'') {
                plain.push('\'');
                at += 2;
            } else if let Some(brace @ ('{' | '}')) = char(at + 1).filter(|_| char(at + 2) == Some('\'')) {
                plain.push(brace);
                at += 3;
            } else {
                if !std::mem::replace(&mut quoted, true) {
                    note(
                        place,
                        "`MessageFormat` takes a single `'` for a quote: Java shows none, and leaves `{0}` as it is up \
                         to the next one; here it is an apostrophe"
                            .to_owned(),
                    );
                }
                plain.push(c);
                at += 1;
            }
        } else {
            plain.push(c);
            at += 1;
        }
    }
    parts.push(Part::Text(plain));
    parts
}

/// The argument of `${name}`, told when it has another name in Bails, or is none that Bails gives.
fn argument(
    name: &str,
    own: Option<&names::Own>,
    place: Place,
    told: &mut Vec<String>,
    note: &mut impl FnMut(Place, String),
) -> Part {
    if let Some(own) = own {
        if let Some((_, bails)) = own.args.iter().find(|(wicket, _)| *wicket == name) {
            return Part::Argument((*bails).to_owned());
        }
        if !matches!(name, "label" | "input") {
            note(
                place,
                format!(
                    "Bails gives `{}` no argument for `${{{name}}}`: write the text without it, until then it shows it as it \
                     was",
                    own.bails
                ),
            );
            return Part::Left(format!("${{{name}}}"));
        }
    }
    let argument = names::argument(name);
    if argument != name && !told.contains(&argument) {
        note(
            place,
            format!("`${{{name}}}` is `${argument}`: the code gives the text an argument of that name"),
        );
        told.push(argument.clone());
    }
    Part::Argument(argument)
}

/// `text` as a placeable that shows it.
fn literal(text: &str) -> String {
    format!(
        "{{\"{}\"}}",
        text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\u000A")
    )
}

/// The pattern of `parts`, on the line of its key or on lines of its own, and whether white space at its end is left
/// out, as Fluent leaves it.
fn write(parts: &[Part]) -> (String, bool) {
    let mut whole = String::new();
    for part in parts {
        match part {
            Part::Text(text) => text.chars().for_each(|c| match c {
                '{' | '}' => whole.push_str(&literal(c.encode_utf8(&mut [0; 4]))),
                c => whole.push(c),
            }),
            Part::Argument(name) => whole.push_str(&format!("{{ ${name} }}")),
            Part::Left(text) => whole.push_str(&literal(text)),
        }
    }
    let text = whole.trim_end_matches(|c: char| c.is_ascii_whitespace());
    let cut = text.len() < whole.len();
    if text.is_empty() {
        return (" {\"\"}".to_owned(), cut);
    }
    let many = text.contains('\n');
    let mut out = String::new();
    for (at, line) in text.split('\n').enumerate() {
        let start = line.trim_start_matches([' ', '\t']);
        let white = &line[..line.len() - start.len()];
        out.push_str(if many { "\n    " } else { " " });
        if at == 0 && line.is_empty() {
            out.push_str("{\"\"}");
        } else if at > 0 && start.is_empty() {
            out.truncate(out.len() - 4);
        } else if at == 0 && !white.is_empty() {
            // Fluent would leave it out.
            out.push_str(&literal(white));
            out.push_str(start);
        } else if many && start.starts_with(['.', '*', '[']) {
            // At the start of a line these are Fluent's own.
            out.push_str(&literal(&line[..=white.len()]));
            out.push_str(&start[1..]);
        } else if !white.is_empty() && start.starts_with('{') {
            // Fluent keeps no white space between the start of a line and a placeable.
            out.push_str(&literal(white));
            out.push_str(start);
        } else {
            out.push_str(line);
        }
    }
    (out, cut)
}

/// Why Bails would refuse the file of texts `ftl`, if it would: the first mistake.
pub fn refused(ftl: &str) -> Option<Note> {
    let (_, errors) = parser::parse(ftl).err()?;
    let error = errors.first()?;
    let before = ftl.get(..error.pos.start).unwrap_or(ftl);
    Some(Note {
        line: before.matches('\n').count() + 1,
        column: before.rsplit('\n').next().unwrap_or_default().chars().count() + 1,
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use fluent_syntax::ast::{Entry as Ast, Expression, InlineExpression, PatternElement};

    use super::*;
    use crate::properties::{Item, read};

    fn converted(line: &str) -> (String, Vec<Note>) {
        let Item::Entry(entry) = read(line).unwrap().remove(0) else {
            panic!("{line}: no entry");
        };
        pattern(&entry)
    }

    /// What Fluent shows of `pattern`, with each argument as `<name>`.
    fn shown(pattern: &str) -> String {
        let ftl = format!("a ={pattern}\nb = c\n");
        assert_eq!(refused(&ftl), None, "{ftl}");
        let resource = parser::parse(ftl.as_str()).unwrap();
        assert_eq!(resource.body.len(), 2, "{ftl}");
        let Ast::Message(message) = &resource.body[0] else {
            panic!("{ftl}")
        };
        let elements = &message.value.as_ref().unwrap().elements;
        let elements = elements.iter().map(|element| match element {
            PatternElement::TextElement { value } => (*value).to_owned(),
            PatternElement::Placeable {
                expression: Expression::Inline(InlineExpression::StringLiteral { value }),
            } => fluent_syntax::unicode::unescape_unicode_to_string(value).into_owned(),
            PatternElement::Placeable {
                expression: Expression::Inline(InlineExpression::VariableReference { id }),
            } => format!("<{}>", id.name),
            PatternElement::Placeable { .. } => panic!("{ftl}"),
        });
        elements.collect()
    }

    #[test]
    fn a_pattern_is_what_a_person_would_write() {
        for (line, expected) in [
            (
                "a=The ticket «${subject}» was saved.",
                " The ticket «{ $subject }» was saved.",
            ),
            ("a=It''s {0} of {1}", " It's { $arg0 } of { $arg1 }"),
            ("a=It''s {here}", " It''s {\"{\"}here{\"}\"}"),
            ("a=1\\n\\n.2", "\n    1\n\n    {\".\"}2"),
            ("a=[1]", " [1]"),
            ("a=[1]\\n2", "\n    {\"[\"}1]\n    2"),
            ("a=", " {\"\"}"),
            (
                "a.StringValidator.maximum=${label}: ${maximum}",
                " { $label }: { $max }",
            ),
            (
                "a={0,choice,0#no \"file\"|1<{0} files}",
                " {\"{0,choice,0#no \\\"file\\\"|1<{0} files}\"}",
            ),
        ] {
            assert_eq!(converted(line).0, expected, "{line}");
        }
    }

    #[test]
    fn fluent_shows_the_text_java_does() {
        for (text, expected) in [
            ("plain # text = \"1\" -> 2 \\\\ 3", "plain # text = \"1\" -> 2 \\ 3"),
            ("*[a] .b", "*[a] .b"),
            ("${address.city} $${city} $ {} }", "<address-city> ${city} $ {} }"),
            ("{0} '{'x'}' ''", "<arg0> {x} '"),
            ("\\ \\ two", "  two"),
            ("\\tone", "\tone"),
            ("\\none", "\none"),
            (
                "\\ one\\n\\ \\ two\\n three\\n*four\\n}five\\r\\n\\ [six\\n#7\\nb = 8\\n\\ ${x}",
                " one\n  two\n three\n*four\n}five\n [six\n#7\nb = 8\n <x>",
            ),
            ("\\u00a0-\\u00a0", "\u{a0}-\u{a0}"),
            ("a\\n\\n\\nb", "a\n\n\nb"),
            ("{0,choice,0#a\\nb|1#c} end", "{0,choice,0#a\nb|1#c} end"),
            ("${open", "${open"),
            ("{0,number,#.#} of {1,date}", "<arg0> of <arg1>"),
        ] {
            assert_eq!(shown(&converted(&format!("k={text}")).0), expected, "{text}");
        }
    }

    #[test]
    fn what_is_left_is_told_with_its_place() {
        for (line, column, message) in [
            ("a=By {0}", 6, "`{0}` is `$arg0`"),
            ("a=${user.name}", 3, "`${user.name}` is `$user-name`"),
            ("a=1 {0,choice,0#a}", 5, "a `ChoiceFormat` is a selector"),
            ("a={0,number,#.#}", 3, "with `NUMBER($arg0, …)`"),
            ("a={0,date,short}", 3, "with `DATETIME($arg0, …)`"),
            ("a={0,list}", 3, "no format `list`"),
            ("a=A <b>bold</b> one", 5, "no markup"),
            ("a=1&nbsp;2", 4, "no markup"),
            ("a=b ", 4, "white space at its end"),
            ("a=${b", 3, "a `${` without"),
            ("a=\\ud83d", 3, "a character is lost"),
            (
                "PatternValidator=${pattern}",
                18,
                "gives `no-match` no argument for `${pattern}`",
            ),
            ("a.IConverter=b", 1, "none for all"),
            ("Folder.CSS.open=b", 1, "a class of the style sheet"),
        ] {
            let (_, notes) = converted(line);
            assert_eq!(notes.len(), 1, "{line}: {notes:?}");
            assert_eq!((notes[0].line, notes[0].column), (1, column), "{line}");
            assert!(notes[0].message.contains(message), "{line}: {}", notes[0].message);
        }
        let quote = converted("a=Don't delete {0} or {0}").1;
        assert_eq!(quote.len(), 2);
        assert!(quote[0].message.contains("a single `'`"));
        for line in ["a=${b} isn't {c}", "a=1 < 2 & 3 > 2; <", "Required=${label} ${input}"] {
            let notes = converted(line).1;
            assert!(notes.is_empty(), "{line}: {notes:?}");
        }
    }

    #[test]
    fn a_mistake_is_told_with_its_place() {
        let refused = refused("a = b\nc = {").unwrap();
        assert_eq!(refused.line, 2);
        assert!(super::refused("a = b\n").is_none());
    }
}
