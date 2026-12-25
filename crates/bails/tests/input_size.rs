//! The size of a form's input (#379): a text field takes at most so many characters, which it writes as its
//! `maxlength`, and refuses longer input before converting it, without keeping it; a refused form keeps its fields'
//! input only within the room the page's state leaves, so a form refused with more input than the state takes answers
//! with its messages, by Ajax and without JavaScript, never with the error page.

use bails::form::{FeedbackPanel, TEXT_AREA_MAX_LENGTH, TEXT_FIELD_MAX_LENGTH};
use bails::{
    App, Button, Component, ComponentExt, DropDownChoice, Form, Handle, Label, ListView, Mode, Page, PageContext,
    Result, TextArea, TextField, Texts, keys, lens, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::Request;
use http::header::{CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

const FORM: Handle = Handle::new();
const FORM_CODE: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();

// A profile, with text fields of each kind of input, a text area, a choice and fields that take more or less.

#[template("templates/input_size.html")]
struct ProfileView;

#[derive(Default, Serialize, Deserialize)]
struct Profile {
    name: String,
    age: Option<u32>,
    bio: String,
    essay: String,
    plan: String,
    email: String,
    token: String,
    code: String,
    saved: u32,
}

struct ProfilePage;

impl Page for ProfilePage {
    type Params = ();
    type State = Profile;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Profile> {
        Ok(Profile::default())
    }

    fn build(_state: &Profile) -> Box<dyn Component<Profile>> {
        Box::new(ProfileView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            saved: Label::new(|profile: &Profile| profile.saved),
            form: Form::new(profile_view::Form {
                name: TextField::new(lens!(Profile => name)).required(),
                age: TextField::new(lens!(Profile => age)),
                bio: TextArea::new(lens!(Profile => bio)),
                essay: TextArea::new(lens!(Profile => essay)).max_length(20_000),
                plan: DropDownChoice::new(lens!(Profile => plan), |_: &Profile| {
                    vec!["Free".to_owned(), "Pro".to_owned()]
                }),
                email: TextField::new(lens!(Profile => email)),
                token: TextField::new(lens!(Profile => token)),
                code: TextField::new(lens!(Profile => code))
                    .max_length(6)
                    .on_update("change", |_: &mut Profile, cx| cx.add(&MESSAGES))
                    .on_update_error(|_: &mut Profile, cx| {
                        cx.add(&FORM_CODE);
                        cx.add(&MESSAGES);
                    })
                    .handle(FORM_CODE),
                save: Button::new(|profile: &mut Profile, cx| {
                    profile.saved += 1;
                    cx.success("Saved.");
                }),
            })
            .on_error(|_: &mut Profile, cx| {
                cx.add(&FORM);
                cx.add(&MESSAGES);
            })
            .validating(|_: &mut Profile, cx| {
                cx.add(&FORM);
                cx.add(&MESSAGES);
            })
            .handle(FORM),
        })
    }
}

fn profile_app(texts: Option<Texts>) -> App {
    let builder = App::builder().mount::<ProfilePage>("/profile").mode(Mode::Development);
    match texts {
        Some(texts) => builder.texts(texts).build(),
        None => builder.build(),
    }
}

async fn profile(javascript: bool) -> Tester {
    let mut tester = Tester::new(profile_app(None));
    tester.set_javascript(javascript);
    tester.start::<ProfilePage>(()).await;
    tester
}

/// Posts `fields` to the event URL of the form `form` on the current page, with the page's tokens, as no page would,
/// without JavaScript; then shows where the answer sends the browser.
async fn forge(tester: &mut Tester, form: &str, fields: &[(&str, &str)]) {
    let url = tester
        .element(form)
        .and_then(|form| form.attribute("data-bails-on-submit").map(str::to_owned))
        .expect("the form takes a submit");
    let meta = |name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let html = tester.html();
        let at = html.find(&start).expect("the page has its tokens") + start.len();
        html[at..].split('"').next().unwrap().replace("&amp;", "&")
    };
    let mut body = form_urlencoded::Serializer::new(String::new());
    body.append_pair("bails-state", &meta("bails-state"));
    body.append_pair("bails-token", &meta("bails-token"));
    body.extend_pairs(fields);
    let request = Request::post(&url)
        .header(HOST, bails_test::HOST_NAME)
        .header(ORIGIN, "http://bails.test")
        .header(
            COOKIE,
            format!("bails-session={}", tester.cookie("bails-session").unwrap()),
        )
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Full::new(Bytes::from(body.finish())))
        .unwrap();
    let answer = tester.app().clone().call(request).await.unwrap();
    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    let location = answer.headers()[LOCATION].to_str().unwrap().to_owned();
    tester.get(&location).await;
}

