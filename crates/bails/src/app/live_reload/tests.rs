use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::{LEAST, LiveReload};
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
    let texts = Shelf::new(Texts::default());
    let one = LiveReload::new(&texts);
    let other = LiveReload::new(&texts);
    assert!(one.topic.as_str().starts_with("bails-development:"), "{:?}", one.topic);
    assert_eq!(one.topic.as_str().len(), "bails-development:".len() + 16);
    assert_ne!(one.topic, other.topic);
}

/// Whether the files of `texts` changed since `live` looked last, looking `at`, as with no template nor asset: those of
/// the other tests, which development records for the whole process, are left out.
fn changed(live: &LiveReload, texts: &Shelf, at: Instant) -> bool {
    live.looked_at(Duration::ZERO, at, || (Vec::new(), texts.watched()))
}

/// The instants the tests look at, `steps` times 100 ms after `start`: the tests move the clock themselves, so none
/// depends on how fast it runs.
fn step(start: Instant, steps: u32) -> Instant {
    start + LEAST * steps
}

#[test]
fn a_file_of_the_texts_that_comes_changes_or_goes_is_a_change_once() {
    let dir = Crate::new();
    write(&dir, "en.ftl", "greeting = Hello\n");
    let texts = Shelf::new(Texts::builder().dir(&dir.dir).build().unwrap());
    let live = LiveReload::new(&texts);
    let start = Instant::now();
    assert!(
        !changed(&live, &texts, step(start, 0)),
        "nothing changed since the texts were read"
    );

    // At most once per 100 ms, whatever the poll interval.
    write(&dir, "en.ftl", "greeting = Hi\n");
    assert!(!changed(&live, &texts, step(start, 0) + LEAST / 2));
    assert!(changed(&live, &texts, step(start, 1)));
    assert!(!changed(&live, &texts, step(start, 2)), "a change is told once");

    write(&dir, "en/address.ftl", "street = Street\n");
    assert!(changed(&live, &texts, step(start, 3)));

    std::fs::remove_file(dir.dir.join("en/address.ftl")).unwrap();
    assert!(changed(&live, &texts, step(start, 4)));
    assert!(!changed(&live, &texts, step(start, 5)));
}

#[test]
fn a_file_of_the_texts_that_a_request_read_again_before_the_first_look_is_a_change() {
    let dir = Crate::new();
    write(&dir, "en.ftl", "greeting = Hello\n");
    let texts = Shelf::new(Texts::builder().dir(&dir.dir).build().unwrap());
    let live = LiveReload::new(&texts);
    write(&dir, "en.ftl", "greeting = Hi\n");
    // A request, as the check of a page's connection, reads the texts again before the live reload looks (#514).
    texts.current(Some(Duration::ZERO));
    assert!(changed(&live, &texts, Instant::now()));
}

#[test]
fn a_poll_interval_longer_than_100_ms_spaces_the_looks() {
    let dir = Crate::new();
    write(&dir, "en.ftl", "greeting = Hello\n");
    let texts = Shelf::new(Texts::builder().dir(&dir.dir).build().unwrap());
    let live = LiveReload::new(&texts);
    let second = Duration::from_secs(1);
    let look = |at: Instant| live.looked_at(second, at, || (Vec::new(), texts.watched()));
    let start = Instant::now();
    assert!(!look(start));
    write(&dir, "en.ftl", "greeting = Hi\n");
    assert!(!look(start + second / 2), "half a poll interval later");
    assert!(look(start + second));
}

#[test]
fn texts_without_a_directory_never_change() {
    let texts = Shelf::new(Texts::builder().add("en", "greeting = Hello\n").build().unwrap());
    let live = LiveReload::new(&texts);
    assert!(!changed(&live, &texts, Instant::now()));
}

#[test]
fn a_file_of_a_template_or_an_asset_is_a_change_from_when_development_read_it() {
    let dir = Crate::new();
    write(&dir, "page.html", "<p>Hello</p>");
    let file: &'static str = Box::leak(dir.dir.join("page.html").to_str().unwrap().to_owned().into_boxed_str());
    let read = stamp(file);
    let start = Instant::now();
    let look = |live: &LiveReload, steps: u32| {
        live.looked_at(Duration::ZERO, step(start, steps), || (vec![(file, read)], None))
    };
    let none = Shelf::new(Texts::default());
    let live = LiveReload::new(&none);
    assert!(!look(&live, 0), "as development read it");

    // Changed before the live reload looked at it for the first time, but after development read it.
    write(&dir, "page.html", "<p>Hi</p>");
    let other = LiveReload::new(&none);
    assert!(look(&other, 0));
    assert!(!look(&other, 1), "a change is told once");

    std::fs::remove_file(dir.dir.join("page.html")).unwrap();
    assert!(look(&other, 2), "a file gone is a change");
}
