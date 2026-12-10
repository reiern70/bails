//! What the writing case of the rich text page checks and suggests with, without a service: a proofreader of a few
//! words spelled wrong in English, German, Spanish and French, of a word said twice and of two blanks; the people to
//! mention after `@`, the topics after `#`, and the terms completing a word on Ctrl+Space.

use antilia_widgets::rich_text::{RichTextIssue, RichTextIssueKind, RichTextSuggester, RichTextSuggestion};

use crate::frame::text;

/// The words spelled wrong the proofreader knows, and their replacements.
const MISSPELLED: &[(&str, &[&str])] = &[
    ("teh", &["the"]),
    ("recieve", &["receive"]),
    ("seperate", &["separate"]),
    ("definately", &["definitely"]),
    ("occured", &["occurred"]),
    ("wich", &["which", "witch"]),
    ("accomodate", &["accommodate"]),
    ("tommorow", &["tomorrow"]),
    ("vieleicht", &["vielleicht"]),
    ("nähmlich", &["nämlich"]),
    ("wiederspiegeln", &["widerspiegeln"]),
    ("aver", &["a ver", "haber"]),
    ("nesesario", &["necesario"]),
    ("ojala", &["ojalá"]),
    ("apareil", &["appareil"]),
    ("developement", &["développement"]),
];

/// The people to mention: pioneers of computing, at example.org.
const PEOPLE: &[(&str, &str)] = &[
    ("ada", "Ada Lovelace"),
    ("alan", "Alan Turing"),
    ("grace", "Grace Hopper"),
    ("edsger", "Edsger Dijkstra"),
    ("barbara", "Barbara Liskov"),
    ("donald", "Donald Knuth"),
    ("margaret", "Margaret Hamilton"),
    ("dennis", "Dennis Ritchie"),
    ("frances", "Frances Allen"),
    ("tim", "Tim Berners-Lee"),
    ("radia", "Radia Perlman"),
    ("john", "John von Neumann"),
];

/// The topics to mention after `#`.
const TOPICS: &[&str] = &[
    "accessibility",
    "design",
    "release",
    "review",
    "security",
    "testing",
    "bails",
    "tiptap",
];

/// The terms completing a word on Ctrl+Space.
const TERMS: &[&str] = &[
    "Bails",
    "accessibility",
    "component",
    "ProseMirror",
    "proofreader",
    "rich text editor",
    "suggestion",
    "Rust",
    "Tiptap",
    "TypeScript",
    "bails-test",
];

/// What the proofreader says of a word spelled wrong, of a word said twice and of two blanks.
struct Said {
    misspelled: String,
    repeated: String,
    blanks: String,
}

/// The words of `text`, letters each, with where they are.
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, character) in text.char_indices().chain([(text.len(), ' ')]) {
        match (character.is_alphabetic(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                found.push((from, &text[from..at]));
                start = None;
            }
            _ => {}
        }
    }
    found
}

/// The issues the proofreader finds in `text`.
fn issues(text: &str, said: &Said) -> Vec<RichTextIssue> {
    let words = words(text);
    let mut issues = Vec::new();
    for (at, word) in &words {
        let lower = word.to_lowercase();
        if let Some((_, replacements)) = MISSPELLED.iter().find(|(wrong, _)| *wrong == lower) {
            let replacements = replacements.iter().map(|replacement| {
                let mut letters = replacement.chars();
                match (word.chars().next(), letters.next()) {
                    (Some(first), Some(head)) if first.is_uppercase() => head.to_uppercase().chain(letters).collect(),
                    _ => (*replacement).to_owned(),
                }
            });
            issues.push(
                RichTextIssue::spelling(*at..at + word.len(), replacements)
                    .message(&said.misspelled)
                    .rule("DEMO_SPELLING"),
            );
        }
    }
    for pair in words.windows(2) {
        let [(first, one), (second, other)] = pair else {
            continue;
        };
        if one.to_lowercase() == other.to_lowercase() && &text[first + one.len()..*second] == " " {
            issues.push(
                RichTextIssue::new(*first..second + other.len(), RichTextIssueKind::Grammar)
                    .message(&said.repeated)
                    .replacements([*one])
                    .rule("DEMO_REPEATED"),
            );
        }
    }
    let blank = |character: char| matches!(character, ' ' | '\u{a0}');
    let mut run: Option<usize> = None;
    for (at, character) in text.char_indices() {
        match (blank(character), run) {
            (true, None) => run = Some(at),
            (false, Some(from)) => {
                if from > 0 && text[from..at].chars().count() >= 2 {
                    issues.push(
                        RichTextIssue::new(from..at, RichTextIssueKind::Style)
                            .message(&said.blanks)
                            .replacements([" "])
                            .rule("DEMO_BLANKS"),
                    );
                }
                run = None;
            }
            _ => {}
        }
    }
    issues.sort_by_key(|issue| issue.range.start);
    issues
}

/// The proofreader of the page, saying what it finds in the language of the request.
pub fn proofreader(texts: &[String], _language: Option<&str>) -> Vec<Vec<RichTextIssue>> {
    let said = Said {
        misspelled: text("rich-text-misspelled"),
        repeated: text("rich-text-repeated"),
        blanks: text("rich-text-two-blanks"),
    };
    texts.iter().map(|each| issues(each, &said)).collect()
}

/// The people whose name, or a word of it, starts with the query.
pub fn people() -> RichTextSuggester {
    RichTextSuggester::mentions("people", '@', |query: &str, max: usize| {
        let start = query.to_lowercase();
        PEOPLE
            .iter()
            .filter(|(_, name)| {
                name.to_lowercase()
                    .split([' ', '-'])
                    .any(|word| word.starts_with(&start))
            })
            .take(max)
            .map(|(id, name)| RichTextSuggestion::new(*id, *name).detail(format!("{id}@example.org")))
            .collect()
    })
}

/// The topics starting with the query.
pub fn topics() -> RichTextSuggester {
    RichTextSuggester::mentions("topics", '#', |query: &str, max: usize| {
        let start = query.to_lowercase();
        TOPICS
            .iter()
            .filter(|topic| topic.starts_with(&start))
            .take(max)
            .map(|topic| RichTextSuggestion::new(*topic, *topic))
            .collect()
    })
}

/// The terms starting with the word before the cursor.
pub fn terms() -> RichTextSuggester {
    RichTextSuggester::words("terms", TERMS.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proofreader_finds_its_words_a_word_said_twice_and_two_blanks() {
        let said = Said {
            misspelled: "m".to_owned(),
            repeated: "r".to_owned(),
            blanks: "b".to_owned(),
        };
        let found = issues("Teh word said said \u{a0}twice", &said);
        let ranges: Vec<_> = found.iter().map(|issue| (issue.range.clone(), issue.kind)).collect();
        assert_eq!(
            ranges,
            vec![
                (0..3, RichTextIssueKind::Spelling),
                (9..18, RichTextIssueKind::Grammar),
                (18..21, RichTextIssueKind::Style),
            ]
        );
        assert_eq!(found[0].replacements, vec!["The"]);
    }
}
