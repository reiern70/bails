//! What a CHECK constraint of one column asks of it, read from its condition as each database writes it: a comparison
//! with a constant, a range or a list of values (#1763).

use crate::model::Engine;

/// A constant of a condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Constant {
    /// A number, as `-1.50`.
    Number(String),
    /// A text, or a date.
    Text(String),
}

/// What a condition asks of the values of its column that are not null.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rule {
    /// At least the constant, or more than it.
    Min(Constant, Bound),
    /// At most the constant, or less than it.
    Max(Constant, Bound),
    /// One of the constants.
    OneOf(Vec<Constant>),
}

/// Whether a bound is a value of its range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bound {
    Included,
    Excluded,
}

/// What the values of a column are compared as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compared {
    Text,
    Number,
    /// Neither: a cast of the column is not read.
    Other,
}

/// The name PostgreSQL gives the value in the conditions of a domain.
pub(crate) const DOMAIN_VALUE: &str = "value";

/// All that `definition` asks of `column`, compared as `compared`, or none when it asks anything else of it: then it is
/// left to the database.
pub(crate) fn rules(engine: Engine, definition: &str, column: &str, compared: Compared) -> Option<Vec<Rule>> {
    let mut parser = Parser {
        tokens: tokens(engine, definition)?,
        at: 0,
        engine,
        column,
        compared,
    };
    parser.word("check").then_some(())?;
    parser.sign("(").then_some(())?;
    let condition = parser.any()?;
    parser.sign(")").then_some(())?;
    // Rows written from now on are checked all the same.
    if parser.word("no") {
        parser.word("inherit").then_some(())?;
    }
    if parser.word("not") {
        parser.word("valid").then_some(())?;
    }
    match condition {
        Condition::Rules(rules) if parser.at == parser.tokens.len() => Some(rules),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A word without quotes, in lower case.
    Word(String),
    /// A name in quotes.
    Name(String),
    Number(String),
    Text(String),
    Sign(&'static str),
}

/// The signs a condition that is read has, the longer first.
const SIGNS: [&str; 17] = [
    "::", ">=", "<=", "<>", "!=", "==", ">", "<", "=", "(", ")", ",", "-", "[", "]", ".", ";",
];

/// The tokens of `sql`, or none when it has what no condition that is read has.
fn tokens(engine: Engine, sql: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = sql;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            rest = rest.trim_start();
            continue;
        }
        if engine == Engine::Sqlite {
            if rest.starts_with("--") {
                rest = rest.split_once('\n').map_or("", |(_, after)| after);
                continue;
            }
            if let Some(comment) = rest.strip_prefix("/*") {
                rest = comment.split_once("*/")?.1;
                continue;
            }
        }
        // The information schema of MySQL escapes the quotes of a text.
        if let Some(text) = rest.strip_prefix("\\'").filter(|_| engine == Engine::MySql) {
            let (text, after) = text.split_once("\\'")?;
            if text.contains(['\\', '\'']) || after.starts_with('\'') {
                return None;
            }
            tokens.push(Token::Text(text.to_owned()));
            rest = after;
            continue;
        }
        let bracket = c == '[' && engine == Engine::Sqlite;
        if bracket {
            let (name, after) = rest[1..].split_once(']')?;
            tokens.push(Token::Name(name.to_owned()));
            rest = after;
            continue;
        }
        if matches!(c, '\'' | '"' | '`') {
            let (text, after) = quoted(rest, c)?;
            if c != '\'' {
                tokens.push(Token::Name(text));
            } else if engine == Engine::MySql && text.contains('\\') {
                return None;
            } else {
                tokens.push(Token::Text(text));
            }
            rest = after;
            continue;
        }
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        if c.is_ascii_digit() {
            let end = rest.find(|c| !word(c) && c != '.').unwrap_or(rest.len());
            let number = &rest[..end];
            let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            let (whole, fraction) = number.split_once('.').unwrap_or((number, "0"));
            (digits(whole) && digits(fraction)).then_some(())?;
            tokens.push(Token::Number(number.to_owned()));
            rest = &rest[end..];
            continue;
        }
        if word(c) {
            let end = rest.find(|c| !word(c)).unwrap_or(rest.len());
            tokens.push(Token::Word(rest[..end].to_lowercase()));
            rest = &rest[end..];
            continue;
        }
        let sign = SIGNS.into_iter().find(|sign| rest.starts_with(sign))?;
        tokens.push(Token::Sign(sign));
        rest = &rest[sign.len()..];
    }
    Some(tokens)
}

