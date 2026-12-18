//! Choices shown by their texts (#264), as Wicket's `EnumChoiceRenderer`: an enum's variants and strings, with the
//! texts of their keys in the request's language; and the texts of the declared ones, which the check looks for.

use bails::form::TextChoices;
use bails::{
    App, Button, Component, DropDownChoice, Form, Label, Mode, Page, PageContext, RadioChoice, Result, Texts,
    choice_texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/text_choices.html")]
struct SignupView;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum Size {
    Small,
    ExtraLarge,
}

choice_texts! {
    /// The sizes.
    static SIZES: "size" = Size { Small => "small", ExtraLarge => "extra-large" };
    /// The levels.
    pub static LEVELS: "level" = ["new", "some"];
}

#[derive(Default, Serialize, Deserialize)]
struct Signup {
    size: Option<Size>,
    level: String,
    color: Option<String>,
}

struct SignupPage;

impl Page for SignupPage {
    type Params = ();
    type State = Signup;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
        Ok(Signup::default())
    }

    fn build(_signup: &Signup) -> Box<dyn Component<Signup>> {
        Box::new(SignupView {
            summary: Label::new(|signup: &Signup| format!("{:?} {:?} {:?}", signup.size, signup.level, signup.color)),
            signup: Form::new(signup_view::Signup {
                size: DropDownChoice::new(lens!(Signup => size), |_: &Signup| {
                    vec![None, Some(Size::Small), Some(Size::ExtraLarge)]
                })
                .renderer(SIZES),
                level: RadioChoice::new(lens!(Signup => level), |_: &Signup| LEVELS.values()).renderer(LEVELS),
                color: DropDownChoice::new(lens!(Signup => color), |_: &Signup| {
                    vec![None, Some("red".to_owned()), Some("teal".to_owned())]
                })
                .renderer(TextChoices::new("color")),
                save: Button::new(|_: &mut Signup, _| {}),
            }),
        })
    }
}

const EN: &str = "size-none = Any size\nsize-small = Small & light\nsize-extra-large = Extra large\n\
                  level-new = New to it\nlevel-some = Some\ncolor-red = Red";
const ES: &str = "size-none = Cualquiera\nsize-small = Pequeña\nsize-extra-large = Muy grande\n\
                  level-new = Nuevo\nlevel-some = Algo\ncolor-red = Rojo";

fn texts(en: &str, es: &str) -> Texts {
    Texts::builder()
        .add("en", en)
        .add("es", es)
        .default_language("en")
        .build()
        .expect("the texts read")
}

async fn signup() -> Tester {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<SignupPage>("/signup")
        .texts(texts(EN, ES))
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SignupPage>(()).await;
    tester
}

#[tokio::test]
async fn each_choice_shows_its_text_and_sends_its_key() {
    let mut tester = signup().await;

    tester
        .assert_contains(concat!(
            r#"<option value="" selected>Any size</option><option value="small">Small &amp; light</option>"#,
            r#"<option value="extra-large">Extra large</option>"#,
        ))
        .assert_contains(">New to it</label>")
        // No text: the empty choice shows nothing, another the key of its text.
        .assert_contains(concat!(
            r#"<option value="" selected></option><option value="red">Red</option>"#,
            r#"<option value="teal">color-teal</option>"#,
        ));

    tester
        .form("signup")
        .select("size", "extra-large")
        .select("level", "some")
        .submit_with("save")
        .await;
    tester.assert_text("summary", r#"Some(ExtraLarge) "some" None"#);
}

#[test]
fn the_check_finds_the_texts_of_the_declared_choices_that_are_missing() {
    texts(EN, ES).check().expect("no text is missing");

    let error = texts(
        &EN.replace("level-some", "level-other"),
        &ES.replace("size-small", "size-tiny"),
    )
    .check()
    .expect_err("texts are missing");
    let message = error.message();
    assert!(message.contains("the choices' texts are missing:\n"), "{message}");
    for line in [
        "uses the text `size-small`, missing in es",
        "uses the text `level-some`, missing in en",
    ] {
        assert!(message.contains(line), "{message}");
    }
    assert!(message.contains("text_choices.rs:"), "{message}");
    assert!(!message.contains("color-teal"), "{message}");
}

#[test]
fn a_text_under_the_same_key_in_a_templates_bundle_is_found() {
    let texts = Texts::builder()
        .add("en", EN.replace("level-some = Some", ""))
        .add_template("signup", "en", "level-some = Some")
        .build()
        .expect("the texts read");
    texts.check().expect("the template's bundle has it");
}

#[test]
fn without_texts_the_check_says_so() {
    let error = Texts::default().check().expect_err("there are no texts");
    assert!(
        error
            .message()
            .contains("uses the text `size-small`, and there are no texts"),
        "{error}"
    );
}
