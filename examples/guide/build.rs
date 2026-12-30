//! Writes the doc tests of the guide's pages: each Rust block of a page, with the blocks before it hidden above it, so
//! a page reads as one program and repeats nothing. A block that names what a later one defines is marked `ignore`, and
//! compiled with that one. One marked `ignore,generated` shows what a command writes, and is no part of the program. A
//! block with a `main` is not taken into those after it, and one of `#[tokio::test]`s, from a module of its own, runs
//! them.

use std::path::Path;
use std::{env, fs};

const PAGES: [&str; 8] = [
    "converting-an-application",
    "crud",
    "deploying",
    "forms",
    "migrating-from-wicket",
    "reusing-components",
    "signing-in",
    "tutorial",
];

fn main() {
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    for page in PAGES {
        let path = format!("../../docs/{page}.md");
        println!("cargo::rerun-if-changed={path}");
        let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        fs::write(Path::new(&out).join(format!("{page}.md")), doc_tests(&text)).expect("OUT_DIR is written");
    }
}

/// The page's ```` ```rust ```` blocks as doc tests, each under the hidden lines of those before it.
fn doc_tests(page: &str) -> String {
    let mut tests = String::new();
    let mut before = String::new();
    let mut block: Option<String> = None;
    for (number, line) in (1..).zip(page.lines()) {
        match &mut block {
            None if ["```rust", "```rust,no_run", "```rust,ignore"].contains(&line) => {
                let fence = line.replace("rust", "").replace(',', "");
                tests.push_str(&format!("The block at line {number}:\n\n{fence}\n{before}"));
                block = Some(String::new());
            }
            None => {}
            Some(code) if line == "```" => {
                let runs = without_test_module(code);
                tests.push_str(code);
                if code.contains("fn main()") {
                    // Its page may have another `main` further on.
                } else {
                    tests.push_str(&main_of(&runs));
                    before.extend(code.lines().map(|line| format!("# {line}\n")));
                }
                tests.push_str("```\n\n");
                block = None;
            }
            Some(code) => {
                code.push_str(line);
                code.push('\n');
            }
        }
    }
    assert!(block.is_none(), "a Rust block is not closed");
    tests
}

/// Takes out of `code` what only its place in a module of tests needs, and gives the names of its tests.
fn without_test_module(code: &mut String) -> Vec<String> {
    let mut names = Vec::new();
    let mut kept = String::new();
    let mut lines = code.lines();
    while let Some(line) = lines.next() {
        if line == "#[tokio::test]" {
            let test = lines.next().expect("a test follows its attribute");
            let name = test.strip_prefix("async fn ").and_then(|test| test.split('(').next());
            names.push(name.expect("a test is an `async fn`").to_owned());
            kept.push_str(&format!("{test}\n"));
        } else if line != "use super::*;" {
            kept.push_str(&format!("{line}\n"));
        }
    }
    *code = kept;
    names
}

/// The hidden `main` that runs `tests`.
fn main_of(tests: &[String]) -> String {
    if tests.is_empty() {
        return "# fn main() {}\n".to_owned();
    }
    let calls: String = tests.iter().map(|test| format!("#     {test}().await;\n")).collect();
    format!("# #[tokio::main(flavor = \"current_thread\")]\n# async fn main() {{\n{calls}# }}\n")
}
