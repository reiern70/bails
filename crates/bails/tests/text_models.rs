//! A text as a model (#243): a label or an attribute that shows a text of the bundles with arguments read from the
//! state, looked up as a text of the component that shows it, and formatted at each render in the page's language, so a
//! change of the language, by Ajax too, shows it in the new one; its plurals follow each language's rules, and its
//! arguments are escaped.

use std::panic::{AssertUnwindSafe, catch_unwind};

use bails::{
    App, Args, Component, ComponentExt, Container, Handle, Label, Language, Link, ListView, Mode, Page, PageContext,
    Result, Text, Texts, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const FORM: Handle = Handle::new();
const GREETING: Handle = Handle::new();

const TEXTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/text_models");

/// A name with what HTML escapes, which is the owner's in every test.
const OWNER: &str = r#"<b>"Ana" & Co</b>"#;

/// `OWNER`, escaped.
const OWNER_ESCAPED: &str = "&lt;b&gt;&quot;Ana&quot; &amp; Co&lt;/b&gt;";

fn texts() -> Texts {
    Texts::builder()
        .dir(TEXTS)
        .default_language("en")
        .build()
        .expect("the texts read")
}

#[template("templates/text_models.html")]
struct BookView;

#[derive(Default, Serialize, Deserialize)]
struct Book {
    entries: u32,
    owner: String,
    rows: Vec<(u32, String)>,
    /// A text kept in the state, in no language.
    greeting: Option<Text>,
}

struct BookPage;

impl Page for BookPage {
    type Params = ();
    type State = Book;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Book> {
        Ok(Book {
            entries: 0,
            owner: OWNER.to_owned(),
            rows: vec![(1, "Ana".to_owned()), (2, "Luis".to_owned())],
            greeting: None,
        })
    }

    fn build(_state: &Book) -> Box<dyn Component<Book>> {
        Box::new(BookView {
            count: Label::text("count", |book: &Book| Args::new().with("count", book.entries)).handle(COUNT),
            form: Container::new(book_view::Form {
                count: Label::text("count", |book: &Book| Args::new().with("count", book.entries)),
                save: Container::empty()
                    .set_attribute("value", |book: &Book| Text::new("save").with("count", book.entries)),
            })
            .handle(FORM),
            remove: Link::new(|book: &mut Book, cx| {
                book.entries = 0;
                cx.add(&COUNT);
            })
            .set_attribute("title", |book: &Book| {
                Text::new("hint").with("name", book.owner.as_str())
            })
            .append_attribute(
                "aria-label",
                |book: &Book| Some(Text::new("whose").with("name", book.owner.as_str())),
                ", ",
            ),
            rows: ListView::new(
                |book: &Book| book.rows.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                |id: u32| book_view::Rows {
                    name: Label::new(move |book: &Book| {
                        let name = book
                            .rows
                            .iter()
                            .find(|(row, _)| *row == id)
                            .map(|(_, name)| name.as_str());
                        Text::new("row").with("name", name.unwrap_or_default())
                    }),
                },
            ),
            greeting: Label::new(|book: &Book| book.greeting.clone().unwrap_or_else(|| Text::new("nobody")))
                .handle(GREETING),
            more: Link::new(|book: &mut Book, cx| {
                book.entries += 1;
                cx.add(&COUNT);
                cx.add(&FORM);
            }),
            greet: Link::new(|book: &mut Book, cx| {
                let name = book.owner.clone();
                book.greeting = Some(Text::new("greeting").with("name", name));
                cx.add(&GREETING);
            }),
            french: Link::new(|_: &mut Book, cx| cx.set_language(Language::parse("fr"))),
        })
    }
}

#[template("templates/text_models_value.html")]
struct ValueView;

/// A page that puts a text into the `value` of a field, whose value is what it holds.
struct ValuePage;

impl Page for ValuePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(ValueView {
            field: Container::empty().set_attribute("value", |_: &()| Text::new("nobody")),
        })
    }
}

#[template("templates/text_models_key.html")]
struct KeyView;

/// A page that shows a text whose key is not one.
struct KeyPage;

impl Page for KeyPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(KeyView {
            shown: Label::new(|_: &()| Text::new("not a key")),
        })
    }
}

fn app(mode: Mode, texts: Texts) -> App {
    App::builder()
        .mount::<BookPage>("/book")
        .mount::<ValuePage>("/value")
        .mount::<KeyPage>("/key")
        .mode(mode)
        .texts(texts)
        .build()
}

/// A tester whose browser asks for `language`.
fn browser(language: &str) -> Tester {
    let mut tester = Tester::new(app(Mode::Development, texts()));
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester
}