#[tokio::test]
async fn text_fields_write_the_most_characters_they_take_as_maxlength_where_the_input_takes_one() {
    assert_eq!((TEXT_FIELD_MAX_LENGTH, TEXT_AREA_MAX_LENGTH), (4096, 16_384));
    let tester = profile(true).await;

    tester
        .assert_attribute("form:name", "maxlength", "4096")
        .assert_attribute("form:bio", "maxlength", "16384")
        .assert_attribute("form:essay", "maxlength", "20000")
        // The template's smaller one stays; a larger one gives way to the field's.
        .assert_attribute("form:email", "maxlength", "80")
        .assert_attribute("form:code", "maxlength", "6")
        // An input of a number, or hidden, takes no maxlength; nor does a choice.
        .assert_no_attribute("form:age", "maxlength")
        .assert_no_attribute("form:token", "maxlength")
        .assert_no_attribute("form:plan", "maxlength");
}

#[tokio::test]
async fn input_longer_than_a_field_takes_is_refused_and_not_kept_by_ajax_and_without_javascript() {
    let digits = "1".repeat(100_000);
    let text = "x".repeat(100_000);
    let messages = [
        "age must be at most 4096 characters long.",
        "bio must be at most 16384 characters long.",
    ];
    for javascript in [true, false] {
        let mut tester = profile(javascript).await;

        tester
            .form("form")
            .fill("name", "Ana")
            .fill("age", &digits)
            .fill("bio", &text)
            .fill("email", "ana@example.com")
            .submit_with("save")
            .await;

        if javascript {
            tester.assert_updated("form").assert_updated("messages");
        }
        for reloaded in [false, true] {
            if reloaded {
                tester.reload().await;
            }
            tester
                .assert_status(StatusCode::OK)
                .assert_feedback("messages", &messages)
                .assert_value("form:age", "")
                .assert_value("form:bio", "")
                .assert_attribute("form:age", "aria-invalid", "true")
                .assert_attribute("form:bio", "aria-invalid", "true")
                // The other fields keep what they were sent.
                .assert_value("form:name", "Ana")
                .assert_value("form:email", "ana@example.com")
                .assert_no_attribute("form:name", "aria-invalid")
                .assert_text("saved", "0");
        }
    }
}

#[tokio::test]
async fn a_choice_sent_more_than_the_state_takes_is_refused_and_the_others_keep_their_input() {
    let mut tester = profile(false).await;
    let plan = "p".repeat(100_000);

    forge(
        &mut tester,
        "form",
        &[
            ("name", "Ana"),
            ("plan", &plan),
            ("email", "ana@example.com"),
            ("save", ""),
        ],
    )
    .await;

    tester
        .assert_status(StatusCode::OK)
        .assert_feedback("messages", &["plan must be one of the choices."])
        .assert_attribute("form:plan", "aria-invalid", "true")
        .assert_value("form:name", "Ana")
        .assert_value("form:email", "ana@example.com")
        .assert_text("saved", "0");
}

#[tokio::test]
async fn a_field_takes_the_most_characters_it_says_counting_a_line_break_as_one() {
    let mut tester = profile(true).await;
    // 21 000 characters, of which 1 500 line breaks sent as CRLF: 19 500 as the browser counts them.
    let essay = "Lorem ipsum.\r\n".repeat(1_500);
    assert_eq!(essay.chars().count(), 21_000);

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("code", "1234567")
        .fill("essay", &essay)
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["code must be at most 6 characters long."])
        .assert_value("form:code", "")
        // As the browser reads it, with its line breaks as LF.
        .assert_value("form:essay", &essay.replace("\r\n", "\n"))
        .assert_text("saved", "0");

    tester.form("form").fill("code", "123456").submit_with("save").await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_value("form:code", "123456")
        .assert_text("saved", "1");
}

