//! Forms (#9), driven with the tester (#8): conversion, validation, the input kept after an error, form validators,
//! several buttons, feedback panels, texts for the messages, a form on a page with data, and the requests no page
//! would send.

#![cfg(feature = "chrono")]

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use bails::form::{FeedbackPanel, Field, FormPart, FormTextsExt, Length, Range, ValidationError};
use bails::{
    App, BoxFuture, Button, CheckBox, Component, ComponentExt, Constant, Container, DataPage, DropDownChoice, Form,
    Handle, InState, Label, Link, ListView, Loaded, Markup, Mode, Page, PageContext, RenderContext, Result, TextArea,
    TextField, Texts, keys, lens, template,
};
use bails_test::{StatusCode, Tester, without_answer_bytes};
use bytes::Bytes;
use chrono::NaiveDate;
use http::Request;
use http::header::{ACCEPT_LANGUAGE, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

const COUNT: Handle = Handle::new();
const FEEDBACK: Handle = Handle::new();
const FORM: Handle = Handle::new();
const FORM_LINE_QUANTITY: Handle = Handle::new();
const FORM_TEXT: Handle = Handle::new();
const MESSAGES: Handle = Handle::new();
const OUTER_INNER_ADD: Handle = Handle::new();
const OUTER_INNER_NAME: Handle = Handle::new();
const TOTAL: Handle = Handle::new();

// A page without data: an account, with a field of each kind, three buttons and three feedback panels.

#[template("templates/account.html")]
struct AccountView;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Plan {
    #[default]
    Free,
    Pro,
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Plan::Free => "Free",
            Plan::Pro => "Pro",
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Account {
    name: String,
    age: Option<u8>,
    born: Option<NaiveDate>,
    terms: bool,
    bio: String,
    plan: Plan,
    saved: u32,
    log: Vec<String>,
}

struct AccountPage;

impl Page for AccountPage {
    type Params = ();
    type State = Account;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Account> {
        Ok(Account::default())
    }

    fn build(_state: &Account) -> Box<dyn Component<Account>> {
        Box::new(AccountView {
            messages: FeedbackPanel::new(),
            shown: Label::new(|account: &Account| account.name.clone()),
            saved: Label::new(|account: &Account| account.saved),
            log: Label::new(|account: &Account| account.log.join("; ")),
            again: Link::new(|account: &mut Account, _| account.log.push("again".into())),
            form: Form::new(account_view::Form {
                errors: FeedbackPanel::within_parent(),
                name: TextField::new(lens!(Account => name))
                    .required()
                    .validator(Length::between(2, 20)),
                name_feedback: FeedbackPanel::of("name"),
                age: TextField::new(lens!(Account => age)).validator(Range::min(18)),
                born: TextField::new(lens!(Account => born)),
                terms: CheckBox::new(lens!(Account => terms)).required(),
                bio: TextArea::new(lens!(Account => bio)).validator(Length::max(50)),
                plan: DropDownChoice::new(lens!(Account => plan), |_: &Account| vec![Plan::Free, Plan::Pro]),
                save: Button::new(|account: &mut Account, cx| {
                    account.saved += 1;
                    account.log.push(format!("save at {}", cx.path()));
                    cx.success("Saved.");
                }),
                cancel: Button::new(|account: &mut Account, cx| {
                    account.log.push("cancel".into());
                    cx.info("Nothing changed.");
                })
                .skip_validation(),
                later: Button::new(|account: &mut Account, _| account.log.push("later".into()))
                    .enabled_when(|account: &Account| account.saved > 0),
            })
            .validator(|account: &Account| {
                if account.name == "admin" {
                    Err(ValidationError::text("That name is taken.").at("name"))
                } else {
                    Ok(())
                }
            })
            .validator(|account: &Account| {
                if account.bio.contains("spam") {
                    Err(ValidationError::text("No spam, please."))
                } else {
                    Ok(())
                }
            })
            .on_submit(|account: &mut Account, cx| account.log.push(format!("form at {}", cx.path()))),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<AccountPage>("/account")
        .mode(Mode::Development)
        .build()
}

async fn account() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<AccountPage>(()).await;
    tester
}

#[tokio::test]
async fn a_valid_submit_writes_the_state_then_runs_the_buttons_handler_and_the_forms() {
    let mut tester = account().await;

    tester
        .form("form")
        .fill("name", "  Ana ")
        .fill("age", "30")
        .fill("born", "1996-05-01")
        .check("terms", true)
        .fill("bio", "\nHello")
        .select("plan", "Pro")
        .submit_with("save")
        .await;

    tester
        .assert_page::<AccountPage>()
        .assert_text("shown", "Ana")
        .assert_text("saved", "1")
        .assert_text("log", "save at form:save; form at form")
        .assert_feedback("messages", &["Saved."])
        .assert_feedback("form:errors", &["Saved."])
        .assert_feedback("form:name-feedback", &[])
        .assert_value("form:name", "Ana")
        .assert_value("form:age", "30")
        .assert_value("form:born", "1996-05-01")
        .assert_attribute("form:terms", "checked", "")
        .assert_value("form:bio", "\nHello")
        .assert_value("form:plan", "Pro")
        .assert_no_attribute("form:name", "aria-invalid");
}

#[tokio::test]
async fn fields_are_named_after_their_paths_from_the_form_which_posts_to_its_event() {
    let tester = account().await;

    let form = tester.element("form").unwrap();
    let url = form.attribute("data-bails-on-submit").unwrap();
    assert_eq!(url, "/account?e=form.submit");
    assert_eq!(form.attribute("action"), Some(url));
    assert_eq!(form.attribute("method"), Some("post"));
    tester
        .assert_attribute("form:name", "name", "name")
        .assert_attribute("form:name", "aria-required", "true")
        .assert_attribute("form:save", "name", "save")
        .assert_no_attribute("form:save", "data-bails-on-click")
        .assert_attribute("form:later", "disabled", "")
        .assert_contains(r#"<option value="Free" selected>Free</option><option value="Pro">Pro</option>"#);
}

#[tokio::test]
async fn input_that_does_not_convert_is_a_field_error_and_the_state_stays_untouched() {
    let mut tester = account().await;

    tester
        .form("form")
        .fill("name", " Ana ")
        .fill("age", "abc")
        .fill("born", "31/12/1996")
        .check("terms", true)
        .submit_with("save")
        .await;

    tester
        .assert_page::<AccountPage>()
        .assert_feedback(
            "messages",
            &[
                "age must be a whole number.",
                "born must be a date, such as 2026-12-31.",
            ],
        )
        .assert_attribute("form:age", "aria-invalid", "true")
        .assert_attribute("form:age", "class", "bails-invalid")
        .assert_attribute("form:born", "aria-invalid", "true")
        .assert_no_attribute("form:name", "aria-invalid")
        // What the user typed stays, the valid fields' too; the state does not change, and no handler runs.
        .assert_value("form:age", "abc")
        .assert_value("form:born", "31/12/1996")
        .assert_value("form:name", " Ana ")
        .assert_attribute("form:terms", "checked", "")
        .assert_text("shown", "")
        .assert_text("saved", "0")
        .assert_text("log", "");

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("age", "300")
        .fill("born", "")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["age must be at most 255."]);
}

#[tokio::test]
async fn validators_check_the_converted_input_and_each_field_shows_its_first_error() {
    let mut tester = account().await;

    tester
        .form("form")
        .fill("name", "   ")
        .fill("age", "17")
        .fill("bio", &"x".repeat(51))
        .submit_with("save")
        .await;

    let all = [
        "name is required.",
        "age must be at least 18.",
        "terms is required.",
        "bio must be at most 50 characters long.",
    ];
    tester
        .assert_feedback("messages", &all)
        .assert_feedback("form:errors", &all)
        .assert_feedback("form:name-feedback", &["name is required."])
        .assert_attribute("form:terms", "aria-invalid", "true")
        .assert_text("log", "");

    tester
        .form("form")
        .fill("name", "A")
        .check("terms", true)
        .submit_with("save")
        .await;
    tester.assert_feedback(
        "form:name-feedback",
        &["name must be between 2 and 20 characters long."],
    );
}

#[tokio::test]
async fn an_empty_optional_field_is_not_checked_and_writes_its_empty_value() {
    let mut tester = account().await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("age", "40")
        .check("terms", true)
        .submit_with("save")
        .await;

    tester.form("form").fill("age", " ").submit_with("save").await;

    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("saved", "2")
        .assert_value("form:age", "");
}

#[tokio::test]
async fn the_input_kept_after_an_error_stays_with_that_version_and_goes_with_the_next_event() {
    let mut tester = account().await;
    tester
        .form("form")
        .fill("name", "Ana")
        .fill("age", "x")
        .submit_with("save")
        .await;

    tester.reload().await;
    tester
        .assert_value("form:age", "x")
        .assert_feedback("messages", &["age must be a whole number.", "terms is required."]);

    tester.click("again").await;
    tester
        .assert_text("log", "again")
        .assert_value("form:age", "")
        .assert_value("form:name", "")
        .assert_feedback("messages", &[])
        .assert_no_attribute("form:age", "aria-invalid");
}

#[tokio::test]
async fn the_forms_validators_check_the_state_with_the_input_written_and_their_refusal_undoes_it() {
    let mut tester = account().await;

    tester
        .form("form")
        .fill("name", "admin")
        .fill("bio", "spam")
        .check("terms", true)
        .submit_with("save")
        .await;

    tester
        .assert_feedback("messages", &["That name is taken.", "No spam, please."])
        .assert_feedback("form:name-feedback", &["That name is taken."])
        .assert_attribute("form:name", "aria-invalid", "true")
        .assert_value("form:name", "admin")
        .assert_text("shown", "")
        .assert_text("log", "");
}

#[tokio::test]
async fn a_button_that_skips_validation_runs_alone_and_the_fields_lose_their_input() {
    let mut tester = account().await;

    tester
        .form("form")
        .fill("name", "Ana")
        .fill("age", "x")
        .submit_with("cancel")
        .await;

    tester
        .assert_text("log", "cancel")
        .assert_text("shown", "")
        .assert_feedback("messages", &["Nothing changed."])
        .assert_value("form:age", "")
        .assert_no_attribute("form:age", "aria-invalid");
}

#[tokio::test]
async fn each_button_runs_its_own_handler_and_without_a_button_only_the_forms_runs() {
    let mut tester = account().await;
    fn valid(tester: &mut Tester) -> bails_test::FormTester<'_> {
        tester.form("form").fill("name", "Ana").check("terms", true)
    }

    valid(&mut tester).submit_with("save").await;
    valid(&mut tester).submit_with("later").await;
    valid(&mut tester).submit().await;

    tester.assert_text(
        "log",
        "save at form:save; form at form; later; form at form; form at form",
    );
}

#[tokio::test]
#[should_panic(expected = "cannot submit with `later`: it is disabled")]
async fn the_tester_does_not_press_a_disabled_button() {
    let mut tester = account().await;

    tester.form("form").submit_with("later").await;
}

#[tokio::test]
#[should_panic(expected = "cannot choose \"Gold\" in `plan`: its options are [\"Free\", \"Pro\"]")]
async fn the_tester_chooses_only_among_the_options() {
    let mut tester = account().await;

    tester.form("form").select("plan", "Gold").submit().await;
}

// Texts for the messages and the labels.

#[tokio::test]
async fn messages_and_labels_are_texts_in_the_pages_language_with_english_defaults() {
    let texts = Texts::builder()
        .add(
            "es",
            "required = Falta { $label }.\ntoo-small = { $label } debe ser al menos { $min }.\n",
        )
        .add_template(
            "account",
            "es",
            "form-name-label = el nombre\nform-age-too-small = Hay que tener { $min } años o más, no { $input }.\n",
        )
        .build()
        .unwrap();
    let app = App::builder()
        .mount::<AccountPage>("/account")
        .mode(Mode::Development)
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "es-PA");
    tester.start::<AccountPage>(()).await;

    tester
        .form("form")
        .fill("age", "17")
        .fill("bio", &"x".repeat(51))
        .submit_with("save")
        .await;

    tester.assert_feedback(
        "messages",
        &[
            "Falta el nombre.",
            "Hay que tener 18 años o más, no 17.",
            "Falta terms.",
            "bio must be at most 50 characters long.",
        ],
    );
}

#[tokio::test]
async fn bails_messages_are_in_the_pages_language_under_the_applications_own() {
    let texts = Texts::builder()
        .form_texts(&["en", "es"])
        .add_template("account", "en", "form-name-label = Name")
        .add_template(
            "account",
            "es",
            "form-name-label = Nombre\nform-age-too-small = Hay que tener { $min } años o más.",
        )
        .default_language("en")
        .build()
        .unwrap();
    let app = App::builder()
        .mount::<AccountPage>("/account")
        .mode(Mode::Development)
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, "es-PA");
    tester.start::<AccountPage>(()).await;

    tester
        .form("form")
        .fill("age", "17")
        .fill("bio", &"x".repeat(51))
        .submit_with("save")
        .await;

    tester.assert_feedback(
        "messages",
        &[
            "Falta «Nombre».",
            "Hay que tener 18 años o más.",
            "Falta «terms».",
            "«bio» debe tener como máximo 50 caracteres.",
        ],
    );
}

// A page with data: the fields write into the state through `InState`, and the choices and a check come from the
// data.

#[derive(Clone)]
struct Hotel {
    name: String,
    rooms: Vec<String>,
    max_nights: i64,
}

/// The hotels, put into the requests' extensions as a database pool would be.
#[derive(Clone)]
struct Hotels(Arc<BTreeMap<u32, Hotel>>);

#[derive(Serialize, Deserialize)]
struct HotelId {
    hotel: u32,
}

#[derive(Serialize, Deserialize)]
struct Booking {
    hotel: u32,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    guests: u8,
    room: Option<String>,
    booked: Option<String>,
}

type View = Loaded<Booking, Hotel>;

#[template("templates/booking.html")]
struct BookingView;

struct BookingPage;

impl DataPage for BookingPage {
    type Params = HotelId;
    type State = Booking;
    type Data = Hotel;

    async fn init(params: HotelId, _cx: &PageContext<'_>) -> Result<Booking> {
        Ok(Booking {
            hotel: params.hotel,
            from: None,
            to: None,
            guests: 2,
            room: None,
            booked: None,
        })
    }

    async fn load(state: &Booking, cx: &PageContext<'_>) -> Result<Hotel> {
        let Hotels(hotels) = cx.extension::<Hotels>().expect("the hotels are there");
        Ok(hotels[&state.hotel].clone())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(BookingView {
            hotel: Label::new(|page: &View| page.data().name.clone()),
            booked: Label::new(|page: &View| page.booked.clone().unwrap_or_else(|| "Nothing booked".into())),
            form: Form::new(booking_view::Form {
                feedback: FeedbackPanel::within_parent(),
                from: TextField::new(InState(lens!(Booking => from))).required(),
                to: TextField::new(InState(lens!(Booking => to))).required(),
                to_feedback: FeedbackPanel::of("to"),
                guests: InState(TextField::new(lens!(Booking => guests)).validator(Range::between(1, 4))),
                room: DropDownChoice::new(InState(lens!(Booking => room)), |page: &View| {
                    let rooms = page.data().rooms.iter().cloned().map(Some);
                    std::iter::once(None).chain(rooms).collect::<Vec<_>>()
                })
                .renderer((
                    |room: &Option<String>| room.clone().unwrap_or_default(),
                    |room: &Option<String>| {
                        room.as_ref()
                            .map_or("Choose a room".into(), |room| format!("Room {room}"))
                    },
                ))
                .required(),
                book: Button::new(|page: &mut View, cx| {
                    let booked = format!(
                        "Room {} from {} to {} for {} at {}",
                        page.room.clone().unwrap_or_default(),
                        page.from.unwrap(),
                        page.to.unwrap(),
                        page.guests,
                        page.data().name,
                    );
                    page.booked = Some(booked);
                    cx.success("Booked.");
                }),
            })
            .validator(|page: &View| match (page.from, page.to) {
                (Some(from), Some(to)) if to < from => {
                    Err(ValidationError::text("The stay ends before it starts.").at("to"))
                }
                _ => Ok(()),
            })
            .validator(|page: &View| match (page.from, page.to) {
                (Some(from), Some(to)) if (to - from).num_days() > page.data().max_nights => {
                    let Hotel { name, max_nights, .. } = page.data();
                    Err(ValidationError::text(format!(
                        "{name} takes at most {max_nights} nights."
                    )))
                }
                _ => Ok(()),
            }),
        })
    }
}

async fn booking() -> Tester {
    let hotel = Hotel {
        name: "Hotel Uno".into(),
        rooms: vec!["101".into(), "102".into()],
        max_nights: 7,
    };
    let app = App::builder()
        .mount::<BookingPage>("/hotels/{hotel}/booking")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(Hotels(Arc::new(BTreeMap::from([(1, hotel)]))));
    tester.start::<BookingPage>(HotelId { hotel: 1 }).await;
    tester
}

#[tokio::test]
async fn a_form_on_a_page_with_data_writes_the_state_and_reads_the_data() {
    let mut tester = booking().await;
    tester.assert_contains(concat!(
        r#"<option value="" selected>Choose a room</option>"#,
        r#"<option value="101">Room 101</option><option value="102">Room 102</option>"#,
    ));

    tester
        .form("form")
        .fill("from", "2026-12-01")
        .fill("to", "2026-12-03")
        .fill("guests", "3")
        .select("room", "102")
        .submit_with("book")
        .await;

    tester
        .assert_page::<BookingPage>()
        .assert_text("booked", "Room 102 from 2026-12-01 to 2026-12-03 for 3 at Hotel Uno")
        .assert_feedback("form:feedback", &["Booked."])
        .assert_value("form:room", "102")
        .assert_value("form:guests", "3");
}

#[tokio::test]
async fn a_form_on_a_page_with_data_refuses_its_input_by_the_fields_and_by_the_data() {
    let mut tester = booking().await;

    tester.form("form").fill("guests", "9").submit_with("book").await;
    tester.assert_feedback(
        "form:feedback",
        &[
            "from is required.",
            "to is required.",
            "guests must be between 1 and 4.",
            "room is required.",
        ],
    );

    tester
        .form("form")
        .fill("from", "2026-12-05")
        .fill("to", "2026-12-01")
        .fill("guests", "2")
        .select("room", "101")
        .submit_with("book")
        .await;
    tester
        .assert_feedback("form:to-feedback", &["The stay ends before it starts."])
        .assert_attribute("form:to", "aria-invalid", "true")
        .assert_text("booked", "Nothing booked");

    tester.form("form").fill("to", "2026-12-25").submit_with("book").await;
    tester
        .assert_feedback("form:feedback", &["Hotel Uno takes at most 7 nights."])
        .assert_value("form:to", "2026-12-25")
        .assert_text("booked", "Nothing booked");
}

// Fields of their own (#64): one that finds its value with the request's context, a guest by the key of their card in
// the database the request brings, and one of several values, the extras chosen in a `<select multiple>`.

/// The guests by the keys of their cards, put into the requests' extensions as a database pool would be.
#[derive(Clone)]
struct Cards(Arc<BTreeMap<String, String>>);

#[derive(Default, Serialize, Deserialize)]
struct CheckIn {
    guest: Option<String>,
    extras: Vec<String>,
}

/// A text field of a card's key, which writes the name of the card's guest, found in the database.
struct CardField;

impl Component<CheckIn> for CardField {
    fn render(&self, markup: &Markup, _state: &CheckIn, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = cx.field_name();
        cx.set_attribute("name", &name);
        if let Some(input) = cx.input().and_then(<[String]>::first) {
            let input = input.clone();
            cx.set_attribute("value", &input);
        }
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, CheckIn>> {
        Some(FormPart::Field(self))
    }
}

impl Field<CheckIn> for CardField {
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut CheckIn,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(async move {
            let key = input.first().map_or("", |key| key.trim());
            let Cards(cards) = cx.extension::<Cards>().expect("the cards are there");
            // As a database would answer: later.
            tokio::task::yield_now().await;
            let guest = cards.get(key).ok_or_else(|| ValidationError::new("not-a-choice"))?;
            state.guest = Some(guest.clone());
            Ok(())
        })
    }
}

const EXTRAS: [&str; 3] = ["breakfast", "parking", "late-checkout"];

/// A `<select multiple>` of the extras.
struct ExtrasField;

impl Component<CheckIn> for ExtrasField {
    fn render(&self, markup: &Markup, state: &CheckIn, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = cx.field_name();
        let chosen = cx.input().map_or_else(|| state.extras.clone(), <[String]>::to_vec);
        cx.set_attribute("name", &name);
        cx.open_tag(markup);
        let out = cx.out();
        for extra in EXTRAS {
            out.markup("<option");
            out.attribute("value", extra);
            if chosen.iter().any(|chosen| chosen == extra) {
                out.markup(" selected");
            }
            out.markup(">");
            out.text(extra);
            out.markup("</option>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, CheckIn>> {
        Some(FormPart::Field(self))
    }
}

impl Field<CheckIn> for ExtrasField {
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut CheckIn,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let result = if input.iter().all(|extra| EXTRAS.contains(&extra.as_str())) {
            state.extras = input.to_vec();
            Ok(())
        } else {
            Err(ValidationError::new("not-a-choice"))
        };
        Box::pin(std::future::ready(result))
    }
}

#[template("templates/check_in.html")]
struct CheckInView;

struct CheckInPage;

impl Page for CheckInPage {
    type Params = ();
    type State = CheckIn;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<CheckIn> {
        Ok(CheckIn::default())
    }

    fn build(_state: &CheckIn) -> Box<dyn Component<CheckIn>> {
        Box::new(CheckInView {
            guest: Label::new(|check_in: &CheckIn| check_in.guest.clone().unwrap_or_else(|| "Nobody".into())),
            form: Form::new(check_in_view::Form {
                feedback: FeedbackPanel::within_parent(),
                card: CardField,
                extras: ExtrasField,
                check_in: Button::new(|_: &mut CheckIn, cx| cx.success("Checked in.")),
            }),
        })
    }
}

async fn check_in() -> Tester {
    let app = App::builder()
        .mount::<CheckInPage>("/check-in")
        .mode(Mode::Development)
        .build();
    let cards = BTreeMap::from([("C-7".to_owned(), "Ana".to_owned())]);
    let mut tester = Tester::new(app).with_extension(Cards(Arc::new(cards)));
    tester.start::<CheckInPage>(()).await;
    tester
}

#[tokio::test]
async fn a_field_finds_its_value_with_the_requests_context_and_refuses_a_key_of_none() {
    let mut tester = check_in().await;

    tester
        .form("form")
        .fill("card", "C-7")
        .select_many("extras", &["breakfast", "late-checkout"])
        .submit_with("check-in")
        .await;
    tester
        .assert_feedback("form:feedback", &["Checked in."])
        .assert_text("guest", "Ana")
        .assert_values("form:extras", &["breakfast", "late-checkout"]);

    tester
        .form("form")
        .fill("card", "C-9")
        .select_many("extras", &[])
        .submit_with("check-in")
        .await;
    tester
        .assert_feedback("form:feedback", &["card must be one of the choices."])
        .assert_text("guest", "Ana")
        .assert_value("form:card", "C-9")
        .assert_values("form:extras", &[]);
}

#[tokio::test]
#[should_panic(
    expected = "cannot choose \"wifi\" in `extras`: its options are [\"breakfast\", \"parking\", \"late-checkout\"]"
)]
async fn the_tester_chooses_several_options_only_among_them() {
    let mut tester = check_in().await;

    tester
        .form("form")
        .select_many("extras", &["parking", "wifi"])
        .submit()
        .await;
}

