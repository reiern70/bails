//! The rich text editor (#422): what the server writes for the module and without JavaScript, its toolbars, the HTML
//! and the state the browser sends kept in the page state once cleaned, silently, telling or refusing, what a read
//! only editor keeps, and what is refused.

use antilia_widgets::rich_text::{
    BLUR_EVENT, CHANGE_EVENT, CleaningReport, FOCUS_EVENT, MOST_POSITION, MOST_SELECTED, PASTE_CLEANED_EVENT,
    RICH_TEXT_TRUSTED_TYPES, RichTextBackground, RichTextCleaning, RichTextColor, RichTextEditor, RichTextEditorAt,
    RichTextEditorOptions, RichTextState, RichTextTool, SAVE_EVENT, SAVED_CALL,
};
use antilia_widgets::{Look, ResizableSize, ResizeAxis, RichTextFeature, WidgetTextsExt, WidgetsExt};
use bails::form::FeedbackPanel;
use bails::text::Texts;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Label, Link, Mode, Page, PageContext, Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::json;

const KNOWN: Handle = Handle::new();

const ARTICLE: Handle = Handle::new();

/// What no component carries.
const ABSENT: Handle = Handle::new();

#[template("templates/rich_text_editor.html")]
struct EditorsView;

#[derive(Default, Serialize, Deserialize)]
struct Articles {
    article: String,
    article_state: RichTextState,
    notes: String,
    notes_state: RichTextState,
    strict: String,
    strict_state: RichTextState,
    locked: String,
    locked_state: RichTextState,
    heard: Vec<String>,
    saved: String,
}

struct EditorsPage;

impl Page for EditorsPage {
    type Params = ();
    type State = Articles;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Articles> {
        Ok(Articles {
            article: "<h2>Title</h2><p>Hello <strong>world</strong> &amp; more</p>".to_owned(),
            notes: "\n<p>Notes</p>".to_owned(),
            strict: "<p>Strict</p>".to_owned(),
            locked: "<p>Fixed</p>".to_owned(),
            ..Articles::default()
        })
    }

    fn build(_articles: &Articles) -> Box<dyn Component<Articles>> {
        let heard = |what: &'static str| {
            move |articles: &mut Articles, cx: &mut bails::EventContext<'_>| {
                articles.heard.push(what.to_owned());
                cx.add(&KNOWN);
            }
        };
        let cleaned = |articles: &mut Articles, cx: &mut bails::EventContext<'_>, report: &CleaningReport| {
            articles.heard.push(format!("cleaned {report}"));
            cx.add(&KNOWN);
        };
        Box::new(EditorsView {
            messages: FeedbackPanel::new(),
            form: Form::new(editors_view::Form {
                article: RichTextEditor::new(lens!(Articles => article), lens!(Articles => article_state))
                    .options(RichTextEditorOptions {
                        count: true,
                        bubble_menu: true,
                        spellcheck: Some(false),
                        language: Some("en-GB".to_owned()),
                        ..RichTextEditorOptions::default()
                    })
                    .max_length(500)
                    .height_between(120, Some(800))
                    .on_change(heard("change"))
                    .on_focus(heard("focus"))
                    .on_blur(heard("blur"))
                    .on_paste_cleaned(|articles: &mut Articles, cx, report: &CleaningReport| {
                        articles.heard.push(format!("paste lost {report} ({:?})", report.attributes()));
                        cx.add(&KNOWN);
                    })
                    .saved(lens!(Articles => saved))
                    .on_save(|articles: &mut Articles, cx| {
                        articles.saved = articles.article.clone();
                        RichTextEditorAt::new(&ARTICLE).saved(cx, &articles.saved);
                        articles.heard.push("save".to_owned());
                        cx.add(&KNOWN);
                    })
                    .handle(ARTICLE),
                notes: RichTextEditor::new(lens!(Articles => notes), lens!(Articles => notes_state))
                    .options_with(|articles: &Articles| RichTextEditorOptions {
                        features: [RichTextFeature::Bold, RichTextFeature::Italic, RichTextFeature::Link]
                            .into_iter()
                            .collect(),
                        toolbar: vec![
                            vec![RichTextTool::Heading, RichTextTool::Bold, RichTextTool::Italic],
                            vec![RichTextTool::Table],
                            vec![RichTextTool::Link, RichTextTool::Undo],
                        ],
                        limit: Some(280),
                        paste_notice: true,
                        read_only: articles.heard.iter().any(|each| each == "save"),
                        resize: Some(ResizeAxis::Both),
                        cleaning: RichTextCleaning::Report,
                        ..RichTextEditorOptions::default()
                    })
                    .label("notes")
                    .placeholder("empty")
                    .on_cleaned(cleaned),
                strict: RichTextEditor::new(lens!(Articles => strict), lens!(Articles => strict_state))
                    .options(RichTextEditorOptions {
                        toolbar: Vec::new(),
                        colors: vec![RichTextColor::Red],
                        backgrounds: vec![RichTextBackground::Yellow],
                        cleaning: RichTextCleaning::Reject,
                        resize: None,
                        ..RichTextEditorOptions::default()
                    })
                    .on_cleaned(cleaned),
                save: Button::new(|articles: &mut Articles, cx| {
                    articles.heard.push("submit".to_owned());
                    cx.add(&KNOWN);
                }),
            }),
            locked: RichTextEditor::new(lens!(Articles => locked), lens!(Articles => locked_state))
                .options(RichTextEditorOptions {
                    read_only: true,
                    paste_notice: true,
                    resize: None,
                    ..RichTextEditorOptions::default()
                })
                .enabled_when(|_: &Articles| false),
            known: Label::new(|articles: &Articles| {
                let state = &articles.article_state;
                format!(
                    "{} | {:?} | anchor {} head {} top {} left {} | {:?} | {} | {} | notes cleaned {} | strict cleaned {} | saved {:?} | selected {:?}",
                    articles.article,
                    articles.heard,
                    state.anchor,
                    state.head,
                    state.top,
                    state.left,
                    state.size,
                    articles.notes.escape_debug(),
                    articles.strict,
                    articles.notes_state.cleaned,
                    articles.strict_state.cleaned,
                    articles.saved,
                    state.selected,
                )
            })
            .handle(KNOWN),
            by_path: Link::new(|_: &mut Articles, cx| RichTextEditorAt::new("form:notes").saved(cx, "")),
            nowhere: Link::new(|_: &mut Articles, cx| RichTextEditorAt::new(&ABSENT).saved(cx, "")),
        })
    }
}

