//! The templates the guide's pages show are the files their code compiles with.

use std::fs;
use std::path::Path;

#[test]
fn the_templates_shown_are_the_files() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let page = fs::read_to_string(root.join("../../docs/reusing-components.md")).unwrap();
    let mut shown = 0;
    for block in page.split("```html\n").skip(1) {
        let block = block.split("```").next().unwrap();
        for file in block.split("<!-- src/").skip(1) {
            let (name, html) = file.split_once(" -->\n").expect("a template's name, then its HTML");
            let file =
                fs::read_to_string(root.join("src").join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(html.trim(), file.trim(), "{name}");
            shown += 1;
        }
    }
    assert_eq!(shown, 5, "the page shows its templates");
}
