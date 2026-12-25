//! What the converters write today from the application in `wicket/` is what this example started from: each file they
//! write is here as they write it, or, where it was changed by hand, as it was before that in `converted/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use bails_convert::cli::{self, Command};

/// The files in `folder` and in the folders in it, by their paths from it.
fn files(folder: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_str().unwrap().replace('\\', "/");
                found.insert(name, fs::read_to_string(&path).unwrap());
            }
        }
    }
    found
}

/// What the three commands write and say of the Wicket application.
fn converted(example: &Path) -> BTreeMap<String, String> {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("converted");
    let _ = fs::remove_dir_all(&out);
    let java = example.join("wicket/src/main/java");
    let folders = vec![java.clone()];
    let commands = [
        Command::Templates {
            folders: folders.clone(),
            out: Some(out.join("src")),
        },
        Command::Texts {
            folders: folders.clone(),
            out: Some(out.join("texts")),
            language: "en".to_owned(),
        },
        Command::Pages {
            folders,
            out: Some(out.join("src")),
        },
    ];
    let mut said = String::new();
    for command in commands {
        said += &cli::run(&command).unwrap();
        said += "\n";
    }
    let said = said
        .replace(&format!("{}/", java.display()), "")
        .replace(&format!("{}/", out.display()), "");
    let mut files = files(&out);
    files.insert("notes.txt".to_owned(), said);
    files
}

/// After a change of the converters or of the Wicket application, `BAILS_MOVED=write cargo test -p moved --test
/// converted` writes `converted/` anew; what changed there may have to be done in the example too.
#[test]
fn the_example_started_from_what_the_converters_write() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR"));
    let kept = example.join("converted");
    let written = converted(example);
    let changed: BTreeMap<String, String> = written
        .into_iter()
        .filter(|(name, holds)| fs::read_to_string(example.join(name)).ok().as_ref() != Some(holds))
        .collect();
    if std::env::var("BAILS_MOVED").is_ok_and(|does| does == "write") {
        let _ = fs::remove_dir_all(&kept);
        for (name, holds) in &changed {
            let file = kept.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, holds).unwrap();
        }
    }
    let before = files(&kept);
    let names = |files: &BTreeMap<String, String>| files.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&changed), names(&before));
    for (name, holds) in &changed {
        assert_eq!(holds, &before[name], "{name}");
    }
}
