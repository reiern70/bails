//! The bar on top of every example (#222): the theme and the look the cookie names, on the page's `<html>`, with their
//! style sheets, and the look of the widgets' parts the server writes (#301); a choice keeps the cookie and loads the
//! page anew; a page that keeps its own theme and look keeps them. And the choice of a language (#224), kept in a
//! cookie of its own on the site's domain.

use antilia_widgets::{Look, Theme};
use bails::{
    App, AppBuilder, Component, Label, Markup, Mode, Page, PageContext, RenderContext, Result, Template, Texts, lens,
    template,
};
use bails_test::{HOST_NAME, Tester};
use frameworks::{BOOTSTRAP, DAISYUI};
use http::StatusCode;
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};
use site_bar::{
    BAR_CSS, COOKIE, LANGUAGE_COOKIE, LANGUAGES, SiteBar, SiteBarExt, SiteBarTextsExt, SiteIndex, SiteLook,
};

#[template("templates/plain.html")]
struct PlainView;

#[template("templates/kept.html")]
struct KeptView;

#[template("templates/around.html")]
struct AroundView;

/// Shows the look of the parts a widget there would write ([`Look::around`]).
struct AroundLook;

impl<S> Component<S> for AroundLook {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let look = Look::around(cx).name();
        cx.open_tag(markup);
        cx.out().text(&look);
        cx.close_tag(markup);
        Ok(())
    }
}

struct AroundPage;

impl Page for AroundPage {
    type Params = ();
    type State = Plain;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Plain> {
        Ok(Plain)
    }

    fn build(_plain: &Plain) -> Box<dyn Component<Plain>> {
        Box::new(AroundView {
            site_bar: SiteBar::new(),
            around: AroundLook,
        })
    }
}

/// A page that keeps nothing of its own.
#[derive(Default, Serialize, Deserialize)]
struct Plain;

struct PlainPage;

impl Page for PlainPage {
    type Params = ();
    type State = Plain;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Plain> {
        Ok(Plain)
    }

    fn build(_plain: &Plain) -> Box<dyn Component<Plain>> {
        Box::new(PlainView {
            site_bar: SiteBar::new(),
        })
    }
}

/// A page with its own choice of a theme and a look, which starts in the cookie's.
#[derive(Default, Serialize, Deserialize)]
struct Kept {
    theme: Theme,
    look: Look,
}

struct KeptPage;

impl Page for KeptPage {
    type Params = ();
    type State = Kept;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Kept> {
        let chosen = SiteLook::of(cx);
        Ok(Kept {
            theme: chosen.theme,
            look: chosen.look,
        })
    }

    fn build(_kept: &Kept) -> Box<dyn Component<Kept>> {
        Box::new(KeptView {
            site_bar: SiteBar::new().keeps(lens!(Kept => theme), lens!(Kept => look)),
            shown: Label::new(|kept: &Kept| format!("{} {}", kept.theme.name(), kept.look.name())),
        })
    }
}

fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<PlainPage>("/")
        .mount::<KeptPage>("/kept")
        .mount::<AroundPage>("/around")
        .mode(mode)
        .site_bar()
}

/// The site's application of an example, with the index at the tester's host, `bails.test`.
fn on_the_site() -> Tester {
    let index = SiteIndex::new(HOST_NAME).unwrap();
    Tester::new(builder(Mode::Development).cookie_domain(HOST_NAME).build()).with_extension(index)
}

/// The URLs of the style sheets of the page's head, in order.
fn sheets(tester: &Tester) -> Vec<String> {
    tester
        .head()
        .iter()
        .filter(|item| !item.is_script())
        .map(|item| item.key().into_owned())
        .collect()
}

#[tokio::test]
async fn without_a_cookie_the_page_is_in_the_browsers_theme_and_antilias_look() {
    let mut tester = Tester::new(builder(Mode::Development).build());
    tester.start::<PlainPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains(
        "<html data-antilia-look=\"antilia\" class=\"page antilia-theme antilia-theme-browser antilia-look-antilia\">",
    );
    tester.assert_not_contains("data-bs-theme");
    tester.assert_contains("class=\"site-bar\"");
    tester.assert_contains("<option value=\"browser\" selected>");
    tester.assert_contains("<option value=\"antilia\" selected>");
    // Outside the site, no link to its index.
    tester.assert_not_contains("site-bar-index");
    let sheets = sheets(&tester);
    for theme in Theme::styles() {
        assert!(sheets.contains(&theme.url().to_owned()), "{sheets:?}");
    }
    assert!(sheets.contains(&BAR_CSS.url().to_owned()), "{sheets:?}");
    assert!(!sheets.contains(&BOOTSTRAP.url().to_owned()), "{sheets:?}");
    assert!(!sheets.contains(&DAISYUI.url().to_owned()), "{sheets:?}");
}

