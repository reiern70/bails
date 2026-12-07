//! The index of the examples (#222), at `bails.<domain>`: a top bar with the theme and the look a visitor chooses for
//! the index and every example, a hero, and the examples by category, each with a preview.
//!
//! It is a plain page, not an application of Bails: it makes no session, and keeps nothing about its visitors but
//! the theme and the look they chose, in the cookie [`site_bar::COOKIE`], and the language, in
//! [`site_bar::LANGUAGE_COOKIE`] (#224), which the examples read too. Its texts are in `texts/`, in English, Spanish,
//! French and German, read with Fluent, with the labels of the themes and the looks of Antilia Widgets. Its language
//! is the one the cookie keeps, when it is one of [`site_bar::LANGUAGES`] exactly; else the one the request's
//! `Accept-Language` asks for, of those; else English.
//!
//! - Its links lead to the examples under the domain the site was configured with, never one a request brings.
//! - Its Content Security Policy allows nothing but its own style sheets, images and one script, which only makes
//!   choices apply as they are made and shows the preview of the example pointed at. Without it the page works:
//!   the form's button applies the choices, and the preview shows the first example.
//! - A choice is a `POST` to `/choose`, so a link or a prefetch cannot make it, answered with a redirect to `/`,
//!   never to an address the request names. One from another site is refused ([`from_the_site`]).
//! - The values a choice keeps are each one of a fixed list, checked when they are posted and when they are read.

use std::fmt::Write as _;
use std::sync::OnceLock;

use antilia_widgets::Theme;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use bails::asset::Asset;
use fluent_bundle::FluentResource;
use fluent_bundle::concurrent::FluentBundle;
use http::header::{
    ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_LANGUAGE, CONTENT_TYPE, LOCATION, ORIGIN, SET_COOKIE, VARY,
    X_CONTENT_TYPE_OPTIONS,
};
use http::{HeaderMap, HeaderValue, StatusCode};
use site_bar::{COOKIE, LANGUAGES, SiteIndex, SiteLook, language_named};

use crate::{Category, EXAMPLES, text};

/// The index's style sheet.
static SITE_CSS: Asset = Asset::new("site/site.css", "text/css; charset=utf-8", include_bytes!("site.css"));

/// The index's one script.
static SITE_JS: Asset = Asset::new(
    "site/site.js",
    "text/javascript; charset=utf-8",
    include_bytes!("site.js"),
);

/// Bails' mark, for the top bar.
static LOGO: Asset = Asset::new(
    "site/bails-icon.svg",
    "image/svg+xml",
    include_bytes!("../../../docs/logo/bails-icon.svg"),
);

/// The page's Content Security Policy: its own style sheets, images and script, and nothing else; its forms post to
/// itself alone, it is in no other page's frame, and it has no `<base>`. The themes' style sheet draws some of its
/// images in `data:` URLs.
pub const POLICY: &str = "default-src 'none'; style-src 'self'; img-src 'self' data:; script-src 'self'; \
                          form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

/// A preview of each example: its page in a light theme and in a dark one, as WebP images.
macro_rules! previews {
    ($($name:literal),* $(,)?) => {
        [$((
            $name,
            Asset::new(
                concat!("site/previews/", $name, "-light.webp"),
                "image/webp",
                include_bytes!(concat!("../previews/", $name, "-light.webp")),
            ),
            Asset::new(
                concat!("site/previews/", $name, "-dark.webp"),
                "image/webp",
                include_bytes!(concat!("../previews/", $name, "-dark.webp")),
            ),
        )),*]
    };
}

/// The previews of the examples, by name: light, then dark.
static PREVIEWS: [(&str, Asset, Asset); EXAMPLES.len()] = previews!(
    "crud",
    "people",
    "guestbook",
    "booking",
    "coupons",
    "album",
    "claims",
    "contacts",
    "account",
    "notes",
    "themes",
    "counter",
    "tasks",
);

