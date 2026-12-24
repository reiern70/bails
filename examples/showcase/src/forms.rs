//! The forms and their fields, `/forms`.

use bails::form::{FileField, UploadedFile};
use bails::{
    Args, Button, CheckBox, CheckBoxMultipleChoice, Component, ComponentExt, Container, DropDownChoice, Form, Handle,
    Label, Page, PageContext, RadioChoice, Result, Text, TextArea, TextField, template,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};
use crate::names::{self, COUNTRIES};

const FORM: Handle = Handle::new();
const SAVED: Handle = Handle::new();

#[template("forms.html")]
struct FormsView;

pub const PLANS: [&str; 3] = ["free", "pro", "team"];

pub const INTERESTS: [&str; 4] = ["rust", "web", "databases", "design"];

/// What the form edits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub age: Option<u32>,
    pub born: Option<NaiveDate>,
    #[serde(with = "rust_decimal::serde::str_option")]
    pub budget: Option<Decimal>,
    pub about: String,
    pub newsletter: bool,
    pub plan: String,
    pub country: Option<String>,
    pub interests: Vec<String>,
    #[serde(skip)]
    pub attachment: Option<UploadedFile>,
}

impl Profile {
    fn sample() -> Profile {
        Profile {
            name: "Ada Lovelace".into(),
            age: Some(36),
            born: NaiveDate::from_ymd_opt(1815, 12, 10),
            budget: Some(Decimal::new(125_050, 2)),
            about: text("forms-about-sample"),
            newsletter: true,
            plan: "pro".into(),
            country: Some("GB".into()),
            interests: vec!["rust".into(), "web".into()],
            attachment: None,
        }
    }
}