async fn page() -> Tester {
    page_in(Look::ANTILIA).await
}

async fn page_in(look: Look) -> Tester {
    let texts = Texts::builder()
        .add("en", "notes = The notes\nempty = Nothing yet")
        .widget_texts(&["en", "de"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<EditorsPage>("/editors")
        .default_look(move |_| look)
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<EditorsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

fn known(tester: &Tester) -> String {
    tester.element("known").expect("the known is there").text().to_owned()
}

fn has_all(html: &str, parts: &[&str]) {
    for part in parts {
        assert!(html.contains(part), "{part} in {html}");
    }
}

#[tokio::test]
async fn the_bars_menus_and_forms_take_the_classes_of_the_look() {
    let antilia = written(&page().await, "form:article");
    assert!(!antilia.contains("&quot;classes&quot;"), "{antilia}");
    let bootstrap = written(&page_in(Look::BOOTSTRAP).await, "form:article");
    has_all(
        &bootstrap,
        &[
            r#"<div role="toolbar" class="antilia-rich-text-toolbar btn-toolbar""#,
            r#"<div role="toolbar" class="antilia-rich-text-bubble btn-toolbar""#,
            r#"<div class="antilia-rich-text-group btn-group btn-group-sm" role="group">"#,
            r#"class="antilia-rich-text-tool btn btn-outline-secondary antilia-rich-text-tool-wide" data-tool="heading""#,
            r#"class="antilia-rich-text-tool btn btn-outline-secondary" data-tool="bold""#,
            r#"<ul class="antilia-rich-text-menu dropdown-menu" role="menu" aria-label="Text style""#,
            r#"class="antilia-rich-text-menu-item dropdown-item" tabindex="-1" aria-checked="false" data-level="0""#,
            r#"class="antilia-rich-text-menu-item dropdown-item" tabindex="-1" data-command="insertTable""#,
            r#"<li role="separator" class="antilia-rich-text-menu-separator dropdown-divider"></li>"#,
            r#"<div class="antilia-rich-text-menu dropdown-menu antilia-rich-text-palette" role="menu""#,
            r#"<div class="antilia-rich-text-form antilia-rich-text-menu" role="dialog" aria-label="Link""#,
            r#"<label class="antilia-rich-text-form-label form-label">"#,
            r#"<input class="antilia-rich-text-form-input form-control form-control-sm""#,
            r#"<label class="antilia-rich-text-form-check form-check"><input type="checkbox" class="antilia-rich-text-form-checkbox form-check-input" data-field="blank">"#,
            r#"<p class="antilia-rich-text-form-error invalid-feedback d-block" role="alert" hidden="">"#,
            r#"class="ant-button btn ant-button--small btn-sm ant-button--primary btn-primary" data-action="apply""#,
            r#"<div class="antilia-rich-text-status form-text""#,
            r#"&quot;rich-text-editor&quot;:&quot;form-control&quot;"#,
            r#"&quot;rich-text-tool-active&quot;:&quot;active&quot;"#,
        ],
    );
    let daisyui = written(&page_in(Look::DAISYUI).await, "form:article");
    has_all(
        &daisyui,
        &[
            r#"<div class="antilia-rich-text-group join" role="group">"#,
            r#"class="antilia-rich-text-tool btn btn-sm btn-ghost join-item" data-tool="bold""#,
            r#"<ul class="antilia-rich-text-menu bg-base-100 rounded-box" role="menu""#,
            r#"<input class="antilia-rich-text-form-input input input-sm""#,
        ],
    );
}

#[tokio::test]
async fn an_editor_writes_its_text_area_options_state_and_events() {
    let tester = page().await;
    let article = written(&tester, "form:article");
    has_all(
        &article,
        &[
            r#"class="articles antilia-resizable antilia-resizable-vertical""#,
            r#"data-antilia-rich-text-editor="{&quot;features&quot;:[&quot;heading&quot;,&quot;bold&quot;,"#,
            r#"&quot;textAlign&quot;],&quot;colors&quot;:[&quot;antilia-color-gray&quot;,"#,
            r#"&quot;backgrounds&quot;:[&quot;antilia-background-gray&quot;,"#,
            r#"&quot;otherSites&quot;:false,&quot;headingLevels&quot;:[1,2,3,4],&quot;limit&quot;:null,&quot;count&quot;:{&quot;characters&quot;:&quot;{0} characters&quot;,&quot;character&quot;:&quot;{0} character&quot;,&quot;words&quot;:&quot;{0} words&quot;,&quot;word&quot;:&quot;{0} word&quot;},&quot;task&quot;:&quot;Task: {0}&quot;,&quot;readOnly&quot;:false,&quot;disabled&quot;:false,&quot;spellcheck&quot;:false,&quot;language&quot;:&quot;en-GB&quot;,&quot;placeholder&quot;:null,&quot;label&quot;:null,&quot;revision&quot;:0}""#,
            r#"data-antilia-rich-text-state="{&quot;anchor&quot;:0,&quot;head&quot;:0,&quot;top&quot;:0,&quot;left&quot;:0}""#,
            r#"data-bails-widget=""#,
            r#"data-antilia-handle-label="Drag, or use the arrow keys, to resize the editor""#,
            r#"data-antilia-min-height="120""#,
            r#"data-antilia-max-height="800""#,
            r#"data-bails-on-resize="/editors?e=form:article.resize""#,
            r#"data-bails-on-rich-text-change="/editors?e=form:article.rich-text-change""#,
            r#"data-bails-on-rich-text-focus="/editors?e=form:article.rich-text-focus""#,
            r#"data-bails-on-rich-text-blur="/editors?e=form:article.rich-text-blur""#,
            r#"data-bails-on-rich-text-save="/editors?e=form:article.rich-text-save""#,
            r#"<div role="toolbar" class="antilia-rich-text-toolbar" aria-label="Formatting" hidden="">"#,
            r#"<div role="toolbar" class="antilia-rich-text-bubble" aria-label="Formatting of the selection" hidden="">"#,
            r#"<div class="antilia-rich-text-scroller antilia-scrollbar"><div class="antilia-rich-text-content" data-antilia-scrollbar="both"></div></div><div class="antilia-rich-text-status" aria-live="polite" hidden=""></div>"#,
            r#"<textarea class="antilia-rich-text-editor-loading" bails:path="form:article" id="article-text" name="article" maxlength="500" lang="en-GB" spellcheck="false">&lt;h2&gt;Title&lt;/h2&gt;&lt;p&gt;Hello &lt;strong&gt;world&lt;/strong&gt; &amp;amp; more&lt;/p&gt;</textarea></div>"#,
        ],
    );
    assert!(
        !article.contains("antilia-rich-text-editor\""),
        "the module draws the editor: {article}"
    );
    let html = tester.html();
    for asset in [
        "/_bails/widgets/modules/rich-text-editor-",
        "/_bails/widgets/modules/resizable-",
        "/_bails/widgets/rich-text-editor-",
        "/_bails/widgets/button-",
    ] {
        assert!(html.contains(asset), "{asset} is in the head");
    }
}

#[tokio::test]
async fn the_toolbar_holds_the_tools_of_the_features_with_their_menus_and_forms() {
    let tester = page().await;
    let article = written(&tester, "form:article");
    has_all(
        &article,
        &[
            r#"<div class="antilia-rich-text-group" role="group"><span class="antilia-rich-text-tool-box"><button type="button" class="antilia-rich-text-tool antilia-rich-text-tool-wide" data-tool="heading" title="Text style" aria-label="Text style" tabindex="-1" aria-haspopup="menu" aria-expanded="false"><span class="antilia-rich-text-tool-label">Paragraph</span>"#,
            r#"<ul class="antilia-rich-text-menu" role="menu" aria-label="Text style" hidden=""><li role="none"><button type="button" role="menuitemradio" class="antilia-rich-text-menu-item" tabindex="-1" aria-checked="false" data-level="0">Paragraph</button></li>"#,
            r#"data-level="4">Heading 4</button>"#,
            r#"<button type="button" class="antilia-rich-text-tool" data-tool="bold" title="Bold" aria-label="Bold" tabindex="-1" aria-pressed="false"><svg viewBox="0 0 24 24""#,
            r#"data-tool="textColor" title="Text color" aria-label="Text color" tabindex="-1" aria-haspopup="menu" aria-expanded="false"><span class="antilia-rich-text-tool-icon" aria-hidden="true"><svg"#,
            r#"<span class="antilia-rich-text-tool-bar"></span></span>"#,
            r#"<div class="antilia-rich-text-menu antilia-rich-text-palette" role="menu" aria-label="Text color" hidden=""><button type="button" role="menuitemradio" class="antilia-rich-text-menu-item antilia-rich-text-palette-default" tabindex="-1" data-color="" aria-checked="true"><span class="antilia-rich-text-swatch antilia-rich-text-swatch-text antilia-rich-text-swatch-default" aria-hidden="true"></span><span class="antilia-rich-text-palette-name">Default</span>"#,
            r#"<button type="button" role="menuitemradio" class="antilia-rich-text-palette-color" tabindex="-1" aria-checked="false" data-color="antilia-color-red" title="Red" aria-label="Red"><span class="antilia-rich-text-swatch antilia-rich-text-swatch-text antilia-color-red" aria-hidden="true"><svg class="antilia-rich-text-palette-tick""#,
            r#"<div class="antilia-rich-text-palette-recent" hidden=""><div class="antilia-rich-text-menu-separator" role="separator"></div><div class="antilia-rich-text-palette-label" aria-hidden="true">Recent</div><div class="antilia-rich-text-palette-grid" role="group" aria-label="Recent"></div></div>"#,
            r#"<span class="antilia-rich-text-swatch antilia-rich-text-swatch-none" aria-hidden="true"></span><span class="antilia-rich-text-palette-name">None</span>"#,
            r#"data-color="antilia-background-lime" title="Lime" aria-label="Lime"><span class="antilia-rich-text-swatch antilia-background-lime" aria-hidden="true">"#,
            r#"data-tool="link" title="Link" aria-label="Link" tabindex="-1" aria-haspopup="dialog" aria-expanded="false">"#,
            r#"<div class="antilia-rich-text-form antilia-rich-text-menu" role="dialog" aria-label="Link" hidden=""><label class="antilia-rich-text-form-label">Address<input class="antilia-rich-text-form-input" autocomplete="off" maxlength="2048" type="url" data-field="href"></label><label class="antilia-rich-text-form-check"><input type="checkbox" class="antilia-rich-text-form-checkbox" data-field="blank">Open in a new tab</label><p class="antilia-rich-text-form-error" role="alert" hidden="">Links go to web or mail addresses only.</p><div class="antilia-rich-text-form-buttons"><button type="button" class="ant-button ant-button--small ant-button--primary" data-action="apply">Apply</button><button type="button" class="ant-button ant-button--small ant-button--secondary" data-action="remove">Remove link</button><button type="button" class="ant-button ant-button--small ant-button--ghost" data-action="cancel">Cancel</button></div></div></span>"#,
            r#"<li role="none"><button type="button" role="menuitem" class="antilia-rich-text-menu-item" tabindex="-1" data-command="insertTable">Insert table</button></li><li role="separator" class="antilia-rich-text-menu-separator"></li>"#,
            r#"data-command="toggleHeaderRow">Header row</button>"#,
            r#"data-field="src"></label><label class="antilia-rich-text-form-label">Text for screen readers<input"#,
            r#"data-tool="alignJustify" title="Justify""#,
            r#"data-tool="clearFormatting" title="Clear formatting" aria-label="Clear formatting" tabindex="-1"><svg"#,
            r#"data-tool="redo" title="Redo" aria-label="Redo" tabindex="-1"><svg"#,
        ],
    );
    assert!(!article.contains("Heading 5"), "levels 1 to 4 by default");
    let bubble = article
        .split(r#"class="antilia-rich-text-bubble""#)
        .nth(1)
        .and_then(|rest| rest.split("antilia-rich-text-scroller").next())
        .expect("the bubble menu is there");
    for tool in [
        "bold",
        "italic",
        "underline",
        "strike",
        "code",
        "superscript",
        "subscript",
        "link",
    ] {
        assert!(bubble.contains(&format!(r#"data-tool="{tool}""#)), "{tool} in {bubble}");
    }
    assert!(
        !bubble.contains("aria-haspopup") && !bubble.contains("antilia-rich-text-menu"),
        "{bubble}"
    );

    let notes = written(&tester, "form:notes");
    has_all(
        &notes,
        &[
            r#"data-tool="bold""#,
            r#"data-tool="italic""#,
            r#"data-tool="link""#,
            r#"data-tool="undo""#,
            r#"antilia-resizable-both"#,
            r#"&quot;features&quot;:[&quot;bold&quot;,&quot;italic&quot;,&quot;link&quot;]"#,
            r#"&quot;limit&quot;:280,&quot;count&quot;:{&quot;characters&quot;:&quot;{0} of 280 characters&quot;,&quot;character&quot;:&quot;{0} of 280 characters&quot;,&quot;words&quot;:&quot;{0} words&quot;,&quot;word&quot;:&quot;{0} word&quot;}"#,
            r#"&quot;placeholder&quot;:&quot;Nothing yet&quot;,&quot;label&quot;:&quot;The notes&quot;"#,
            r#"data-antilia-min-width="240""#,
            r#"aria-label="The notes">"#,
            "&lt;p&gt;Notes&lt;/p&gt;</textarea>",
        ],
    );
    for absent in [
        r#"data-tool="heading""#,
        r#"data-tool="table""#,
        "antilia-rich-text-bubble",
    ] {
        assert!(!notes.contains(absent), "{absent} in {notes}");
    }
    assert!(
        notes.contains("</div></div><div role=\"group\"") || notes.matches("antilia-rich-text-group").count() == 2,
        "the group of the table, left empty, is left out: {notes}"
    );
    assert!(
        tester.html().contains("aria-label=\"The notes\">\n\n&lt;p&gt;Notes"),
        "a text that starts with a line break gets another, which the browser drops"
    );

    let strict = written(&tester, "form:strict");
    assert!(
        !strict.contains("antilia-rich-text-toolbar") && !strict.contains("antilia-resizable"),
        "{strict}"
    );
    assert!(!strict.contains("antilia-rich-text-status"), "{strict}");
    has_all(
        &strict,
        &[
            r#"&quot;colors&quot;:[&quot;antilia-color-red&quot;],&quot;backgrounds&quot;:[&quot;antilia-background-yellow&quot;]"#,
        ],
    );

    let locked = written(&tester, "locked");
    has_all(
        &locked,
        &[
            "antilia-rich-text-editor-readonly antilia-rich-text-editor-disabled",
            r#"&quot;readOnly&quot;:true,&quot;disabled&quot;:true"#,
            r#" readonly="" disabled="">&lt;p&gt;Fixed&lt;/p&gt;</textarea>"#,
        ],
    );
    for absent in ["data-bails-on-", "antilia-resizable", "antilia-rich-text-toolbar"] {
        assert!(!locked.contains(absent), "{absent} in {locked}");
    }
}

#[tokio::test]
async fn the_texts_are_in_the_language_of_the_request() {
    let mut tester = page().await;
    tester.set_header(http::header::ACCEPT_LANGUAGE, "de");
    tester.reload().await;
    has_all(
        &written(&tester, "form:article"),
        &[
            r#"aria-label="Formatierung""#,
            r#"title="Fett""#,
            ">Überschrift 2</button>",
            r#"title="Rot""#,
            "{0} Zeichen",
            "Ziehen oder die Pfeiltasten nutzen",
        ],
    );
}

#[tokio::test]
async fn the_html_and_the_state_sent_are_cleaned_kept_and_heard() {
    let mut tester = page().await;
    tester.fire("form:article", FOCUS_EVENT).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_updated("known");
    tester.assert_not_updated("form:article");
    tester
        .fire_with(
            "form:article",
            CHANGE_EVENT,
            &[
                (
                    "text",
                    r#"<p class="antilia-text-center">Hi <span class="antilia-color-red">red</span><script>alert(1)</script><img src="x" onerror="alert(2)"></p>"#,
                ),
                ("anchor", "3"),
                ("head", "9"),
                ("top", "40"),
                ("left", "2"),
            ],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    assert!(
        now.starts_with(
            r#"<p class="antilia-text-center">Hi <span class="antilia-color-red">red</span><img src="x"></p> | ["focus", "change"] | anchor 3 head 9 top 40 left 2 | ResizableSize { width: None, height: None }"#
        ),
        "silently cleaned: {now}"
    );
    tester.fire_with("form:article", "resize", &[("height", "9000")]).await;
    assert!(known(&tester).contains("height: Some(800)"), "{}", known(&tester));
    tester
        .fire_with(
            "form:article",
            SAVE_EVENT,
            &[("text", "<p>Saved</p>"), ("anchor", "2"), ("head", "2")],
        )
        .await;
    tester
        .fire_with("form:article", BLUR_EVENT, &[("anchor", "4"), ("head", "4")])
        .await;
    let now = known(&tester);
    assert!(
        now.starts_with(r#"<p>Saved</p> | ["focus", "change", "change", "save", "blur"] | anchor 4 head 4"#),
        "{now}"
    );
    assert!(now.ends_with(r#"saved "<p>Saved</p>" | selected """#), "{now}");
    tester.reload().await;
    has_all(
        &written(&tester, "form:article"),
        &[
            r#"data-antilia-rich-text-state="{&quot;anchor&quot;:4,&quot;head&quot;:4,&quot;top&quot;:0,&quot;left&quot;:0}""#,
            r#"data-antilia-height="800""#,
            ">&lt;p&gt;Saved&lt;/p&gt;</textarea>",
        ],
    );
}

#[tokio::test]
async fn a_cleaning_that_reports_keeps_the_clean_html_and_tells_what_it_took_away() {
    let mut tester = page().await;
    tester
        .fire_with(
            "form:notes",
            CHANGE_EVENT,
            &[(
                "text",
                r#"<h1>Big</h1><p><b>bold</b> <a href="javascript:alert(1)">x</a><script>bad()</script></p>"#,
            )],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    assert!(
        now.contains(r#"| ["cleaned <a>, <h1>, <script>, href"] |"#),
        "the handler heard what was taken away: {now}"
    );
    assert!(now.contains(r#"| Big<p><b>bold</b> x</p> |"#), "{now}");
    assert!(now.contains("notes cleaned <a>, <h1>, <script>, href"), "{now}");
    tester
        .fire_with("form:notes", CHANGE_EVENT, &[("text", "<p><em>fine</em></p>")])
        .await;
    tester.reload().await;
    let now = known(&tester);
    assert!(
        now.contains("| <p><em>fine</em></p> |") && now.contains("notes cleaned |"),
        "{now}"
    );
}

#[tokio::test]
async fn a_cleaning_that_rejects_keeps_the_text_it_had_and_says_why() {
    let mut tester = page().await;
    tester
        .fire_with(
            "form:strict",
            CHANGE_EVENT,
            &[
                ("text", r#"<p>New <span class="antilia-color-blue">blue</span></p>"#),
                ("anchor", "1"),
            ],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    assert!(now.contains(r#"["cleaned class"]"#), "{now}");
    assert!(
        now.contains("| <p>Strict</p> | notes cleaned | strict cleaned class |"),
        "{now}"
    );
    tester
        .fire_with(
            "form:strict",
            CHANGE_EVENT,
            &[("text", r#"<p>New <span class="antilia-color-red">red</span></p>"#)],
        )
        .await;
    tester.reload().await;
    let now = known(&tester);
    assert!(
        now.contains(r#"| <p>New <span class="antilia-color-red">red</span></p> | notes cleaned | strict cleaned |"#),
        "{now}"
    );

    tester
        .form("form")
        .fill("strict", "<p>Posted<script>x()</script></p>")
        .submit_with("save")
        .await;
    tester.assert_feedback("messages", &["The text holds what the editor does not take: <script>"]);
    let now = known(&tester);
    assert!(
        now.contains(r#"<span class="antilia-color-red">red</span></p> | notes cleaned"#),
        "{now}"
    );
    assert!(
        written(&tester, "form:strict")
            .contains("&lt;p&gt;Posted&lt;script&gt;x()&lt;/script&gt;&lt;/p&gt;</textarea>"),
        "the editor keeps what the user typed"
    );
}

#[tokio::test]
async fn the_form_posts_the_html_cleaned_and_a_read_only_editor_keeps_its_own() {
    let mut tester = page().await;
    tester
        .form("form")
        .fill(
            "article",
            "<p>Posted <u>here</u><iframe src=\"https://x\"></iframe></p>",
        )
        .fill("notes", "<p>new <i>notes</i></p>")
        .fill("strict", "<p>Strict</p>")
        .submit_with("save")
        .await;
    tester.assert_status(StatusCode::OK);
    let now = known(&tester);
    assert!(now.starts_with(r#"<p>Posted <u>here</u></p> | ["submit"]"#), "{now}");
    assert!(now.contains("| <p>new <i>notes</i></p> |"), "{now}");

    tester.fire_with("form:article", SAVE_EVENT, &[]).await;
    tester
        .fire_with("form:notes", CHANGE_EVENT, &[("text", "<p>sent while read only</p>")])
        .await;
    tester.assert_status(StatusCode::OK);
    tester
        .form("form")
        .fill("article", "<p>Again</p>")
        .fill("notes", "<p>posted while read only</p>")
        .fill("strict", "<p>Strict</p>")
        .submit_with("save")
        .await;
    let now = known(&tester);
    assert!(now.starts_with("<p>Again</p>"), "{now}");
    assert!(now.contains("| <p>new <i>notes</i></p> |"), "{now}");
}

#[tokio::test]
async fn what_is_no_text_or_state_is_refused() {
    let long = "x".repeat(501);
    let most = (MOST_POSITION + 1).to_string();
    for fields in [
        vec![("text", long.as_str())],
        vec![("anchor", "-1")],
        vec![("head", "a")],
        vec![("top", most.as_str())],
        vec![("left", "1.5")],
    ] {
        let mut tester = page().await;
        tester.fire_with("form:article", CHANGE_EVENT, &fields).await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_state_reset_writes_the_editor_anew() {
    let mut state = RichTextState {
        anchor: 4,
        head: 9,
        top: 30,
        left: 2,
        size: ResizableSize::height(200),
        ..RichTextState::default()
    };
    assert!(!state.is_cursor());
    state.reset();
    assert_eq!(
        state,
        RichTextState {
            size: ResizableSize::height(200),
            revision: 1,
            ..RichTextState::default()
        }
    );
    let mut tester = page().await;
    let version = |html: &str| {
        html.split("data-bails-widget=\"")
            .nth(1)
            .unwrap_or("")
            .split('"')
            .next()
            .unwrap_or("")
            .to_owned()
    };
    let before = version(&written(&tester, "form:article"));
    tester
        .fire_with("form:article", CHANGE_EVENT, &[("anchor", "3"), ("head", "3")])
        .await;
    tester.reload().await;
    assert_eq!(
        before,
        version(&written(&tester, "form:article")),
        "the state is not in the version"
    );
}

#[test]
fn the_module_parses_html_through_the_policy_the_page_lets_through() {
    let module = include_str!("../modules/rich-text-editor.js");
    assert!(module.contains(&format!("createPolicy(\"{RICH_TEXT_TRUSTED_TYPES}\"")));
    assert!(!module.contains("window.DOMParser"), "Tiptap parses through the policy");
}

#[test]
fn the_tools_name_their_features_and_the_options_their_policy() {
    assert_eq!(RichTextTool::TextBackground.name(), "textBackground");
    assert_eq!(RichTextTool::AlignCenter.feature(), Some(RichTextFeature::TextAlign));
    assert_eq!(RichTextTool::Undo.feature(), None);
    let options = RichTextEditorOptions::default();
    assert!(!options.features.contains(&RichTextFeature::Mention));
    assert!(!options.features.contains(&RichTextFeature::Attachment));
    let policy = RichTextEditorOptions {
        colors: vec![RichTextColor::Blue],
        ..RichTextEditorOptions::of([RichTextFeature::TextColor])
    }
    .policy();
    let cleaned =
        policy.clean(r#"<p><span class="antilia-color-blue">a</span><span class="antilia-color-red">b</span></p>"#);
    assert_eq!(
        cleaned.html.as_str(),
        r#"<p><span class="antilia-color-blue">a</span><span>b</span></p>"#
    );
}

#[tokio::test]
async fn the_text_selected_is_heard_within_its_cap_and_none_for_a_cursor() {
    let mut tester = page().await;
    tester
        .fire_with(
            "form:article",
            CHANGE_EVENT,
            &[("anchor", "3"), ("head", "9"), ("selected", "llo wo")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    assert!(known(&tester).ends_with(r#"| selected "llo wo""#), "{}", known(&tester));
    tester
        .fire_with(
            "form:article",
            CHANGE_EVENT,
            &[("anchor", "4"), ("head", "4"), ("selected", "x")],
        )
        .await;
    assert!(known(&tester).ends_with(r#"| selected """#), "{}", known(&tester));
    let most = "é".repeat(MOST_SELECTED);
    tester
        .fire_with(
            "form:article",
            CHANGE_EVENT,
            &[("anchor", "1"), ("head", "9"), ("selected", &most)],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    for selected in ["é".repeat(MOST_SELECTED + 1), "a\u{0}b".to_owned()] {
        let mut tester = page().await;
        tester
            .fire_with(
                "form:article",
                CHANGE_EVENT,
                &[("anchor", "1"), ("head", "9"), ("selected", &selected)],
            )
            .await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn the_line_of_what_a_paste_lost_waits_empty_under_the_toolbar_once_asked() {
    let tester = page().await;
    const LINE: &str =
        r#"<div class="antilia-rich-text-notice" role="status"></div><div class="antilia-rich-text-scroller"#;
    let notes = written(&tester, "form:notes");
    assert!(notes.contains(LINE), "{notes}");
    assert!(notes.contains("Part of the paste was left out: {0}."), "{notes}");
    assert!(notes.contains("embedded content"), "{notes}");
    let article = written(&tester, "form:article");
    assert!(
        !article.contains("antilia-rich-text-notice") && !article.contains("pasteNotice"),
        "{article}"
    );
    // nothing to paste into
    let locked = written(&tester, "locked");
    assert!(!locked.contains("antilia-rich-text-notice"), "{locked}");
}

#[tokio::test]
async fn what_a_paste_lost_is_heard_by_an_editor_that_listens() {
    let mut tester = page().await;
    assert!(
        written(&tester, "form:article")
            .contains(r#"data-bails-on-rich-text-paste-cleaned="/editors?e=form:article.rich-text-paste-cleaned""#)
    );
    assert!(!written(&tester, "form:notes").contains("rich-text-paste-cleaned"));
    tester
        .fire_with(
            "form:article",
            PASTE_CLEANED_EVENT,
            &[("lost", r#"{"elements":{"font":2,"o:p":1},"attributes":{"style":3}}"#)],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    assert!(
        known(&tester).contains(r#"["paste lost <font>, <o:p>, style ({\"style\": 3})"]"#),
        "{}",
        known(&tester)
    );
    let many: String = (0..33)
        .map(|index| format!(r#""x{index}":1"#))
        .collect::<Vec<_>>()
        .join(",");
    let many = format!(r#"{{"elements":{{{many}}},"attributes":{{}}}}"#);
    let long = format!(
        r#"{{"elements":{{"a":1}},"attributes":{{"b":1}},"c":"{}"}}"#,
        "d".repeat(5000)
    );
    for lost in [
        many.as_str(),
        long.as_str(),
        r#"{"elements":{"<script>":1},"attributes":{}}"#,
        r#"{"elements":{"Font":1},"attributes":{}}"#,
        r#"{"elements":{"font":0},"attributes":{}}"#,
        r#"{"elements":{"font":-1},"attributes":{}}"#,
        r#"{"elements":{},"attributes":{},"more":1}"#,
        r#"["font"]"#,
    ] {
        let mut tester = page().await;
        tester
            .fire_with("form:article", PASTE_CLEANED_EVENT, &[("lost", lost)])
            .await;
        tester.assert_status(StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn an_editor_is_named_by_its_path_too_and_one_nothing_carries_fails_the_event() {
    let mut tester = page().await;
    tester.click("by_path").await;
    assert_eq!(tester.calls()[0].args, [json!("bails-form:notes"), json!("")]);
    tester.click("nowhere").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn an_editor_tells_whether_its_text_has_changes_not_saved() {
    let mut tester = page().await;
    tester
        .fire_with("form:article", SAVE_EVENT, &[("text", "<p>Saved</p>")])
        .await;
    let calls = tester.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].name, SAVED_CALL);
    assert_eq!(
        calls[0].args,
        [json!("article"), json!("<p>Saved</p>")],
        "the id of the template's"
    );
    tester.reload().await;
    let article = written(&tester, "form:article");
    has_all(
        &article,
        &[
            r#"data-antilia-rich-text-key="bails-form:article""#,
            r#"data-modified="false""#,
        ],
    );
    assert!(!article.contains("data-antilia-rich-text-saved"), "{article}");
    tester
        .fire_with("form:article", CHANGE_EVENT, &[("text", "<p>Changed</p>")])
        .await;
    tester.reload().await;
    has_all(
        &written(&tester, "form:article"),
        &[
            r#"data-modified="true""#,
            r#"data-antilia-rich-text-saved="&lt;p&gt;Saved&lt;/p&gt;""#,
        ],
    );
    assert!(
        !written(&tester, "form:notes").contains("data-modified"),
        "without a text saved, the browser tells"
    );
}