// The tests.

#[test]
fn every_language_has_the_same_texts() {
    texts().check().unwrap();
}

#[tokio::test]
async fn a_label_shows_its_text_with_the_arguments_of_the_state_in_the_request_s_language() {
    for (language, count, greeting) in [
        ("en", "0 entries", "Nobody greeted yet."),
        ("es-PA,es;q=0.9", "0 entradas", "Nadie saludó todavía."),
        ("fr", "0 entrée", "Personne n’a encore salué."),
    ] {
        let mut tester = browser(language);

        tester.start::<BookPage>(()).await;

        tester
            .assert_status(StatusCode::OK)
            .assert_text("count", count)
            // A text of the application's bundle, when the template's has none.
            .assert_text("greeting", greeting);
    }
}

#[tokio::test]
async fn the_plurals_follow_the_rules_of_each_language() {
    for (language, counts) in [
        ("en", ["0 entries", "One entry", "2 entries"]),
        // French says one of 0 too.
        ("fr", ["0 entrée", "1 entrée", "2 entrées"]),
        ("es", ["0 entradas", "Una entrada", "2 entradas"]),
    ] {
        let mut tester = browser(language);
        tester.start::<BookPage>(()).await;

        for (clicks, count) in counts.into_iter().enumerate() {
            if clicks > 0 {
                tester.click("more").await;
                tester.assert_updated("count");
            }
            tester.assert_text("count", count);
        }
    }
}

#[tokio::test]
async fn a_text_is_one_of_the_component_that_shows_it() {
    let mut tester = browser("en");

    tester.start::<BookPage>(()).await;

    tester
        // `form-count-count` before `count`, with a term of the application's.
        .assert_text("form:count", "0 entries in Bails's form")
        // `remove-hint` before `hint`, for the attribute of the link at `remove`.
        .assert_attribute("remove", "title", &format!("Remove the entries of {OWNER}"))
        // The rows' keys are left out of the path: `rows-name-row` for every row.
        .assert_text("rows:1:name", "Row of Ana")
        .assert_text("rows:2:name", "Row of Luis");
}

#[tokio::test]
async fn an_attribute_shows_its_text_in_the_request_s_language() {
    for (language, title, label, value) in [
        (
            "en",
            format!("Remove the entries of {OWNER}"),
            format!("Remove, {OWNER}'s"),
            "Save 0",
        ),
        (
            "es",
            format!("Quitar las entradas de {OWNER}"),
            format!("Remove, de {OWNER}"),
            "Guardar 0",
        ),
    ] {
        let mut tester = browser(language);

        tester.start::<BookPage>(()).await;

        tester
            .assert_attribute("remove", "title", &title)
            // Appended to the template's value.
            .assert_attribute("remove", "aria-label", &label)
            // The caption of an `<input type="submit">`.
            .assert_attribute("form:save", "value", value);
    }
}

