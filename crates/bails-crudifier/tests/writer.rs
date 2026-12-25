//! The writer (#864) on the small rental shop of `fixtures/shop.sql`: the project it writes is the one in
//! `snapshots/shop`, which CI builds and tests with its `tests/shop.rs`, and its notes those of `snapshots/shop-notes.txt`. Run with
//! `BAILS_CRUDIFIER_BLESS=1` to write them there after a change of the writer.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use bails_crudifier::{Database, Source, WriteOptions, plan, write};

mod common;

/// The files of `dir` and its folders, by their paths relative to `root`, but Cargo's.
fn files(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let relative = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        // `tests/shop.rs` is the test of the application written, which CI runs.
        if relative == "target" || relative == "Cargo.lock" || relative == "tests" {
            continue;
        }
        if path.is_dir() {
            files(root, &path, found);
        } else {
            found.insert(relative);
        }
    }
}

/// The shop as [`common::read`] reads it, large, and the options of its project, whose Bails is at `bails`.
fn large(mut database: Database, bails: &str) -> (Database, WriteOptions) {
    // What the statistics of a shop with many films would say: films are picked, and their descriptions ticked.
    for relation in database.relations.iter_mut().filter(|r| r.name == "film") {
        relation.large = true;
        for column in relation.columns.iter_mut().filter(|c| c.name == "description") {
            column.few_values = true;
        }
    }
    let options = WriteOptions {
        name: "shop-admin".to_owned(),
        bails: Source::Path(bails.to_owned()),
        mcp: true,
        ..WriteOptions::default()
    };
    (database, options)
}

/// A project written before #1512 stays one crate: CI writes it into the folder `BAILS_CRUDIFIER_ONE_CRATE` names, and
/// checks that it compiles, here without saved views.
#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_writes_the_shop_s_project_as_one_crate() {
    let (database, _pool, _container) = common::read("crudifier_writer_one").await;
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (database, mut options) = large(database, &repository.canonicalize().unwrap().to_string_lossy());
    options.crates = None;
    options.views = false;
    let project = write(&database, &plan(&database), &options);
    assert!(!project.files.keys().any(|path| path.starts_with("crates/")));
    assert!(project.files["src/sales/rental.rs"].contains("pub struct Rental {"));
    assert!(project.files["src/sales/rental.rs"].contains(".link_to::<crate::public::film::Page, _, _, _>("));
    if let Some(dir) = std::env::var_os("BAILS_CRUDIFIER_ONE_CRATE") {
        project.save(Path::new(&dir)).unwrap();
    }
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_writes_the_shop_s_project() {
    let (database, _pool, _container) = common::read("crudifier_writer").await;
    // The repository's root, from `crates/bails-crudifier/tests/snapshots/shop`.
    let (database, options) = large(database, "../../../../..");
    let project = write(&database, &plan(&database), &options);
    let notes: String = project
        .notes
        .iter()
        .map(|n| {
            let column = n.column.as_deref().map(|c| format!(".{c}")).unwrap_or_default();
            format!("{}.{}{column}: {}\n", n.schema, n.relation, n.message)
        })
        .collect();

    let snapshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let dir = snapshots.join("shop");
    if std::env::var_os("BAILS_CRUDIFIER_BLESS").is_some() {
        let mut old = BTreeSet::new();
        if dir.exists() {
            files(&dir, &dir, &mut old);
        }
        for path in old {
            fs::remove_file(dir.join(path)).unwrap();
        }
        project.save(&dir).unwrap();
        fs::write(snapshots.join("shop-notes.txt"), &notes).unwrap();
    }

    assert_eq!(fs::read_to_string(snapshots.join("shop-notes.txt")).unwrap(), notes);
    let mut written = BTreeSet::new();
    files(&dir, &dir, &mut written);
    assert_eq!(written, project.files.keys().cloned().collect::<BTreeSet<_>>());
    for (path, content) in &project.files {
        assert_eq!(&fs::read_to_string(dir.join(path)).unwrap(), content, "{path}");
    }
}
