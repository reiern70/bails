//! The rich text's HTML cleaned on the server by a policy of its features (#422): what the editor writes kept as it is,
//! anything else taken away and told, links and images only to safe addresses, and a saved text shown by its view.

use std::sync::Arc;

use antilia_widgets::rich_text::{
    CleanHtml, Cleaned, CleaningReport, HtmlPolicy, RichTextBackground, RichTextColor, Values, is_safe_url, is_site_url,
};
use antilia_widgets::{HtmlSanitizer, RichTextFeature, RichTextPolicy, RichTextView, WidgetsExt};
use bails::{App, Component, HtmlWriter, Mode, Page, PageContext, Result, template};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

/// What the editor writes with every feature.
const ARTICLE: &str = concat!(
    r#"<h2 class="antilia-text-center">Title</h2><p>Plain <strong>bold</strong> <b>b</b> <em>it</em> <i>i</i> "#,
    r#"<u>under</u> <s>struck</s> <del>gone</del> <code>x = 1</code> x<sup>2</sup> H<sub>2</sub>O "#,
    r#"<span class="antilia-color-red">red</span> <mark class="antilia-background-lime">lime</mark> "#,
    r#"<a target="_blank" href="https://example.com/a?b=1&amp;c=2" rel="noopener noreferrer nofollow">link</a> "#,
    r#"<a href="/files/report.pdf" class="antilia-attachment antilia-attachment-pdf" data-size="1.2 MB" "#,
    r#"rel="noopener noreferrer nofollow">report.pdf</a> "#,
    r#"<span class="antilia-mention" data-mention="mention" data-id="ana@example.com">@Ana</span><br>next</p>"#,
    r#"<p class="antilia-text-justify">Justified &lt;not a tag&gt; &amp; &quot;quoted&quot;</p>"#,
    r#"<ul><li><p>one</p></li></ul><ol start="3" type="a"><li><p>three</p></li></ol>"#,
    r#"<ul data-type="taskList"><li data-checked="true" data-type="taskItem"><label><input type="checkbox" "#,
    r#"checked="checked"><span></span></label><div><p>done</p></div></li></ul>"#,
    r#"<blockquote><p>quoted</p></blockquote><pre><code class="language-rust">fn main() {}</code></pre><hr>"#,
    r#"<table><tbody><tr><th colspan="1" rowspan="1" colwidth="120" class="antilia-text-right"><p>A</p></th>"#,
    r#"<td colspan="2" rowspan="1"><p>B</p></td></tr></tbody></table>"#,
    r#"<p><img src="/images/a.png" alt="A &quot;cat&quot;" title="Cat" width="320" height="200"></p>"#,
);

#[test]
fn what_the_editor_writes_passes_as_it_is() {
    let cleaned = RichTextPolicy::all().clean(ARTICLE);
    assert_eq!(cleaned.html.as_str(), ARTICLE);
    assert!(cleaned.report.is_empty(), "{}", cleaned.report);
}

#[test]
fn what_runs_goes_with_its_content_and_is_told() {
    let cleaned = RichTextPolicy::all().clean(concat!(
        r#"<p onclick="steal()" onmouseover="x()">Hi<script>alert(1)</script><style>p{}</style></p>"#,
        r#"<iframe src="https://evil.example"><p>inside</p></iframe><svg><script>x()</script></svg>"#,
        r#"<template><p>later</p></template><textarea>typed</textarea><object data="x"></object>"#,
        r#"<form action="/steal"><p>kept <font color="red">text</font></p></form><!-- a comment -->"#,
    ));
    assert_eq!(cleaned.html.as_str(), "<p>Hi</p><p>kept text</p>");
    let names: Vec<(&str, u32)> = cleaned
        .report
        .elements()
        .iter()
        .map(|(name, n)| (name.as_str(), *n))
        .collect();
    assert_eq!(
        names,
        [
            ("font", 1),
            ("form", 1),
            ("iframe", 1),
            ("object", 1),
            ("script", 1),
            ("style", 1),
            ("svg", 1),
            ("template", 1),
            ("textarea", 1)
        ]
    );
    assert_eq!(cleaned.report.attributes().get("onclick"), Some(&1));
    assert_eq!(cleaned.report.attributes().get("onmouseover"), Some(&1));
    assert_eq!(
        cleaned.report.to_string(),
        "<font>, <form>, <iframe>, <object>, <script>, <style>, <svg>, <template>, <textarea>, onclick, onmouseover"
    );
}

