//! The update (#864): after a migration, a project written before takes the generator's changes, and keeps its
//! user's. The generator keeps an untouched copy of what it wrote in `.bails-admin/`; each file is merged three ways
//! from that copy, the newly written one and the user's, as `git merge-file` does, real conflicts marked as in git.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

use crate::writer::{Project, WriteOptions};

/// The folder of a project that keeps what the generator last wrote, untouched.
pub const BASE: &str = ".bails-admin";

/// The file of [`BASE`] that keeps the options the project was written with.
const OPTIONS: &str = "options.json";

/// What an update did to the project's files, by their paths.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Updated {
    /// Files the generator writes now, which were not there: new tables' among them.
    pub added: Vec<String>,
    /// Files the user had not changed, which take the generator's.
    pub replaced: Vec<String>,
    /// Files both changed, merged without a conflict.
    pub merged: Vec<String>,
    /// Files both changed where they overlap, merged with conflicts marked as in git.
    pub conflicts: Vec<String>,
    /// Files the generator no longer writes, the user had not changed, removed.
    pub removed: Vec<String>,
    /// What was left as it is and why, a line each.
    pub kept: Vec<String>,
}

/// Keeps `project`, just written into `dir`, and `options` as the untouched copy an update merges from.
///
/// # Errors
///
/// When a file cannot be written.
pub fn keep_base(dir: &Path, project: &Project, options: &WriteOptions) -> io::Result<()> {
    let base = dir.join(BASE);
    if base.exists() {
        fs::remove_dir_all(&base)?;
    }
    for (path, content) in &project.files {
        write(&base.join(path), content)?;
    }
    let options = serde_json::to_string_pretty(options).map_err(io::Error::other)?;
    fs::write(base.join(OPTIONS), options + "\n")
}

/// The options the project in `dir` was written with.
///
/// # Errors
///
/// When the project has no untouched copy, or its options do not read.
pub fn options(dir: &Path) -> Result<WriteOptions, String> {
    let path = dir.join(BASE).join(OPTIONS);
    let text = fs::read_to_string(&path).map_err(|e| {
        format!(
            "cannot read {}: {e}; a project written before cargo bails admin kept one cannot be updated",
            path.display()
        )
    })?;
    serde_json::from_str(&text).map_err(|e| format!("{} does not read: {e}", path.display()))
}

/// Updates the project in `dir` to `project`, newly written with the options [`options`] read, and keeps it as the
/// next untouched copy.
///
/// # Errors
///
/// When a file cannot be read or written, or `git merge-file` cannot run.
pub fn update(dir: &Path, project: &Project, options: &WriteOptions) -> Result<Updated, String> {
    let base_dir = dir.join(BASE);
    let mut base = BTreeMap::new();
    files(&base_dir, &base_dir, &mut base).map_err(|e| format!("cannot read {}: {e}", base_dir.display()))?;
    base.remove(OPTIONS);
    let paths: BTreeSet<&String> = base.keys().chain(project.files.keys()).collect();
    let mut updated = Updated::default();
    for path in paths {
        let target = dir.join(path);
        let current = read(&target).map_err(|e| format!("cannot read {}: {e}", target.display()))?;
        let was = base.get(path);
        let is = project.files.get(path);
        let failed = |e: io::Error| format!("cannot write {}: {e}", target.display());
        match (was, is, current) {
            (None, Some(is), None) => {
                write(&target, is).map_err(failed)?;
                updated.added.push(path.clone());
            }
            (Some(_), Some(_), None) => {
                updated.kept.push(format!("{path}: removed by you, left out"));
            }
            (Some(was), None, Some(current)) if *was == current => {
                fs::remove_file(&target).map_err(failed)?;
                updated.removed.push(path.clone());
            }
            (Some(_), None, Some(_)) => {
                updated
                    .kept
                    .push(format!("{path}: no longer written, changed by you, kept"));
            }
            (_, None, None) => {}
            (Some(was), Some(is), Some(current)) => {
                if current == *is || was == is {
                    continue;
                }
                if current == *was {
                    write(&target, is).map_err(failed)?;
                    updated.replaced.push(path.clone());
                } else if merge(dir, &target, was, is, &mut updated, path)? {
                    updated.merged.push(path.clone());
                }
            }
            (None, Some(is), Some(current)) => {
                if current != *is && merge(dir, &target, "", is, &mut updated, path)? {
                    updated.merged.push(path.clone());
                }
            }
            (None, None, Some(_)) => unreachable!("a path of the untouched copy or of the project"),
        }
    }
    keep_base(dir, project, options).map_err(|e| format!("cannot write {}: {e}", base_dir.display()))?;
    Ok(updated)
}

