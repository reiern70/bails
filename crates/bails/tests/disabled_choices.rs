//! The choices disabled on their own, from the state (#335), as Wicket's `AbstractChoice#isDisabled`: `disabled` on
//! their `<option>`, radio button or check box; refused when posted anyway; and kept when the state held them before.

use bails::form::FeedbackPanel;
use bails::{
    App, Button, CheckBoxMultipleChoice, Component, DropDownChoice, Form, Label, Mode, Page, PageContext, RadioChoice,
    Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/disabled_choices.html")]
struct BookingView;

#[derive(Default, Serialize, Deserialize)]
struct Booking {
    plan: String,
    seat: String,
    extras: Vec<String>,
    /// The choices gone, of every field.
    gone: Vec<String>,
}

impl Booking {
    fn is_gone(&self, choice: &String) -> bool {
        self.gone.contains(choice)
    }
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

/// The page of a booking: what it holds at first and the choices gone, each separated by `,`.
struct BookingPage;

#[derive(Clone, Serialize, Deserialize)]
struct Start {
    plan: String,
    seat: String,
    extras: String,
    gone: String,
}

impl Page for BookingPage {
    type Params = Start;
    type State = Booking;

    async fn init(start: Start, _cx: &PageContext<'_>) -> Result<Booking> {
        let split = |all: &str| {
            all.split(',')
                .filter(|one| !one.is_empty())
                .map(str::to_owned)
                .collect()
        };
        Ok(Booking {
            extras: split(&start.extras),
            gone: split(&start.gone),
            plan: start.plan,
            seat: start.seat,
        })
    }

    fn build(_booking: &Booking) -> Box<dyn Component<Booking>> {
        Box::new(BookingView {
            messages: FeedbackPanel::new(),
            summary: Label::new(|booking: &Booking| {
                format!("{:?} {:?} {:?}", booking.plan, booking.seat, booking.extras)
            }),
            booking: Form::new(booking_view::Booking {
                plan: DropDownChoice::new(lens!(Booking => plan), |_: &Booking| strings(&["", "Basic", "Plus"]))
                    .disabled_when(Booking::is_gone)
                    .required(),
                seat: RadioChoice::new(lens!(Booking => seat), |_: &Booking| strings(&["A1", "A2"]))
                    .disabled_when(Booking::is_gone)
                    .required(),
                extras: CheckBoxMultipleChoice::new(lens!(Booking => extras), |_: &Booking| {
                    strings(&["Lunch", "Wifi", "Pillow"])
                })
                .disabled_when(Booking::is_gone)
                .required(),
                save: Button::new(|_: &mut Booking, cx| cx.success("Saved.")),
            }),
        })
    }
}

async fn booking(plan: &str, seat: &str, extras: &str, gone: &str) -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mode(Mode::Development)
            .mount::<BookingPage>("/booking")
            .build(),
    );
    tester
        .start::<BookingPage>(Start {
            plan: plan.to_owned(),
            seat: seat.to_owned(),
            extras: extras.to_owned(),
            gone: gone.to_owned(),
        })
        .await;
    tester
}

/// The disabled controls and options of the page, by their values, and those chosen among them.
fn disabled(tester: &Tester) -> Vec<String> {
    let mut found = Vec::new();
    for tag in tester
        .html()
        .split('<')
        .filter(|tag| tag.starts_with("option") || tag.starts_with("input"))
    {
        let tag = &tag[..tag.find('>').expect("a tag ends")];
        if tag.ends_with(" disabled") {
            let value = tag.split("value=\"").nth(1).expect("it has a value");
            let value = value.split('"').next().expect("the value ends");
            let chosen = tag.contains(" selected") || tag.contains(" checked");
            found.push(format!("{value}{}", if chosen { "*" } else { "" }));
        }
    }
    found
}

#[tokio::test]
async fn each_kind_disables_the_choices_the_state_says() {
    let tester = booking("Basic", "A1", "Lunch", "Plus,A1,Wifi").await;
    assert_eq!(disabled(&tester), ["Plus", "A1*", "Wifi"]);

    let tester = booking("Basic", "A1", "Lunch", "").await;
    assert!(disabled(&tester).is_empty());
}

#[tokio::test]
async fn a_disabled_choice_posted_anyway_is_refused_and_not_shown_as_chosen() {
    let mut tester = booking("Basic", "A1", "Lunch", "Plus,A2,Wifi").await;

    tester
        .fire_with(
            "booking",
            "submit",
            &[
                ("plan", "Plus"),
                ("seat", "A2"),
                ("extras", "Lunch"),
                ("extras", "Wifi"),
                ("save", ""),
            ],
        )
        .await;

    tester
        .assert_feedback(
            "messages",
            &[
                "plan must be one of the choices.",
                "seat must be one of the choices.",
                "extras must be one of the choices.",
            ],
        )
        .assert_text("summary", r#""Basic" "A1" ["Lunch"]"#)
        .assert_value("booking:plan", "Basic");
    assert_eq!(disabled(&tester), ["Plus", "A2", "Wifi"]);
}

#[tokio::test]
async fn a_choice_disabled_after_it_was_chosen_stays_chosen_until_another_is() {
    let mut tester = booking("Plus", "A2", "Wifi", "Plus,A2,Wifi").await;

    // The browser sends none of them, though the fields are required.
    tester.form("booking").submit_with("save").await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("summary", r#""Plus" "A2" ["Wifi"]"#);

    // Sent again, they are kept as well.
    tester
        .fire_with(
            "booking",
            "submit",
            &[("plan", "Plus"), ("seat", "A2"), ("extras", "Wifi"), ("save", "")],
        )
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("summary", r#""Plus" "A2" ["Wifi"]"#);

    // One choice gives way to another; the disabled one of several stays with those chosen.
    tester
        .form("booking")
        .select("plan", "Basic")
        .select("seat", "A1")
        .select("extras", "Pillow")
        .submit_with("save")
        .await;
    tester
        .assert_feedback("messages", &["Saved."])
        .assert_text("summary", r#""Basic" "A1" ["Wifi", "Pillow"]"#);
}

#[tokio::test]
async fn a_refused_form_still_shows_the_disabled_choices_the_state_holds() {
    let mut tester = booking("Plus", "", "Wifi", "Plus,Wifi").await;

    tester.form("booking").submit_with("save").await;

    tester.assert_feedback("messages", &["seat is required."]);
    assert_eq!(disabled(&tester), ["Plus*", "Wifi*"]);
}

#[tokio::test]
async fn a_disabled_empty_choice_is_no_value_of_a_required_field() {
    let mut tester = booking("", "A1", "Lunch", ",").await;
    tester
        .fire_with(
            "booking",
            "submit",
            &[("seat", "A1"), ("extras", "Lunch"), ("save", "")],
        )
        .await;
    tester.assert_feedback("messages", &["plan is required."]);
}

#[tokio::test]
#[should_panic(expected = "cannot choose \"Plus\" in `plan`")]
async fn the_tester_chooses_no_disabled_option() {
    let mut tester = booking("Basic", "A1", "Lunch", "Plus").await;
    let _ = tester.form("booking").select("plan", "Plus");
}

#[tokio::test]
#[should_panic(expected = "cannot choose \"A2\" in `seat`")]
async fn the_tester_chooses_no_disabled_radio_button() {
    let mut tester = booking("Basic", "A1", "Lunch", "A2").await;
    let _ = tester.form("booking").select("seat", "A2");
}
