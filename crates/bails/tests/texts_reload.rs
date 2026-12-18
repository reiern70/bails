//! Texts read again while the application runs (#246, #255): in `Mode::Development` when a file of their directory
//! changes, in any mode with `App::reload_texts`, and never when the new texts have a problem `Texts::check` finds that
//! the texts before did not have.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use bails::{App, Component, Error, ErrorKind, Label, Mode, Page, PageContext, Result, TextSource, Texts, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/texts_reload.html")]
struct ReloadView;

#[derive(Serialize, Deserialize)]
struct Visit;

struct ReloadPage;

impl Page for ReloadPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(ReloadView {
            name: Label::new(|_: &Visit| "Ana"),
        })
    }
}

/// A directory of texts in English and Spanish, removed at the end of the test.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bails-texts-reload-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = Self(dir);
        dir.write("en.ftl", "title = Texts\ngreeting = Hello\n");
        dir.write("es.ftl", "title = Textos\ngreeting = Hola\n");
        dir
    }

    /// Writes `source` to `file`, with a time of its own, so that the change is seen even when its size is the same
    /// and the clock did not move.
    fn write(&self, file: &str, source: &str) {
        static LATER: AtomicU64 = AtomicU64::new(1);
        let path = self.0.join(file);
        std::fs::write(&path, source).unwrap();
        let at = SystemTime::now() + Duration::from_secs(LATER.fetch_add(1, Ordering::Relaxed));
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn app(dir: &Dir, mode: Mode) -> App {
    let texts = Texts::builder().dir(dir.path()).default_language("en").build().unwrap();
    App::builder()
        .mount::<ReloadPage>("/")
        .texts(texts)
        .mode(mode)
        .poll_interval(Duration::ZERO)
        .build()
}

/// The page's greeting, as a new request renders it.
async fn greeting(tester: &mut Tester) -> String {
    tester.start::<ReloadPage>(()).await;
    let html = tester.html();
    let start = html.find("<p>").expect("the greeting") + 3;
    html[start..].split(',').next().unwrap().to_owned()
}

#[tokio::test]
async fn development_shows_a_changed_text_at_the_next_request() {
    let dir = Dir::new();
    let mut tester = Tester::new(app(&dir, Mode::Development));
    assert_eq!(greeting(&mut tester).await, "Hello");

    dir.write("en.ftl", "title = Texts\ngreeting = Good morning\n");
    assert_eq!(greeting(&mut tester).await, "Good morning");

    // A broken file leaves the texts as they were, until it is mended.
    dir.write("en.ftl", "title = Texts\ngreeting = Good { evening\n");
    assert_eq!(greeting(&mut tester).await, "Good morning");
    dir.write("en.ftl", "title = Texts\ngreeting = Good evening\n");
    assert_eq!(greeting(&mut tester).await, "Good evening");
}

#[tokio::test]
async fn production_reads_the_texts_again_only_when_asked() {
    let dir = Dir::new();
    let app = app(&dir, Mode::Production);
    let mut tester = Tester::new(app.clone());
    dir.write("en.ftl", "title = Texts\ngreeting = Good morning\n");
    assert_eq!(greeting(&mut tester).await, "Hello");

    app.reload_texts().unwrap();
    assert_eq!(greeting(&mut tester).await, "Good morning");
    assert_eq!(
        format!("{:?}", app.texts()),
        r#"Texts { languages: ["en []", "es []"] }"#
    );
}

#[tokio::test]
async fn texts_a_template_uses_are_not_taken_away() {
    let dir = Dir::new();
    let app = app(&dir, Mode::Production);
    let mut tester = Tester::new(app.clone());
    let before = app.texts();

    dir.write("es.ftl", "title = Textos\n");
    let error = app.reload_texts().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Internal);
    let message = error.to_string();
    assert!(
        message.contains("the texts read again have problems the texts before did not:"),
        "{message}"
    );
    assert!(
        message.contains("es lacks, of the application's texts: `greeting`"),
        "{message}"
    );
    assert!(
        message.contains("texts_reload.html") && message.contains("uses the text `greeting`, missing in es"),
        "{message}"
    );
    assert!(Arc::ptr_eq(&before, &app.texts()));
    assert_eq!(greeting(&mut tester).await, "Hello");
}

