//! Choices in the order of their labels, and those of countries and languages by their names (#1847).

use bails::form::{ChoiceGroup, CountryNames, FormTextsExt, LanguageNames};
use bails::{
    App, CheckBoxMultipleChoice, Component, DropDownChoice, Form, Label, ListMultipleChoice, Mode, Page, PageContext,
    RadioChoice, Result, TextField, Texts, choice_texts, lens, template,
};
use bails_test::Tester;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

choice_texts! {
    static FRUITS: "fruit" = ["apple", "orange", "pear"];
}

const EN: &str = "fruit-none = Any\nfruit-apple = Apple\nfruit-orange = Orange\nfruit-pear = Pear";
const DE: &str = "fruit-none = Egal\nfruit-apple = Äpfel\nfruit-orange = Zitrone\nfruit-pear = Birne";

#[template("templates/sorted_choices.html")]
struct ChoicesView;

#[derive(Default, Serialize, Deserialize)]
struct Chosen {
    country: String,
    language: Option<String>,
    fruit: Option<String>,
    fruits: Vec<String>,
    several: Vec<String>,
    grouped: String,
    note: String,
}

struct ChoicesPage;

fn fruits() -> Vec<String> {
    ["pear", "orange", "apple"].map(str::to_owned).to_vec()
}

impl Page for ChoicesPage {
    type Params = ();
    type State = Chosen;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Chosen> {
        Ok(Chosen {
            country: "AT".to_owned(),
            ..Chosen::default()
        })
    }

    fn build(_chosen: &Chosen) -> Box<dyn Component<Chosen>> {
        Box::new(ChoicesView {
            got: Label::new(|chosen: &Chosen| format!("{} {:?}", chosen.country, chosen.fruits)),
            form: Form::new(choices_view::Form {
                country: DropDownChoice::new(lens!(Chosen => country), |_: &Chosen| CountryNames.values())
                    .renderer(CountryNames)
                    .sorted_by_label(),
                language: DropDownChoice::optional(lens!(Chosen => language), |_: &Chosen| {
                    ["en", "de", "es", "xx"].map(str::to_owned).to_vec()
                })
                .renderer(LanguageNames)
                .sorted_by_label(),
                fruit: RadioChoice::new(lens!(Chosen => fruit), |_: &Chosen| {
                    fruits().into_iter().map(Some).chain([None]).collect()
                })
                .renderer(FRUITS)
                .sorted_by_label(),
                fruits: CheckBoxMultipleChoice::new(lens!(Chosen => fruits), |_: &Chosen| fruits())
                    .renderer(FRUITS)
                    .sorted_by_label(),
                several: ListMultipleChoice::new(lens!(Chosen => several), |_: &Chosen| fruits())
                    .renderer(FRUITS)
                    .sorted_by_label(),
                grouped: DropDownChoice::new(lens!(Chosen => grouped), |_: &Chosen| {
                    ["ES", "AT", "PA", "AR"].map(str::to_owned).to_vec()
                })
                .renderer(CountryNames)
                .groups(|country: &String| {
                    Some(ChoiceGroup::new(match country.as_str() {
                        "ES" | "AT" => "Europe",
                        _ => "America",
                    }))
                })
                .sorted_by_label(),
                note: TextField::new(lens!(Chosen => note)),
            }),
        })
    }
}

async fn page(language: &str) -> Tester {
    let texts = Texts::builder()
        .add("en", EN)
        .add("de", DE)
        .form_texts(&["en", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ChoicesPage>("/")
        .mode(Mode::Development)
        .texts(texts)
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(ACCEPT_LANGUAGE, language);
    tester.start::<ChoicesPage>(()).await;
    tester
}

/// The values of the options, the radio buttons or the check boxes of the field at `path`, in their order.
fn values(tester: &Tester, path: &str) -> Vec<String> {
    let html = tester.element(path).expect("the field is there").html().to_owned();
    let mut values = Vec::new();
    for tag in html
        .split('<')
        .filter(|tag| tag.starts_with("option") || tag.starts_with("input"))
    {
        let value = tag.split(" value=\"").nth(1).expect("a value");
        values.push(value.split('"').next().expect("its end").to_owned());
    }
    values
}

#[tokio::test]
async fn the_choices_go_in_the_order_of_their_labels_in_the_page_s_language() {
    let english = page("en").await;
    assert_eq!(values(&english, "form:fruit"), ["", "apple", "orange", "pear"]);
    let german = page("de").await;
    // The Ä goes with the A, the empty choice first.
    assert_eq!(values(&german, "form:fruit"), ["", "apple", "pear", "orange"]);
    assert_eq!(values(&german, "form:fruits"), ["apple", "pear", "orange"]);
    assert_eq!(values(&german, "form:several"), ["apple", "pear", "orange"]);
    // Within each group.
    assert_eq!(values(&german, "form:grouped"), ["AT", "ES", "AR", "PA"]);
}

#[tokio::test]
async fn countries_and_languages_show_their_names() {
    let german = page("de").await;
    let countries = values(&german, "form:country");
    assert_eq!(countries.len(), 249);
    assert_eq!(countries[..3], ["AF", "EG", "AX"]); // Afghanistan, Ägypten, Ålandinseln
    german.assert_contains(r#"<option value="AT" selected>Österreich</option>"#);
    // A code with no name shows as it is.
    assert_eq!(values(&german, "form:language"), ["", "de", "en", "es", "xx"]);
    german.assert_contains(r#"<option value="de">Deutsch</option>"#);
    page("en")
        .await
        .assert_contains(r#"<option value="AT" selected>Austria</option>"#);
}

#[tokio::test]
async fn the_state_gets_the_choices_in_the_order_they_are_given_in() {
    let mut tester = page("en").await;
    tester
        .form("form")
        .select("country", "PA")
        .select_many("fruits", &["apple", "pear"])
        .submit()
        .await;
    tester.assert_text("got", r#"PA ["pear", "apple"]"#);
}
