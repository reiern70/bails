//! The notice a page shows when the browser runs no JavaScript (#835), with [`AppBuilder::noscript_notice`](super::AppBuilder::noscript_notice).

use std::sync::LazyLock;

use crate::text::Scope;
use crate::{ComponentPath, HtmlWriter, Language, Texts};

/// The key of the notice's text, in the application's texts and in Bails' own.
pub(crate) const NOSCRIPT_KEY: &str = "bails-noscript";

/// The `id` of the notice's `<noscript>`, which no component's can be, as a path segment has no `~`. An Ajax update of
/// a `<body>` that is a component brings no notice: the client's morph takes out an old child whose id the update
/// lacks, so the notice does not stand in the place of the body's first child, and the body's elements are kept.
const NOSCRIPT_ID: &str = "bails~noscript";

/// Bails' own notice in each language it is written in, English first.
const TEXTS: &[(&str, &str)] = &[
    ("en", include_str!("../../texts/noscript/en.ftl")),
    ("de", include_str!("../../texts/noscript/de.ftl")),
    ("es", include_str!("../../texts/noscript/es.ftl")),
    ("fr", include_str!("../../texts/noscript/fr.ftl")),
];

static DEFAULTS: LazyLock<Texts> = LazyLock::new(|| {
    TEXTS
        .iter()
        .fold(Texts::builder(), |builder, (language, ftl)| builder.add(language, *ftl))
        .default_language("en")
        .build()
        .expect("the notices are valid Fluent")
});

/// The `<noscript>` the page's `<body>` starts with, in `language`: the application's text, else Bails' own in that
/// language or in English.
pub(crate) fn notice(texts: &Texts, language: &Language) -> String {
    let find = |texts: &Texts, language: &Language| {
        texts
            .try_find(
                language,
                language,
                &Scope::default(),
                &ComponentPath::root(),
                NOSCRIPT_KEY,
                None,
            )
            .ok()
            .flatten()
    };
    let text = find(texts, language)
        .or_else(|| find(&DEFAULTS, &DEFAULTS.speaks(language).unwrap_or_default()))
        .unwrap_or_default();
    let mut html = HtmlWriter::new();
    html.markup("<noscript");
    html.attribute("id", NOSCRIPT_ID);
    html.markup("><p class=\"bails-noscript\" role=\"alert\">");
    html.text(&text);
    html.markup("</p></noscript>");
    html.into_string()
}

/// `html` with `notice` right after its `<body>`'s start tag, else after its head's end tag; as it was without either.
/// The body is looked for after the head, whose scripts and comments may write `<body>`.
pub(crate) fn with_notice(mut html: String, notice: &str) -> String {
    let head = head_end(&html);
    if let Some(at) = body_start_end(&html, head.unwrap_or(0)).or(head) {
        html.insert_str(at, notice);
    }
    html
}

/// Where the first `<body>` start tag of `html` from `from` on ends, past its `>`; quoted attribute values may hold a
/// `>`.
fn body_start_end(html: &str, mut from: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    while let Some(found) = html[from..].find('<') {
        let at = from + found;
        from = at + 1;
        let name_end = at + "<body".len();
        if !bytes
            .get(at..name_end)
            .is_some_and(|tag| tag.eq_ignore_ascii_case(b"<body"))
        {
            continue;
        }
        if !bytes
            .get(name_end)
            .is_some_and(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/')
        {
            continue;
        }
        let mut quote = None;
        for (offset, c) in bytes[name_end..].iter().enumerate() {
            match (quote, c) {
                (None, b'"' | b'\'') => quote = Some(*c),
                (Some(open), _) if open == *c => quote = None,
                (None, b'>') => return Some(name_end + offset + 1),
                _ => {}
            }
        }
        return None;
    }
    None
}

/// Where the first `</head>` of `html` ends, past its `>`.
fn head_end(html: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut from = 0;
    while let Some(found) = html[from..].find('<') {
        let at = from + found;
        from = at + 1;
        if bytes
            .get(at..at + "</head>".len())
            .is_some_and(|tag| tag.eq_ignore_ascii_case(b"</head>"))
        {
            return Some(at + "</head>".len());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_goes_right_after_the_body_start_tag() {
        let html = "<html><head></head><BODY class=\"a>b\" data-x='>'><main></main></BODY></html>".to_owned();

        assert_eq!(
            with_notice(html, "<noscript>n</noscript>"),
            "<html><head></head><BODY class=\"a>b\" data-x='>'><noscript>n</noscript><main></main></BODY></html>"
        );
    }

    #[test]
    fn without_a_body_the_notice_follows_the_head() {
        assert_eq!(
            with_notice("<html><head></HEAD><p>x</p></html>".to_owned(), "N"),
            "<html><head></HEAD>N<p>x</p></html>"
        );
        assert_eq!(with_notice("<p>x</p>".to_owned(), "N"), "<p>x</p>");
        assert_eq!(
            with_notice("<html><bodyguard></bodyguard><body></body></html>".to_owned(), "N"),
            "<html><bodyguard></bodyguard><body>N</body></html>"
        );
        assert_eq!(
            with_notice("<html><head><!-- <body> --></head><body></body></html>".to_owned(), "N"),
            "<html><head><!-- <body> --></head><body>N</body></html>"
        );
    }

    #[test]
    fn the_notice_is_in_the_page_language_and_the_application_may_word_it() {
        let none = Texts::default();
        let english = notice(&none, &Language::default());
        assert!(english.starts_with(
            "<noscript id=\"bails~noscript\"><p class=\"bails-noscript\" role=\"alert\">JavaScript is turned off"
        ));
        assert!(english.ends_with("</p></noscript>"));
        assert!(notice(&none, &Language::parse("es-PA").unwrap()).contains("JavaScript está desactivado"));
        assert!(notice(&none, &Language::parse("de").unwrap()).contains("JavaScript ist in Ihrem Browser"));
        assert!(notice(&none, &Language::parse("fr").unwrap()).contains("JavaScript est désactivé"));
        assert!(notice(&none, &Language::parse("ja").unwrap()).contains("JavaScript is turned off"));

        let own = Texts::builder()
            .add("en", "bails-noscript = Turn <JavaScript> on")
            .build()
            .unwrap();
        assert!(notice(&own, &Language::default()).contains(">Turn &lt;JavaScript&gt; on<"));
    }
}