/// The index's router: its page, the choice of a theme and a look, its own assets, the logo, the favicon's files and
/// the robots' file.
pub fn router(site: SiteIndex) -> Router {
    let mut assets: Vec<&'static Asset> = vec![&SITE_CSS, &SITE_JS, &LOGO];
    assets.extend(Theme::styles());
    assets.extend(PREVIEWS.iter().flat_map(|(_, light, dark)| [light, dark]));
    let own = Router::new()
        .route("/", get(page))
        .route("/choose", post(choose))
        .with_state(site);
    let mut router = favicon::routes()
        .merge(own)
        .route("/robots.txt", get(|| async { text("User-agent: *\nDisallow:\n") }));
    for asset in assets {
        router = router.route(asset.url(), get(move || async move { hashed(asset) }));
    }
    router.fallback(|| async { (StatusCode::NOT_FOUND, text("Not found.\n")) })
}

/// An asset whose URL holds the hash of its content: kept by browsers for a year, as Bails keeps its own.
fn hashed(asset: &'static Asset) -> Response {
    (
        [
            (CONTENT_TYPE, HeaderValue::from_static(asset.content_type())),
            (
                CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        ],
        asset.bytes(),
    )
        .into_response()
}

/// The page, in the theme and the look the request's cookie names, or the default ones, and in its language
/// ([`language`]).
async fn page(State(site): State<SiteIndex>, request: Request) -> Response {
    let chosen = SiteLook::read(bails::cookie::value(request.headers(), COOKIE));
    let language = language(&site, request.headers());
    let mut response = (
        [
            (CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        written(&site, &chosen, language),
    )
        .into_response();
    let headers = response.headers_mut();
    headers.insert("content-security-policy", HeaderValue::from_static(POLICY));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(CONTENT_LANGUAGE, HeaderValue::from_static(language));
    headers.insert(VARY, HeaderValue::from_static("Accept-Language, Cookie"));
    response
}

/// The language of the index for the request of `headers`, one of [`LANGUAGES`]: the one its language cookie keeps,
/// when it is one of them exactly; else the one its `Accept-Language` asks for, `es` for `es-PA` too; else English.
pub fn language(site: &SiteIndex, headers: &HeaderMap) -> &'static str {
    let languages = negotiator();
    let chosen = site
        .language_cookie()
        .read(headers, languages.languages())
        .unwrap_or_else(|| {
            let accepted = headers
                .get(ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default();
            languages.negotiate(accepted)
        });
    language_named(&chosen.to_string()).unwrap_or(LANGUAGES[0].0)
}

/// The languages of the index, with no texts of their own: what finds the one a request asks for, as Bails finds an
/// application's.
fn negotiator() -> &'static bails::Texts {
    static LANGUAGES_SPOKEN: OnceLock<bails::Texts> = OnceLock::new();
    LANGUAGES_SPOKEN.get_or_init(|| {
        LANGUAGES
            .iter()
            .fold(bails::Texts::builder(), |builder, (code, _)| builder.add(code, ""))
            .default_language(LANGUAGES[0].0)
            .build()
            .expect("the index's languages are languages")
    })
}

/// Whether a choice posted with `headers` comes from the site, which `POST /choose` asks before it keeps anything: when
/// the browser says it does, with `Sec-Fetch-Site: same-origin` or `same-site`; when its `Origin` is the index's or
/// one of its examples', at the domain the site was configured with; or when it says neither, as an older browser
/// may. A page of another site cannot make a visitor's browser choose for them.
pub fn from_the_site(site: &SiteIndex, headers: &HeaderMap) -> bool {
    let fetch_site = headers.get("sec-fetch-site").map(|value| value.as_bytes());
    let origin = headers.get(ORIGIN).map(|value| value.as_bytes());
    if matches!(fetch_site, Some(b"same-origin" | b"same-site")) {
        return true;
    }
    if origin.is_some_and(|origin| is_the_sites(site, origin)) {
        return true;
    }
    fetch_site.is_none() && origin.is_none()
}

/// Whether `origin`, an `Origin` header's value, is the index's, `https://bails.example.com`, or one of its examples',
/// `https://crud.bails.example.com`, over HTTPS or HTTP, at the domain the site was configured with.
fn is_the_sites(site: &SiteIndex, origin: &[u8]) -> bool {
    let Ok(origin) = std::str::from_utf8(origin) else {
        return false;
    };
    let Some(host) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    host == site.domain()
        || EXAMPLES.iter().any(|(name, _, _)| {
            host.strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|rest| rest == site.domain())
        })
}

/// Keeps what the form posted, each in its cookie: the theme and the look, when both are among those offered; the
/// language, when it is one of [`LANGUAGES`]. Then sends the browser back to the index: a fixed `/`, never an address
/// the request names. Anything else changes nothing; a choice from another site ([`from_the_site`]) is refused.
async fn choose(State(site): State<SiteIndex>, headers: HeaderMap, body: Bytes) -> Response {
    if !from_the_site(&site, &headers) {
        return (
            StatusCode::FORBIDDEN,
            [(CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            text("A choice comes from the site's own pages.\n"),
        )
            .into_response();
    }
    let mut theme = None;
    let mut look = None;
    let mut lang = None;
    for (name, value) in form_urlencoded::parse(&body) {
        match &*name {
            "theme" if theme.is_none() => theme = Some(value.into_owned()),
            "look" if look.is_none() => look = Some(value.into_owned()),
            "lang" if lang.is_none() => lang = Some(value.into_owned()),
            _ => {}
        }
    }
    let chosen = theme
        .zip(look)
        .and_then(|(theme, look)| SiteLook::parse(&format!("{theme}.{look}")));
    let mut response = (StatusCode::SEE_OTHER, [(LOCATION, HeaderValue::from_static("/"))]).into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let cookies = [
        chosen.map(|chosen| site.set_cookie(&chosen)),
        lang.and_then(|lang| site.set_language_cookie(&lang)),
    ];
    for cookie in cookies.into_iter().flatten() {
        if let Ok(cookie) = HeaderValue::from_str(&cookie) {
            headers.append(SET_COOKIE, cookie);
        }
    }
    response
}

/// The page written for `site`, in `chosen`, in `language`, one of [`LANGUAGES`].
pub fn written(site: &SiteIndex, chosen: &SiteLook, language: &str) -> String {
    let texts = texts(language);
    let fill = |key: &str| -> String {
        if let Some(key) = key.strip_prefix("t:") {
            return escaped(&texts.text(key));
        }
        match key {
            "lang" => escaped(language),
            "language-options" => options_of_languages(language),
            "html-class" => escaped(&chosen.theme.classes()),
            "html-scheme" => match chosen.theme.is_dark() {
                Some(true) => " data-scheme=\"dark\"".into(),
                Some(false) => " data-scheme=\"light\"".into(),
                None => String::new(),
            },
            "color-scheme" => match chosen.theme.is_dark() {
                Some(true) => "dark".into(),
                Some(false) => "light".into(),
                None => "light dark".into(),
            },
            "themes-css" => Theme::styles()[0].url().into(),
            // The colors of the browser's theme, every visitor's until they choose one (#397).
            "browser-css" => Theme::styles()[1].url().into(),
            "site-css" => SITE_CSS.url().into(),
            "site-js" => SITE_JS.url().into(),
            "logo" => LOGO.url().into(),
            "theme-options" => options(SiteLook::themes().iter().map(|theme| {
                (
                    theme.name().to_owned(),
                    texts.text(&theme.label_key()),
                    *theme == chosen.theme,
                )
            })),
            "look-options" => options(
                SiteLook::looks()
                    .iter()
                    .map(|look| (look.name(), texts.text(&look.label_key()), *look == chosen.look)),
            ),
            "count-examples" => EXAMPLES.len().to_string(),
            "count-themes" => SiteLook::themes().len().to_string(),
            "count-looks" => SiteLook::looks().len().to_string(),
            "count-stores" => "5".into(),
            "categories" => categories(site, texts),
            "preview" => preview(texts),
            _ => unreachable!("the index's template has no `{key}`"),
        }
    };
    let template = include_str!("index.html");
    let mut page = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let end = rest[start..].find("}}").expect("each {{ of the template ends") + start;
        page.push_str(&rest[..start]);
        page.push_str(&fill(&rest[start + 2..end]));
        rest = &rest[end + 2..];
    }
    page.push_str(rest);
    page
}

/// The `<option>`s of a choice: each value, its label, and whether it is the one chosen.
fn options(choices: impl Iterator<Item = (String, String, bool)>) -> String {
    let mut written = String::new();
    for (value, label, selected) in choices {
        let selected = if selected { " selected" } else { "" };
        let _ = write!(
            written,
            "<option value=\"{}\"{selected}>{}</option>",
            escaped(&value),
            escaped(&label)
        );
    }
    written
}

/// The `<option>`s of the languages, each by its name in itself, `language` selected.
fn options_of_languages(language: &str) -> String {
    let mut written = String::new();
    for (code, name) in LANGUAGES {
        let selected = if code == language { " selected" } else { "" };
        let _ = write!(
            written,
            "<option value=\"{code}\" lang=\"{code}\"{selected}>{}</option>",
            escaped(name)
        );
    }
    written
}

/// The examples by category, each a link to its host under the site's domain, with what it shows, the tags of its
/// widgets and features (#397), and its preview's shots for the script. Its name reads as a link, with an arrow that
/// screen readers skip.
fn categories(site: &SiteIndex, texts: &Texts) -> String {
    let mut written = String::new();
    for category in Category::ALL {
        let key = category.key();
        let _ = write!(
            written,
            "<section class=\"index-group index-group-{key}\">\n<h3 class=\"index-category\">{}</h3>\n\
             <ul class=\"index-list\">\n",
            escaped(&texts.text(&format!("category-{key}")))
        );
        for (name, _, features) in EXAMPLES.iter().filter(|(_, of, _)| *of == category) {
            let (light, dark) = shots(name);
            let previewed = if *name == EXAMPLES[0].0 { " index-previewed" } else { "" };
            let mut tags = String::new();
            for feature in *features {
                let _ = write!(
                    tags,
                    " <span class=\"index-tag\">{}</span>",
                    escaped(&texts.text(&format!("feature-{}", feature.key())))
                );
            }
            let _ = writeln!(
                written,
                "<li><a class=\"index-link{previewed}\" href=\"{}\" data-light=\"{light}\" data-dark=\"{dark}\">\
                 <span class=\"index-head\"><span class=\"index-name\">{name}</span>\
                 <span class=\"index-arrow\" aria-hidden=\"true\">&rarr;</span></span> \
                 <span class=\"index-what\">{}</span> \
                 <span class=\"index-tags\"><span class=\"visually-hidden\">{}</span>{tags}</span></a></li>",
                escaped(&site.example_url(name)),
                escaped(&texts.text(&format!("example-{name}"))),
                escaped(&texts.text("shows"))
            );
        }
        written.push_str("</ul>\n</section>\n");
    }
    written
}

/// The preview, of the first example until the script shows another: its shots, light and dark, of which the theme
/// shows one, its name and what it shows.
fn preview(texts: &Texts) -> String {
    let name = EXAMPLES[0].0;
    let (light, dark) = shots(name);
    format!(
        "<img class=\"shot-light\" src=\"{light}\" alt=\"\" width=\"800\" height=\"500\">\n\
         <img class=\"shot-dark\" src=\"{dark}\" alt=\"\" width=\"800\" height=\"500\">\n\
         <p class=\"index-preview-name\">{name}</p>\n<p class=\"index-preview-what\">{}</p>\n",
        escaped(&texts.text(&format!("example-{name}")))
    )
}

/// The URLs of the shots of the example `name`, light and dark.
fn shots(name: &str) -> (&'static str, &'static str) {
    let (_, light, dark) = PREVIEWS
        .iter()
        .find(|(of, _, _)| *of == name)
        .expect("each example has its previews");
    (light.url(), dark.url())
}

/// `text`, escaped for HTML's text and attribute values.
fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            c => escaped.push(c),
        }
    }
    escaped
}