#[tokio::test]
#[should_panic(expected = "cannot choose several options in `card`: it is no drop-down choice of several choices")]
async fn the_tester_chooses_several_options_only_in_a_select_multiple() {
    let mut tester = check_in().await;

    tester.form("form").select_many("card", &["C-7"]).submit().await;
}

// A page whose URL has a parameter of the same name as a field.

#[derive(Serialize, Deserialize)]
struct Query {
    q: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Search {
    q: String,
}

#[template("templates/search.html")]
struct SearchView;

struct SearchPage;

impl Page for SearchPage {
    type Params = Query;
    type State = Search;

    async fn init(params: Query, _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search {
            q: params.q.unwrap_or_default(),
        })
    }

    fn build(_state: &Search) -> Box<dyn Component<Search>> {
        Box::new(SearchView {
            form: Form::new(search_view::Form {
                q: TextField::new(lens!(Search => q)),
                go: Button::new(|_: &mut Search, _| {}),
            }),
            results: Label::new(|search: &Search| format!("Results for {}", search.q)),
        })
    }
}

#[tokio::test]
async fn a_field_reads_the_form_body_not_the_pages_query() {
    let app = App::builder()
        .mount::<SearchPage>("/search")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get("/search?q=shoes").await;
    tester.assert_value("form:q", "shoes");

    tester.form("form").fill("q", "boots").submit_with("go").await;

    tester
        .assert_text("results", "Results for boots")
        .assert_value("form:q", "boots");
    assert!(tester.url().starts_with("/search?q=shoes&s="), "{}", tester.url());
}

