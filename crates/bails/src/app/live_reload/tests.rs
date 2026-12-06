use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use super::LiveReload;
use crate::Texts;
use crate::reread::stamp;
use crate::reread::tests::Crate;
use crate::text::Shelf;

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

#[test]
fn each_application_has_a_topic_of_its_own() {
    let one = LiveReload::new();
    let other = LiveReload::new();
    assert!(one.topic.as_str().starts_with("bails-development:"), "{:?}", one.topic);
    assert_eq!(one.topic.as_str().len(), "bails-development:".len() + 16);
    assert_ne!(one.topic, other.topic);
}

/// Whether the files of `texts` changed since `live` looked last, as with no template nor asset: those of the other
/// tests, which development records for the whole process, are left out.
fn changed(live: &LiveReload, texts: &Shelf) -> bool {
    live.looked_at(Duration::ZERO, || (Vec::new(), texts.watched()))
}

#[test]
fn a_file_of_the_texts_that_comes_changes_or_goes_is_a_change_once() {
    let dir = Crate::new();
    write(&dir, "en.ftl", "greeting = Hello\n");
    let texts = Shelf::new(Texts::builder().dir(&dir.dir).build().unwrap());
    let live = LiveReload::new();
    assert!(!changed(&live, &texts), "nothing changed since the texts were read");

    // At most once per 100 ms, whatever the poll interval.
    write(&dir, "en.ftl", "greeting = Hi\n");
    assert!(!changed(&live, &texts));
    std::thread::sleep(super::LEAST);
    assert!(changed(&live, &texts));
    std::thread::sleep(super::LEAST);
    assert!(!changed(&live, &texts), "a change is told once");

    write(&dir, "en/address.ftl", "street = Street\n");
    std::thread::sleep(super::LEAST);
    assert!(changed(&live, &texts));

    std::fs::remove_file(dir.dir.join("en/address.ftl")).unwrap();
    std::thread::sleep(super::LEAST);
    assert!(changed(&live, &texts));
    std::thread::sleep(super::LEAST);
    assert!(!changed(&live, &texts));
}

#[test]
fn texts_without_a_directory_never_change() {
    let texts = Shelf::new(Texts::builder().add("en", "greeting = Hello\n").build().unwrap());
    let live = LiveReload::new();
    assert!(!changed(&live, &texts));
}

#[test]
fn a_file_of_a_template_or_an_asset_is_a_change_from_when_development_read_it() {
    let dir = Crate::new();
    write(&dir, "page.html", "<p>Hello</p>");
    let file: &'static str = Box::leak(dir.dir.join("page.html").to_str().unwrap().to_owned().into_boxed_str());
    let read = stamp(file);
    let live = LiveReload::new();
    let look = |live: &LiveReload| {
        std::thread::sleep(super::LEAST);
        live.looked_at(Duration::ZERO, || (vec![(file, read)], None))
    };
    assert!(!look(&live), "as development read it");

    // Changed before the live reload looked at it for the first time, but after development read it.
    write(&dir, "page.html", "<p>Hi</p>");
    let other = LiveReload::new();
    assert!(look(&other));
    assert!(!look(&other), "a change is told once");

    std::fs::remove_file(dir.dir.join("page.html")).unwrap();
    assert!(look(&other), "a file gone is a change");
}