/// The index's texts in one language: its own, and the labels of Antilia Widgets' themes and looks.
pub struct Texts(FluentBundle<FluentResource>);

impl Texts {
    /// The text `key`; a missing one is a mistake of the code, which the tests find.
    pub fn text(&self, key: &str) -> String {
        let message = self
            .0
            .get_message(key)
            .and_then(|message| message.value())
            .unwrap_or_else(|| panic!("the index has no text `{key}`"));
        let mut errors = Vec::new();
        let text = self.0.format_pattern(message, None, &mut errors);
        assert!(errors.is_empty(), "the text `{key}` is malformed: {errors:?}");
        text.into_owned()
    }
}

/// The index's own texts and the widgets', by language, in the order of [`LANGUAGES`].
const SOURCES: [(&str, &str, &str); 4] = [
    (
        "en",
        include_str!("../texts/en.ftl"),
        include_str!("../../../crates/antilia-widgets/texts/en.ftl"),
    ),
    (
        "es",
        include_str!("../texts/es.ftl"),
        include_str!("../../../crates/antilia-widgets/texts/es.ftl"),
    ),
    (
        "fr",
        include_str!("../texts/fr.ftl"),
        include_str!("../../../crates/antilia-widgets/texts/fr.ftl"),
    ),
    (
        "de",
        include_str!("../texts/de.ftl"),
        include_str!("../../../crates/antilia-widgets/texts/de.ftl"),
    ),
];

