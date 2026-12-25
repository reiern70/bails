//! The forms name their buttons, forms and fields by handles (#1375): the default button, a button or an event outside
//! the form, the feedback panels and the errors of the validators. Of a panel used twice, each names its own.

use bails::form::{DEFAULT_BUTTON_CLASS, Equal, FeedbackPanel, Length, ValidationError, Validator, validate_within};
use bails::model::Lens;
use bails::{
    App, Button, Component, ComponentExt, Container, EventContext, Form, Handle, Label, Mode, Page, PageContext,
    Result, TextField, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const LOG: Handle = Handle::new();

#[template("templates/form_handles.html")]
struct TripsView;

#[template("templates/form_handles_trip.html")]
struct TripPanel;

#[template("templates/form_handles_parts.html")]
struct PartsView;

#[template("templates/form_handles_broken.html")]
struct BrokenView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    from: String,
    to: String,
    far: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Trips {
    left: Trip,
    right: Trip,
    log: Vec<String>,
}

fn log(entry: &'static str) -> impl Fn(&mut Trips, &mut EventContext<'_>) + Send + Sync {
    move |trips, cx| {
        trips.log.push(format!("{entry}@{}", cx.path()));
        cx.add(&LOG);
    }
}

/// A panel used twice, so the two have the same handles: what is outside its form reaches the form beside it.
fn trip(trip: impl Lens<Trips, Target = Trip> + Clone + 'static) -> impl Component<Trips> {
    let form = Handle::new();
    let from = Handle::new();
    let to = Handle::new();
    let go = Handle::new();
    let (from_lens, to_lens, far_lens) = (
        trip.clone().then(lens!(Trip => from)),
        trip.clone().then(lens!(Trip => to)),
        trip.then(lens!(Trip => far)),
    );
    TripPanel {
        save: Button::new(log("save")).submits(&form),
        far: TextField::new(far_lens).submit_form_on(&form, "change", log("far")),
        to_errors: FeedbackPanel::of(&to),
        others: FeedbackPanel::within(&form).fenced(),
        form: Form::new(trip_panel::Form {
            cancel: Button::new(log("cancel")).skip_validation(),
            from: TextField::new(from_lens.clone())
                .required()
                .validator(Length::max(9))
                .handle(from),
            dates: Container::new(trip_panel::form::Dates {
                to: TextField::new(to_lens.clone()).required().handle(to),
            }),
            go: Button::new(log("go")).handle(go),
        })
        .default_button(&go)
        .validator(Equal::new(from_lens, to_lens, &to).other(&from))
        .on_submit(log("form"))
        .handle(form),
    }
}

struct TripsPage;

impl Page for TripsPage {
    type Params = ();
    type State = Trips;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trips> {
        Ok(Trips::default())
    }

    fn build(_trips: &Trips) -> Box<dyn Component<Trips>> {
        Box::new(TripsView {
            log: Label::new(|trips: &Trips| trips.log.join(" ")).handle(LOG),
            all: FeedbackPanel::new().fenced(),
            left: trip(lens!(Trips => left)),
            right: trip(lens!(Trips => right)),
        })
    }
}

async fn trips(javascript: bool) -> Tester {
    let app = App::builder().mode(Mode::Development).mount::<TripsPage>("/").build();
    let mut tester = Tester::new(app);
    tester.start::<TripsPage>(()).await;
    tester.set_javascript(javascript);
    tester
}

#[tokio::test]
async fn the_default_button_is_the_one_in_the_form_that_carries_the_handle() {
    for javascript in [true, false] {
        let mut tester = trips(javascript).await;
        let html = tester.html();
        assert_eq!(html.matches(DEFAULT_BUTTON_CLASS).count(), 2);
        // The hidden button has the name of the one it stands for, and not its id.
        assert_eq!(html.matches("name=\"go\"").count(), 4, "{html}");
        assert_eq!(html.matches("id=\"bails-right:form:go\"").count(), 1, "{html}");

        let form = tester.form("right:form").fill("from", "a").fill("dates:to", "a");
        form.submit().await;
        tester.assert_text("log", "go@right:form:go form@right:form");
    }
}

#[tokio::test]
async fn a_button_and_an_event_outside_submit_the_nearest_form_that_carries_the_handle() {
    for javascript in [true, false] {
        let mut tester = trips(javascript).await;
        tester
            .assert_attribute("left:save", "form", "bails-left:form")
            .assert_attribute("right:save", "form", "bails-right:form");
        let form = tester.form("right:form").fill("from", "a").fill("dates:to", "a");
        form.submit_from("right:save").await;
        tester.assert_text("log", "save@right:save form@right:form");
    }

    let mut tester = trips(true).await;
    let form = tester.form("left:form").fill("from", "a").fill("dates:to", "a");
    form.submit_by("left:far", "change").await;
    tester.assert_text("log", "far@left:far form@left:form");
}

#[tokio::test]
async fn a_button_whose_handle_names_another_form_is_refused() {
    for (button, value) in [("right:save", ""), ("right:far", "change")] {
        let mut tester = trips(true).await;
        let name = format!("~{button}");
        let fields = [("from", "a"), ("dates:to", "a"), (&*name, value)];
        tester.fire_with("left:form", "submit", &fields).await;
        assert_eq!(tester.status(), StatusCode::FORBIDDEN, "{button}");
    }
}

#[tokio::test]
async fn the_panels_show_the_messages_of_the_component_that_carries_the_handle() {
    for javascript in [true, false] {
        let mut tester = trips(javascript).await;
        tester.form("right:form").submit().await;

        // Each outer panel leaves out what the panels inside its scope show, wherever they are.
        tester
            .assert_feedback("all", &[])
            .assert_feedback("left:to_errors", &[])
            .assert_feedback("left:others", &[])
            .assert_feedback("right:to_errors", &["to is required."])
            .assert_feedback("right:others", &["from is required."]);
    }
}

#[tokio::test]
async fn the_error_of_a_validator_is_about_the_component_that_carries_the_handle() {
    let mut tester = trips(true).await;
    let form = tester.form("left:form").fill("from", "a").fill("dates:to", "b");
    form.submit().await;

    tester
        .assert_feedback("left:to_errors", &["to must be the same as from."])
        .assert_feedback("left:others", &[])
        .assert_feedback("right:to_errors", &[])
        .assert_attribute("left:form:dates:to", "aria-invalid", "true");
}

#[derive(Default, Serialize, Deserialize)]
struct Addresses {
    home: String,
    work: String,
}

/// Checks the address of one part of the form, whose fields have the handles of the other part's.
struct Within(&'static str, Handle);

impl Validator<Addresses> for Within {
    fn validate(&self, _: &Addresses) -> std::result::Result<(), ValidationError> {
        Err(ValidationError::text("Refused.").at(&self.1))
    }

    fn validate_in(&self, addresses: &Addresses, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError> {
        validate_within(&|addresses: &Addresses| self.validate(addresses), addresses, cx, self.0)
    }
}

struct PartsPage;

impl Page for PartsPage {
    type Params = ();
    type State = Addresses;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Addresses> {
        Ok(Addresses::default())
    }

    fn build(_addresses: &Addresses) -> Box<dyn Component<Addresses>> {
        let street = Handle::new();
        Box::new(PartsView {
            form: Form::new(parts_view::Form {
                home: Container::new(parts_view::form::Home {
                    street: TextField::new(lens!(Addresses => home)).handle(street),
                }),
                work: Container::new(parts_view::form::Work {
                    street: TextField::new(lens!(Addresses => work)).handle(street),
                }),
            })
            .validator(Within("work", street)),
        })
    }
}

#[tokio::test]
async fn a_validator_of_a_part_of_the_form_names_the_component_of_that_part() {
    let app = App::builder().mode(Mode::Development).mount::<PartsPage>("/").build();
    let mut tester = Tester::new(app);
    tester.start::<PartsPage>(()).await;
    tester.form("form").submit().await;

    tester.assert_attribute("form:work:street", "aria-invalid", "true");
    let home = tester.element("form:home:street").expect("the street");
    assert_eq!(home.attribute("aria-invalid"), None);
}

/// What names a component that is not there, or that several are.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Broken {
    #[serde(default)]
    what: String,
    #[serde(default)]
    name: String,
}

struct BrokenPage;

impl Page for BrokenPage {
    type Params = Broken;
    type State = Broken;

    async fn init(broken: Broken, _cx: &PageContext<'_>) -> Result<Broken> {
        Ok(broken)
    }

    fn build(broken: &Broken) -> Box<dyn Component<Broken>> {
        let nowhere = Handle::new();
        let twice = Handle::new();
        let form = Handle::new();
        let second = Handle::new();
        let term = Handle::new();
        let spare = Handle::new();
        let what = broken.what.as_str();
        let labelled = what == "label";
        let checked = match what {
            "validator" => Some(term),
            "two validated" => Some(twice),
            _ => None,
        };
        let first = Form::new(broken_view::Form {
            name: TextField::new(lens!(Broken => name))
                .validator(move |_: &String| match labelled {
                    true => Err(ValidationError::new("not-equal").with_label("other", &term)),
                    false => Ok(()),
                })
                .handle(twice),
            first: Button::new(|_: &mut Broken, _| ()).handle(if what == "two validated" { twice } else { spare }),
        })
        .validator(move |_: &Broken| match checked {
            Some(checked) => Err(ValidationError::text("Refused.").at(&checked)),
            None => Ok(()),
        });
        Box::new(BrokenView {
            errors: match what {
                "panel" => FeedbackPanel::of(&nowhere),
                "two in a panel" => FeedbackPanel::within(&twice),
                _ => FeedbackPanel::new(),
            },
            save: Button::new(|_: &mut Broken, _| ()).submits(if what == "button" { &nowhere } else { &form }),
            form: match what {
                "default button" => first.default_button(&second),
                _ => first,
            }
            .handle(form),
            other: Form::new(broken_view::Other {
                term: TextField::new(lens!(Broken => name)).handle(twice).handle(term),
                second: Button::new(|_: &mut Broken, _| ()).handle(second),
            }),
        })
    }
}

async fn broken(what: &str) -> Tester {
    let app = App::builder().mode(Mode::Development).mount::<BrokenPage>("/").build();
    let mut tester = Tester::new(app);
    let what = Broken {
        what: what.to_owned(),
        ..Broken::default()
    };
    tester.start::<BrokenPage>(what).await;
    tester
}

#[tokio::test]
async fn a_handle_that_names_none_or_several_is_an_error() {
    assert_eq!(broken("").await.status(), StatusCode::OK);

    // The second button is of the other form.
    for (what, problem) in [
        ("panel", "no component on the page carries the handle"),
        ("two in a panel", "2 components"),
        ("button", "no component on the page carries the handle"),
        ("default button", "the default button `other:second` of the form"),
    ] {
        let tester = broken(what).await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR, "{what}");
        assert!(tester.html().contains(problem), "{what}: {}", tester.html());
    }

    // The term is in the other form, the first form has two that carry the same handle, and a field's own error names
    // no other component.
    for (what, problem) in [
        ("validator", "a handle that nothing inside the form at `form` carries"),
        ("two validated", "2 components"),
        ("label", "which only a form's validator can"),
    ] {
        let mut tester = broken(what).await;
        tester.assert_status(StatusCode::OK);
        tester.form("form").fill("name", "Ana").submit().await;
        assert_eq!(tester.status(), StatusCode::INTERNAL_SERVER_ERROR, "{what}");
        assert!(tester.html().contains(problem), "{what}: {}", tester.html());
    }
}
