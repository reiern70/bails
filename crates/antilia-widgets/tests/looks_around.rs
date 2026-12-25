//! Where the parts of a widget the server writes take their look from (#301), shown with the notifications: the
//! widget's own `look`, else the one of the nearest component around it in a look (`LookExt::look`), else the
//! application's (`WidgetsExt::default_look`), here read from a cookie by a fixed list, else Antilia's. In a whole
//! page, without JavaScript; in an Ajax update of the widget alone; and after the look changed by Ajax, which renders
//! the component in it again with the widgets inside it (#104). Under Bootstrap's look and daisyUI's.

use antilia_widgets::{
    FieldExt, Look, LookChoice, LookExt, Notifications, Part, Theme, ThemeExt, WidgetTextsExt, WidgetsExt,
};
use bails::asset::Asset;
use bails::{
    App, AppBuilder, Component, ComponentExt, Container, Handle, Link, Mode, Page, PageContext, Result, TextField,
    Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const STYLED: Handle = Handle::new();

#[template("templates/looks_around.html")]
struct LooksView;

/// How the page starts, from its URL.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Setup {
    /// The look of the component around the notifications `styled:inside`.
    #[serde(default)]
    look: Look,
}

#[derive(Default, Serialize, Deserialize)]
struct Looks {
    look: Look,
}

struct LooksPage;

impl Page for LooksPage {
    type Params = Setup;
    type State = Looks;

    async fn init(setup: Setup, _cx: &PageContext<'_>) -> Result<Looks> {
        Ok(Looks { look: setup.look })
    }

    fn build(_looks: &Looks) -> Box<dyn Component<Looks>> {
        Box::new(LooksView {
            // In the look of the component around them.
            styled: Container::new(looks_view::Styled {
                inside: Notifications::new().feedback(),
            })
            .look(|looks: &Looks| looks.look)
            .handle(STYLED),
            // In their own, whatever is around them.
            own: Notifications::new().feedback().look(|_: &Looks| Look::DAISYUI),
            // In the application's, if it has one.
            outside: Notifications::new().feedback(),
            look: LookChoice::updating(lens!(Looks => look), Look::all(), |_: &mut Looks, cx| {
                cx.info("Look changed.");
                cx.add(&STYLED);
            }),
            greet: Link::new(|_: &mut Looks, cx| {
                cx.info("Hello.");
                cx.add_inside(&STYLED, "inside");
                cx.add_beside("own");
                cx.add_beside("outside");
            }),
        })
    }
}

/// The cookie the application of [`with_cookie`] reads its look from.
const COOKIE: &str = "look";

/// The application, without a look of its own yet.
fn builder() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mode(Mode::Development)
        .mount::<LooksPage>("/looks")
        .texts(texts)
        .widgets()
}

/// The application, without a look of its own.
fn plain() -> App {
    builder().build()
}

/// The application, whose look is the one of the cookie [`COOKIE`] the request brings, from a fixed list.
fn with_cookie() -> App {
    builder()
        .default_look(|page| match page.cookie(COOKIE) {
            Some("bootstrap") => Look::BOOTSTRAP,
            Some("daisyui") => Look::DAISYUI,
            _ => Look::ANTILIA,
        })
        .build()
}

async fn looks(app: App, look: Look, cookie: Option<&str>, javascript: bool) -> Tester {
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    if let Some(cookie) = cookie {
        tester.set_cookie(COOKIE, cookie);
    }
    tester.start::<LooksPage>(Setup { look }).await;
    tester
}

