//! The drop-downs and the palette show their choices in the order of their labels (#1847).

use antilia_widgets::{Dropdown, MultiDropdown, Palette, WidgetTextsExt, WidgetsExt};
use bails::form::CountryNames;
use bails::{App, Component, Form, Mode, Page, PageContext, Result, Texts, lens, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/sorted_choices.html")]
struct TripView;

#[derive(Default, Serialize, Deserialize)]
struct Trip {
    from: String,
    to: Vec<String>,
    seen: Vec<String>,
}

struct TripPage;

fn countries(_: &Trip) -> Vec<String> {
    ["US", "ES", "AX", "DE"].map(str::to_owned).to_vec()
}

impl Page for TripPage {
    type Params = ();
    type State = Trip;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Trip> {
        Ok(Trip {
            from: "ES".to_owned(),
            ..Trip::default()
        })
    }

    fn build(_trip: &Trip) -> Box<dyn Component<Trip>> {
        Box::new(TripView {
            form: Form::new(trip_view::Form {
                from: Dropdown::new(lens!(Trip => from), countries)
                    .renderer(CountryNames)
                    .groups(|country: &String| Some(if country == "US" { "America" } else { "Europe" }.to_owned()))
                    .sorted_by_label(),
                to: MultiDropdown::new(lens!(Trip => to), countries)
                    .renderer(CountryNames)
                    .sorted_by_label(),
                seen: Palette::new(lens!(Trip => seen), countries)
                    .renderer(CountryNames)
                    .sorted_by_label(),
            }),
        })
    }
}

/// The values of the options of the `<select>` at `path`, in their order.
fn values(tester: &Tester, path: &str) -> Vec<String> {
    let html = tester.element(path).expect("the field is there").html().to_owned();
    html.split("<option value=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().expect("its end").to_owned())
        .collect()
}

#[tokio::test]
async fn the_choices_go_in_the_order_of_their_labels() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .texts(texts)
        .mount::<TripPage>("/")
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<TripPage>(()).await;

    // Åland Islands, Germany, Spain, United States; the groups in the order they are given in.
    assert_eq!(values(&tester, "form:from"), ["US", "AX", "DE", "ES"]);
    assert_eq!(values(&tester, "form:to"), ["AX", "DE", "ES", "US"]);
    assert_eq!(values(&tester, "form:seen"), ["AX", "DE", "ES", "US"]);
}