// Fields in a list's rows.

#[derive(Serialize, Deserialize)]
struct Line {
    id: u32,
    product: String,
    quantity: u32,
}

impl bails::Keyed for Line {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

#[derive(Serialize, Deserialize)]
struct Order {
    lines: Vec<Line>,
}

#[template("templates/lines.html")]
struct LinesView;

struct LinesPage;

impl Page for LinesPage {
    type Params = ();
    type State = Order;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
        let line = |id: u32, product: &str| Line {
            id,
            product: product.into(),
            quantity: 1,
        };
        Ok(Order {
            lines: vec![line(1, "Apples"), line(2, "Pears")],
        })
    }

    fn build(_state: &Order) -> Box<dyn Component<Order>> {
        Box::new(LinesView {
            form: Form::new(lines_view::Form {
                feedback: FeedbackPanel::within_parent(),
                rows: ListView::new(keys(lens!(Order => lines)), |id: u32| lines_view::form::Rows {
                    product: Label::new(lens!(Order => lines[id].product)),
                    quantity: TextField::new(lens!(Order => lines[id].quantity))
                        .required()
                        .validator(Range::max(10)),
                }),
                save: Button::new(|_: &mut Order, _| {}),
            }),
            total: Label::new(|order: &Order| order.lines.iter().map(|line| line.quantity).sum::<u32>())
                .with_markup_id(),
        })
    }
}