/// The look the notifications at `path` show theirs in: the one whose classes their close button and their info
/// notification have.
#[track_caller]
fn shown_in(tester: &Tester, path: &str) -> Look {
    let html = tester
        .element(path)
        .unwrap_or_else(|| panic!("no element at {path}"))
        .html()
        .to_owned();
    let html = html.split("<template").next().unwrap_or_default();
    assert!(
        html.contains("Hello.") || html.contains("Look changed."),
        "{path} shows a notification: {html}"
    );
    let looks: Vec<Look> = Look::all()
        .into_iter()
        .filter(|look| {
            html.contains(&format!("class=\"{}\"", look.classes(&[Part::NOTIFICATION_CLOSE])))
                && html.contains(&format!(
                    "class=\"{}\"",
                    look.classes(&[Part::NOTIFICATION, Part::NOTIFICATION_INFO])
                ))
        })
        .collect();
    assert_eq!(looks.len(), 1, "{path} is in one look: {looks:?} in {html}");
    looks[0]
}

#[test]
fn the_three_looks_write_the_notifications_apart() {
    let closes: Vec<String> = Look::all()
        .iter()
        .map(|look| look.classes(&[Part::NOTIFICATION_CLOSE]))
        .collect();
    assert_eq!(closes.len(), 3);
    assert!(
        closes[0] != closes[1] && closes[1] != closes[2] && closes[0] != closes[2],
        "{closes:?}"
    );
}

#[tokio::test]
async fn without_javascript_the_page_writes_each_widget_in_the_look_around_it() {
    for look in [Look::BOOTSTRAP, Look::DAISYUI] {
        let mut tester = looks(plain(), look, None, false).await;
        tester.click("greet").await;
        assert!(tester.ajax_answer().is_none(), "the page loaded anew");
        assert_eq!(
            shown_in(&tester, "styled:inside"),
            look,
            "the component around it gives its look"
        );
        assert_eq!(shown_in(&tester, "own"), Look::DAISYUI, "its own wins");
        assert_eq!(
            shown_in(&tester, "outside"),
            Look::ANTILIA,
            "nothing around it, no application's"
        );
    }
}

#[tokio::test]
async fn an_ajax_update_of_a_widget_alone_writes_it_in_the_look_around_it() {
    for look in [Look::BOOTSTRAP, Look::DAISYUI] {
        let mut tester = looks(plain(), look, None, true).await;
        tester.click("greet").await;
        tester.assert_updated("styled:inside").assert_not_updated("styled");
        assert_eq!(shown_in(&tester, "styled:inside"), look);
        assert_eq!(shown_in(&tester, "own"), Look::DAISYUI);
        assert_eq!(shown_in(&tester, "outside"), Look::ANTILIA);
    }
}

#[tokio::test]
async fn the_applications_look_from_a_cookie_is_the_one_of_widgets_with_none_around_them() {
    for (cookie, around) in [("bootstrap", Look::DAISYUI), ("daisyui", Look::BOOTSTRAP)] {
        let application = if cookie == "bootstrap" {
            Look::BOOTSTRAP
        } else {
            Look::DAISYUI
        };
        for javascript in [false, true] {
            let mut tester = looks(with_cookie(), around, Some(cookie), javascript).await;
            tester.click("greet").await;
            assert_eq!(
                shown_in(&tester, "outside"),
                application,
                "the application's, by JavaScript: {javascript}"
            );
            assert_eq!(
                shown_in(&tester, "styled:inside"),
                around,
                "the one around it wins over the application's"
            );
            assert_eq!(shown_in(&tester, "own"), Look::DAISYUI, "its own wins over both");
        }
    }
}

#[tokio::test]
async fn a_cookie_of_no_look_the_application_knows_gives_antilias() {
    for forged in [
        "Bootstrap",
        "bootstrap color:antilia",
        "bootstrap\"><script>alert(1)</script>",
        "dark.daisyui",
        "",
        "%62ootstrap",
    ] {
        let mut tester = Tester::new(with_cookie());
        tester.set_javascript(false);
        // As a request brings it, which needs not be a cookie the tester would set.
        tester.set_header(http::header::COOKIE, &format!("{COOKIE}={forged}"));
        tester.start::<LooksPage>(Setup { look: Look::BOOTSTRAP }).await;
        tester.click("greet").await;
        assert_eq!(shown_in(&tester, "outside"), Look::ANTILIA, "the cookie {forged:?}");
        assert!(
            !tester.html().contains("<script>alert"),
            "the cookie {forged:?} is written nowhere"
        );
    }
}

