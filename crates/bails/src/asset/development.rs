//! Assets read again in development (#255): an asset [`asset!`](crate::asset!) made with debug assertions knows its
//! file, which an application in [`Mode::Development`](crate::Mode::Development) looks at again at most once per poll
//! interval, and reads, confined to its crate's directory, only when its modification time or length changed.
//!
//! What a changed file holds is kept, with its URL, its entity tag and its integrity, until it changes again: leaked,
//! so a page's head items can borrow them for the life of the process, bounded by the edits made.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use crate::clock::Instant;

use bails_template::css;
use bytes::Bytes;

use super::{Asset, integrity_of, made};
use crate::reread::{MANY, Refused, Stamp, read_confined, stamp};

/// The largest asset file read again: 16 MiB.
pub(crate) const LIMIT: u64 = 16 * 1024 * 1024;

/// Where [`asset!`](crate::asset!) read an asset's file, recorded only with debug assertions: its canonical path, and
/// the canonical directory of its crate, out of which nothing is read.
pub struct File {
    file: &'static str,
    crate_dir: &'static str,
}

impl File {
    /// The file `file` of the crate in `crate_dir`.
    pub const fn new(file: &'static str, crate_dir: &'static str) -> Self {
        Self { file, crate_dir }
    }

    /// Whether it is `file`, a canonical path.
    pub(super) fn is(&self, file: &Path) -> bool {
        Path::new(self.file) == file
    }
}

impl fmt::Debug for File {
    /// Shows no path of the machine the application was built on.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File").finish_non_exhaustive()
    }
}

/// An asset as its file is now, when it differs from the compiled one.
#[derive(Clone)]
pub(crate) struct Changed {
    pub(crate) url: &'static str,
    pub(crate) etag: &'static str,
    pub(crate) integrity: &'static str,
    pub(crate) bytes: Bytes,
}

/// What development mode knows of an asset's file.
#[derive(Default)]
struct Seen {
    /// The file.
    file: &'static str,
    /// When the file was last looked at.
    looked: Option<Instant>,
    /// Its modification time and length then.
    stamp: Option<Stamp>,
    /// The URLs, then, of the files a style sheet names (#1813).
    files: Vec<&'static str>,
    /// What it held, when it differed from the compiled asset.
    changed: Option<Changed>,
    /// Whether it is outside its crate's directory, and so never read.
    outside: bool,
}

/// What development mode knows of each asset's file, by the address of its [`File`].
static SEEN: LazyLock<Mutex<HashMap<usize, Seen>>> = LazyLock::new(Mutex::default);

/// How many times a changed asset was read in this process.
static CHANGES: AtomicUsize = AtomicUsize::new(0);

/// `asset`, whose file is `source`, as its file is now, when it differs from the compiled asset; the file is looked
/// at when `poll` passed since the last time.
pub(crate) fn changed(asset: &Asset, source: &'static File, poll: Duration) -> Option<Changed> {
    // Before the lock, which each of them takes.
    let files: Vec<&'static str> = asset
        .files
        .iter()
        .map(
            |(_, file)| match file.source.and_then(|source| changed(file, source, poll)) {
                Some(changed) => changed.url,
                None => file.made().0.as_str(),
            },
        )
        .collect();
    let mut all = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let seen = all.entry(std::ptr::from_ref(source) as usize).or_insert_with(|| Seen {
        file: source.file,
        ..Seen::default()
    });
    let now = Instant::now();
    let another = seen.files != files;
    if !seen.outside && (another || seen.looked.is_none_or(|looked| now.duration_since(looked) >= poll)) {
        seen.looked = Some(now);
        if another {
            seen.files = files;
            seen.stamp = None;
        }
        look(asset, source, seen);
    }
    seen.changed.clone()
}

/// The files of the assets development served or wrote the URL of, which it may read again, each with its time and
/// size when it was looked at last: what the pages' live reload looks at (#255).
pub(crate) fn watched() -> Vec<(&'static str, Option<Stamp>)> {
    let all = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    all.values()
        .filter(|seen| !seen.outside)
        .map(|seen| (seen.file, seen.stamp))
        .collect()
}

/// Has the next request for each asset look at its file, however recently it did: one of them changed.
pub(crate) fn look_again() {
    let mut all = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    for seen in all.values_mut() {
        seen.looked = None;
    }
}

/// Looks at the file of `asset` again, and reads it when it changed.
fn look(asset: &Asset, source: &File, seen: &mut Seen) {
    let stamp = stamp(source.file);
    if stamp.is_none() || stamp == seen.stamp {
        return;
    }
    seen.stamp = stamp;
    let name = asset.name();
    let bytes = match read_confined(Path::new(source.file), Path::new(source.crate_dir), LIMIT) {
        Ok(bytes) => bytes,
        Err(Refused::Outside) => {
            tracing::warn!(
                asset = name,
                "the file of the asset is outside its crate's directory, so development mode does not read it again"
            );
            seen.outside = true;
            return;
        }
        Err(Refused::Because(why)) => {
            tracing::warn!(
                asset = name,
                "development mode cannot read the file of the asset again, so it serves it as before: {why}"
            );
            return;
        }
    };
    let bytes = with_files(asset, &seen.files, bytes);
    let (url, etag) = made(name, &bytes, asset.hashed);
    if etag == asset.etag() {
        seen.changed = None;
        return;
    }
    if seen.changed.as_ref().is_some_and(|changed| changed.etag == etag) {
        return;
    }
    if CHANGES.fetch_add(1, Ordering::Relaxed) + 1 == MANY {
        tracing::warn!(
            "{MANY} assets were read again in development mode; each stays in memory for the life of the process: \
             restart the application to free it"
        );
    }
    seen.changed = Some(Changed {
        url: leak(url),
        etag: leak(etag),
        integrity: leak(integrity_of(&bytes)),
        bytes: Bytes::from(bytes),
    });
}

/// The style sheet `bytes` with the URLs of the files it names, `urls` in the order of the asset's (#1813).
fn with_files(asset: &Asset, urls: &[&str], bytes: Vec<u8>) -> Vec<u8> {
    if super::bundle::main_type(asset.content_type) != "text/css" {
        return bytes;
    }
    let written = std::str::from_utf8(&bytes)
        .map_err(|_| "it is not UTF-8".to_owned())
        .and_then(|text| {
            css::rewrite(text, &mut |path| {
                let Some(at) = asset.files.iter().position(|(written, _)| *written == path) else {
                    tracing::warn!(
                        asset = asset.name(),
                        "the style sheet names `{path}` since it was compiled: build the application again to serve it"
                    );
                    return Ok(None);
                };
                // The last segment has the hash; the folders stay as the sheet writes them.
                let file = urls[at].rsplit('/').next().unwrap_or_default();
                Ok(Some(match path.rsplit_once('/') {
                    Some((folder, _)) => format!("{folder}/{file}"),
                    None => file.to_owned(),
                }))
            })
        });
    match written {
        Ok(written) => written.into_bytes(),
        Err(problem) => {
            tracing::warn!(
                asset = asset.name(),
                "development mode cannot read the URLs of the style sheet, so it serves it as it is: {problem}"
            );
            bytes
        }
    }
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

#[cfg(test)]
mod tests;
