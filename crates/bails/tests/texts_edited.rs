//! Texts that somebody edits in the application (#1870): a source that changes one of them, the list of them all, a
//! source that is waited for, and a handler that has them read again.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::form::FormTextsExt;
use bails::{
    App, Args, AsyncTextSource, BoxFuture, Component, Error, ErrorKind, EventContext, Label, Language, Link, Mode,
    Page, PageContext, Result, SharedTexts, SourceText, TextSource, Texts, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

/// What changes texts at once: Fluent sources in English, of a template or of the application.
struct Changes(Vec<(Option<&'static str>, &'static str)>);

impl TextSource for Changes {
    fn name(&self) -> String {
        "changes".to_owned()
    }

    fn languages(&self) -> Result<Vec<String>> {
        Ok(vec!["en".to_owned()])
    }

    fn application(&self, _language: &str) -> Result<Option<String>> {
        let own = self.0.iter().find(|(template, _)| template.is_none());
        Ok(own.map(|(_, ftl)| (*ftl).to_owned()))
    }

    fn templates(&self, _language: &str) -> Result<Vec<(String, String)>> {
        let templates = self.0.iter();
        Ok(templates
            .filter_map(|(template, ftl)| Some(((*template)?.to_owned(), (*ftl).to_owned())))
            .collect())
    }

    fn overrides(&self) -> bool {
        true
    }
}

/// Each text of `texts`, as `template key = pattern`.
fn listed(texts: &Texts) -> Vec<String> {
    texts
        .entries()
        .map(|text| format!("{} {} = {}", text.template().unwrap_or("-"), text.key(), text.pattern()))
        .collect()
}

#[test]
fn a_source_changes_one_text_and_leaves_the_others() {
    let changes = Changes(vec![
        (Some("rooms"), "title = Halls"),
        (None, "email =\n    .placeholder = you@example.com\nbrand = Halls Ltd"),
    ]);
    // Its texts go over those added after it too.
    let texts = Texts::builder()
        .source(changes)
        .add_template("rooms", "en", "title = Rooms\nby = By { brand }")
        .add(
            "en",
            "brand = Rooms Ltd\nemail = Email\n    .placeholder = ana@example.com\n    .title = Yours",
        )
        .build()
        .unwrap();
    assert_eq!(
        listed(&texts),
        [
            "- brand = Halls Ltd",
            "- email = Email",
            "- email.placeholder = you@example.com",
            "- email.title = Yours",
            "rooms by = By { brand }",
            "rooms title = Halls",
        ]
    );
    let english = Language::parse("en").unwrap();
    let mail = texts.text_in(&english, "email.placeholder", &Args::new()).unwrap();
    assert_eq!(mail, "you@example.com");
}

#[test]
fn the_list_has_bails_own_texts_and_what_changes_them() {
    let texts = Texts::builder()
        .add("en", "title = Rooms")
        .form_texts(&["en"])
        .source(Changes(vec![(None, "required = Say your { $label }.")]))
        .build()
        .unwrap();
    let required: Vec<_> = texts.entries().filter(|text| text.key() == "required").collect();
    assert_eq!(required.len(), 1);
    assert_eq!(required[0].pattern(), "Say your { $label }.");
    assert!(required[0].args().contains("label"));
    assert!(texts.entries().count() > 20);
}

#[test]
fn a_text_defined_twice_is_a_problem_but_for_a_change() {
    let twice = Texts::builder()
        .add("en", "title = Rooms")
        .add("en", "title = Halls")
        .build()
        .unwrap_err();
    assert!(twice.to_string().contains("`title` is defined twice"), "{twice}");
    let twice = Texts::builder()
        .add("en", "title = Rooms")
        .source(Changes(vec![(None, "title = Halls\ntitle = Rooms")]))
        .build()
        .unwrap_err();
    assert!(
        twice.to_string().contains("changes/en.ftl: `title` is defined twice"),
        "{twice}"
    );
}

/// The texts an administrator changed, as a database keeps them: a key and its pattern, of the template
/// `texts_edited`; and how long each read waits, the first first.
#[derive(Clone, Default)]
struct Database {
    rows: Arc<Mutex<Vec<(String, String)>>>,
    waits: Arc<Mutex<Vec<u64>>>,
}

impl Database {
    fn put(&self, key: &str, pattern: &str) {
        let mut rows = self.rows.lock().unwrap();
        rows.retain(|(known, _)| known != key);
        rows.push((key.to_owned(), pattern.to_owned()));
    }
}

impl AsyncTextSource for Database {
    fn name(&self) -> String {
        "db".to_owned()
    }

    fn read(&self) -> BoxFuture<'_, Result<Vec<SourceText>>> {
        Box::pin(async {
            let rows = self.rows.lock().unwrap().clone();
            let wait = self.waits.lock().unwrap().pop();
            tokio::time::sleep(Duration::from_millis(wait.unwrap_or(1))).await;
            if rows.iter().any(|(key, _)| key == "down") {
                return Err(Error::new(ErrorKind::Unavailable, "the database is down"));
            }
            rows.iter()
                .map(|(key, pattern)| SourceText::text(Some("texts_edited"), "en", key, pattern))
                .collect()
        })
    }

    fn overrides(&self) -> bool {
        true
    }
}

