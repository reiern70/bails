//! Every example speaks English, Spanish, French and German, with the same texts in each (#224): its `texts/` folder
//! has the same Fluent files for each language, the application's (`en.ftl`) and its templates' (`en/page.ftl`), and
//! each file the same keys as in the others. Each example's own test checks its texts with `Texts::check` as well,
//! which knows the keys its templates use.
//!
//! The examples not translated yet are in [`PENDING`], which shrinks as they are; one in it that speaks the four
//! languages already fails the test, so it is taken out.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The languages every example speaks.
const LANGUAGES: [&str; 4] = ["en", "es", "fr", "de"];

/// The examples whose texts are still to come (#224).
const PENDING: &[&str] = &[
    "account", "album", "booking", "claims", "notes", "people", "tasks", "workshop",
];

/// The crates in `examples/` that are not applications: the favicon's files, and the style sheets of the frameworks
/// of CSS that the widgets' looks are made of (#223).
const NOT_EXAMPLES: &[&str] = &["favicon", "frameworks"];

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// The names of the examples: the folders of `examples/` with a crate.
fn names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(examples())
        .expect("examples/ reads")
        .map(|entry| entry.expect("an entry reads").path())
        .filter(|path| path.join("Cargo.toml").is_file())
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .filter(|name| !NOT_EXAMPLES.contains(&name.as_str()))
        .collect();
    names.sort();
    names
}

/// The Fluent files of `language` in `texts`, by their path with the language taken out: `.ftl` for `en.ftl`, `/page.ftl`
/// for `en/page.ftl`.
fn files(texts: &Path, language: &str) -> BTreeMap<String, PathBuf> {
    let mut files = BTreeMap::new();
    let application = texts.join(format!("{language}.ftl"));
    if application.is_file() {
        files.insert(".ftl".to_owned(), application);
    }
    if let Ok(entries) = fs::read_dir(texts.join(language)) {
        for entry in entries {
            let path = entry.expect("an entry reads").path();
            if path.extension().is_some_and(|extension| extension == "ftl") {
                let name = path.file_name().unwrap().to_string_lossy();
                files.insert(format!("/{name}"), path);
            }
        }
    }
    files
}

/// The keys of the Fluent source `ftl`: its messages and terms, `title`, `-brand`, and their attributes,
/// `email.placeholder`.
fn keys(ftl: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut message = None;
    for line in ftl.lines() {
        if line.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-') {
            let name = line.split('=').next().unwrap_or_default().trim();
            message = Some(name.to_owned());
            keys.insert(name.to_owned());
        } else if let (Some(attribute), Some(message)) = (line.trim_start().strip_prefix('.'), &message)
            && line.starts_with(char::is_whitespace)
        {
            let name = attribute.split('=').next().unwrap_or_default().trim();
            keys.insert(format!("{message}.{name}"));
        } else if line.starts_with('#') {
            message = None;
        }
    }
    keys
}

#[test]
fn every_example_has_the_same_texts_in_every_language() {
    let mut problems = Vec::new();
    for name in names() {
        let texts = examples().join(&name).join("texts");
        let by_language: Vec<(&str, BTreeMap<String, PathBuf>)> = LANGUAGES
            .iter()
            .map(|&language| (language, files(&texts, language)))
            .collect();
        let speaks_all = by_language.iter().all(|(_, files)| !files.is_empty());
        if PENDING.contains(&name.as_str()) {
            if speaks_all {
                problems.push(format!("{name} speaks every language: take it out of PENDING"));
            }
            continue;
        }
        let (_, english) = &by_language[0];
        if english.is_empty() {
            problems.push(format!("{name} has no texts in English"));
            continue;
        }
        for (language, files) in &by_language[1..] {
            let wanted: BTreeSet<&String> = english.keys().collect();
            let found: BTreeSet<&String> = files.keys().collect();
            for missing in wanted.difference(&found) {
                problems.push(format!("{name} lacks texts/{language}{missing}"));
            }
            for extra in found.difference(&wanted) {
                problems.push(format!("{name} has texts/{language}{extra}, which English lacks"));
            }
            for (file, path) in files {
                let Some(english_path) = english.get(file) else {
                    continue;
                };
                let english_keys = keys(&fs::read_to_string(english_path).expect("the file reads"));
                let keys = keys(&fs::read_to_string(path).expect("the file reads"));
                for missing in english_keys.difference(&keys) {
                    problems.push(format!("{name}: texts/{language}{file} lacks `{missing}`"));
                }
                for extra in keys.difference(&english_keys) {
                    problems.push(format!(
                        "{name}: texts/{language}{file} has `{extra}`, which English lacks"
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "the examples' texts:\n{}", problems.join("\n"));
}

#[test]
fn pending_names_examples() {
    let names = names();
    for pending in PENDING {
        assert!(names.iter().any(|name| name == pending), "{pending} is no example");
    }
}

#[test]
fn the_layout_leaves_the_lang_to_the_request() {
    let layout = fs::read_to_string(examples().join("layout.html")).expect("the layout reads");
    let tag = layout
        .find("<html")
        .map(|at| &layout[at..])
        .expect("the layout has <html>");
    let tag = &tag[..tag.find('>').expect("the tag ends")];
    assert!(
        !tag.contains("lang"),
        "Bails writes the lang of each request (#252): {tag}"
    );
}

#[test]
fn the_keys_are_those_of_the_messages_terms_and_attributes() {
    let ftl = "# A comment = not a key\n\
               -brand = Bails\n\
               title = Orders\n\
               email =\n    .placeholder = you@example.com\n\
               count =\n    { $count ->\n        [one] One\n       *[other] { $count }\n    }\n";
    assert_eq!(
        keys(ftl),
        ["-brand", "count", "email", "email.placeholder", "title"]
            .map(str::to_owned)
            .into()
    );
}
