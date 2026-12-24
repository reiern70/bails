//! The files a [`FileBacking`](super::FileBacking) wrote before #1679, a folder for each page and a file for each of
//! its versions: read once, when it opens, to write them again in the page's file.

use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use bytes::Bytes;

use super::{Spending, TabId};

/// The format of the files with the stamp of the version's write (#576), their first byte.
const FILE_FORMAT: u8 = 2;

/// The format of the files written before #576: without the stamp.
const FIRST_FORMAT: u8 = 1;

/// The bytes of a version's file before its state.
const HEAD: usize = 17;

/// The name of a page's spending in its folder.
const SPENDING: &str = "spent";

/// The name of the file in a page's folder that holds the id of the browser tab whose event wrote it last (#576).
const TAB: &str = "browser-tab";

/// What the head of a version's file holds.
#[derive(Clone, Copy, Debug)]
struct Head {
    expires: u64,
    /// The stamp of its write: higher for a later write of its page.
    stamp: u64,
}

/// A page's folder, as its files say.
#[derive(Debug)]
pub(super) struct OldPage {
    /// The one written longest ago first.
    pub(super) versions: Vec<OldVersion>,
    pub(super) spending: Spending,
    pub(super) tab: Option<String>,
}

#[derive(Debug)]
pub(super) struct OldVersion {
    pub(super) version: u32,
    pub(super) stamp: u64,
    pub(super) expires: u64,
    pub(super) state: Bytes,
    /// When its file was written, in milliseconds since the Unix epoch.
    pub(super) written: u64,
}

/// The page in `folder`; a file of no known format counts for nothing.
pub(super) fn read_page(folder: &Path) -> io::Result<OldPage> {
    let mut versions = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(number) = name
            .to_str()
            .and_then(|name| name.strip_prefix('v'))
            .and_then(|number| number.parse().ok())
        else {
            continue;
        };
        let bytes = fs::read(entry.path())?;
        let Ok((head, state)) = version(&bytes) else {
            continue;
        };
        let written = entry
            .metadata()?
            .modified()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        versions.push(OldVersion {
            version: number,
            stamp: head.stamp,
            expires: head.expires,
            state: Bytes::copy_from_slice(state),
            written: u64::try_from(written.as_millis()).unwrap_or(u64::MAX),
        });
    }
    versions.sort_by_key(|version| (version.stamp, version.written));
    Ok(OldPage {
        versions,
        spending: read_spending(&folder.join(SPENDING))?.unwrap_or_default(),
        tab: read_tab(&folder.join(TAB))?,
    })
}

/// What the head of a version's file holds, and its state.
fn version(bytes: &[u8]) -> io::Result<(Head, &[u8])> {
    let number = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().expect("eight bytes"));
    match bytes {
        [FILE_FORMAT, rest @ ..] if rest.len() >= HEAD - 1 => {
            let (expires, rest) = rest.split_at(8);
            let (stamp, state) = rest.split_at(8);
            Ok((
                Head {
                    expires: number(expires),
                    stamp: number(stamp),
                },
                state,
            ))
        }
        [FIRST_FORMAT, rest @ ..] if rest.len() >= 8 => {
            let (expires, state) = rest.split_at(8);
            Ok((
                Head {
                    expires: number(expires),
                    stamp: 0,
                },
                state,
            ))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a version's file is of no known format",
        )),
    }
}

fn read_spending(path: &Path) -> io::Result<Option<Spending>> {
    match fs::read(path) {
        Ok(bytes) => Spending::from_bytes(&bytes)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The browser tab the file at `path` names (#576); none when it is not there, or names none.
fn read_tab(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok().filter(|tab| TabId::parse(tab).is_some())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
