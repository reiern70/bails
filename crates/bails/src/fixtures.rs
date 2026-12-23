//! The fixtures of the formats Bails stores (#233): the bytes of a session's record and of a version of a page's state
//! in each format, kept in `tests/fixtures`, which every later version of Bails must read, and write again when the
//! application pins the format; and the tokens the browser holds (#281), in each layout.

use std::io::ErrorKind;
use std::path::PathBuf;

/// The bytes of the fixture `name`. One that is not there yet, as for a new format, is written with `written`, the
/// bytes Bails writes now, and the test fails, so it is checked in; one that is there is never written again.
pub(crate) fn kept(name: &str, written: &[u8]) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    match std::fs::read(&path) {
        Ok(kept) => kept,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            std::fs::create_dir_all(path.parent().expect("a directory")).expect("the directory is made");
            std::fs::write(&path, written).expect("the fixture is written");
            panic!(
                "the fixture {} was not there: it is written now, check it in",
                path.display()
            );
        }
        Err(error) => panic!("the fixture {} does not read: {error}", path.display()),
    }
}
