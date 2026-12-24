//! The templates the guide's pages show are the files their code compiles with.

use std::fs;
use std::path::Path;

/// The templates that `page` shows, each compared with its file.
fn shown(page: &str) -> usize {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let page = fs::read_to_string(root.join("../../docs").join(page)).unwrap();
    let mut shown = 0;
    for block in page.split("```html\n").skip(1) {
        let block = block.split("```").next().unwrap();
        let block = block
            .strip_prefix("<!-- src/")
            .expect("a template begins with its name");
        let (name, html) = block.split_once(" -->\n").expect("the name, then its HTML");
        let file = fs::read_to_string(root.join("src").join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(html, file, "{name}");
        shown += 1;
    }
    shown
}

#[test]
fn the_templates_shown_are_the_files() {
    assert_eq!(shown("migrating-from-wicket.md"), 1);
    assert_eq!(shown("reusing-components.md"), 5);
    assert_eq!(shown("tutorial.md"), 4);
}
