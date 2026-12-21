//! A regular expression of the `regex` crate as an element's `pattern` (#1396), which a browser reads as JavaScript's.

use std::iter::Peekable;
use std::str::Chars;

/// The general categories whose short names both languages share.
const CATEGORIES: [&str; 29] = [
    "L", "Lu", "Ll", "Lt", "Lm", "Lo", "M", "Mn", "Mc", "Me", "N", "Nd", "Nl", "No", "P", "Pc", "Pd", "Ps", "Pe", "Pi",
    "Pf", "Po", "S", "Sm", "Sc", "Sk", "So", "Z", "Zs",
];

/// The characters JavaScript lets a backslash precede, in and out of a class.
const SYNTAX: &str = r"^$\.*+?()[]{}|/";

/// What a backslash starts.
enum Escape {
    Literal(char),
    /// A class of characters, written as it goes inside brackets.
    Class(String),
}

/// The JavaScript of `pattern`, a valid expression of the `regex` crate, which takes the same texts with the flag `u` as
/// with `v`; `None` when it has something this does not know to mean the same.
pub(super) fn of(pattern: &str) -> Option<String> {
    let mut rest = pattern.chars().peekable();
    let mut out = String::new();
    // Whether a quantifier may come next: JavaScript takes none after another, nor after an anchor.
    let mut repeats = false;
    while let Some(c) = rest.next() {
        let atom = !matches!(c, '^' | '$' | '|' | '(' | '*' | '+' | '?' | '{');
        match c {
            '^' | '$' | '|' | ')' => out.push(c),
            '(' => {
                out.push(c);
                if rest.next_if_eq(&'?').is_some() {
                    rest.next_if_eq(&':')?;
                    out.push_str("?:");
                }
            }
            '*' | '+' | '?' | '{' => {
                if !repeats {
                    return None;
                }
                out.push(c);
                if c == '{' {
                    count(&mut rest, &mut out)?;
                }
                if rest.next_if_eq(&'?').is_some() {
                    out.push('?');
                }
            }
            '.' => out.push_str(r"[^\n]"),
            '[' => class(&mut rest, &mut out)?,
            ']' | '}' => push_literal(&mut out, c),
            '\\' => match escape(&mut rest)? {
                Escape::Literal(c) => push_literal(&mut out, c),
                Escape::Class(class) => {
                    out.push('[');
                    out.push_str(&class);
                    out.push(']');
                }
            },
            c => out.push(c),
        }
        repeats = atom;
    }
    Some(out)
}

fn push_literal(out: &mut String, c: char) {
    if SYNTAX.contains(c) {
        out.push('\\');
    }
    out.push(c);
}

/// The rest of a `{2}`, `{2,}` or `{2,3}`, whose brace is read.
fn count(rest: &mut Peekable<Chars<'_>>, out: &mut String) -> Option<()> {
    let mut commas = 0;
    let mut first = true;
    loop {
        let c = rest.next()?;
        match c {
            '0'..='9' => {}
            ',' if !first && commas == 0 => commas = 1,
            '}' if !first => {
                out.push(c);
                return Some(());
            }
            _ => return None,
        }
        first = false;
        out.push(c);
    }
}

/// What follows a backslash.
fn escape(rest: &mut Peekable<Chars<'_>>) -> Option<Escape> {
    let c = rest.next()?;
    Some(match c {
        'd' => Escape::Class(r"\p{Nd}".to_owned()),
        'D' => Escape::Class(r"\P{Nd}".to_owned()),
        's' => Escape::Class(r"\p{White_Space}".to_owned()),
        'S' => Escape::Class(r"\P{White_Space}".to_owned()),
        'w' => Escape::Class(r"\p{Alphabetic}\p{M}\p{Nd}\p{Pc}\p{Join_Control}".to_owned()),
        'p' | 'P' => {
            rest.next_if_eq(&'{')?;
            let mut name = String::new();
            loop {
                match rest.next()? {
                    '}' => break,
                    letter => name.push(letter),
                }
            }
            if !CATEGORIES.contains(&name.as_str()) {
                return None;
            }
            Escape::Class(format!(r"\{c}{{{name}}}"))
        }
        // `\<` and `\>` are the ends of a word.
        '<' | '>' => return None,
        c if c.is_ascii_punctuation() => Escape::Literal(c),
        _ => return None,
    })
}

