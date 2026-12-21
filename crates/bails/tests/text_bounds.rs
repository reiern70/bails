//! The length and the pattern of a text's validators in its element (#1396).
#![cfg(feature = "regex")]

use bails::form::{Converter, Length, Pattern, ValidationError};
use bails::{
    App, Button, Component, Form, Mode, Page, PageContext, PasswordField, RenderContext, Result, TextArea, TextField,
    lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/text_bounds.html")]
struct MemberView;

#[derive(Default, Serialize, Deserialize)]
struct Member {
    text: String,
    other: Option<String>,
}

/// A code shown with a dash its value lacks.
struct Dashed;

impl Converter<String> for Dashed {
    fn read(&self, input: &str, _cx: &PageContext<'_>) -> std::result::Result<String, ValidationError> {
        Ok(input.replace('-', ""))
    }

    fn write(&self, code: &String, _cx: &RenderContext<'_>) -> String {
        format!("-{code}")
    }
}

fn pattern(pattern: &str) -> Pattern {
    Pattern::new(pattern).unwrap()
}

struct MemberPage;

impl Page for MemberPage {
    type Params = ();
    type State = Member;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Member> {
        Ok(Member::default())
    }

    fn build(_member: &Member) -> Box<dyn Component<Member>> {
        Box::new(MemberView {
            form: Form::new(member_view::Form {
                name: TextField::new(lens!(Member => text)).validator(Length::max(40)),
                nick: TextField::new(lens!(Member => other)).validator(Length::between(2, 40)),
                city: TextField::new(lens!(Member => text)).validator(Length::between(2, 40).in_browser()),
                short: TextField::new(lens!(Member => text))
                    .max_length(20)
                    .validator(Length::max(40)),
                several: TextField::new(lens!(Member => text))
                    .validator(Length::between(3, 30).in_browser())
                    .validator(Length::between(5, 50).in_browser())
                    .validator(Length::min(9)),
                floor: TextField::new(lens!(Member => text)).validator(Length::between(1, 3).in_browser()),
                code: TextField::new(lens!(Member => text))
                    .converter(Dashed)
                    .validator(Length::between(4, 4).in_browser()),
                year: TextField::new(lens!(Member => other))
                    .validator(pattern("[0-9]+"))
                    .validator(pattern(r"\d{4}").in_browser()),
                word: TextField::new(lens!(Member => text)).validator(pattern(r"\bword\b").in_browser()),
                own: TextField::new(lens!(Member => text)).validator(pattern("(?i)a\"").in_browser_as("[aA]\"")),
                kept: TextField::new(lens!(Member => text)).validator(pattern("[a-z]+").in_browser()),
                bio: TextArea::new(lens!(Member => text))
                    .validator(Length::between(2, 50).in_browser())
                    .validator(pattern("[a-z]+").in_browser()),
                password: PasswordField::new(lens!(Member => text))
                    .validator(Length::between(8, 60).in_browser())
                    .validator(pattern("[a-z]+").in_browser()),
                save: Button::new(|_: &mut Member, _| {}),
            }),
        })
    }
}

#[tokio::test]
async fn the_element_gets_the_strictest_lengths_and_the_pattern_asked_for() {
    let app = App::builder()
        .mount::<MemberPage>("/member")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<MemberPage>(()).await;

    for (field, max, min, pattern) in [
        ("name", Some("40"), None, None),
        ("nick", Some("10"), None, None),
        ("city", Some("40"), Some("2"), None),
        ("short", Some("20"), None, None),
        ("several", Some("30"), Some("5"), None),
        // A number's input takes none of them.
        ("floor", None, None, None),
        // The length is the value's, not that of the converter's text.
        ("code", Some("4096"), None, None),
        ("year", Some("4096"), None, Some(r"[\p{Nd}]{4}")),
        // JavaScript's `\b` knows only the letters of ASCII.
        ("word", Some("4096"), None, None),
        ("own", Some("4096"), None, Some("[aA]\"")),
        ("kept", Some("4096"), None, Some("[a-z]*")),
        ("bio", Some("50"), Some("2"), None),
        ("password", Some("60"), Some("8"), Some("[a-z]+")),
    ] {
        let element = tester.element(&format!("form:{field}")).unwrap();
        assert_eq!(element.attribute("maxlength"), max, "{field}");
        assert_eq!(element.attribute("minlength"), min, "{field}");
        assert_eq!(element.attribute("pattern"), pattern, "{field}");
    }
}