#[tokio::test]
async fn the_fields_of_a_lists_rows_are_named_after_their_rows() {
    let app = App::builder()
        .mount::<LinesPage>("/lines")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<LinesPage>(()).await;
    tester.assert_attribute("form:rows:2:quantity", "name", "rows:2:quantity");

    tester
        .form("form")
        .fill("rows:1:quantity", "3")
        .fill("rows:2:quantity", "x")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("form:feedback", &["quantity must be a whole number."])
        .assert_attribute("form:rows:2:quantity", "aria-invalid", "true")
        .assert_no_attribute("form:rows:1:quantity", "aria-invalid")
        .assert_text("total", "2");

    tester
        .form("form")
        .fill("rows:1:quantity", "3")
        .fill("rows:2:quantity", "4")
        .submit_with("save")
        .await;
    tester.assert_feedback("form:feedback", &[]).assert_text("total", "7");
}

// Ajax (#10): a form's submit goes through the same steps, and an Ajax behavior of the form answers after them.

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    text: String,
    notes: Vec<String>,
}

#[template("templates/notes.html")]
struct NotesView;

struct NotesPage;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(_state: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(NotesView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            count: Label::new(|notes: &Notes| notes.notes.len()).handle(COUNT),
            clear: Link::new(|notes: &mut Notes, _| notes.text.clear()).on("click", |notes: &mut Notes, cx| {
                notes.text = "cleared".into();
                cx.add(&FORM_TEXT);
            }),
            form: Form::new(notes_view::Form {
                text: TextField::new(lens!(Notes => text))
                    .required()
                    .validator(Length::max(10))
                    .handle(FORM_TEXT),
                add: Button::new(|notes: &mut Notes, cx| {
                    let text = std::mem::take(&mut notes.text);
                    notes.notes.push(text);
                    cx.success("Added.");
                }),
            })
            .on("submit", |_: &mut Notes, cx| {
                cx.add(&FORM);
                cx.add(&COUNT);
                cx.add(&MESSAGES);
            })
            .handle(FORM),
        })
    }
}