/// Merges into `target` the generator's change from `was` to `is` with the user's: whether it merged without a
/// conflict; with one, the file holds it marked as in git and `path` is among the `updated` conflicts.
fn merge(dir: &Path, target: &Path, was: &str, is: &str, updated: &mut Updated, path: &str) -> Result<bool, String> {
    let scratch = dir.join(BASE).join(".merge");
    let base_file = scratch.join("base");
    let new_file = scratch.join("new");
    let written = write(&base_file, was).and_then(|()| write(&new_file, is));
    written.map_err(|e| format!("cannot write {}: {e}", scratch.display()))?;
    let output = Command::new("git")
        .args([
            "merge-file",
            "-p",
            "-L",
            "yours",
            "-L",
            "generated before",
            "-L",
            "generated now",
        ])
        .arg(target)
        .arg(&base_file)
        .arg(&new_file)
        .output();
    let _ = fs::remove_dir_all(&scratch);
    let output = output.map_err(|e| format!("cannot run git merge-file: {e}"))?;
    let conflicts = match output.status.code() {
        Some(code) if (0..128).contains(&code) => code > 0,
        _ => {
            return Err(format!(
                "git merge-file failed on {path}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    };
    fs::write(target, &output.stdout).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
    if conflicts {
        updated.conflicts.push(path.to_owned());
    }
    Ok(!conflicts)
}

/// The text of the file at `path`, or none when it is not there.
fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Writes `content` to `path`, making its folders.
fn write(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

/// The files of `dir` and its folders, by their paths relative to `root`, with `/` between folders.
fn files(root: &Path, dir: &Path, found: &mut BTreeMap<String, String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files(root, &path, found)?;
        } else {
            let relative = path.strip_prefix(root).map_err(io::Error::other)?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            found.insert(relative, fs::read_to_string(&path)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> Project {
        Project {
            files: files.iter().map(|(p, c)| ((*p).to_owned(), (*c).to_owned())).collect(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn the_generator_s_changes_are_merged_with_the_user_s_and_conflicts_marked() {
        let dir = std::env::temp_dir().join(format!("bails-crudifier-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let options = WriteOptions::default();
        let before = project(&[
            ("untouched.rs", "one\n"),
            ("edited.rs", "a\nb\nc\nd\ne\n"),
            ("clash.rs", "x\n"),
            ("gone.rs", "old\n"),
            ("gone_edited.rs", "old\n"),
            ("deleted.rs", "mine to delete\n"),
        ]);
        before.save(&dir).unwrap();
        keep_base(&dir, &before, &options).unwrap();
        fs::write(dir.join("edited.rs"), "a\nb\nc\nd\ne\nmine\n").unwrap();
        fs::write(dir.join("clash.rs"), "mine\n").unwrap();
        fs::write(dir.join("gone_edited.rs"), "old, kept\n").unwrap();
        fs::remove_file(dir.join("deleted.rs")).unwrap();

        let after = project(&[
            ("untouched.rs", "two\n"),
            ("edited.rs", "generated\na\nb\nc\nd\ne\n"),
            ("clash.rs", "generated\n"),
            ("deleted.rs", "changed\n"),
            ("new.rs", "new\n"),
        ]);
        assert_eq!(options_of(&dir), options);
        let updated = update(&dir, &after, &options).unwrap();

        assert_eq!(updated.added, ["new.rs"]);
        assert_eq!(updated.replaced, ["untouched.rs"]);
        assert_eq!(updated.merged, ["edited.rs"]);
        assert_eq!(updated.conflicts, ["clash.rs"]);
        assert_eq!(updated.removed, ["gone.rs"]);
        assert_eq!(
            updated.kept,
            [
                "deleted.rs: removed by you, left out",
                "gone_edited.rs: no longer written, changed by you, kept"
            ]
        );
        let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();
        assert_eq!(read("untouched.rs"), "two\n");
        assert_eq!(read("edited.rs"), "generated\na\nb\nc\nd\ne\nmine\n");
        assert_eq!(
            read("clash.rs"),
            "<<<<<<< yours\nmine\n=======\ngenerated\n>>>>>>> generated now\n"
        );
        assert!(!dir.join("gone.rs").exists());
        assert!(!dir.join("deleted.rs").exists());
        assert_eq!(read("gone_edited.rs"), "old, kept\n");
        assert_eq!(read(".bails-admin/clash.rs"), "generated\n");
        assert!(!dir.join(".bails-admin/gone.rs").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    fn options_of(dir: &Path) -> WriteOptions {
        options(dir).unwrap()
    }
}
