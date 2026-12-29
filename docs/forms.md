# Forms and validation

How a form takes what a user typed, refuses what it must, and says why. The [tutorial](tutorial.md) has a small form;
this page goes on from there, with one that books a stay. You need not know Apache Wicket.

CI compiles the code of this page and runs its test (`examples/guide`), on what the tutorial's
[first section](tutorial.md#1-a-first-page) adds to a project.

## The form

Each field of the template has a `bails:id`, and so has the form around them:

```html
<!-- src/booking.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Book a stay</title>
</head>
<body>
<h1>Book a stay</h1>
<form bails:id="form">
<ul bails:id="messages"></ul>
<p><label>Name <input type="text" bails:id="name"></label></p>
<p><label>Email <input type="email" bails:id="email"></label></p>
<p><label>Guests <input type="number" bails:id="guests"></label></p>
<ul bails:id="problem"></ul>
<p><label>Rooms <input type="number" bails:id="rooms"></label></p>
<p><label><input type="checkbox" bails:id="breakfast"> With breakfast</label></p>
<p><button bails:id="book">Book</button></p>
</form>
</body>
</html>
```

The page's state is what the form edits. Each field names its place in it with `lens!`, which the compiler checks:

```rust
use bails::form::{Email, FormTextsExt, Length, Range, ValidationError};
use bails::{
    App, Button, CheckBox, Component, ComponentExt, FeedbackPanel, Form, Handle, Mode, Page, PageContext, Result,
    TextField, Texts, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("booking.html")]
struct BookingView;

#[derive(Serialize, Deserialize)]
struct Booking {
    name: String,
    email: String,
    /// `None` until the user says how many.
    guests: Option<u8>,
    rooms: u8,
    breakfast: bool,
}

const FORM: Handle = Handle::new();
const GUESTS: Handle = Handle::new();
const ROOMS: Handle = Handle::new();

struct BookingPage;

impl Page for BookingPage {
    type Params = ();
    type State = Booking;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Booking> {
        Ok(Booking {
            name: String::new(),
            email: String::new(),
            guests: None,
            rooms: 1,
            breakfast: false,
        })
    }

    fn build(_booking: &Booking) -> Box<dyn Component<Booking>> {
        let fields = booking_view::Form {
            messages: FeedbackPanel::new(),
            name: TextField::new(lens!(Booking => name))
                .required()
                .validator(Length::max(80))
                .label(|_: &Booking| "Name"),
            email: TextField::new(lens!(Booking => email))
                .required()
                .validator(Email)
                .label(|_: &Booking| "Email"),
            guests: TextField::new(lens!(Booking => guests))
                .required()
                .validator(Range::between(1, 12))
                .label(|_: &Booking| "Guests")
                .handle(GUESTS),
            problem: FeedbackPanel::of(&GUESTS),
            rooms: TextField::new(lens!(Booking => rooms))
                .required()
                .validator(Range::min(1))
                .label(|_: &Booking| "Rooms")
                .handle(ROOMS),
            breakfast: CheckBox::new(lens!(Booking => breakfast)),
            book: Button::new(|booking: &mut Booking, cx| {
                cx.success(format!("Thank you, {}. We expect you.", booking.name));
            }),
        };
        Box::new(BookingView {
            form: Form::new(fields)
                .validator(a_guest_in_each_room)
                .on_error(|_: &mut Booking, cx| cx.add(&FORM))
                .on("submit", |_: &mut Booking, cx| cx.add(&FORM))
                .handle(FORM),
        })
    }
}

/// A rule across two fields. Its error is shown as the rooms'.
fn a_guest_in_each_room(booking: &Booking) -> Result<(), ValidationError> {
    if booking.guests < Some(booking.rooms) {
        return Err(ValidationError::new("more-rooms-than-guests").at(&ROOMS));
    }
    Ok(())
}
```

## What a submit does

1. Each field reads what it was sent: is it there, if it is required; does it convert to the type of its place in the
   state; do its validators take it. Every field is checked, so the user sees all the errors at once.
2. The values are written into the state, and the form's own validators look at it, once every field passed.
3. When all passed, the button's handler runs, with a state it can trust: here, `guests` is there and is from 1 to 12.
4. When something failed, the state is as it was before the submit, the handler does not run, and the fields show again
   what the user typed.

A button that must not check the form, such as «Cancel», is `Button::new(…).skip_validation()`.

The checks run on the server, whoever sends the form. The browser's own, such as those of `type="email"`, are a help to
the user and nothing to rely on.

## The type of a field

A field converts to the type its lens points at, and refuses what does not: a `u8` takes `3`, not `three` nor `300`. A
field of a number starts with the number of the state, `1` for the rooms; an `Option` starts empty, and may stay so
unless the field is `required()`. A field takes `chrono`'s dates and times, `rust_decimal`'s decimals and UUIDs too. A type of your own implements [`Convert`](https://docs.rs/bails/latest/bails/form/trait.Convert.html).

## Validators

| Checks | With |
|---|---|
| The length of a text | `Length::min(2)`, `Length::max(80)`, `Length::between(2, 80)` |
| A number or a date in a range | `Range::min(1)`, `Range::max(12)`, `Range::between(1, 12)` |
| An email or a web address | `Email`, `Url::new()` |
| A regular expression | `Pattern::new("…")?` |
| Anything else | a closure or a function that returns `Result<(), ValidationError>` |
| Several fields together | `Form::validator`, with a function of the state; `Equal` for an address typed twice |

A validator only checks. What must look at the database, such as whether a name is taken, may also be checked by the
button's handler, which reports it with `cx.error("…")`, or, of one field, with
`cx.message_for(&PASSWORD, Level::Error, "…")`, where `PASSWORD` is the `Handle` the field carries.

## The messages

An error is a key, `required` or `more-rooms-than-guests`, and its message a text in [Fluent](https://projectfluent.org),
where `$label` is the field's label. Bails brings its own in English, German, Spanish and French; an application adds
those of its keys, and may replace Bails':

```rust
const TEXTS: &str = "
required = Please fill in { $label }.
more-rooms-than-guests = There are more rooms than guests.
";

fn app() -> App {
    let texts = Texts::builder()
        .form_texts(&["en"])
        .add("en", TEXTS)
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<BookingPage>("/")
        .texts(texts)
        .mode(Mode::Development)
        .build()
}
```

A `FeedbackPanel` goes on a `<ul>`. `FeedbackPanel::new()` shows every message of the page, and
`FeedbackPanel::of(&GUESTS)` those of one field, next to it. A field with an error gets `aria-invalid="true"` and the class `bails-invalid`, for the style sheet.
For an application in one language, `ValidationError::text("There are more rooms than guests.")` needs no key.

## By Ajax

With `on` and `on_error` above, a submit goes by Ajax and only the form is rendered again: `on("submit", …)` once it
was taken, `on_error` when it was refused. Without them the form works too, and the page loads whole. It also does
where the browser has no JavaScript, with the same checks and messages, and nothing more to write.

To say what is wrong as the user types, give the form a handler for that as well, `.validating(|_, cx| cx.add(&FORM))`;
it checks everything and writes nothing. For a field another part of the page depends on, such as a price, use the
field's `.on_change(|_, cx| cx.add(&PRICE))`.

## Its test

```rust
use bails_test::Tester;

#[tokio::test]
async fn a_stay_is_booked_once_it_makes_sense() {
    let mut tester = Tester::new(app());
    tester.start::<BookingPage>(()).await;

    tester.form("form").fill("name", "Ana").fill("email", "ana").submit_with("book").await;
    tester
        .assert_updated("form")
        .assert_feedback("form:problem", &["Please fill in Guests."])
        .assert_value("form:email", "ana");

    tester
        .form("form")
        .fill("email", "ana@example.com")
        .fill("guests", "2")
        .fill("rooms", "3")
        .submit_with("book")
        .await;
    tester.assert_feedback("form:messages", &["There are more rooms than guests."]);

    tester.form("form").fill("rooms", "1").submit_with("book").await;
    tester.assert_feedback("form:messages", &["Thank you, Ana. We expect you."]);
}
```

## More

- **Choices**: `DropDownChoice`, `RadioChoice` and `CheckBoxMultipleChoice`; **files**: `FileField` and `FilesField`,
  as in the [`claims`](../examples/claims/) example; **forms inside forms** and the table of every message are in the
  documentation of [`bails::form`](https://docs.rs/bails/latest/bails/form/).
- **[Antilia Widgets](../crates/antilia-widgets/README.md)** have date pickers, auto-completes and resumable uploads,
  which go into a form as these fields do.
- **[Signing in](signing-in.md)** has a form with a password.