#[tokio::test]
async fn the_arguments_are_escaped_once_in_the_body_and_in_an_attribute() {
    let mut tester = browser("en");

    tester.start::<BookPage>(()).await;

    tester
        .assert_contains(&format!(r#"title="Remove the entries of {OWNER_ESCAPED}""#))
        .assert_contains(&format!(r#"aria-label="Remove, {OWNER_ESCAPED}&#39;s""#))
        .assert_not_contains("&amp;lt;")
        .assert_not_contains("&amp;quot;");

    // In an element's body: the greeting the state keeps, with the owner's name, which shows as it is, once unescaped.
    tester.click("greet").await;
    tester.assert_text("greeting", &format!("Hello, {OWNER}!"));
    let html = tester.element("greeting").unwrap().html().to_owned();
    assert!(html.contains("Hello, &lt;b&gt;") && !html.contains("<b>"), "{html}");
}

#[tokio::test]
async fn a_change_of_the_language_shows_every_text_in_the_new_one() {
    for javascript in [true, false] {
        let mut tester = browser("en");
        tester.set_javascript(javascript);
        tester.start::<BookPage>(()).await;
        tester.click("more").await;
        tester.click("greet").await;
        tester
            .assert_text("count", "One entry")
            .assert_text("greeting", &format!("Hello, {OWNER}!"));

        tester.click("french").await;

        tester
            .assert_status(StatusCode::OK)
            .assert_text("count", "1 entrée")
            .assert_text("form:count", "1 entrée dans le formulaire de Bails")
            .assert_attribute("remove", "title", &format!("Retirer les entrées de {OWNER}"))
            .assert_attribute("form:save", "value", "Enregistrer 1")
            .assert_text("rows:1:name", "Ligne de Ana")
            // The text the state keeps has no language: it shows in the page's.
            .assert_text("greeting", &format!("Bonjour, {OWNER} !"));
    }
}

#[tokio::test]
async fn an_ajax_update_shows_the_text_in_the_request_s_language() {
    let mut tester = browser("es");
    tester.start::<BookPage>(()).await;
    tester.assert_text("count", "0 entradas");

    tester.set_header(ACCEPT_LANGUAGE, "en").click("more").await;

    tester
        .assert_updated("count")
        .assert_updated("form")
        .assert_text("count", "One entry")
        .assert_attribute("form:save", "value", "Save 1");
}

#[test]
fn a_text_kept_in_the_state_is_serialized_with_its_arguments() {
    let text = Text::new("count").with("count", 2).with("name", "Ana");

    let kept: Text = serde_json::from_str(&serde_json::to_string(&text).unwrap()).unwrap();

    assert_eq!(kept, text);
    assert_eq!(kept.key(), "count");
    assert_eq!(kept.args(), &Args::new().with("count", 2).with("name", "Ana"));
}

#[tokio::test]
async fn a_missing_text_fails_the_render_and_says_where() {
    for mode in [Mode::Development, Mode::Production] {
        let texts = Texts::builder()
            .add("en", "-brand = Bails\nnobody = Nobody")
            .add_template("text_models", "en", "hint = A hint\nwhose = whose\nsave = Save")
            .build()
            .unwrap();
        let mut tester = Tester::new(app(mode, texts));

        tester.start::<BookPage>(()).await;

        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        if mode == Mode::Development {
            tester.assert_contains(
                "at templates/text_models.html:5:1: the label&#39;s text: no text `count` for the component at \
                 `count` in en",
            );
        }
    }

    // In an attribute.
    let texts = Texts::builder()
        .add("en", "nobody = Nobody")
        .add_template(
            "text_models",
            "en",
            "count = Count\nform-count-count = Count\nsave = Save",
        )
        .build()
        .unwrap();
    let mut tester = Tester::new(app(Mode::Development, texts));

    tester.start::<BookPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR).assert_contains(
        "at templates/text_models.html:7:1: the text of `title`: no text `hint` for the component at `remove` in en",
    );
}

#[tokio::test]
async fn a_key_that_is_not_one_fails_the_render() {
    let mut tester = Tester::new(app(Mode::Development, texts()));

    tester.start::<KeyPage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR).assert_contains(
        "at templates/text_models_key.html:1:1: the label&#39;s text: `not a key` is not the key of a text",
    );
}

#[tokio::test]
async fn a_text_goes_into_a_value_only_as_the_caption_of_an_input() {
    let mut tester = Tester::new(app(Mode::Development, texts()));

    tester.start::<ValuePage>(()).await;

    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR).assert_contains(
        "at templates/text_models_value.html:1:4: a text goes into the `value` of `field`&#39;s &lt;input&gt; only \
         when it is an &lt;input&gt; whose `type` is submit, button or reset",
    );
}

#[test]
fn a_text_goes_only_into_an_attribute_people_read_or_hear() {
    for (name, why) in [
        ("onclick", "a text is never code, and `onclick` holds a script"),
        ("href", "a text is never a URL, and `href` holds one"),
        ("style", "a text is never code, and `style` holds CSS"),
        ("data-url", "a text is never code nor a URL"),
        ("class", "`class` takes no text"),
    ] {
        let panic = catch_unwind(AssertUnwindSafe(|| {
            Container::empty().set_attribute(name, |_: &()| Text::new("hint"))
        }))
        .err()
        .unwrap_or_else(|| panic!("a text went into `{name}`"));
        let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(
            message.starts_with(&format!("a text cannot go into the attribute `{name}`: {why}")),
            "{message}"
        );
        assert!(
            message.contains("A text goes only into an attribute people read or hear: `title`"),
            "{message}"
        );
    }
    // Appended, or optional, a text is a text; the name's case does not matter.
    assert!(catch_unwind(|| Container::empty().append_attribute("onclick", |_: &()| Text::new("x"), ";")).is_err());
    assert!(catch_unwind(|| Container::empty().set_attribute("HREF", |_: &()| Some(Text::new("x")))).is_err());

    // The attributes people read or hear take one, and a plain string goes anywhere, as it always did.
    let _ = Container::empty()
        .set_attribute("title", |_: &()| Text::new("hint"))
        .set_attribute("Aria-Label", |_: &()| Some(Text::new("hint")))
        .append_attribute("alt", |_: &()| Text::new("hint"), " ")
        .set_attribute("onclick", |_: &()| "go()".to_owned())
        .set_attribute("href", |_: &()| "/home");
}