/// What `text` starts with between two of `quote`, which is written twice within, and what follows it.
fn quoted(text: &str, quote: char) -> Option<(String, &str)> {
    let mut within = String::new();
    let mut chars = text.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        if c == quote && chars.next_if(|(_, next)| *next == quote).is_none() {
            return Some((within, &text[at + 1..]));
        }
        within.push(c);
    }
    None
}

/// What a part of a condition asks.
enum Condition {
    /// That there is no value, which every column that is not required may have.
    Null,
    Rules(Vec<Rule>),
}

enum Operand {
    Column,
    Constant(Constant),
}

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    engine: Engine,
    column: &'a str,
    compared: Compared,
}

impl Parser<'_> {
    fn next_is(&mut self, is: impl Fn(&Token) -> bool) -> bool {
        let found = self.tokens.get(self.at).is_some_and(is);
        self.at += usize::from(found);
        found
    }

    fn word(&mut self, word: &str) -> bool {
        self.next_is(|token| matches!(token, Token::Word(w) if w == word))
    }

    fn sign(&mut self, sign: &str) -> bool {
        self.next_is(|token| matches!(token, Token::Sign(s) if *s == sign))
    }

    /// What `read` reads, or none, back where it started.
    fn attempt<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let start = self.at;
        let found = read(self);
        if found.is_none() {
            self.at = start;
        }
        found
    }

    /// Conditions of which one holds: no value or one other, or lists of values.
    fn any(&mut self) -> Option<Condition> {
        let mut conditions = vec![self.all()?];
        while self.word("or") {
            conditions.push(self.all()?);
        }
        let mut rules: Vec<Vec<Rule>> = conditions
            .into_iter()
            .filter_map(|condition| match condition {
                Condition::Null => None,
                Condition::Rules(rules) => Some(rules),
            })
            .collect();
        if rules.len() < 2 {
            return Some(rules.pop().map_or(Condition::Null, Condition::Rules));
        }
        let mut values = Vec::new();
        for rules in rules {
            let [Rule::OneOf(more)] = rules.as_slice() else {
                return None;
            };
            values.extend(more.iter().cloned());
        }
        Some(Condition::Rules(vec![Rule::OneOf(values)]))
    }

    /// Conditions that all hold.
    fn all(&mut self) -> Option<Condition> {
        let first = self.one()?;
        if !self.word("and") {
            return Some(first);
        }
        let mut all = Vec::new();
        let mut condition = first;
        loop {
            let Condition::Rules(rules) = condition else {
                return None;
            };
            all.extend(rules);
            condition = self.one()?;
            if !self.word("and") {
                let Condition::Rules(rules) = condition else {
                    return None;
                };
                all.extend(rules);
                return Some(Condition::Rules(all));
            }
        }
    }

    fn one(&mut self) -> Option<Condition> {
        if let Some(condition) = self.attempt(Self::comparison) {
            return Some(condition);
        }
        self.sign("(").then_some(())?;
        let condition = self.any()?;
        self.sign(")").then_some(condition)
    }

    fn comparison(&mut self) -> Option<Condition> {
        let left = self.operand()?;
        if let Operand::Column = left {
            if self.word("is") {
                return self.word("null").then_some(Condition::Null);
            }
            if self.word("between") {
                let min = self.constant()?;
                self.word("and").then_some(())?;
                let max = self.constant()?;
                return Some(Condition::Rules(vec![
                    Rule::Min(min, Bound::Included),
                    Rule::Max(max, Bound::Included),
                ]));
            }
            if self.word("in") {
                self.sign("(").then_some(())?;
                let values = self.constants()?;
                return self.sign(")").then_some(Condition::Rules(vec![Rule::OneOf(values)]));
            }
        }
        let Some(Token::Sign(sign)) = self.tokens.get(self.at).cloned() else {
            return None;
        };
        self.at += 1;
        if matches!(left, Operand::Column) && sign == "=" && self.word("any") {
            self.sign("(").then_some(())?;
            let values = self.array()?;
            return self.sign(")").then_some(Condition::Rules(vec![Rule::OneOf(values)]));
        }
        let (constant, flipped) = match (left, self.operand()?) {
            (Operand::Column, Operand::Constant(constant)) => (constant, false),
            (Operand::Constant(constant), Operand::Column) => (constant, true),
            _ => return None,
        };
        let rule = match (sign, flipped) {
            ("=" | "==", _) => Rule::OneOf(vec![constant]),
            (">=", false) | ("<=", true) => Rule::Min(constant, Bound::Included),
            (">", false) | ("<", true) => Rule::Min(constant, Bound::Excluded),
            ("<=", false) | (">=", true) => Rule::Max(constant, Bound::Included),
            ("<", false) | (">", true) => Rule::Max(constant, Bound::Excluded),
            // A form reads an empty text as none.
            ("<>" | "!=", _) if constant == Constant::Text(String::new()) => return Some(Condition::Rules(Vec::new())),
            _ => return None,
        };
        Some(Condition::Rules(vec![rule]))
    }

    /// The column, cast to no type that changes how it compares, or a constant.
    fn operand(&mut self) -> Option<Operand> {
        self.attempt(Self::column)
            .map(|()| Operand::Column)
            .or_else(|| self.attempt(Self::constant).map(Operand::Constant))
    }

    fn column(&mut self) -> Option<()> {
        if self.sign("(") {
            self.column()?;
            self.sign(")").then_some(())?;
        } else {
            let (column, engine) = (self.column, self.engine);
            self.next_is(|token| match token {
                Token::Word(name) => name.eq_ignore_ascii_case(column),
                Token::Name(name) if engine == Engine::Postgres => name == column,
                Token::Name(name) => name.eq_ignore_ascii_case(column),
                _ => false,
            })
            .then_some(())?;
        }
        while self.sign("::") {
            let to = self.type_name()?;
            let same = match self.compared {
                Compared::Text => matches!(to.as_str(), "text" | "character varying" | "bpchar"),
                Compared::Number => matches!(to.as_str(), "numeric" | "double precision"),
                Compared::Other => false,
            };
            same.then_some(())?;
        }
        Some(())
    }

    fn constant(&mut self) -> Option<Constant> {
        let mut constant = if self.sign("(") {
            let constant = self.constant()?;
            self.sign(")").then_some(constant)?
        } else {
            let negative = self.sign("-");
            // The character set of a text of MySQL, or that it is a date.
            let engine = self.engine;
            let introduced = !negative
                && self.next_is(
                    |t| matches!(t, Token::Word(w) if w == "date" || (engine == Engine::MySql && w.starts_with('_'))),
                );
            let constant = match self.tokens.get(self.at)? {
                Token::Number(number) if !introduced => {
                    Constant::Number(format!("{}{number}", if negative { "-" } else { "" }))
                }
                Token::Text(text) if !negative => Constant::Text(text.clone()),
                _ => return None,
            };
            self.at += 1;
            constant
        };
        while self.sign("::") {
            constant = cast(constant, &self.type_name()?)?;
        }
        Some(constant)
    }

    fn constants(&mut self) -> Option<Vec<Constant>> {
        let mut constants = vec![self.constant()?];
        while self.sign(",") {
            constants.push(self.constant()?);
        }
        Some(constants)
    }

    /// An array of constants, as PostgreSQL writes a list of values.
    fn array(&mut self) -> Option<Vec<Constant>> {
        let values = if self.sign("(") {
            let values = self.array()?;
            self.sign(")").then_some(values)?
        } else {
            self.word("array").then_some(())?;
            self.sign("[").then_some(())?;
            let values = self.constants()?;
            self.sign("]").then_some(values)?
        };
        while self.sign("::") {
            self.type_name()?;
            self.sign("[").then_some(())?;
            self.sign("]").then_some(())?;
        }
        Some(values)
    }

    /// The name of a type without a size, which would change what is cast to it.
    fn type_name(&mut self) -> Option<String> {
        let mut words: Vec<String> = Vec::new();
        while let Some(Token::Word(word)) = self.tokens.get(self.at) {
            if matches!(word.as_str(), "and" | "or" | "is" | "in" | "between" | "not") {
                break;
            }
            words.push(word.clone());
            self.at += 1;
        }
        let sized = matches!(self.tokens.get(self.at), Some(Token::Sign("(" | ".")));
        (!words.is_empty() && !sized).then(|| words.join(" "))
    }
}

