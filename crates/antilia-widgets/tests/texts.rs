//! The texts of the widgets (#62, #11): in English, German, Spanish and French, with the same keys in each, added to
//! the application's texts in the languages it asks for.

use antilia_widgets::{Look, Theme, WidgetTextsExt, text_languages};
use bails::{Args, ComponentPath, EventUrls, Language, Mode, RenderContext, Texts};

struct Urls;

impl EventUrls for Urls {
    fn event_url(&self, path: &ComponentPath, event: &str) -> String {
        format!("?e={path}.{event}")
    }
}

/// The text `key` with `args`, in `language`, as a component at the root of a page finds it.
fn text(texts: &Texts, language: &str, key: &str, args: &Args) -> String {
    let language = Language::parse(language).expect("a language");
    let cx = RenderContext::new(ComponentPath::root(), Mode::Development, &Urls).with_texts(texts, language);
    cx.text_with(key, args).expect("the text is there")
}

#[test]
fn the_widgets_have_the_same_texts_in_each_of_their_languages() {
    let languages: Vec<&str> = text_languages().collect();
    assert_eq!(languages, ["en", "de", "es", "fr"]);

    let texts = Texts::builder()
        .widget_texts(&languages)
        .default_language("en")
        .build()
        .expect("the texts parse, and define each message once");

    texts.check().expect("every language has the same keys");
}

#[test]
fn a_page_finds_the_texts_of_the_widgets_in_its_language() {
    let texts = Texts::builder()
        .add("en", "title = Orders")
        .add("es", "title = Pedidos")
        .widget_texts(&["en", "es"])
        .default_language("en")
        .build()
        .unwrap();
    let rows = Args::new().with("from", 1).with("to", 20).with("of", 900);

    assert_eq!(
        text(&texts, "en", "antilia-table-next", &Args::new()),
        "Go to next page"
    );
    assert_eq!(
        text(&texts, "es", "antilia-table-next", &Args::new()),
        "Ir a página siguiente"
    );
    assert_eq!(
        text(&texts, "en", "antilia-table-rows", &rows),
        "Showing 1 to 20 of 900"
    );
    assert_eq!(
        text(&texts, "es", "antilia-table-rows", &rows),
        "Mostrando de 1 a 20 de 900"
    );
    assert_eq!(
        text(&texts, "fr", "antilia-table-next", &Args::new()),
        "Go to next page",
        "French is not among the application's languages"
    );
}

#[test]
fn the_application_writes_the_texts_in_a_language_the_widgets_lack() {
    let texts = Texts::builder()
        .add("en", "title = Orders")
        .add("it", "title = Ordini")
        .widget_texts(&["en", "it"])
        .default_language("en")
        .build()
        .unwrap();

    let error = texts.check().expect_err("Italian lacks the widgets' texts");

    assert!(error.message().contains("antilia-table-next"), "{error}");
}

#[test]
fn every_theme_has_its_label_in_each_language() {
    let languages: Vec<&str> = text_languages().collect();
    let texts = Texts::builder()
        .widget_texts(&languages)
        .default_language("en")
        .build()
        .expect("the texts parse");

    for (language, dark, choice) in [
        ("en", "Dark", "Theme"),
        ("de", "Dunkel", "Design"),
        ("es", "Oscuro", "Tema"),
        ("fr", "Sombre", "Thème"),
    ] {
        assert_eq!(text(&texts, language, "antilia-theme-dark", &Args::new()), dark);
        assert_eq!(text(&texts, language, "antilia-theme-choice", &Args::new()), choice);
        for theme in Theme::all() {
            assert!(!text(&texts, language, &theme.label_key(), &Args::new()).is_empty());
        }
    }
}

#[test]
fn every_look_has_its_label_in_each_language() {
    let languages: Vec<&str> = text_languages().collect();
    let texts = Texts::builder()
        .widget_texts(&languages)
        .default_language("en")
        .build()
        .expect("the texts parse");

    for (language, choice) in [
        ("en", "Look"),
        ("de", "Darstellung"),
        ("es", "Estilo"),
        ("fr", "Apparence"),
    ] {
        assert_eq!(text(&texts, language, "antilia-look-choice", &Args::new()), choice);
        assert_eq!(text(&texts, language, "antilia-look-daisyui", &Args::new()), "daisyUI");
        for look in Look::all() {
            assert!(!text(&texts, language, &look.label_key(), &Args::new()).is_empty());
        }
    }
}
