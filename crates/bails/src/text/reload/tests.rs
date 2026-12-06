use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::Shelf;
use crate::reread::tests::Crate;
use crate::text::{Scope, Texts};
use crate::{ComponentPath, ErrorKind, Language};

/// A directory of texts: the application's in English and Spanish.
fn texts() -> Crate {
    let dir = Crate::new();
    write(&dir, "en.ftl", "greeting = Hello\n");
    write(&dir, "es.ftl", "greeting = Hola\n");
    dir
}

/// Writes `source` to `file` of `dir`, with a time of its own, so that a change is seen even when its size is the same
/// and the clock did not move.
fn write(dir: &Crate, file: &str, source: &str) {
    static LATER: AtomicU64 = AtomicU64::new(1);
    dir.write(file, source);
    let at = SystemTime::now() + Duration::from_secs(LATER.fetch_add(1, Ordering::Relaxed));
    std::fs::File::options()
        .write(true)
        .open(dir.dir.join(file))
        .unwrap()
        .set_modified(at)
        .unwrap();
}

fn shelf(dir: &Crate) -> Shelf {
    Shelf::new(Texts::builder().dir(&dir.dir).default_language("en").build().unwrap())
}

/// The text `key` of `texts` in `language`.
fn text(texts: &Texts, language: &str, key: &str) -> String {
    texts
        .find(
            &Language::parse(language).unwrap(),
            &Language::parse(language).unwrap(),
            &Scope::default(),
            &ComponentPath::root(),
            key,
            None,
        )
        .unwrap()
}

const EVERY_TIME: Option<Duration> = Some(Duration::ZERO);

#[test]
fn development_reads_a_changed_file_again_and_a_request_keeps_the_texts_it_started_with() {
    let dir = texts();
    let shelf = shelf(&dir);
    let started = shelf.current(EVERY_TIME);
    assert_eq!(text(&started, "en", "greeting"), "Hello");

    write(&dir, "en.ftl", "greeting = Good morning\n");
    let after = shelf.current(EVERY_TIME);
    assert_eq!(text(&after, "en", "greeting"), "Good morning");
    assert_eq!(text(&after, "es", "greeting"), "Hola");
    // The request that started before answers with its texts to its end.
    assert_eq!(text(&started, "en", "greeting"), "Hello");
    // Unchanged files are not read again.
    assert!(Arc::ptr_eq(&after, &shelf.current(EVERY_TIME)));
}

#[test]
fn a_file_added_or_removed_is_a_change() {
    let dir = texts();
    let shelf = shelf(&dir);
    write(&dir, "en/address.ftl", "street = Street\n");
    write(&dir, "es/address.ftl", "street = Calle\n");
    let texts = shelf.current(EVERY_TIME);
    assert_eq!(
        format!("{texts:?}"),
        r#"Texts { languages: ["en [\"address\"]", "es [\"address\"]"] }"#
    );

    std::fs::remove_file(dir.dir.join("en/address.ftl")).unwrap();
    std::fs::remove_file(dir.dir.join("es/address.ftl")).unwrap();
    let texts = shelf.current(EVERY_TIME);
    assert_eq!(format!("{texts:?}"), r#"Texts { languages: ["en []", "es []"] }"#);
}

#[test]
fn files_are_looked_at_once_per_poll_interval() {
    let dir = texts();
    let shelf = shelf(&dir);
    let hour = Duration::from_secs(3600);
    // The test moves the clock itself, so it does not depend on how fast it runs. The first look starts the interval.
    let start = Instant::now();
    shelf.look(hour, start);
    write(&dir, "en.ftl", "greeting = Good morning\n");
    shelf.look(hour, start + hour / 2);
    assert_eq!(text(&shelf.texts(), "en", "greeting"), "Hello");
    shelf.look(hour, start + hour);
    assert_eq!(text(&shelf.texts(), "en", "greeting"), "Good morning");
    // A poll interval of zero looks every time.
    write(&dir, "en.ftl", "greeting = Good evening\n");
    assert_eq!(text(&shelf.current(EVERY_TIME), "en", "greeting"), "Good evening");
}

#[test]
fn production_never_looks_at_the_files() {
    let dir = texts();
    let shelf = shelf(&dir);
    write(&dir, "en.ftl", "greeting = Good morning\n");
    assert_eq!(text(&shelf.current(None), "en", "greeting"), "Hello");
}

#[test]
fn a_broken_file_keeps_the_texts_as_they_were_until_it_is_mended() {
    let dir = texts();
    let shelf = shelf(&dir);
    let before = shelf.current(EVERY_TIME);
    write(&dir, "en.ftl", "greeting = Good { morning\n");
    let after = shelf.current(EVERY_TIME);
    assert!(Arc::ptr_eq(&before, &after));
    assert_eq!(text(&after, "en", "greeting"), "Hello");

    // Asked for, the error says what is broken, and where.
    let error = shelf.reload().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Internal);
    assert!(
        error
            .to_string()
            .contains("en.ftl, line 2, column 1: Expected a token starting with \"}\""),
        "{error}"
    );

    write(&dir, "en.ftl", "greeting = Good morning\n");
    assert_eq!(text(&shelf.current(EVERY_TIME), "en", "greeting"), "Good morning");
}