#[derive(Serialize, Deserialize)]
struct Edit {
    answer: String,
}

#[template("templates/texts_edited.html")]
struct EditView;

struct EditPage;

/// Saves the title `pattern` and has the texts read again.
async fn save(edit: &mut Edit, pattern: &str, cx: &mut EventContext<'_>) {
    cx.extension::<Database>().unwrap().put("title", pattern);
    let texts = cx.extension::<SharedTexts>().unwrap().clone();
    edit.answer = match texts.reload().await {
        Ok(()) => "Saved".to_owned(),
        Err(error) => error.to_string(),
    };
}

impl Page for EditPage {
    type Params = ();
    type State = Edit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Edit> {
        Ok(Edit { answer: String::new() })
    }

    fn build(_state: &Edit) -> Box<dyn Component<Edit>> {
        Box::new(EditView {
            halls: Link::new_async(|edit: &mut Edit, cx| Box::pin(save(edit, "Halls", cx))),
            broken: Link::new_async(|edit: &mut Edit, cx| Box::pin(save(edit, "Halls of { $", cx))),
            answer: Label::new(|edit: &Edit| edit.answer.clone()),
        })
    }
}

async fn app(database: &Database) -> App {
    let texts = Texts::builder()
        .add_template("texts_edited", "en", "title = Rooms")
        .async_source(database.clone())
        .build_async()
        .await
        .unwrap();
    App::builder()
        .mount::<EditPage>("/")
        .texts(texts)
        .extension(database.clone())
        .mode(Mode::Development)
        .build()
}

/// The page's heading, as a new request renders it.
async fn heading(tester: &mut Tester) -> String {
    tester.start::<EditPage>(()).await;
    let html = tester.html();
    let heading = html.split("<h1>").nth(1).unwrap().split("</h1>").next().unwrap();
    heading.to_owned()
}

#[tokio::test]
async fn a_handler_that_saved_a_change_has_the_texts_read_again() {
    let mut tester = Tester::new(app(&Database::default()).await);
    assert_eq!(heading(&mut tester).await, "Rooms");
    tester.click("halls").await.assert_text("answer", "Saved");
    assert_eq!(heading(&mut tester).await, "Halls");

    // A change that cannot be read is not taken, and says why.
    tester.click("broken").await;
    let answer = tester.state::<EditPage>().answer;
    assert!(answer.contains("db/en/texts_edited.ftl, line 1"), "{answer}");
    assert_eq!(heading(&mut tester).await, "Halls");
}

#[tokio::test]
async fn texts_read_again_without_waiting_keep_what_the_database_gave() {
    let database = Database::default();
    database.put("title", "Halls");
    let app = app(&database).await;
    database.put("title", "Theaters");
    app.reload_texts().unwrap();
    assert_eq!(listed(&app.texts()), ["texts_edited title = Halls"]);
    app.shared_texts().reload().await.unwrap();
    assert_eq!(listed(&app.texts()), ["texts_edited title = Theaters"]);

    database.put("down", "x");
    let error = app.shared_texts().reload().await.unwrap_err();
    assert!(error.to_string().contains("db: the database is down"), "{error}");
    assert_eq!(listed(&app.shared_texts().current()), ["texts_edited title = Theaters"]);
}

#[tokio::test]
async fn a_change_with_an_argument_the_page_does_not_give_is_refused() {
    let database = Database::default();
    let app = app(&database).await;
    database.put("title", "Rooms of { $owner }");
    let error = app.shared_texts().reload().await.unwrap_err().to_string();
    assert!(
        error.contains("texts_edited.html:3:14: the text `title` in en takes `owner`"),
        "{error}"
    );
    assert_eq!(heading(&mut Tester::new(app)).await, "Rooms");
}

#[tokio::test(start_paused = true)]
async fn of_two_reads_at_once_the_last_to_start_stays() {
    let database = Database::default();
    let texts = app(&database).await.shared_texts();
    // The first read ends after the second.
    *database.waits.lock().unwrap() = vec![10, 500];
    database.put("title", "Halls");
    let first = tokio::spawn({
        let texts = texts.clone();
        async move { texts.reload().await }
    });
    tokio::time::sleep(Duration::from_millis(1)).await;
    database.put("title", "Theaters");
    texts.reload().await.unwrap();
    first.await.unwrap().unwrap();
    assert_eq!(listed(&texts.current()), ["texts_edited title = Theaters"]);
}

#[test]
fn a_source_to_wait_for_is_not_built_without_waiting() {
    let error = Texts::builder().async_source(Database::default()).build().unwrap_err();
    assert!(error.to_string().contains("`build_async`"), "{error}");
}
