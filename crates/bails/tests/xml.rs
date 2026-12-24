//! Templates of XML (#1591): a feed, a site map or an image, which a resource answers with.

use bails::{
    Answer, App, AppBuilder, Component, ComponentExt, EventContext, Label, Language, Link, ListView, Mode, Page,
    PageContext, PageLink, Resource, ResourceContext, Result, Texts, TrustedHtml, TrustedLabel, template,
};
use bails_test::Tester;
use http::StatusCode;
use http::header::CONTENT_TYPE;

#[template("templates/xml_feed.xml")]
struct Feed;

#[template("templates/xml_layout.xml")]
struct Layout;

#[template("templates/xml_sitemap.xml")]
struct Sitemap;

#[template("templates/xml_part.xml")]
struct Part;

#[template("templates/xml_declared.xml")]
struct Declared;

#[template("templates/xml_html_part.html")]
struct HtmlPart;

#[template("templates/xml_icon.svg")]
struct Icon;

#[template("templates/xml_page.html")]
struct Slot;

struct Home;

impl Page for Home {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok("a < b".into())
    }

    fn build(_state: &String) -> Box<dyn Component<String>> {
        Box::new(Slot {
            slot: Icon { text: text() },
        })
    }
}

/// A page that renders a template of XML, which it cannot.
struct Wrong;

impl Page for Wrong {
    type Params = ();
    type State = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<String> {
        Ok(String::new())
    }

    fn build(_state: &String) -> Box<dyn Component<String>> {
        Box::new(Slot {
            slot: Part { text: text() },
        })
    }
}

struct News {
    site: String,
    about: Option<String>,
    items: Vec<String>,
}

struct FeedXml;

impl Resource for FeedXml {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let news = News {
            site: cx.full_url(&cx.url_of::<Home>(&())?),
            about: None,
            items: vec!["Tom & \"Jerry\"".into(), "<b>\u{1}".into()],
        };
        cx.xml("application/rss+xml; charset=utf-8", &feed(), &news)
    }
}

struct AsHtml;

impl Resource for AsHtml {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.xml("text/html", &Icon { text: text() }, &String::new())
    }
}

fn feed() -> impl Component<News> {
    Feed {
        site: Label::new(|news: &News| news.site.clone()),
        page: PageLink::to::<Home>(|_: &News| ()),
        about: Label::new(|news: &News| news.about.clone().unwrap_or_default())
            .visible_when(|news: &News| news.about.is_some()),
        items: ListView::new(
            |news: &News| (0..news.items.len()).collect::<Vec<_>>(),
            |item: usize| feed::Items {
                title: Label::new(move |news: &News| news.items[item].clone()),
            },
        ),
    }
}

fn text() -> impl Component<String> {
    Label::new(|text: &String| text.clone()).with_markup_id()
}

fn sitemap<C: Component<String>>(slot: C) -> impl Component<String> {
    Sitemap { slot }
}

fn builder() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "title = News")
        .add("es", "title = Noticias & más")
        .default_language("en")
        .build()
        .unwrap();
    App::builder()
        .mount::<Home>("/")
        .mount::<Wrong>("/wrong")
        .mount_resource::<FeedXml>("/feed.xml")
        .mount_resource::<AsHtml>("/as-html")
        .texts(texts)
        .mode(Mode::Development)
}

fn language(tag: &str) -> Language {
    Language::parse(tag).unwrap()
}

fn refusal(component: &dyn Component<String>) -> String {
    let error = builder()
        .build()
        .document(&language("en"))
        .render_xml(component, &"x".to_owned())
        .unwrap_err();
    error.message().to_owned()
}

#[tokio::test]
async fn a_resource_answers_with_a_feed() {
    let app = builder()
        .public_origin("https://news.example")
        .base_path("/daily")
        .language_prefix(true)
        .build();
    let mut tester = Tester::new(app);

    let answer = tester.fetch_url("/daily/es/feed.xml").await;

    assert_eq!(answer.status(), StatusCode::OK, "{}", answer.text());
    assert_eq!(answer.headers()[CONTENT_TYPE], "application/rss+xml; charset=utf-8");
    assert_eq!(
        answer.text(),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<?xml-stylesheet href="feed.css"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">
  <channel>
    <title>Noticias &amp; más</title>
    <link>https://news.example/daily/es/</link>
    <atom:link rel="alternate" href="https://news.example/daily/es/"></atom:link>
    <image href="https://news.example/daily/logo.png"/>
    
    
    <item><title>Tom &amp; &quot;Jerry&quot;</title><pubDate>  <![CDATA[a < b & c]]></pubDate></item><item><title>&lt;b&gt;�</title><pubDate>  <![CDATA[a < b & c]]></pubDate></item>
  </channel>
</rss>
"#
    );
    assert!(tester.session_id().is_none(), "no session");
}

#[tokio::test]
async fn the_urls_have_the_origin_of_the_request_without_a_public_one() {
    let mut tester = Tester::new(builder().build());

    let answer = tester.fetch_url("/feed.xml").await;

    let page = answer
        .text()
        .split("rel=\"alternate\" href=\"")
        .nth(1)
        .unwrap()
        .to_owned();
    assert!(page.starts_with("http"), "{page}");
}

#[tokio::test]
async fn an_answer_of_xml_has_a_content_type_of_xml() {
    let answer = Tester::new(builder().build()).fetch_url("/as-html").await;

    assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
fn a_template_of_xml_extends_a_layout_and_holds_another() {
    let xml = builder()
        .build()
        .document(&language("en"))
        .render_xml(&sitemap(Part { text: text() }), &"a & b".to_owned())
        .unwrap();

    assert_eq!(xml.trim_end(), "<urlset><url><loc>a &amp; b</loc><br/></url></urlset>");
}

#[test]
fn an_enclosure_shows_without_an_id() {
    let news = News {
        site: String::new(),
        about: Some("us".into()),
        items: Vec::new(),
    };

    let xml = builder()
        .build()
        .document(&language("en"))
        .render_xml(&feed(), &news)
        .unwrap();

    assert!(xml.contains("<description>About: <b>us</b></description>"), "{xml}");
}

#[test]
fn what_is_not_xml_is_refused() {
    let trusted = TrustedLabel::new(|_: &String| TrustedHtml::trust("<br>"));
    let lines = Label::new(|_: &String| "a\nb").multi_line();
    let link = Link::new(|_: &mut String, _: &mut EventContext<'_>| {});

    for (message, wanted) in [
        (refusal(&sitemap(trusted)), "`slot`, a "),
        (refusal(&sitemap(lines)), "writes HTML of its own"),
        (refusal(&sitemap(link)), "writes the URL of its event `click`"),
        (
            refusal(&sitemap(HtmlPart { text: text() })),
            "xml_html_part.html is HTML",
        ),
        (
            refusal(&sitemap(Declared { text: text() })),
            "starts with a declaration",
        ),
    ] {
        assert!(message.contains(wanted), "no {wanted} in {message}");
    }
}

#[tokio::test]
async fn a_page_holds_an_image_but_no_other_xml() {
    let mut tester = Tester::new(builder().build());

    tester.start::<Home>(()).await;
    tester.assert_contains("a &lt; b</text><path d=\"M0 0\"/></svg>");

    tester.start::<Wrong>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