async fn notes() -> Tester {
    let app = App::builder()
        .mount::<NotesPage>("/notes")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<NotesPage>(()).await;
    tester
}

#[tokio::test]
async fn an_ajax_behavior_of_the_form_answers_once_the_form_took_the_input() {
    let mut tester = notes().await;

    tester.form("form").fill("text", "Milk").submit_with("add").await;

    tester
        .assert_updated("form")
        .assert_updated("count")
        .assert_updated("messages")
        .assert_text("count", "1")
        .assert_feedback("messages", &["Added."])
        .assert_value("form:text", "");
}

#[tokio::test]
async fn an_ajax_submit_the_form_refuses_loads_the_page_with_its_messages() {
    let mut tester = notes().await;

    tester
        .form("form")
        .fill("text", "Far too long")
        .submit_with("add")
        .await;

    tester
        .assert_feedback("messages", &["text must be at most 10 characters long."])
        .assert_value("form:text", "Far too long")
        .assert_attribute("form:text", "aria-invalid", "true")
        .assert_text("count", "0");
}

/// The notes, whose form answers a refused input by Ajax, with the form and the messages (#63).
struct RemarksPage;

impl Page for RemarksPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Notes> {
        Ok(Notes::default())
    }

    fn build(_state: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(NotesView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            count: Label::new(|notes: &Notes| notes.notes.len()).handle(COUNT),
            clear: Link::new(|notes: &mut Notes, _| notes.text.clear()),
            form: Form::new(notes_view::Form {
                text: TextField::new(lens!(Notes => text))
                    .required()
                    .validator(Length::max(10)),
                add: Button::new(|notes: &mut Notes, cx| {
                    let text = std::mem::take(&mut notes.text);
                    notes.notes.push(text);
                    cx.success("Added.");
                }),
            })
            .on_error(|notes: &mut Notes, cx| {
                // Dropped with the input.
                notes.notes.push("refused".into());
                cx.add(&FORM);
                cx.add(&MESSAGES);
            })
            .on("submit", |_: &mut Notes, cx| {
                cx.add(&FORM);
                cx.add(&COUNT);
                cx.add(&MESSAGES);
            })
            .handle(FORM),
        })
    }
}