/// `constant` cast to the type `to`, unless that changes it: a fraction to a whole number.
fn cast(constant: Constant, to: &str) -> Option<Constant> {
    let whole = matches!(to, "integer" | "bigint" | "smallint");
    if !whole && !matches!(to, "numeric" | "double precision" | "real") {
        return Some(constant);
    }
    let (Constant::Number(number) | Constant::Text(number)) = constant;
    let digits = number.strip_prefix('-').unwrap_or(&number);
    let (before, after) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    (plain(before) && plain(after) && !(whole && digits.contains('.'))).then_some(Constant::Number(number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Constant {
        Constant::Number(text.to_owned())
    }

    fn texts(texts: &[&str]) -> Vec<Rule> {
        vec![Rule::OneOf(
            texts.iter().map(|t| Constant::Text((*t).to_owned())).collect(),
        )]
    }

    fn min(text: &str) -> Rule {
        Rule::Min(number(text), Bound::Included)
    }

    fn max(text: &str) -> Rule {
        Rule::Max(number(text), Bound::Included)
    }

    #[test]
    fn the_conditions_of_postgresql_are_read() {
        let read = |definition: &str, compared| rules(Engine::Postgres, definition, "a", compared);
        let numbers = |definition| read(definition, Compared::Number);
        assert_eq!(numbers("CHECK ((a >= (0)::numeric))"), Some(vec![min("0")]));
        assert_eq!(
            numbers("CHECK (((a >= 1) AND (a <= 5))) NOT VALID"),
            Some(vec![min("1"), max("5")])
        );
        assert_eq!(
            numbers("CHECK (((a IS NULL) OR (a > '-1'::integer)))"),
            Some(vec![Rule::Min(number("-1"), Bound::Excluded)])
        );
        assert_eq!(
            numbers("CHECK ((a = ANY (ARRAY[10, 20])))"),
            Some(vec![Rule::OneOf(vec![number("10"), number("20")])])
        );
        let words = |definition| read(definition, Compared::Text);
        assert_eq!(
            words("CHECK (((a)::text = ANY ((ARRAY['x'::character varying, 'it''s'::character varying])::text[])))"),
            Some(texts(&["x", "it's"]))
        );
        // The same condition, as PostgreSQL writes it once a dump of it is restored.
        assert_eq!(
            words(
                "CHECK (((a)::text = ANY (ARRAY[('x'::character varying)::text, ('it''s'::character varying)::text])))"
            ),
            Some(texts(&["x", "it's"]))
        );
        assert_eq!(
            words("CHECK (((a = 'x'::text) OR (a = 'y'::text)))"),
            Some(texts(&["x", "y"]))
        );
        assert_eq!(words("CHECK ((a <> ''::text))"), Some(Vec::new()));
        assert_eq!(
            read("CHECK ((a >= '2000-01-01'::date))", Compared::Other),
            Some(vec![Rule::Min(
                Constant::Text("2000-01-01".to_owned()),
                Bound::Included
            )])
        );
        for left in [
            "CHECK ((char_length(a) > 3))",
            "CHECK ((a ~ '^x'::text))",
            "CHECK (((a >= 1) OR (a <= -5)))",
            "CHECK (((a)::integer >= 1))",
            "CHECK (((a % 2) = 0))",
            "CHECK ((a <> 5))",
            "CHECK ((a IS NOT NULL))",
            "CHECK ((NOT (a > 5)))",
            "CHECK ((a >= 0)) NOT ENFORCED",
            "CHECK (((a >= 1) AND (b >= 1)))",
            "CHECK ((a >= (1.5)::integer))",
            "CHECK ((\"A\" >= 1))",
        ] {
            assert_eq!(numbers(left), None, "{left}");
        }
    }

    #[test]
    fn the_conditions_of_mysql_mariadb_and_sqlite_are_read() {
        let number_rules = |engine, definition| rules(engine, definition, "a", Compared::Number);
        let text_rules = |engine, definition| rules(engine, definition, "a", Compared::Text);
        assert_eq!(
            number_rules(Engine::MySql, "CHECK (`a` between 1 and 5)"),
            Some(vec![min("1"), max("5")])
        );
        assert_eq!(
            number_rules(Engine::MySql, "CHECK ((`a` >= 1) and (`a` <= 5))"),
            Some(vec![min("1"), max("5")])
        );
        assert_eq!(
            text_rules(Engine::MySql, r"CHECK (`a` in (_utf8mb4\'x\',_utf8mb4\'y\'))"),
            Some(texts(&["x", "y"]))
        );
        assert_eq!(
            text_rules(Engine::MySql, "CHECK (`a` in ('x','y'))"),
            Some(texts(&["x", "y"]))
        );
        assert_eq!(text_rules(Engine::MySql, r"CHECK (`a` in ('it\'s','y'))"), None);
        assert_eq!(
            number_rules(Engine::Sqlite, "CHECK (0 < [A] -- more\n)"),
            Some(vec![Rule::Min(number("0"), Bound::Excluded)])
        );
        assert_eq!(
            text_rules(Engine::Sqlite, "CHECK (\"a\" IN ('x', 'y') OR a IS NULL)"),
            Some(texts(&["x", "y"]))
        );
        assert_eq!(number_rules(Engine::Sqlite, "CHECK (a > 1e3)"), None);
        assert_eq!(
            number_rules(Engine::Sqlite, "CHECK (a BETWEEN 1 AND 5 COLLATE x)"),
            None
        );
    }
}