/// The index's texts in `language`, one of [`LANGUAGES`], read once; English for any other.
pub fn texts(language: &str) -> &'static Texts {
    static TEXTS: OnceLock<Vec<(&'static str, Texts)>> = OnceLock::new();
    let all = TEXTS.get_or_init(|| {
        SOURCES
            .iter()
            .map(|(code, own, widgets)| {
                let mut bundle = FluentBundle::new_concurrent(vec![code.parse().expect("a language")]);
                bundle.set_use_isolating(false);
                for ftl in [own, widgets] {
                    let resource = FluentResource::try_new((*ftl).to_owned()).expect("the index's texts read");
                    bundle.add_resource(resource).expect("no text is given twice");
                }
                (*code, Texts(bundle))
            })
            .collect()
    });
    all.iter()
        .find(|(code, _)| *code == language)
        .map_or(&all[0].1, |(_, texts)| texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_of_the_index_is_there_in_every_language() {
        let site = SiteIndex::new("bails.example.com").unwrap();
        for (language, _) in LANGUAGES {
            for theme in SiteLook::themes() {
                for look in SiteLook::looks() {
                    let page = written(
                        &site,
                        &SiteLook {
                            theme: theme.clone(),
                            look,
                        },
                        language,
                    );
                    assert!(!page.contains("{{"), "{page}");
                }
            }
        }
        assert_eq!(SOURCES.map(|(code, _, _)| code), LANGUAGES.map(|(code, _)| code));
    }

    #[test]
    fn the_index_has_the_same_texts_in_every_language() {
        let keys = |ftl: &str| -> Vec<String> {
            ftl.lines()
                .filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase()))
                .map(|line| line.split('=').next().unwrap().trim().to_owned())
                .collect()
        };
        let english = keys(SOURCES[0].1);
        for (language, own, _) in SOURCES {
            assert_eq!(keys(own), english, "{language}");
        }
    }

    #[test]
    fn text_is_escaped() {
        assert_eq!(
            escaped("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
    }
}