async fn remarks() -> Tester {
    let app = App::builder()
        .mount::<RemarksPage>("/remarks")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<RemarksPage>(()).await;
    tester
}

#[tokio::test]
async fn an_ajax_submit_the_form_refuses_updates_what_its_error_handler_adds_and_keeps_the_page() {
    let mut tester = remarks().await;

    tester
        .form("form")
        .fill("text", "Far too long")
        .submit_with("add")
        .await;

    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.redirect, None, "the page stays");
    assert!(answer.url.as_deref().is_some_and(|url| url.contains("s=")));
    tester
        .assert_updated("form")
        .assert_updated("messages")
        .assert_not_updated("count")
        .assert_feedback("messages", &["text must be at most 10 characters long."])
        .assert_value("form:text", "Far too long")
        .assert_attribute("form:text", "aria-invalid", "true")
        .assert_text("count", "0");

    tester.reload().await;
    tester
        .assert_feedback("messages", &["text must be at most 10 characters long."])
        .assert_value("form:text", "Far too long")
        .assert_text("count", "0");

    tester.form("form").fill("text", "Milk").submit_with("add").await;
    tester
        .assert_updated("count")
        .assert_text("count", "1")
        .assert_feedback("messages", &["Added."])
        .assert_value("form:text", "");
}

#[tokio::test]
async fn without_javascript_a_refused_submit_loads_the_page_though_the_form_has_an_error_handler() {
    let mut tester = remarks().await;
    tester.set_javascript(false);

    tester.form("form").submit_with("add").await;

    assert!(tester.ajax_answer().is_none());
    tester
        .assert_feedback("messages", &["text is required."])
        .assert_attribute("form:text", "aria-invalid", "true")
        .assert_text("count", "0");
}

#[tokio::test]
async fn a_field_updated_alone_by_ajax_keeps_the_name_it_has_in_its_form() {
    let mut tester = notes().await;

    tester.click("clear").await;

    tester
        .assert_updated("form:text")
        .assert_not_updated("form")
        .assert_attribute("form:text", "name", "text")
        .assert_value("form:text", "cleared");
}

#[tokio::test]
async fn a_form_works_without_javascript() {
    let mut tester = notes().await;
    tester.set_javascript(false);

    tester.form("form").submit_with("add").await;
    tester.assert_feedback("messages", &["text is required."]);

    tester.form("form").fill("text", "Bread").submit_with("add").await;
    tester
        .assert_feedback("messages", &["Added."])
        .assert_text("count", "1")
        .assert_value("form:text", "");
}

// Requests no page would send.

/// Posts `fields` to the event URL of the form `form` on the current page, with the page's tokens, as no page
/// would; then shows where the answer sends the browser.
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
async fn a_choice_that_is_none_of_the_options_is_refused() {
    let mut tester = account().await;

    forge(
        &mut tester,
        "form",
        &[("name", "Ana"), ("terms", "on"), ("plan", "Gold"), ("save", "")],
    )
    .await;

    tester
        .assert_feedback("messages", &["plan must be one of the choices."])
        .assert_attribute("form:plan", "aria-invalid", "true")
        .assert_text("log", "");
}

#[tokio::test]
async fn a_disabled_button_named_by_a_request_does_not_run() {
    let mut tester = account().await;

    forge(&mut tester, "form", &[("name", "Ana"), ("terms", "on"), ("later", "")]).await;

    tester.assert_text("log", "form at form");
}

#[tokio::test]
async fn a_field_that_would_take_the_name_of_a_token_is_an_error_of_the_code() {
    #[template("templates/tokens.html")]
    struct TokensView;

    #[derive(Default, Serialize, Deserialize)]
    struct Tokens {
        token: String,
    }

    struct TokensPage;

    impl Page for TokensPage {
        type Params = ();
        type State = Tokens;

        async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tokens> {
            Ok(Tokens::default())
        }

        fn build(_state: &Tokens) -> Box<dyn Component<Tokens>> {
            Box::new(TokensView {
                form: Form::new(tokens_view::Form {
                    bails_token: TextField::new(lens!(Tokens => token)),
                }),
            })
        }
    }

    let app = App::builder()
        .mount::<TokensPage>("/tokens")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TokensPage>(()).await;

    tester
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("would be named `bails-token`, the name of one of the page&#39;s tokens");
}

// A field's change by Ajax (#64): the field takes the input before the handler runs, as Wicket's
// `AjaxFormComponentUpdatingBehavior`.

#[derive(Default, Serialize, Deserialize)]
struct Basket {
    quantity: u32,
    note: String,
}

#[template("templates/basket.html")]
struct BasketView;

struct BasketPage;

impl Page for BasketPage {
    type Params = ();
    type State = Basket;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Basket> {
        Ok(Basket {
            quantity: 1,
            note: String::new(),
        })
    }

    fn build(_state: &Basket) -> Box<dyn Component<Basket>> {
        Box::new(BasketView {
            messages: FeedbackPanel::new().handle(MESSAGES),
            total: Label::new(|basket: &Basket| basket.quantity * 3).handle(TOTAL),
            form: Form::new(basket_view::Form {
                line: Container::new(basket_view::form::Line {
                    quantity: TextField::new(lens!(Basket => quantity))
                        .required()
                        .validator(Range::between(1, 9))
                        .on_update("change", |_: &mut Basket, cx| cx.add(&TOTAL))
                        .on_update_error(|basket: &mut Basket, cx| {
                            // Dropped with the input.
                            basket.note = "refused".into();
                            cx.add(&FORM_LINE_QUANTITY);
                            cx.add(&MESSAGES);
                        })
                        .handle(FORM_LINE_QUANTITY),
                }),
                note: TextField::new(lens!(Basket => note))
                    .validator(Length::max(5))
                    .on_update("change", |basket: &mut Basket, cx| {
                        basket.quantity += 1;
                        cx.add(&TOTAL);
                    }),
                buy: Button::new(|_: &mut Basket, cx| cx.success("Bought.")),
            }),
        })
    }
}

