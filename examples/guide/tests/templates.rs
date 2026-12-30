//! The templates and the texts the guide's pages show are the files their code compiles with, and the converters write
//! the ones they are said to.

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
    assert_eq!(shown("converting-an-application.md"), 3);
    assert_eq!(shown("crud.md"), 1);
    assert_eq!(shown("forms.md"), 1);
    assert_eq!(shown("migrating-from-wicket.md"), 1);
    assert_eq!(shown("reusing-components.md"), 5);
    assert_eq!(shown("signing-in.md"), 2);
    assert_eq!(shown("tutorial.md"), 4);
}

/// The blocks of `docs/converting-an-application.md` in `language`, each with the name its first line gives it between
/// `before` and `after`.
fn blocks(language: &str, before: &str, after: &str) -> Vec<(String, String)> {
    blocks_of("converting-an-application.md", language, before, after)
}

/// The same of `page`.
fn blocks_of(page: &str, language: &str, before: &str, after: &str) -> Vec<(String, String)> {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(page);
    let page = fs::read_to_string(page).unwrap();
    let (start, end) = (format!("```{language}\n{before}"), format!("{after}\n"));
    let blocks = page.split(&start).skip(1);
    let blocks = blocks.map(|block| block.split("```").next().unwrap().split_once(&end).unwrap());
    blocks.map(|(name, text)| (name.to_owned(), text.to_owned())).collect()
}

#[test]
fn the_texts_shown_are_the_files() {
    let mut texts = blocks("ftl", "# ", "");
    texts.extend(blocks_of("crud.md", "ftl", "# ", ""));
    assert_eq!(texts.len(), 3);
    for (name, text) in texts {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(&name);
        assert_eq!(text, fs::read_to_string(file).unwrap(), "{name}");
    }
}

/// The templates and the texts of the Wicket application the page shows, with a Java class for each template, in a
/// folder named after the test `name`, which gives what `convert` makes of it.
fn converted<T>(name: &str, convert: impl FnOnce(&Path) -> T) -> T {
    let folder = std::env::temp_dir().join(format!("bails-guide-{name}-{}", std::process::id()));
    let templates = blocks("xml", "<!-- ", " -->");
    assert_eq!(templates.len(), 3);
    let texts = blocks("properties", "# ", "");
    assert_eq!(texts.len(), 2);
    for (name, holds) in templates.iter().chain(&texts) {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, holds).unwrap();
        let class = file.file_stem().unwrap().to_str().unwrap();
        let parent = if class == "BasePage" { "WebPage" } else { "BasePage" };
        fs::write(
            file.with_extension("java"),
            format!("class {class} extends {parent} {{}}"),
        )
        .unwrap();
    }
    let converted = convert(&folder);
    fs::remove_dir_all(&folder).unwrap();
    converted
}

#[test]
fn the_converter_writes_the_texts_shown_and_leaves_nothing_to_do() {
    let texts = converted("texts", |folder| {
        bails_convert::texts::convert(&[folder.to_owned()], "en")
    });
    let texts = texts.unwrap();
    assert!(texts.failed.is_empty());
    let written: Vec<_> = texts.files.iter().map(|f| (f.to.clone(), f.ftl.clone())).collect();
    assert_eq!(written, blocks("ftl", "# texts/", ""));
    for file in &texts.files {
        assert_eq!((&file.notes[..], &file.refused), (&[][..], &None), "{}", file.to);
    }
    let count: usize = texts.files.iter().map(|file| file.count).sum();
    assert_eq!((texts.files.len(), count), (2, 8), "the page says so");
}

#[test]
fn the_converter_writes_the_templates_shown_and_leaves_nothing_to_do() {
    let converted = converted("templates", |folder| {
        bails_convert::templates::convert(&[folder.to_owned()])
    });

    let converted = converted.unwrap();
    assert!(converted.failed.is_empty());
    let written: Vec<_> = converted
        .templates
        .iter()
        .map(|t| (t.to.clone(), t.html.clone()))
        .collect();
    let mut shown = blocks("html", "<!-- src/", " -->");
    shown.sort();
    assert_eq!(written, shown);
    for template in &converted.templates {
        assert_eq!(
            (&template.notes[..], &template.refused),
            (&[][..], &None),
            "{}",
            template.to
        );
    }
}
