//! The validation, `/validation`.

use bails::form::{Email, Equal, FeedbackPanel, Length, Pattern, Range, ValidationError};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, Form, Handle, Label, ListView, Page, PageContext,
    PasswordField, Result, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text_with};

const FORM: Handle = Handle::new();
const USERNAME: Handle = Handle::new();
const EMAIL: Handle = Handle::new();
const PASSWORD: Handle = Handle::new();
const REPEAT: Handle = Handle::new();
const AGE: Handle = Handle::new();
const TERMS: Handle = Handle::new();
const MEMBERS: Handle = Handle::new();

#[template("validation.html")]
struct ValidationView;

/// The user names taken already.
pub const TAKEN: [&str; 3] = ["admin", "root", "bails"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Signup {
    pub username: String,
    pub email: String,
    #[serde(skip)]
    pub password: String,
    #[serde(skip)]
    pub repeat: String,
    pub age: Option<u32>,
    pub terms: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Validation {
    pub frame: Frame,
    pub signup: Signup,
    pub members: Vec<Signup>,
}

impl Framed for Validation {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

fn not_taken(username: &str) -> std::result::Result<(), ValidationError> {
    if TAKEN.contains(&username.to_lowercase().as_str()) {
        Err(ValidationError::new("validation-taken"))
    } else {
        Ok(())
    }
}

/// The validation's page.
pub struct ValidationPage;

impl Page for ValidationPage {
    type Params = ();
    type State = Validation;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Validation> {
        Ok(Validation {
            frame: Frame::of(cx),
            ..Validation::default()
        })
    }

    fn build(validation: &Validation) -> Box<dyn Component<Validation>> {
        Box::new(ValidationView {
            layout: demo(validation.frame.notifications, Demo::shown_by("validation.rs")),
            form: Form::new(validation_view::Form {
                username: TextField::new(bails::lens!(Validation => signup.username))
                    .required()
                    .validator(Length::between(3, 20))
                    .validator(Pattern::new("^[a-z0-9_]+$").expect("the pattern of user names"))
                    .validator(|username: &String| not_taken(username))
                    .handle(USERNAME),
                username_feedback: FeedbackPanel::of(&USERNAME),
                email: TextField::new(bails::lens!(Validation => signup.email))
                    .max_length(254)
                    .required()
                    .validator(Email)
                    .handle(EMAIL),
                email_feedback: FeedbackPanel::of(&EMAIL),
                password: PasswordField::new(bails::lens!(Validation => signup.password))
                    .max_length(128)
                    .validator(Length::min(8))
                    .handle(PASSWORD),
                password_feedback: FeedbackPanel::of(&PASSWORD),
                repeat: PasswordField::new(bails::lens!(Validation => signup.repeat))
                    .max_length(128)
                    .handle(REPEAT),
                repeat_feedback: FeedbackPanel::of(&REPEAT),
                age: TextField::new(bails::lens!(Validation => signup.age))
                    .validator(Range::between(18, 120))
                    .handle(AGE),
                age_feedback: FeedbackPanel::of(&AGE),
                terms: CheckBox::new(bails::lens!(Validation => signup.terms))
                    .required()
                    .handle(TERMS),
                terms_feedback: FeedbackPanel::of(&TERMS),
                sign_up: Button::new(|validation: &mut Validation, cx| {
                    let signup = std::mem::take(&mut validation.signup);
                    cx.success(text_with(
                        "validation-welcome",
                        &Args::new().with("name", signup.username.as_str()),
                    ));
                    validation.members.insert(0, signup);
                    cx.add(&FORM);
                    cx.add(&MEMBERS);
                    cx.add(&NOTIFICATIONS);
                }),
            })
            .validator(Equal::new(
                bails::lens!(Validation => signup.password),
                bails::lens!(Validation => signup.repeat),
                "repeat",
            ))
            .validating(|_: &mut Validation, cx| cx.add(&FORM))
            .on_error(|_: &mut Validation, cx| cx.add(&FORM))
            .handle(FORM),
            members: Container::new(validation_view::Members {
                none: Container::empty().visible_when(|validation: &Validation| validation.members.is_empty()),
                list: Container::new(validation_view::members::List {
                    member: ListView::new(
                        |validation: &Validation| (0..validation.members.len()).collect::<Vec<_>>(),
                        |index: usize| validation_view::members::list::Member {
                            member_name: Label::new(move |validation: &Validation| {
                                validation
                                    .members
                                    .get(index)
                                    .map(|member| member.username.clone())
                                    .unwrap_or_default()
                            }),
                            member_email: Label::new(move |validation: &Validation| {
                                validation
                                    .members
                                    .get(index)
                                    .map(|member| member.email.clone())
                                    .unwrap_or_default()
                            }),
                        },
                    ),
                })
                .visible_when(|validation: &Validation| !validation.members.is_empty()),
            })
            .handle(MEMBERS),
        })
    }
}