#[tokio::test]
async fn a_look_changed_by_ajax_renders_the_component_in_it_again_with_the_widgets_inside_in_the_new_one() {
    let mut tester = looks(plain(), Look::BOOTSTRAP, None, true).await;
    tester.click("greet").await;
    assert_eq!(shown_in(&tester, "styled:inside"), Look::BOOTSTRAP);

    tester
        .fire_with("look", "change", &[("look", "daisyui")])
        .await
        .assert_updated("styled")
        .assert_attribute("styled", "data-antilia-look", "daisyui");
    assert_eq!(shown_in(&tester, "styled:inside"), Look::DAISYUI);

    tester
        .fire_with("look", "change", &[("look", "antilia")])
        .await
        .assert_attribute("styled", "data-antilia-look", "antilia");
    assert_eq!(shown_in(&tester, "styled:inside"), Look::ANTILIA);
}

/// The style sheet that bridges the test's own look to the widgets.
static OWN_CSS: Asset = Asset::new(
    "test/look-own.css",
    "text/css; charset=utf-8",
    b".antilia-look-own .own-close { color: red; }",
);

/// A look of the test's own (#1214), with a class that HTML has to escape.
fn own_look() -> Look {
    Look::custom("own")
        .part(Part::NOTIFICATION, "own-box")
        .part(Part::NOTIFICATION_CLOSE, "own-close [&>svg]:x\"y")
        .text_field("own-input")
        .style(&OWN_CSS)
        .mode_attribute("data-theme")
        .register()
        .expect("the look registers")
}

#[template("templates/own_look.html")]
struct OwnView;

#[derive(Default, Serialize, Deserialize)]
struct Person {
    name: String,
}

struct OwnPage;

impl Page for OwnPage {
    type Params = ();
    type State = Person;

    async fn init(_: (), _cx: &PageContext<'_>) -> Result<Person> {
        Ok(Person::default())
    }

    fn build(_person: &Person) -> Box<dyn Component<Person>> {
        Box::new(OwnView {
            styled: Container::new(own_view::Styled {
                name: TextField::new(lens!(Person => name)).drawn_as_field(),
            })
            .theme(|_: &Person| Theme::DARK)
            .look(|_: &Person| own_look()),
        })
    }
}

#[tokio::test]
async fn a_look_of_the_applications_own_dresses_the_widgets_and_is_kept_by_its_name() {
    let look = own_look();
    for javascript in [false, true] {
        let mut tester = looks(plain(), look, None, javascript).await;
        tester.click("greet").await;
        tester.assert_attribute("styled", "data-antilia-look", "own");
        let inside = tester.element("styled:inside").expect("it shows").html().to_owned();
        assert!(inside.contains(" own-box"), "{inside}");
        assert!(inside.contains("own-close [&amp;&gt;svg]:x&quot;y\""), "{inside}");
        assert_eq!(shown_in(&tester, "own"), Look::DAISYUI);
        assert_eq!(shown_in(&tester, "outside"), Look::ANTILIA);
    }
}

#[tokio::test]
async fn an_element_in_a_look_of_the_applications_own_brings_its_sheet_its_color_mode_and_its_fields() {
    let app = builder().mount::<OwnPage>("/own").assets([&OWN_CSS]).build();
    let mut tester = Tester::new(app);
    tester.start::<OwnPage>(()).await;
    tester.assert_attribute("styled", "data-theme", "dark");
    assert!(tester.html().contains(OWN_CSS.url()), "{}", tester.html());
    assert!(
        tester.html().contains("class=\"antilia-input own-input\""),
        "{}",
        tester.html()
    );
}
