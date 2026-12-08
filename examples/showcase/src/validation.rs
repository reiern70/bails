//! The validation, `/validation`.

use bails::form::{FeedbackPanel, Length, Pattern, Range, ValidationError};
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, Container, Form, Label, ListView, Page, PageContext, Result,
    TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text_with};

#[template("validation.html")]
struct ValidationView;

/// The user names taken already.
pub const TAKEN: [&str; 3] = ["admin", "root", "bails"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Signup {
    pub username: String,
    pub email: String,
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

fn an_email(email: &str) -> std::result::Result<(), ValidationError> {
    match email.split_once('@') {
        Some((name, domain)) if !name.is_empty() && domain.contains('.') && !domain.starts_with('.') => Ok(()),
        _ => Err(ValidationError::new("not-an-email")),
    }
}

fn the_same_email(validation: &Validation) -> std::result::Result<(), ValidationError> {
    if validation.signup.email.eq_ignore_ascii_case(&validation.signup.repeat) {
        Ok(())
    } else {
        Err(ValidationError::new("validation-emails-differ").at("repeat"))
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
                    .validator(|username: &String| not_taken(username)),
                username_feedback: FeedbackPanel::of("username"),
                email: TextField::new(bails::lens!(Validation => signup.email))
                    .max_length(254)
                    .required()
                    .validator(|email: &String| an_email(email)),
                email_feedback: FeedbackPanel::of("email"),
                repeat: TextField::new(bails::lens!(Validation => signup.repeat))
                    .max_length(254)
                    .required(),
                repeat_feedback: FeedbackPanel::of("repeat"),
                age: TextField::new(bails::lens!(Validation => signup.age)).validator(Range::between(18, 120)),
                age_feedback: FeedbackPanel::of("age"),
                terms: CheckBox::new(bails::lens!(Validation => signup.terms)).required(),
                terms_feedback: FeedbackPanel::of("terms"),
                sign_up: Button::new(|validation: &mut Validation, cx| {
                    let signup = std::mem::take(&mut validation.signup);
                    cx.success(text_with(
                        "validation-welcome",
                        &Args::new().with("name", signup.username.as_str()),
                    ));
                    validation.members.insert(0, signup);
                    cx.add("form");
                    cx.add("members");
                    cx.add("notifications");
                }),
            })
            .validator(the_same_email)
            .validating(|_: &mut Validation, cx| cx.add("form"))
            .on_error(|_: &mut Validation, cx| cx.add("form")),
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
            .with_markup_id(),
        })
    }
}
