//! The tags of each example on the index (#397), the widgets and features it shows, stay true to its code: each tag's
//! [evidence](Feature::evidence) is in the example's Rust sources, its comments left out.

use std::fs;
use std::path::Path;

use bails_site::{EXAMPLES, Feature};

/// The Rust sources of the example `name`, `src/*.rs`, without their comments' lines.
fn code(name: &str) -> String {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
        .join("src");
    let mut code = String::new();
    for entry in fs::read_dir(&src).unwrap_or_else(|error| panic!("{}: {error}", src.display())) {
        let path = entry.expect("an entry reads").path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let source = fs::read_to_string(&path).expect("a source reads");
            for line in source.lines().filter(|line| !line.trim_start().starts_with("//")) {
                code.push_str(line);
                code.push('\n');
            }
        }
    }
    code
}

#[test]
fn every_examples_tags_are_true_to_its_code() {
    let mut problems = Vec::new();
    for (name, _, features) in EXAMPLES {
        if features.is_empty() {
            problems.push(format!("{name} has no tags"));
        }
        let code = code(name);
        for (at, feature) in features.iter().enumerate() {
            if features[..at].contains(feature) {
                problems.push(format!("{name} has {feature:?} twice"));
            }
            if !feature.evidence().iter().any(|evidence| code.contains(evidence)) {
                problems.push(format!(
                    "{name} shows {feature:?}, but its code has none of {:?}",
                    feature.evidence()
                ));
            }
        }
    }
    assert!(problems.is_empty(), "the examples' tags:\n{}", problems.join("\n"));
}

#[test]
fn a_tag_without_its_evidence_is_found() {
    assert!(!code("counter").contains(Feature::Tabs.evidence()[0]));
    assert!(code("account").contains(Feature::Tabs.evidence()[0]));
}
