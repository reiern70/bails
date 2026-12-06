//! Texts read again while the application runs (#246, #255): in `Mode::Development` when a file of their directory
//! changes, in any mode with `App::reload_texts`, and never when the new texts have a problem `Texts::check` finds that
//! the texts before did not have.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use bails::{App, Component, ErrorKind, Label, Mode, Page, PageContext, Result, Texts, template};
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