#[tokio::test]
async fn the_cookie_names_the_theme_and_the_look_and_the_frameworks_sheets_come_first() {
    let mut tester = on_the_site();
    tester.set_cookie(COOKIE, "dark.bootstrap");
    tester.start::<PlainPage>(()).await;
    tester.assert_contains(
        "<html data-antilia-look=\"bootstrap\" data-bs-theme=\"dark\" class=\"page antilia-theme antilia-theme-dark \
         antilia-look-bootstrap\">",
    );
    tester.assert_contains("<option value=\"dark\" selected>");
    tester.assert_contains("<option value=\"bootstrap\" selected>");
    tester.assert_contains("class=\"site-bar-index\" href=\"//bails.test/\"");
    let sheets = sheets(&tester);
    assert_eq!(sheets.first(), Some(&BOOTSTRAP.url().to_owned()), "{sheets:?}");
    for look in Look::BOOTSTRAP.styles() {
        assert!(sheets.contains(&look.url().to_owned()), "{sheets:?}");
    }

    // A value that names none of those offered is the default.
    for value in [
        "dark",
        "dark.x",
        "x.bootstrap",
        "Dark.bootstrap",
        "dark.bootstrap.daisyui",
    ] {
        tester.set_cookie(COOKIE, value);
        tester.start::<PlainPage>(()).await;
        tester.assert_contains("antilia-theme-browser antilia-look-antilia\">");
        tester.assert_not_contains("antilia-theme-dark");
    }
}

#[tokio::test]
async fn a_choice_keeps_the_cookie_on_the_sites_domain_and_loads_the_page_anew() {
    let mut tester = on_the_site();
    tester.set_cookie(COOKIE, "navy.antilia");
    tester.start::<PlainPage>(()).await;
    tester.take_set_cookies();
    tester
        .fire_with("site_bar:bar:look", "change", &[("look", "daisyui")])
        .await;
    let set: Vec<String> = tester.take_set_cookies();
    assert_eq!(
        set,
        ["bails-look=navy.daisyui; Path=/; Domain=bails.test; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"]
    );
    tester.reload().await;
    tester.assert_contains("class=\"page antilia-theme antilia-theme-navy antilia-look-daisyui\"");
    assert_eq!(sheets(&tester).first(), Some(&DAISYUI.url().to_owned()));

    tester
        .fire_with("site_bar:bar:theme", "change", &[("theme", "rose")])
        .await;
    assert_eq!(tester.cookie(COOKIE), Some("rose.daisyui"));

    // A choice that is not offered changes nothing.
    for (name, value) in [
        ("theme", "x"),
        ("look", "Antilia"),
        ("theme", "rose.antilia"),
        ("look", ""),
    ] {
        tester.take_set_cookies();
        tester
            .fire_with(&format!("site_bar:bar:{name}"), "change", &[(name, value)])
            .await;
        assert!(tester.take_set_cookies().is_empty(), "{name}={value}");
        assert_eq!(tester.cookie(COOKIE), Some("rose.daisyui"));
    }
}

#[tokio::test]
async fn outside_the_site_the_cookie_is_the_hosts() {
    let mut tester = Tester::new(builder(Mode::Development).build());
    tester.start::<PlainPage>(()).await;
    tester.take_set_cookies();
    tester
        .fire_with("site_bar:bar:theme", "change", &[("theme", "green")])
        .await;
    assert_eq!(
        tester.take_set_cookies(),
        ["bails-look=green.antilia; Path=/; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"]
    );
}

#[tokio::test]
async fn a_page_that_keeps_its_own_theme_and_look_starts_in_the_cookies_and_writes_them_itself() {
    let mut tester = on_the_site();
    tester.set_cookie(COOKIE, "magenta.bootstrap");
    tester.start::<KeptPage>(()).await;
    tester.assert_text("shown", "magenta bootstrap");
    // The page writes what it keeps on its own element: the bar leaves `<html>` alone.
    tester.assert_contains("<html class=\"page\">");
    tester.assert_contains("<option value=\"magenta\" selected>");
    assert_eq!(sheets(&tester).first(), Some(&BOOTSTRAP.url().to_owned()));

    tester
        .fire_with("site_bar:bar:theme", "change", &[("theme", "dark")])
        .await;
    assert_eq!(tester.cookie(COOKIE), Some("dark.bootstrap"));
    tester.reload().await;
    tester.assert_text("shown", "dark bootstrap");
    tester.assert_contains("<option value=\"dark\" selected>");
}

