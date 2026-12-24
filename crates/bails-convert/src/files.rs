//! The files of an application: found in its folders, and new ones written into another.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::Note;

/// The folders that hold no sources.
const SKIPPED: &[&str] = &["build", "node_modules", "target"];

/// Gives `each` the files in `folder`, which is `path` in the folder the walk started from, and in the folders in it,
/// but for hidden ones, those of [`SKIPPED`] and links.
pub fn walk(folder: &Path, path: &str, each: &mut impl FnMut(&Path, &str) -> Result<(), String>) -> Result<(), String> {
    let failed = |e: std::io::Error| cannot("read", folder, &e);
    let mut entries = fs::read_dir(folder)
        .map_err(failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
            continue;
        };
        let path = if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}/{name}")
        };
        let kind = entry.file_type().map_err(failed)?;
        if kind.is_file() {
            each(&entry.path(), &path)?;
        } else if kind.is_dir() && !SKIPPED.contains(&name) {
            walk(&entry.path(), &path, each)?;
        }
    }
    Ok(())
}

/// Writes `files`, each with its path in the folder `out` and what it holds, or nothing if one of them is there, or a
/// folder in `out` on the way to it is a link.
pub fn save<'f>(out: &Path, files: impl Iterator<Item = (&'f str, &'f str)> + Clone) -> Result<(), String> {
    for (to, _) in files.clone() {
        let file = out.join(to);
        if file.symlink_metadata().is_ok() {
            return Err(format!("{} is already there: nothing was written", file.display()));
        }
        for (at, _) in to.match_indices('/') {
            let folder = out.join(&to[..at]);
            if folder.symlink_metadata().is_ok_and(|kind| kind.is_symlink()) {
                return Err(format!("{} is a link: nothing was written", folder.display()));
            }
        }
    }
    for (to, holds) in files {
        let file = out.join(to);
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder).map_err(|e| cannot("write", folder, &e))?;
        }
        fs::File::create_new(&file)
            .and_then(|mut new| new.write_all(holds.as_bytes()))
            .map_err(|e| cannot("write", &file, &e))?;
    }
    Ok(())
}

pub fn cannot(what: &str, file: &Path, e: &std::io::Error) -> String {
    format!("cannot {what} {}: {e}", file.display())
}

/// A note about a whole file.
pub fn start(message: String) -> Note {
    Note {
        line: 1,
        column: 1,
        message,
    }
}

/// The folder of `path`, with its `/`, and its last part.
pub fn split(path: &str) -> (&str, &str) {
    path.split_at(path.rfind('/').map_or(0, |at| at + 1))
}