#[test]
fn texts_that_check_finds_worse_are_not_taken() {
    let dir = texts();
    let shelf = shelf(&dir);
    // English has a key Spanish lacks.
    write(&dir, "en.ftl", "greeting = Hello\nfarewell = Goodbye\n");
    let texts = shelf.current(EVERY_TIME);
    assert!(
        texts
            .try_find(
                &Language::parse("en").unwrap(),
                &Language::parse("en").unwrap(),
                &Scope::default(),
                &ComponentPath::root(),
                "farewell",
                None
            )
            .unwrap()
            .is_none()
    );
    let error = shelf.reload().unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the texts read again have problems the texts before did not:\nthe languages have different texts:\nes lacks, of the application's texts: `farewell`"),
        "{error}"
    );

    write(&dir, "es.ftl", "greeting = Hola\nfarewell = Adiós\n");
    let texts = shelf.current(EVERY_TIME);
    assert_eq!(text(&texts, "en", "farewell"), "Goodbye");
    assert_eq!(text(&texts, "es", "farewell"), "Adiós");
}

#[test]
fn texts_that_had_problems_take_changes_that_add_none() {
    let dir = texts();
    write(&dir, "en.ftl", "greeting = Hello\nfarewell = Goodbye\n");
    let shelf = shelf(&dir);
    assert!(shelf.texts().check().is_err());
    write(&dir, "en.ftl", "greeting = Good morning\nfarewell = Goodbye\n");
    assert_eq!(text(&shelf.current(EVERY_TIME), "en", "greeting"), "Good morning");
}

#[test]
fn reload_reads_again_on_demand_in_any_mode() {
    let dir = texts();
    let shelf = shelf(&dir);
    write(&dir, "en.ftl", "greeting = Good morning\n");
    shelf.reload().unwrap();
    assert_eq!(text(&shelf.current(None), "en", "greeting"), "Good morning");
}

#[test]
fn texts_without_a_directory_are_never_looked_at_and_read_again_as_they_were() {
    let shelf = Shelf::new(Texts::builder().add("en", "greeting = Hello\n").build().unwrap());
    let before = shelf.current(EVERY_TIME);
    assert!(Arc::ptr_eq(&before, &shelf.current(EVERY_TIME)));
    shelf.reload().unwrap();
    assert_eq!(text(&shelf.current(None), "en", "greeting"), "Hello");

    let none = Shelf::new(Texts::default());
    none.reload().unwrap();
    assert!(none.current(EVERY_TIME).default_language().is_none());
}

#[test]
fn sources_added_and_directories_are_read_in_the_order_given() {
    let dir = texts();
    let error = Texts::builder()
        .add("en", "greeting = Hi\n")
        .dir(&dir.dir)
        .default_language("en")
        .build()
        .unwrap_err();
    // The second definition, the directory's, is the one refused.
    assert!(error.to_string().contains("en.ftl"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_file_of_texts_outside_its_directory_is_not_read() {
    let dir = texts();
    let outside = Crate::new();
    write(&outside, "fr.ftl", "greeting = Bonjour\n");
    std::os::unix::fs::symlink(outside.dir.join("fr.ftl"), dir.dir.join("fr.ftl")).unwrap();
    let error = Texts::builder()
        .dir(&dir.dir)
        .default_language("en")
        .build()
        .unwrap_err();
    let fr = dir.dir.join("fr.ftl");
    assert!(
        error.to_string().contains(&format!(
            "{} is outside the texts' directory, {}, through a symbolic link, so it is not read",
            fr.display(),
            dir.dir.display()
        )),
        "{error}"
    );
}

#[test]
fn a_file_of_texts_too_large_or_not_utf_8_is_not_read() {
    let dir = texts();
    std::fs::write(dir.dir.join("fr.ftl"), vec![b'#'; 4 * 1024 * 1024 + 1]).unwrap();
    std::fs::write(dir.dir.join("pt.ftl"), [0xff, 0xfe, b'\n']).unwrap();
    let error = Texts::builder()
        .dir(&dir.dir)
        .default_language("en")
        .build()
        .unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains(&format!(
            "cannot read {}: it is larger than 4096 KiB",
            dir.dir.join("fr.ftl").display()
        )),
        "{message}"
    );
    assert!(
        message.contains(&format!(
            "cannot read {}: it is not UTF-8",
            dir.dir.join("pt.ftl").display()
        )),
        "{message}"
    );
}