#[tokio::test]
async fn a_fields_own_update_and_a_check_as_the_user_types_refuse_longer_input_too() {
    let mut tester = profile(true).await;

    tester
        .fire_with("form:code", "change", &[("code", &"9".repeat(100_000))])
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_updated("form:code")
        .assert_feedback("messages", &["code must be at most 6 characters long."])
        .assert_value("form:code", "")
        .assert_attribute("form:code", "aria-invalid", "true");

    tester.reload().await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("bio", &"y".repeat(100_000))
        .validate()
        .await;
    tester
        .assert_status(StatusCode::OK)
        .assert_feedback("messages", &["bio must be at most 16384 characters long."])
        .assert_value("form:bio", "")
        .assert_value("form:name", "Ana");
}

#[tokio::test]
async fn a_messages_input_shows_at_most_256_characters_of_what_the_field_was_sent() {
    let texts = Texts::builder()
        .add_template(
            "input_size",
            "en",
            "form-age-not-an-integer = Not a whole number: { $input }\n",
        )
        .build()
        .unwrap();
    let mut tester = Tester::new(profile_app(Some(texts)));
    tester.start::<ProfilePage>(()).await;

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("age", &"a".repeat(300))
        .submit_with("save")
        .await;
    let shown = format!("Not a whole number: {}…", "a".repeat(256));
    tester.assert_feedback("messages", &[shown.as_str()]);

    tester
        .form("form")
        .fill("age", &"b".repeat(256))
        .submit_with("save")
        .await;
    let shown = format!("Not a whole number: {}", "b".repeat(256));
    tester.assert_feedback("messages", &[shown.as_str()]);
}

// A notebook of a hundred lines, more than the state takes together.

#[derive(Serialize, Deserialize)]
struct Line {
    id: u32,
    text: String,
}

impl bails::Keyed for Line {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

#[derive(Serialize, Deserialize)]
struct Notebook {
    title: String,
    number: Option<u32>,
    lines: Vec<Line>,
}

#[template("templates/input_rows.html")]
struct NotebookView;

struct NotebookPage;

impl Page for NotebookPage {
    type Params = ();
    type State = Notebook;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notebook> {
        Ok(Notebook {
            title: String::new(),
            number: None,
            lines: (1..=100)
                .map(|id| Line {
                    id,
                    text: String::new(),
                })
                .collect(),
        })
    }

    fn build(_state: &Notebook) -> Box<dyn Component<Notebook>> {
        Box::new(NotebookView {
            form: Form::new(notebook_view::Form {
                feedback: FeedbackPanel::within_parent(),
                title: TextField::new(lens!(Notebook => title)).required(),
                number: TextField::new(lens!(Notebook => number)),
                rows: ListView::new(keys(lens!(Notebook => lines)), |id: u32| notebook_view::form::Rows {
                    text: TextField::new(lens!(Notebook => lines[id].text)),
                }),
                save: Button::new(|_: &mut Notebook, cx| cx.success("Saved.")),
            })
            .on_error(|_: &mut Notebook, cx| cx.add(&FORM))
            .handle(FORM),
        })
    }
}

/// Submits the notebook with its title left empty, a number that is none, refused too, and line `id` filled with
/// `line(id)`; gives which lines kept their input, by their ids.
async fn submit_notebook(javascript: bool, line: impl Fn(u32) -> String) -> (Tester, Vec<u32>) {
    let app = App::builder()
        .mount::<NotebookPage>("/notebook")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester.start::<NotebookPage>(()).await;
    let mut form = tester.form("form").fill("number", &"n".repeat(3_000));
    let texts: Vec<String> = (1..=100).map(&line).collect();
    for (id, text) in (1..=100).zip(&texts) {
        form = form.fill(&format!("rows:{id}:text"), text);
    }
    form.submit_with("save").await;
    tester.assert_status(StatusCode::OK);
    let kept = (1..=100)
        .filter(|&id| {
            let value = tester
                .element(&format!("form:rows:{id}:text"))
                .and_then(|input| input.attribute("value").map(str::to_owned))
                .unwrap_or_default();
            assert!(value.is_empty() || value == texts[id as usize - 1], "line {id}");
            !value.is_empty()
        })
        .collect();
    (tester, kept)
}

/// The messages of the notebook refused with its lines `kept` kept, and the others not.
fn notebook_messages(kept: &[u32]) -> Vec<&'static str> {
    let again = "text could not be kept, as the form held too much: type it again.";
    let mut messages = vec!["title is required.", "number must be a whole number."];
    messages.extend((kept.len()..100).map(|_| again));
    messages
}

