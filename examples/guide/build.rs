//! Writes the doc tests of the guide's pages: each Rust block of a page, with the blocks before it hidden above it, so
//! a page reads as one program and repeats nothing.

use std::path::Path;
use std::{env, fs};

const PAGES: [&str; 1] = ["reusing-components"];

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
            None if line == "```rust" => {
                tests.push_str(&format!("The block at line {number}:\n\n```\n{before}"));
                block = Some(String::new());
            }
            None => {}
            Some(code) if line == "```" => {
                tests.push_str(code);
                if !code.contains("fn main()") {
                    tests.push_str("# fn main() {}\n");
                }
                tests.push_str("```\n\n");
                // `# ` hides a line; one that begins with `#`, as an attribute, is hidden the same way.
                before.extend(code.lines().map(|line| format!("# {line}\n")));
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
