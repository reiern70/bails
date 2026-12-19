//! Rust names for the database's names: modules and fields in snake case, types and variants in upper camel case,
//! each a valid identifier, none a keyword, none twice in its scope.

use std::collections::HashSet;

/// The words Rust reserves, in every edition the generated code may use.
const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn", "else",
    "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match", "mod",
    "move", "mut", "override", "priv", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
    "true", "try", "type", "typeof", "union", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// The words of `name`: its runs of ASCII letters and digits, split also where a lower case letter meets an upper
/// case one; anything else separates them.
pub(crate) fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && previous_lower && !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
            word.push(c);
        } else {
            previous_lower = false;
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// `ident` made safe: one that is empty or starts with a digit gets `fallback` before it, a keyword gets
/// `the_` before it: a template's field drops an underscore after its name.
fn safe(ident: String, fallback: &str) -> String {
    let ident = if ident.is_empty() {
        fallback.to_owned()
    } else if ident.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{fallback}{ident}")
    } else {
        ident
    };
    if KEYWORDS.contains(&ident.as_str()) {
        if fallback == "n" {
            format!("the_{ident}")
        } else {
            format!("The{ident}")
        }
    } else {
        ident
    }
}

/// `name` in snake case, as a module, a function or a field: `FilmActor` and `film actor` give `film_actor`.
pub fn snake_case(name: &str) -> String {
    let joined = words(name)
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_");
    safe(joined, "n")
}

/// `name` in upper camel case, as a type or a variant: `film_actor` gives `FilmActor`, `PG-13` gives `Pg13`.
pub fn camel_case(name: &str) -> String {
    let joined: String = words(name)
        .iter()
        .map(|w| {
            let lower = w.to_ascii_lowercase();
            let mut chars = lower.chars();
            chars
                .next()
                .map(|f| f.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect();
    safe(joined, "N")
}

/// The names given in one scope, each once: a name met again gets a number after it.
#[derive(Debug, Default)]
pub struct Scope(HashSet<String>);

impl Scope {
    /// A scope where `taken` are already used.
    pub fn with(taken: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self(taken.into_iter().map(Into::into).collect())
    }

    /// `ident`, or `ident_2`, `ident_3`... (`Ident2`, or `Ident9N2` after a digit, for a camel case one) when it is
    /// already taken here.
    pub fn claim(&mut self, ident: String) -> String {
        if self.0.insert(ident.clone()) {
            return ident;
        }
        let camel = ident.starts_with(|c: char| c.is_ascii_uppercase());
        let base = ident.trim_end_matches('_');
        (2..)
            .map(|n| match (camel, base.ends_with(|c: char| c.is_ascii_digit())) {
                (true, true) => format!("{base}N{n}"),
                (true, false) => format!("{base}{n}"),
                (false, _) => format!("{base}_{n}"),
            })
            .find(|candidate| self.0.insert(candidate.clone()))
            .expect("a free name")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_identifiers() {
        assert_eq!(snake_case("film_actor"), "film_actor");
        assert_eq!(snake_case("FilmActor"), "film_actor");
        assert_eq!(snake_case("Unit Price (€)"), "unit_price");
        assert_eq!(snake_case("type"), "the_type");
        assert_eq!(snake_case("2fa"), "n2fa");
        assert_eq!(snake_case("ñ"), "n");
        assert_eq!(camel_case("film_actor"), "FilmActor");
        assert_eq!(camel_case("PG-13"), "Pg13");
        assert_eq!(camel_case("self"), "TheSelf");
        assert_eq!(camel_case("1st"), "N1st");
        assert_eq!(camel_case("HTTPServer"), "Httpserver");
    }

    #[test]
    fn a_scope_numbers_names_met_again() {
        let mut scope = Scope::with(["id"]);
        assert_eq!(scope.claim("id".into()), "id_2");
        assert_eq!(scope.claim("name".into()), "name");
        assert_eq!(scope.claim("name".into()), "name_2");
        assert_eq!(scope.claim("the_type".into()), "the_type");
        assert_eq!(scope.claim("the_type".into()), "the_type_2");
        assert_eq!(scope.claim("Pg13".into()), "Pg13");
        assert_eq!(scope.claim("Pg13".into()), "Pg13N2");
        assert_eq!(scope.claim("Film".into()), "Film");
        assert_eq!(scope.claim("Film".into()), "Film2");
    }
}