#[tokio::test]
async fn a_hundred_fields_together_larger_than_the_state_keep_their_first_and_the_others_ask_to_type_again() {
    for javascript in [true, false] {
        let (mut tester, kept) = submit_notebook(javascript, |_| "a".repeat(4_000)).await;

        // The refused number drops its input first; then, of lines sent as much, the last first.
        tester.assert_value("form:number", "");
        let first = kept.len() as u32;
        assert!((5..100).contains(&first), "{kept:?}");
        assert_eq!(kept, (1..=first).collect::<Vec<_>>());
        tester
            .assert_feedback("form:feedback", &notebook_messages(&kept))
            .assert_attribute("form:rows:100:text", "aria-invalid", "true")
            .assert_no_attribute(&format!("form:rows:{first}:text"), "aria-invalid");

        tester.reload().await;
        tester
            .assert_status(StatusCode::OK)
            .assert_value(&format!("form:rows:{first}:text"), &"a".repeat(4_000))
            .assert_value(&format!("form:rows:{}:text", first + 1), "");
    }
}

#[tokio::test]
async fn fields_sent_the_most_drop_their_input_first_and_the_same_submit_always_keeps_the_same() {
    // Line 50 is sent the most, then lines 1 to 49 and 51 to 100 the more the later.
    let line = |id: u32| "b".repeat(if id == 50 { 4_000 } else { 1_000 + 20 * id as usize });
    let (tester, kept) = submit_notebook(true, line).await;
    let (_, again) = submit_notebook(false, line).await;

    assert_eq!(kept, again);
    assert!(!kept.contains(&50) && kept.contains(&1), "{kept:?}");
    let last = *kept.last().unwrap();
    let expected: Vec<u32> = (1..=last).filter(|&id| id != 50).collect();
    assert_eq!(kept, expected);
    tester.assert_feedback("form:feedback", &notebook_messages(&kept));
}

// A letter, on an application whose pages' states take at most 8 KiB, whose form's error handler adds a long message.

#[derive(Default, Serialize, Deserialize)]
struct Letter {
    to: String,
    text: String,
}

#[template("templates/input_letter.html")]
struct LetterView;

struct LetterPage;

impl Page for LetterPage {
    type Params = ();
    type State = Letter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Letter> {
        Ok(Letter::default())
    }

    fn build(_state: &Letter) -> Box<dyn Component<Letter>> {
        Box::new(LetterView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            form: Form::new(letter_view::Form {
                to: TextField::new(lens!(Letter => to)).required(),
                text: TextArea::new(lens!(Letter => text)),
                send: Button::new(|_: &mut Letter, cx| cx.success("Sent.")),
            })
            .on_error(|_: &mut Letter, cx| {
                cx.error(format!("Not sent: {}", "z".repeat(4_000)));
                cx.add(&FORM);
                cx.add(&MESSAGES);
            })
            .handle(FORM),
        })
    }
}

#[tokio::test]
async fn input_that_fits_until_the_error_handler_adds_its_messages_is_dropped_and_the_form_answers() {
    for javascript in [true, false] {
        let app = App::builder()
            .mount::<LetterPage>("/letter")
            .mode(Mode::Development)
            .state_limit(8 * 1024)
            .build();
        let mut tester = Tester::new(app);
        tester.set_javascript(javascript);
        tester.start::<LetterPage>(()).await;

        tester
            .form("form")
            .fill("text", &"t".repeat(5_000))
            .submit_with("send")
            .await;

        let long = format!("Not sent: {}", "z".repeat(4_000));
        for reloaded in [false, true] {
            if reloaded {
                tester.reload().await;
            }
            tester
                .assert_status(StatusCode::OK)
                .assert_feedback("messages", &["to is required.", long.as_str()])
                .assert_value("form:text", "");
        }
    }
}