/// The rest of a class in brackets, whose first is read. One in another, and the operators on classes, are not known.
fn class(rest: &mut Peekable<Chars<'_>>, out: &mut String) -> Option<()> {
    out.push('[');
    if rest.next_if_eq(&'^').is_some() {
        out.push('^');
    }
    if rest.peek() == Some(&']') {
        return None;
    }
    if rest.next_if_eq(&'-').is_some() {
        out.push_str(r"\-");
        if rest.peek() == Some(&'-') {
            return None;
        }
    }
    loop {
        let low = match rest.next()? {
            ']' => {
                out.push(']');
                return Some(());
            }
            '-' => {
                if rest.peek() != Some(&']') {
                    return None;
                }
                '-'
            }
            '[' => return None,
            '\\' => match escape(rest)? {
                Escape::Literal(c) => c,
                Escape::Class(class) => {
                    out.push_str(&class);
                    continue;
                }
            },
            c => c,
        };
        push_member(out, low)?;
        let mut ahead = rest.clone();
        if ahead.next() == Some('-') && ahead.peek() != Some(&']') {
            rest.next();
            let high = match rest.next()? {
                '-' | '[' => return None,
                '\\' => match escape(rest)? {
                    Escape::Literal(c) => c,
                    Escape::Class(_) => return None,
                },
                c => c,
            };
            out.push('-');
            push_member(out, high)?;
        }
    }
}

/// Writes one character of a class; none that would double a mark, which the flag `v` keeps for its operators.
fn push_member(out: &mut String, c: char) -> Option<()> {
    if c == '-' {
        out.push('\\');
    } else if c.is_ascii_punctuation() && !SYNTAX.contains(c) && out.ends_with(c) {
        return None;
    }
    push_literal(out, c);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::of;

    #[test]
    fn what_means_the_same_in_both_is_written() {
        for (ours, browser) in [
            ("[0-9]{4}", "[0-9]{4}"),
            ("^[a-z0-9_]+$", "^[a-z0-9_]+$"),
            ("(?:ab|c)*?x{2,}y{1,3}", "(?:ab|c)*?x{2,}y{1,3}"),
            (r"\d+", r"[\p{Nd}]+"),
            (r"[\d\s]", r"[\p{Nd}\p{White_Space}]"),
            (r"\w", r"[\p{Alphabetic}\p{M}\p{Nd}\p{Pc}\p{Join_Control}]"),
            (r"\p{Lu}\P{L}", r"[\p{Lu}][\P{L}]"),
            (r".@a\.b\-c", r"[^\n]@a\.b-c"),
            ("[-a]", r"[\-a]"),
            ("[^a-z.-]", r"[^a-z\.\-]"),
            (r"[(/\]]", r"[\(\/\]]"),
            ("a]}", r"a\]\}"),
            ("ñ/é", "ñ/é"),
        ] {
            assert!(regex::Regex::new(ours).is_ok(), "{ours}");
            assert_eq!(of(ours).as_deref(), Some(browser), "{ours}");
        }
    }

    #[test]
    fn what_may_mean_something_else_is_not() {
        for ours in [
            "(?i)a",
            "(?P<year>a)",
            r"\bword\b",
            r"\<word",
            r"\W",
            r"\x41",
            r"\p{Greek}",
            r"\pL",
            r"\Aa\z",
            "a**",
            "a{2}{3}",
            "^*a",
            "[a-z&&[^b]]",
            "[[:alpha:]]",
            "[]a]",
            "[--a]",
            "[a-z-9]",
            "[!!]",
        ] {
            assert!(regex::Regex::new(ours).is_ok(), "{ours}");
            assert_eq!(of(ours), None, "{ours}");
        }
    }
}