/// What a save took, the file told by its name and size.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Saved {
    pub profile: Profile,
    pub attachment: Option<(String, u64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Forms {
    pub frame: Frame,
    pub profile: Profile,
    pub saved: Option<Saved>,
}

impl Framed for Forms {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Forms {
    fn told(&self, tell: impl Fn(&Profile) -> String) -> String {
        self.saved
            .as_ref()
            .map(|saved| tell(&saved.profile))
            .unwrap_or_default()
    }
}

fn yes_or_no(yes: bool) -> String {
    text(if yes { "forms-yes" } else { "forms-no" })
}

fn or_none(value: Option<String>) -> String {
    value.unwrap_or_else(|| text("forms-none"))
}

/// The forms' page.
pub struct FormsPage;

impl Page for FormsPage {
    type Params = ();
    type State = Forms;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Forms> {
        Ok(Forms {
            frame: Frame::of(cx),
            profile: Profile::sample(),
            saved: None,
        })
    }

    fn build(forms: &Forms) -> Box<dyn Component<Forms>> {
        Box::new(FormsView {
            layout: demo(forms.frame.notifications, Demo::shown_by("forms.rs")),
            form: Form::new(forms_view::Form {
                name: TextField::new(bails::lens!(Forms => profile.name)).max_length(80),
                age: TextField::new(bails::lens!(Forms => profile.age)),
                born: TextField::new(bails::lens!(Forms => profile.born)),
                budget: TextField::new(bails::lens!(Forms => profile.budget)).localized(),
                country: DropDownChoice::new(bails::lens!(Forms => profile.country), |_: &Forms| {
                    std::iter::once(None)
                        .chain(
                            names::by_name(COUNTRIES, names::country)
                                .into_iter()
                                .map(|code| Some(code.to_owned())),
                        )
                        .collect::<Vec<_>>()
                })
                .renderer((
                    |country: &Option<String>| country.clone().unwrap_or_default(),
                    |country: &Option<String>| country.as_deref().map_or_else(|| text("forms-choose"), names::country),
                )),
                about: TextArea::new(bails::lens!(Forms => profile.about)).max_length(500),
                plan: RadioChoice::new(bails::lens!(Forms => profile.plan), |_: &Forms| {
                    PLANS.map(str::to_owned).to_vec()
                })
                .renderer((
                    |plan: &String| plan.clone(),
                    |plan: &String| text(&format!("forms-plan-{plan}")),
                ))
                .required(),
                interests: CheckBoxMultipleChoice::new(bails::lens!(Forms => profile.interests), |_: &Forms| {
                    INTERESTS.map(str::to_owned).to_vec()
                })
                .renderer((
                    |interest: &String| interest.clone(),
                    |interest: &String| text(&format!("forms-interest-{interest}")),
                )),
                newsletter: CheckBox::new(bails::lens!(Forms => profile.newsletter)),
                attachment: FileField::new(bails::lens!(Forms => profile.attachment)).max_size(1024 * 1024),
                save: Button::new(|forms: &mut Forms, cx| {
                    let attachment = forms
                        .profile
                        .attachment
                        .take()
                        .map(|file| (file.file_name().to_owned(), file.size()));
                    forms.saved = Some(Saved {
                        profile: forms.profile.clone(),
                        attachment,
                    });
                    cx.add(&FORM);
                    cx.add(&SAVED);
                }),
                reset: Button::new(|forms: &mut Forms, cx| {
                    forms.profile = Profile::sample();
                    forms.saved = None;
                    cx.add(&FORM);
                    cx.add(&SAVED);
                })
                .skip_validation(),
            })
            .on_error(|_: &mut Forms, cx| {
                cx.add(&FORM);
                cx.add(&NOTIFICATIONS);
            })
            .handle(FORM),
            saved: Container::new(forms_view::Saved {
                nothing: Container::empty().visible_when(|forms: &Forms| forms.saved.is_none()),
                values: Container::new(forms_view::saved::Values {
                    saved_name: Label::new(|forms: &Forms| forms.told(|profile| profile.name.clone())),
                    saved_age: Label::new(|forms: &Forms| {
                        forms.told(|profile| or_none(profile.age.map(|age| age.to_string())))
                    }),
                    saved_born: Label::new(|forms: &Forms| {
                        forms
                            .saved
                            .as_ref()
                            .and_then(|saved| saved.profile.born)
                            .map(|born| Text::new("forms-date").with_args(Args::new().with("date", born)))
                            .unwrap_or_else(|| Text::new("forms-none"))
                    }),
                    saved_budget: Label::new(|forms: &Forms| {
                        forms.told(|profile| {
                            or_none(
                                profile
                                    .budget
                                    .map(|budget| text_with("forms-money", &Args::new().with("amount", budget))),
                            )
                        })
                    }),
                    saved_country: Label::new(|forms: &Forms| {
                        forms.told(|profile| or_none(profile.country.as_deref().map(names::country)))
                    }),
                    saved_about: Label::new(|forms: &Forms| {
                        forms.told(|profile| or_none(Some(profile.about.clone()).filter(|about| !about.is_empty())))
                    }),
                    saved_plan: Label::new(|forms: &Forms| {
                        forms.told(|profile| text(&format!("forms-plan-{}", profile.plan)))
                    }),
                    saved_interests: Label::new(|forms: &Forms| {
                        forms.told(|profile| {
                            or_none(
                                Some(
                                    profile
                                        .interests
                                        .iter()
                                        .map(|interest| text(&format!("forms-interest-{interest}")))
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                )
                                .filter(|interests| !interests.is_empty()),
                            )
                        })
                    }),
                    saved_newsletter: Label::new(|forms: &Forms| forms.told(|profile| yes_or_no(profile.newsletter))),
                    saved_attachment: Label::new(|forms: &Forms| {
                        or_none(
                            forms
                                .saved
                                .as_ref()
                                .and_then(|saved| saved.attachment.as_ref())
                                .map(|(name, size)| {
                                    text_with(
                                        "forms-file",
                                        &Args::new().with("name", name.as_str()).with("size", *size),
                                    )
                                }),
                        )
                    }),
                })
                .visible_when(|forms: &Forms| forms.saved.is_some()),
            })
            .handle(SAVED),
        })
    }
}