/// Texts kept in memory, as a database would keep them for its translators (#246): the application's in each language,
/// and the template `texts_reload`'s.
#[derive(Clone, Default)]
struct Database(Arc<Mutex<Vec<Row>>>);

/// A language, a template or none for the application's texts, and the Fluent source.
type Row = (String, Option<String>, String);

impl Database {
    fn put(&self, language: &str, template: Option<&str>, ftl: &str) {
        let mut rows = self.0.lock().unwrap();
        rows.retain(|(known, its, _)| !(known == language && its.as_deref() == template));
        rows.push((language.to_owned(), template.map(str::to_owned), ftl.to_owned()));
    }
}

impl TextSource for Database {
    fn name(&self) -> String {
        "db".to_owned()
    }

    fn languages(&self) -> Result<Vec<String>> {
        let mut languages: Vec<String> = self
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|(language, ..)| language.clone())
            .collect();
        languages.dedup();
        Ok(languages)
    }

    fn application(&self, language: &str) -> Result<Option<String>> {
        let rows = self.0.lock().unwrap();
        Ok(rows
            .iter()
            .find(|(known, template, _)| known == language && template.is_none())
            .map(|(.., ftl)| ftl.clone()))
    }

    fn templates(&self, language: &str) -> Result<Vec<(String, String)>> {
        let rows = self.0.lock().unwrap();
        Ok(rows
            .iter()
            .filter(|(known, ..)| known == language)
            .filter_map(|(_, template, ftl)| Some((template.clone()?, ftl.clone())))
            .collect())
    }
}

/// A source that cannot be read.
struct Down;

impl TextSource for Down {
    fn name(&self) -> String {
        "down".to_owned()
    }

    fn languages(&self) -> Result<Vec<String>> {
        Err(Error::new(ErrorKind::Unavailable, "the database is down"))
    }

    fn application(&self, _language: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn templates(&self, _language: &str) -> Result<Vec<(String, String)>> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn texts_come_from_a_source_of_the_application_s_and_are_read_again_from_it() {
    let database = Database::default();
    database.put("en", None, "title = Texts\ngreeting = Hello\n");
    database.put("en", Some("texts_reload"), "greeting = Welcome\n");
    let texts = Texts::builder().source(database.clone()).build().unwrap();
    let app = App::builder().mount::<ReloadPage>("/").texts(texts).build();
    let mut tester = Tester::new(app.clone());
    assert_eq!(greeting(&mut tester).await, "Welcome");

    database.put("en", Some("texts_reload"), "greeting = Good morning\n");
    assert_eq!(greeting(&mut tester).await, "Welcome");
    app.reload_texts().unwrap();
    assert_eq!(greeting(&mut tester).await, "Good morning");

    // A broken source leaves the texts as they were, its problem named as a file's.
    database.put("en", Some("texts_reload"), "greeting = Good { evening\n");
    let message = app.reload_texts().unwrap_err().to_string();
    assert!(message.contains("db/en/texts_reload.ftl, line 2"), "{message}");
    assert_eq!(greeting(&mut tester).await, "Good morning");
}

#[test]
fn a_source_s_problems_are_reported_by_the_builder() {
    let message = Texts::builder().source(Down).build().unwrap_err().to_string();
    assert!(message.contains("down: the database is down"), "{message}");

    let database = Database::default();
    database.put("en", Some("../secrets"), "greeting = Hello\n");
    database.put("en", None, &format!("big = {}\n", "x".repeat(4 * 1024 * 1024)));
    let message = Texts::builder().source(database).build().unwrap_err().to_string();
    assert!(
        message.contains("db/en/../secrets.ftl: not the name of a template"),
        "{message}"
    );
    assert!(message.contains("db/en.ftl: more than 4 MiB"), "{message}");
}