#[test]
fn links_go_only_to_safe_addresses_and_carry_the_policy_s_rel() {
    let cleaned = RichTextPolicy::all().clean(concat!(
        r#"<a href="javascript:alert(1)">a</a><a href="java&#x09;script:alert(1)">b</a>"#,
        r#"<a href=" JAVASCRIPT:alert(1)">c</a><a href="data:text/html,x">d</a><a href="vbscript:x">e</a>"#,
        r#"<a href="mailto:ana@example.com" rel="opener" target="_self">f</a><a href="page#top" target="_blank">g</a>"#,
    ));
    assert_eq!(
        cleaned.html.as_str(),
        concat!(
            "abcde",
            r#"<a href="mailto:ana@example.com" rel="noopener noreferrer nofollow">f</a>"#,
            r#"<a href="page#top" target="_blank" rel="noopener noreferrer nofollow">g</a>"#,
        )
    );
    assert_eq!(cleaned.report.attributes().get("href"), Some(&5));
    assert_eq!(cleaned.report.elements().get("a"), Some(&5));
    assert_eq!(cleaned.report.attributes().get("target"), Some(&1));
    assert_eq!(cleaned.report.attributes().get("rel"), None);
}

#[test]
fn images_load_from_the_site_alone_unless_the_policy_lets_others() {
    let html = concat!(
        r#"<img src="/a.png"><img src="b.png"><img src="https://tracker.example/p.gif"><img src="//cdn.example/c.png">"#,
        r#"<img src="\\cdn.example\d.png"><img src="javascript:x"><img alt="no source">"#,
    );
    let cleaned = RichTextPolicy::all().clean(html);
    assert_eq!(cleaned.html.as_str(), r#"<img src="/a.png"><img src="b.png">"#);
    assert_eq!(cleaned.report.elements().get("img"), Some(&5));
    assert_eq!(cleaned.report.attributes().get("src"), Some(&4));

    let others = RichTextPolicy::all().images_from_other_sites(true).clean(html);
    assert_eq!(
        others.html.as_str(),
        concat!(
            r#"<img src="/a.png"><img src="b.png"><img src="https://tracker.example/p.gif">"#,
            r#"<img src="//cdn.example/c.png"><img src="\\cdn.example\d.png">"#,
        )
    );
}

#[test]
fn a_feature_left_out_takes_its_html_away() {
    let policy = RichTextPolicy::of([RichTextFeature::Bold]);
    let cleaned = policy.clean(concat!(
        r#"<h1 class="antilia-text-center">T</h1><p class="antilia-text-right"><b>b</b> <i>i</i> "#,
        r#"<span class="antilia-color-red">r</span> <a href="/x">l</a></p><img src="/a.png">"#,
    ));
    assert_eq!(cleaned.html.as_str(), "T<p><b>b</b> i r l</p>");
    assert_eq!(
        cleaned.report.names(),
        ["<a>", "<h1>", "<i>", "<img>", "<span>", "class"]
    );
    assert_eq!(cleaned.report.attributes().get("class"), Some(&1));
}

#[test]
fn colors_come_from_the_palettes() {
    let html = concat!(
        r#"<span class="antilia-color-red">a</span><span class="antilia-color-red evil">b</span>"#,
        r#"<span class="antilia-color-lime">c</span><mark class="antilia-background-lime">d</mark>"#,
        r#"<mark class="antilia-background-indigo">e</mark><span style="position:fixed">f</span>"#,
    );
    let cleaned = RichTextPolicy::all().clean(html);
    assert_eq!(
        cleaned.html.as_str(),
        r#"<span class="antilia-color-red">a</span><span>b</span><span>c</span><mark class="antilia-background-lime">d</mark><mark>e</mark><span>f</span>"#
    );
    assert_eq!(cleaned.report.attributes().get("class"), Some(&3));
    assert_eq!(cleaned.report.attributes().get("style"), Some(&1));

    let own = RichTextPolicy::all()
        .colors([RichTextColor::Blue.class()])
        .backgrounds(Vec::<String>::new())
        .clean(r#"<span class="antilia-color-red">a</span><span class="antilia-color-blue">b</span><mark>c</mark>"#);
    assert_eq!(
        own.html.as_str(),
        r#"<span>a</span><span class="antilia-color-blue">b</span>c"#
    );
    assert_eq!(RichTextBackground::ALL.len(), 12);
}

#[test]
fn values_are_checked_and_written_escaped() {
    let cleaned = RichTextPolicy::all().clean(concat!(
        r#"<ol start="-1" type="disc"><li>x</li></ol><table><tr><td colspan="1e9">c</td></tr></table><code class="language-a b">c</code>"#,
        r#"<a href="/x" class="antilia-attachment antilia-attachment-PDF" data-size="12 TB">f</a>"#,
        r#"<span class="antilia-mention" data-mention="a b" data-id="ana ruiz">m</span>"#,
        r#"<img src='/a.png?x="1"&amp;y=<2>' alt="'&quot;<>">"#,
        r#"<input type="text" value="x"><input type="checkbox" checked="yes">"#,
    ));
    assert_eq!(
        cleaned.html.as_str(),
        concat!(
            r#"<ol><li>x</li></ol><table><tbody><tr><td>c</td></tr></tbody></table><code>c</code><a href="/x" rel="noopener noreferrer nofollow">f</a>"#,
            r#"<span class="antilia-mention">m</span>"#,
            r#"<img src="/a.png?x=&quot;1&quot;&amp;y=&lt;2&gt;" alt="&#39;&quot;&lt;&gt;"><input type="checkbox">"#,
        )
    );
    assert_eq!(cleaned.report.elements().get("input"), Some(&1));
    assert_eq!(cleaned.report.attributes().get("colspan"), Some(&1));
}

#[test]
fn a_cell_spans_as_many_columns_and_rows_as_html_lets_it() {
    let html = r#"<table><tbody><tr><td colspan="1000" rowspan="65534">a</td></tr></tbody></table>"#;
    let cleaned = RichTextPolicy::all().clean(html);
    assert_eq!((cleaned.html.as_str(), cleaned.report.is_empty()), (html, true));
    let cleaned = RichTextPolicy::all().clean(&html.replace("1000", "1001").replace("65534", "65535"));
    assert_eq!(
        cleaned.html.as_str(),
        "<table><tbody><tr><td>a</td></tr></tbody></table>"
    );
    assert_eq!(cleaned.report.names(), ["colspan", "rowspan"]);
}

#[test]
fn a_preformatted_text_keeps_its_first_line_break() {
    let html = "<pre><code>\n\nfn main() {}\n</code></pre><pre>\n\nx</pre>";
    let once = RichTextPolicy::all().clean(html);
    let twice = RichTextPolicy::all().clean(once.html.as_str());
    assert_eq!(once.html, twice.html);
    assert_eq!(
        once.html.as_str(),
        "<pre><code>\n\nfn main() {}\n</code></pre><pre>\n\nx</pre>"
    );
}

#[test]
fn a_text_nested_too_deep_keeps_its_words() {
    let depth = 2_000;
    let html = format!("{}deep{}", "<blockquote>".repeat(depth), "</blockquote>".repeat(depth));
    let cleaned = RichTextPolicy::all().clean(&html);
    assert!(cleaned.html.as_str().contains("deep"));
    assert!(cleaned.report.elements().get("blockquote").is_some_and(|n| *n > 0));
}

#[test]
fn a_report_keeps_a_few_names_each_short() {
    let html: String = (0..100)
        .map(|i| format!("<x-{i:03}{}>t</x-{i:03}>", "a".repeat(60)))
        .collect();
    let cleaned = RichTextPolicy::all().clean(&html);
    assert_eq!(cleaned.html.as_str(), "t".repeat(100));
    assert_eq!(cleaned.report.elements().len(), 32);
    assert!(cleaned.report.elements().keys().all(|name| name.chars().count() <= 40));
}

#[test]
fn a_policy_of_its_own_keeps_what_it_names() {
    let policy = HtmlPolicy::new()
        .allow_elements(&["p", "abbr"])
        .allow_attribute("title", Values::Any, &["abbr", "em"])
        .allow_attribute("lang", Values::Matching(|value| value.len() == 2), &["p"]);
    assert!(policy.allows("abbr") && !policy.allows("em"));
    let cleaned =
        policy.clean(r#"<p lang="es" dir="rtl"><abbr title="HyperText">HTML</abbr> <em title="x">y</em></p>"#);
    assert_eq!(
        cleaned.html.as_str(),
        r#"<p lang="es"><abbr title="HyperText">HTML</abbr> y</p>"#
    );
    assert_eq!(cleaned.report.names(), ["<em>", "dir"]);
    assert_eq!(HtmlPolicy::new().clean("<p>a</p><b>b</b>").html.as_str(), "ab");
}

#[test]
fn safe_and_site_addresses() {
    for url in [
        "/a",
        "a/b:c",
        "page#x",
        "?q=1",
        "https://x.example",
        "HTTP://x",
        "mailto:a@b",
        "//cdn.example/x",
    ] {
        assert!(is_safe_url(url), "{url}");
    }
    for url in [
        "",
        " ",
        "javascript:x",
        "java\nscript:x",
        "\u{0}javascript:x",
        "jav\u{a0}ascript:x",
        "data:x",
        "file:///etc",
    ] {
        assert!(!is_safe_url(url), "{url:?}");
    }
    for url in ["/a.png", "a.png", "../a.png", "?v=1"] {
        assert!(is_site_url(url), "{url}");
    }
    for url in [
        "https://x.example/a.png",
        "//x.example/a.png",
        "\\\\x.example\\a.png",
        "/\\x.example",
        " //x",
        "javascript:x",
    ] {
        assert!(!is_site_url(url), "{url:?}");
    }
}

#[test]
fn features_tell_whether_markdown_writes_them() {
    let markdown: Vec<RichTextFeature> = RichTextFeature::ALL.into_iter().filter(|f| !f.in_markdown()).collect();
    assert_eq!(
        markdown,
        [
            RichTextFeature::Underline,
            RichTextFeature::Superscript,
            RichTextFeature::Subscript,
            RichTextFeature::TextColor,
            RichTextFeature::TextBackground,
            RichTextFeature::TextAlign,
            RichTextFeature::Mention,
        ]
    );
    assert_eq!(
        serde_json::to_string(&RichTextFeature::TextBackground).unwrap(),
        r#""textBackground""#
    );
}

/// A sanitizer of the application's own, as an adapter of another library would be: it keeps text alone.
struct TextOnly;

impl HtmlSanitizer for TextOnly {
    fn clean(&self, html: &str) -> Cleaned {
        let mut out = HtmlWriter::new();
        out.text(html);
        let mut report = CleaningReport::default();
        if html.contains('<') {
            report.add_element("any");
        }
        Cleaned {
            html: CleanHtml::trust(out.into_string()),
            report,
        }
    }
}

#[test]
fn a_sanitizer_of_its_own_stands_where_the_policy_does() {
    let sanitizers: [Arc<dyn HtmlSanitizer>; 2] = [Arc::new(TextOnly), Arc::new(RichTextPolicy::of([]))];
    let cleaned: Vec<Cleaned> = sanitizers.iter().map(|sanitizer| sanitizer.clean("<b>x</b>")).collect();
    assert_eq!(cleaned[0].html.as_str(), "&lt;b&gt;x&lt;/b&gt;");
    assert_eq!(cleaned[0].report.names(), ["<any>"]);
    assert_eq!(cleaned[1].html.as_str(), "x");
    assert_eq!(cleaned[1].report.names(), ["<b>"]);
    assert_eq!(Box::new(HtmlPolicy::new()).clean("<p>y</p>").html.as_str(), "y");
}

#[template("templates/rich_text.html")]
struct ArticleView;

#[derive(Serialize, Deserialize)]
struct Article {
    body: String,
    notes: String,
}

struct ArticlePage;

impl Page for ArticlePage {
    type Params = ();
    type State = Article;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Article> {
        Ok(Article {
            body: r#"<p onclick="x()">Saved <b>text</b> &amp; <i>more</i><script>x()</script></p>"#.to_owned(),
            notes: "<h1>Notes</h1><p>a <i>b</i></p>".to_owned(),
        })
    }

    fn build(_article: &Article) -> Box<dyn Component<Article>> {
        Box::new(ArticleView {
            body: RichTextView::new(|article: &Article| article.body.clone(), RichTextPolicy::all()),
            notes: RichTextView::new(
                |article: &Article| article.notes.clone(),
                RichTextPolicy::of([RichTextFeature::Italic]),
            ),
            plain: RichTextView::new(
                |article: &Article| article.notes.clone(),
                Arc::new(TextOnly) as Arc<dyn HtmlSanitizer>,
            ),
        })
    }
}

#[tokio::test]
async fn the_view_shows_the_saved_text_cleaned_with_the_style_sheet() {
    let app = App::builder()
        .mount::<ArticlePage>("/")
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ArticlePage>(()).await;
    let html = tester.html();
    assert!(
        html.contains(
            r#"class="antilia-rich-text-view" bails:path="body"><p>Saved <b>text</b> &amp; <i>more</i></p></article>"#
        ),
        "{html}"
    );
    assert!(
        html.contains(r#"class="antilia-rich-text-view" bails:path="notes">Notes<p>a <i>b</i></p></div>"#),
        "{html}"
    );
    assert!(
        html.contains(
            r#"bails:path="plain">&lt;h1&gt;Notes&lt;/h1&gt;&lt;p&gt;a &lt;i&gt;b&lt;/i&gt;&lt;/p&gt;</section>"#
        ),
        "{html}"
    );
    for asset in ["rich-text-editor", "themes"] {
        assert!(html.contains(&format!("/_bails/widgets/{asset}-")), "{asset} in {html}");
    }
}

/// The same policy on ammonia, with the feature `ammonia`.
#[cfg(feature = "ammonia")]
mod on_ammonia {
    use antilia_widgets::rich_text::AmmoniaSanitizer;

    use super::*;

    #[test]
    fn what_the_editor_writes_passes_as_ours_would_write_it() {
        let cleaned = AmmoniaSanitizer::from(&RichTextPolicy::all()).clean(ARTICLE);
        assert!(cleaned.report.is_empty(), "{}", cleaned.report);
        let ours = RichTextPolicy::all().clean(cleaned.html.as_str());
        // ammonia writes the type it sets last.
        let ours = ours.html.as_str().replace(
            r#"<input checked="checked" type="checkbox">"#,
            r#"<input type="checkbox" checked="checked">"#,
        );
        assert_eq!(ours, ARTICLE);
    }

    #[test]
    fn what_runs_goes_and_is_told() {
        let cleaned = AmmoniaSanitizer::from(&RichTextPolicy::all()).clean(concat!(
            r#"<p onclick="steal()">Hi<script>alert(1)</script><style>p{}</style></p>"#,
            r#"<iframe src="https://evil.example"><p>inside</p></iframe><template><p>later</p></template>"#,
            r#"<form action="/steal"><p>kept <font color="red">text</font></p></form><!-- a comment -->"#,
            r#"<a href="javascript:alert(1)">a</a><a href=" JAVASCRIPT:alert(1)">b</a><a href="/x" rel="opener">c</a>"#,
            r#"<img src="https://tracker.example/p.gif"><img src="/a.png"><input type="text" value="x">"#,
            r#"<span class="evil antilia-color-red">d</span><span class="antilia-color-red">e</span>"#,
        ));
        assert_eq!(
            cleaned.html.as_str(),
            concat!(
                r#"<p>Hi</p><p>kept text</p><a rel="noopener noreferrer nofollow">a</a>"#,
                r#"<a rel="noopener noreferrer nofollow">b</a><a href="/x" rel="noopener noreferrer nofollow">c</a>"#,
                r#"<img><img src="/a.png"><input type="checkbox"><span>d</span>"#,
                r#"<span class="antilia-color-red">e</span>"#,
            )
        );
        for element in ["script", "style", "iframe", "template", "form", "font"] {
            assert!(
                cleaned.report.elements().contains_key(element),
                "{element} in {}",
                cleaned.report
            );
        }
        for attribute in ["onclick", "href", "src", "class", "value", "action", "color"] {
            assert!(
                cleaned.report.attributes().contains_key(attribute),
                "{attribute} in {}",
                cleaned.report
            );
        }
        assert!(!cleaned.report.attributes().contains_key("rel"));
    }

    #[test]
    fn a_builder_of_the_application_s_own_cleans_its_way() {
        let mut builder = ammonia::Builder::default();
        builder.rm_tags(["b"]);
        let cleaned = AmmoniaSanitizer::new(builder).clean("<p><b>x</b><i>y</i></p>");
        assert_eq!(cleaned.html.as_str(), "<p>x<i>y</i></p>");
        assert_eq!(cleaned.report.names(), ["<b>"]);
    }

    #[test]
    fn a_text_nested_too_deep_keeps_its_words() {
        let depth = 2_000;
        let html = format!("{}deep{}", "<blockquote>".repeat(depth), "</blockquote>".repeat(depth));
        assert!(
            AmmoniaSanitizer::from(&RichTextPolicy::all())
                .clean(&html)
                .html
                .as_str()
                .contains("deep")
        );
    }
}