async fn basket() -> Tester {
    let app = App::builder()
        .mount::<BasketPage>("/basket")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<BasketPage>(()).await;
    tester
}

#[tokio::test]
async fn a_fields_change_by_ajax_writes_its_input_before_the_handler_runs() {
    let mut tester = basket().await;
    tester.assert_attribute("form:line:quantity", "name", "line:quantity");

    tester
        .fire_with("form:line:quantity", "change", &[("line:quantity", "4")])
        .await;
    tester
        .assert_updated("total")
        .assert_not_updated("form")
        .assert_text("total", "12");

    tester.reload().await;
    tester
        .assert_value("form:line:quantity", "4")
        .assert_text("total", "12");
}

#[tokio::test]
async fn a_fields_change_it_refuses_runs_the_error_handler_with_the_message_and_the_input_kept() {
    let mut tester = basket().await;

    tester
        .fire_with("form:line:quantity", "change", &[("line:quantity", "12")])
        .await;
    tester
        .assert_updated("form:line:quantity")
        .assert_updated("messages")
        .assert_not_updated("total")
        .assert_feedback("messages", &["quantity must be between 1 and 9."])
        .assert_value("form:line:quantity", "12")
        .assert_attribute("form:line:quantity", "aria-invalid", "true");

    tester.reload().await;
    tester.assert_text("total", "3").assert_value("form:note", "");
}

#[tokio::test]
async fn a_fields_change_it_refuses_without_an_error_handler_loads_the_page_whole() {
    let mut tester = basket().await;

    tester
        .fire_with("form:note", "change", &[("note", "far too long")])
        .await;
    tester
        .assert_page::<BasketPage>()
        .assert_feedback("messages", &["note must be at most 5 characters long."])
        .assert_value("form:note", "far too long")
        .assert_text("total", "3");
    assert!(tester.ajax_answer().is_none_or(|answer| answer.updates.is_empty()));
}

// Without the client (#131): a form carries the page's tokens for a post of its own.

#[tokio::test]
async fn a_form_writes_the_pages_tokens_first_as_hidden_fields() {
    let mut tester = notes().await;
    let meta = |tester: &Tester, name: &str| {
        let start = format!("<meta name=\"{name}\" content=\"");
        let html = tester.html();
        let at = html.find(&start).unwrap() + start.len();
        html[at..].split('"').next().unwrap().to_owned()
    };
    // The form's request token: the one the answer that wrote the form masked with its pad (#210).
    let field = |tester: &Tester| {
        let start = format!(
            " bails:path=\"form\" bails:handle=\"{}\"><input type=\"hidden\" name=\"bails-state\" value=\"",
            FORM.name()
        );
        let html = tester.html();
        let at = html.find(&start).unwrap() + start.len();
        let (state, rest) = html[at..].split_once('"').unwrap();
        let token = rest
            .strip_prefix("><input type=\"hidden\" name=\"bails-token\" value=\"")
            .unwrap();
        let (token, rest) = token.split_once('"').unwrap();
        assert!(rest.starts_with(">\n<input"), "the tokens come first");
        (state.to_owned(), token.to_owned())
    };
    assert_eq!(
        field(&tester),
        (meta(&tester, "bails-state"), meta(&tester, "bails-token")),
        "a page's forms write its tokens"
    );

    // The client keeps the state at the page's version, as an update of the form writes it.
    tester.click("clear").await.assert_not_updated("form");
    assert_eq!(
        field(&tester),
        (meta(&tester, "bails-state"), meta(&tester, "bails-token"))
    );
    tester.form("form").fill("text", "Bread").submit_with("add").await;
    tester.assert_updated("form");
    let (state, token) = field(&tester);
    assert_eq!(state, meta(&tester, "bails-state"));
    // An update writes the session's request token masked with a pad of its own, which the client leaves in the form.
    assert_eq!(token.len(), 43);
    assert_ne!(token, meta(&tester, "bails-token"));
    // A post without the client brings it, and is taken.
    let before = tester.url().to_owned();
    tester.set_javascript(false);
    tester.form("form").fill("text", "Milk").submit_with("add").await;
    tester.assert_status(StatusCode::OK);
    assert_ne!(tester.url(), before, "the post made a new version");
    tester.set_javascript(true);
    // Each render has an id of its own (#176), which the page's events bring.
    let applied = without_answer_bytes(tester.html());
    tester.reload().await;
    assert_eq!(without_answer_bytes(tester.html()), applied);
}

#[derive(Default, Serialize, Deserialize)]
struct Nested {
    name: String,
    note: String,
    text: String,
    after: String,
    saved: String,
    typed: String,
}

#[template("templates/nested_forms.html")]
struct NestedView;

struct NestedPage;

impl Page for NestedPage {
    type Params = ();
    type State = Nested;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Nested> {
        Ok(Nested::default())
    }

    fn build(_state: &Nested) -> Box<dyn Component<Nested>> {
        Box::new(NestedView {
            saved: Label::new(|nested: &Nested| nested.saved.clone()),
            typed: Label::new(|nested: &Nested| nested.typed.clone()),
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            outer: Form::new(nested_view::Outer {
                name: TextField::new(lens!(Nested => name)).required(),
                save: Button::new(|nested: &mut Nested, _| {
                    nested.saved = format!("{}|{}", nested.name, nested.after);
                }),
                // The inner form's field has the id of one of the outer form's.
                inner: Form::new(nested_view::outer::Inner {
                    name: TextField::new(lens!(Nested => note))
                        .required()
                        .handle(OUTER_INNER_NAME),
                    add: Button::new(|nested: &mut Nested, _| nested.saved = format!("note {}", nested.note))
                        .handle(OUTER_INNER_ADD),
                })
                .on_error(|_: &mut Nested, cx| {
                    cx.add(&FEEDBACK);
                    cx.add(&OUTER_INNER_NAME);
                    cx.add(&OUTER_INNER_ADD);
                }),
                plain: Form::new(nested_view::outer::Plain {
                    text: TextField::new(lens!(Nested => text)),
                })
                .on_submit(|nested: &mut Nested, _| nested.typed = format!("text {}", nested.text)),
                after: TextField::new(lens!(Nested => after)),
            }),
            off: Form::new(nested_view::Off {
                text: TextField::new(lens!(Nested => saved)),
            })
            .enabled_when(Constant(false)),
        })
    }
}