#[test]
fn the_bars_template_has_its_parts() {
    // The bar's own markup is read once, at its first render; a mistake in it shows here.
    let _ = PlainView::<SiteBar<Plain>>::markup();
}

/// The site's application of an example that speaks the four languages and has the bar's texts, keeping the language
/// chosen in the site's cookie, with the index at the tester's host.
fn speaking_on_the_site() -> Tester {
    let index = SiteIndex::new(HOST_NAME).unwrap();
    let languages = LANGUAGES.map(|(code, _)| code);
    let texts = Texts::builder()
        .site_bar_texts(&languages)
        .default_language("en")
        .build()
        .unwrap();
    let app = builder(Mode::Development)
        .texts(texts)
        .language_cookie(index.language_cookie())
        .build();
    Tester::new(app).with_extension(index)
}

#[tokio::test]
async fn the_language_chosen_in_the_bar_is_kept_in_the_sites_cookie_and_the_page_loads_in_it() {
    let mut tester = speaking_on_the_site();
    tester.set_header(ACCEPT_LANGUAGE, "es");
    tester.start::<PlainPage>(()).await;
    tester
        .assert_contains("<html lang=\"es\"")
        .assert_text("site_bar:bar:theme_label", "Tema")
        .assert_contains("<option value=\"es\" lang=\"es\" selected>Español</option>")
        .assert_contains("<option value=\"de\" lang=\"de\">Deutsch</option>")
        .assert_contains("<span>Idioma</span> <select name=\"lang\">");

    tester.take_set_cookies();
    tester
        .fire_with("site_bar:bar:language", "change", &[("lang", "fr")])
        .await;
    let set = tester.take_set_cookies();
    assert!(
        set.contains(
            &"bails-lang=fr; Path=/; Domain=bails.test; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax".to_owned()
        ),
        "{set:?}"
    );
    tester.reload().await;
    tester
        .assert_contains("<html lang=\"fr\"")
        .assert_text("site_bar:bar:look_label", "Apparence")
        .assert_contains("<option value=\"fr\" lang=\"fr\" selected>Français</option>");

    // A value that is not one of the languages changes nothing.
    for value in ["pt", "FR", "de-DE", "", "\"><script>"] {
        tester.take_set_cookies();
        tester
            .fire_with("site_bar:bar:language", "change", &[("lang", value)])
            .await;
        assert!(tester.take_set_cookies().is_empty(), "{value}");
        assert_eq!(tester.cookie(LANGUAGE_COOKIE), Some("fr"), "{value}");
    }
}

#[tokio::test]
async fn the_language_another_host_of_the_site_chose_is_the_pages() {
    let mut tester = speaking_on_the_site();
    tester.set_header(ACCEPT_LANGUAGE, "en");
    tester.set_cookie(LANGUAGE_COOKIE, "de");
    tester.start::<PlainPage>(()).await;
    tester
        .assert_contains("<html lang=\"de\"")
        .assert_text("site_bar:bar:theme_label", "Design")
        .assert_contains("<option value=\"de\" lang=\"de\" selected>Deutsch</option>");
}

#[tokio::test]
async fn an_application_without_the_bars_texts_offers_no_language() {
    let mut tester = Tester::new(builder(Mode::Development).build());
    tester.start::<PlainPage>(()).await;
    tester.assert_not_contains("name=\"lang\"");
    tester.assert_text("site_bar:bar:language", "");
}

#[tokio::test]
async fn the_widgets_the_server_writes_take_the_cookies_look_and_antilias_for_any_other_value() {
    for (value, look) in [
        ("dark.bootstrap", "bootstrap"),
        ("navy.daisyui", "daisyui"),
        ("browser.antilia", "antilia"),
    ] {
        let mut tester = on_the_site();
        tester.set_cookie(COOKIE, value);
        tester.start::<AroundPage>(()).await;
        tester.assert_status(StatusCode::OK).assert_text("around", look);
    }
    let mut tester = on_the_site();
    tester.start::<AroundPage>(()).await;
    tester.assert_text("around", "antilia");

    // Only a value of the fixed lists names a look: anything else a request brings is Antilia's, and written nowhere.
    for forged in [
        "dark.Bootstrap",
        "bootstrap",
        "dark.bootstrap color:antilia",
        "dark.bootstrap.daisyui",
        "navy.daisyui\"><script>alert(1)</script>",
        "dark.%64aisyui",
        "",
    ] {
        let mut tester = on_the_site();
        tester.set_header(http::header::COOKIE, &format!("{COOKIE}={forged}"));
        tester.start::<AroundPage>(()).await;
        tester.assert_status(StatusCode::OK).assert_text("around", "antilia");
        tester.assert_not_contains("<script>alert");
    }
}