async fn nested_tester() -> Tester {
    let app = App::builder()
        .mount::<NestedPage>("/nested")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<NestedPage>(()).await;
    tester
}

#[tokio::test]
async fn only_the_outermost_enabled_form_writes_the_tokens() {
    let mut tester = nested_tester().await;

    let html = tester.html();
    assert_eq!(
        html.matches("name=\"bails-state\"").count(),
        2,
        "the meta and the outer form's: {html}"
    );
    assert_eq!(html.matches("name=\"bails-token\"").count(), 2, "{html}");
    assert!(
        html.contains("bails:path=\"outer\"><input type=\"hidden\" name=\"bails-state\""),
        "{html}"
    );

    tester.set_javascript(false);
    tester
        .form("outer")
        .fill("name", "Ana")
        .fill("inner:name", "Hi")
        .submit_with("save")
        .await;
    tester.assert_text("saved", "Ana|");
}

#[tokio::test]
async fn a_form_inside_a_form_renders_as_a_div_in_the_outer_form() {
    let tester = nested_tester().await;
    let html = tester.html();

    // No <form> inside the outer one, which the browser would cut short at the inner one's end tag.
    let outer = html.find("bails:path=\"outer\"").expect("the outer form");
    let body = &html[outer..outer + html[outer..].find("</form>").expect("its end tag")];
    assert!(!body.contains("<form"), "{body}");
    assert!(body.contains("bails:path=\"outer:after\""), "{body}");
    assert_eq!(
        html.matches("<form").count(),
        2,
        "the outer form and the one beside it: {html}"
    );

    // The inner form is a <div> with its id, its class and its event, without what only the posted form has.
    let inner = tester.element("outer:inner").expect("the inner form");
    assert_eq!(inner.name(), "div");
    assert_eq!(inner.attribute("id"), Some("bails-outer:inner"));
    assert_eq!(inner.attribute("class"), Some("inner"));
    assert!(inner.attribute("data-bails-on-submit").is_some());
    for attribute in ["action", "method", "enctype"] {
        tester.assert_no_attribute("outer:inner", attribute);
    }
    tester
        .assert_attribute("outer", "method", "post")
        .assert_no_attribute("outer:inner:name", "formaction");

    // Its controls are named from the outer form, apart from the outer form's own; its button posts the outer form
    // to the inner one's submit.
    tester
        .assert_attribute("outer:name", "name", "name")
        .assert_attribute("outer:inner:name", "name", "inner:name")
        .assert_attribute("outer:inner:add", "name", "inner:add")
        .assert_attribute("outer:plain:text", "name", "plain:text")
        .assert_attribute("outer:after", "name", "after")
        .assert_no_attribute("outer:save", "formaction");
    let action = tester
        .element("outer:inner:add")
        .unwrap()
        .attribute("formaction")
        .map(str::to_owned);
    assert_eq!(action.as_deref(), inner.attribute("data-bails-on-submit"));
}

#[tokio::test]
async fn a_form_inside_a_form_processes_only_its_own_fields_with_javascript_and_without() {
    for javascript in [true, false] {
        let mut tester = nested_tester().await;
        tester.set_javascript(javascript);

        // The inner form takes its field, though the outer one's required field is empty, and leaves the outer
        // form's alone.
        tester.form("outer:inner").fill("name", "Hi").submit_with("add").await;
        tester
            .assert_text("saved", "note Hi")
            .assert_feedback("feedback", &[])
            .assert_value("outer:name", "")
            .assert_value("outer:inner:name", "Hi");

        // The outer form takes the field after the inner one, and the inner forms' with its own (#163).
        tester
            .form("outer")
            .fill("name", "Ana")
            .fill("plain:text", "t")
            .fill("after", "Lee")
            .submit_with("save")
            .await;
        tester
            .assert_text("saved", "Ana|Lee")
            .assert_text("typed", "text t")
            .assert_value("outer:inner:name", "Hi");

        // The inner form refuses its input alone.
        tester.form("outer:inner").fill("name", "").submit_with("add").await;
        tester
            .assert_text("saved", "Ana|Lee")
            .assert_feedback("feedback", &["name is required."]);
        if javascript {
            // Its Ajax answer renders its field and its button alone, as in the page.
            tester
                .assert_updated("outer:inner:name")
                .assert_attribute("outer:inner:name", "name", "inner:name")
                .assert_attribute("outer:inner:add", "name", "inner:add");
            let add = tester.element("outer:inner:add").unwrap();
            let inner = tester.element("outer:inner").unwrap();
            assert_eq!(add.attribute("formaction"), inner.attribute("data-bails-on-submit"));
        }
    }
}

#[tokio::test]
async fn a_form_inside_a_form_without_buttons_is_submitted_by_the_client_and_without_it_by_the_outer_form() {
    let mut tester = nested_tester().await;
    tester.form("outer:plain").fill("text", "t").submit().await;
    tester.assert_text("typed", "text t");

    // Without the client, Enter posts the outer <form> without a button: the outer form processes it, with the forms
    // inside it (#163), whose required fields, the outer form's and the inner form's, refuse it.
    let mut tester = nested_tester().await;
    tester.set_javascript(false);
    tester.form("outer:plain").fill("text", "t").submit().await;
    tester
        .assert_text("typed", "")
        .assert_value("outer:plain:text", "t")
        .assert_feedback("feedback", &["name is required.", "name is required."]);
}
