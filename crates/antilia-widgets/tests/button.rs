//! The buttons (#404): variants, sizes, an icon or the icon alone, disabled, a link drawn as a button, busy while
//! calling, in the looks, and each state the server writes keeps the contract of `@antilia/rendered`.

mod markup_contract;

use antilia_widgets::{
    Button, ButtonExt, ButtonOptions, ButtonSize, ButtonVariant, Icon, Look, LookExt, WidgetsExt, font_awesome,
};
use bails::{
    App, Component, ComponentExt, Container, Form, Handle, Label, Link, Mode, Page, PageContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();
const EXPORT: Handle = Handle::new();

/// The icon of the contract's fixtures.
const SQUARE: Icon =
    Icon::svg(r#"<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false"><path d="M2 2h12v12H2z"></path></svg>"#);

#[template("templates/button.html")]
struct ButtonsView;

#[derive(Default, Serialize, Deserialize)]
struct Clicks {
    count: u32,
    exporting: bool,
}

struct ButtonsPage;

impl Page for ButtonsPage {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks::default())
    }

    fn build(_clicks: &Clicks) -> Box<dyn Component<Clicks>> {
        let save = |_: &Clicks| ButtonOptions::new("Save <&>");
        let link = |_: &Clicks| {
            ButtonOptions::default()
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Small)
        };
        Box::new(ButtonsView {
            text: Button::new(save).with_markup_id(),
            icon_text: Button::new(move |clicks: &Clicks| {
                save(clicks)
                    .icon(SQUARE)
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Small)
            })
            .with_markup_id(),
            icon_only: Button::new(move |clicks: &Clicks| {
                save(clicks)
                    .icon(SQUARE)
                    .variant(ButtonVariant::Danger)
                    .size(ButtonSize::Large)
                    .icon_only()
            })
            .with_markup_id(),
            font_icon: Button::new(move |clicks: &Clicks| {
                save(clicks)
                    .icon(Icon::font("fas fa-gear"))
                    .variant(ButtonVariant::Ghost)
            })
            .with_markup_id(),
            disabled: Button::new(save).enabled_when(|_: &Clicks| false).with_markup_id(),
            link: Button::new(link).with_markup_id(),
            disabled_link: Button::new(link).enabled_when(|_: &Clicks| false).with_markup_id(),
            calling: Button::new(move |clicks: &Clicks| save(clicks).busy_while_calling())
                .with_markup_id()
                .on("click", |clicks: &mut Clicks, cx| {
                    clicks.count += 1;
                    cx.add(&COUNT);
                }),
            submit: Button::new(|_: &Clicks| ButtonOptions::new("Send").icon(font_awesome::FLOPPY_DISK)),
            bootstrap: Button::labelled(|_: &Clicks| "Back".to_owned()).look(|_: &Clicks| Look::BOOTSTRAP),
            export: Button::new(|clicks: &Clicks| ButtonOptions::new("Export").busy(clicks.exporting))
                .handle(EXPORT)
                .on("click", |clicks: &mut Clicks, cx| {
                    clicks.exporting = true;
                    cx.add(&EXPORT);
                }),
            form: Form::new(buttons_view::Form {
                send: bails::Button::new(|clicks: &mut Clicks, cx| {
                    clicks.count += 10;
                    cx.add(&COUNT);
                })
                .drawn_as_button(|clicks: &Clicks| {
                    ButtonOptions::default()
                        .icon(SQUARE)
                        .variant(ButtonVariant::Primary)
                        .busy(clicks.count > 0)
                })
                .with_markup_id(),
                send_input: bails::Button::new(|_: &mut Clicks, _| {})
                    .drawn_as_button(|_: &Clicks| ButtonOptions::default().size(ButtonSize::Small)),
            }),
            drawn_link: Link::new(|clicks: &mut Clicks, cx| {
                clicks.count += 100;
                cx.add(&COUNT);
            })
            .drawn_as_button(move |clicks: &Clicks| save(clicks).icon(SQUARE))
            .with_markup_id(),
            drawn_button: Link::new(|_: &mut Clicks, _| {})
                .drawn_as_button(move |clicks: &Clicks| save(clicks).icon(SQUARE).icon_only()),
            drawn_disabled_button: Link::new(|_: &mut Clicks, _| {})
                .drawn_as_button(save)
                .enabled_when(|_: &Clicks| false),
            drawn_disabled: Link::new(|_: &mut Clicks, _| {})
                .drawn_as_button(save)
                .enabled_when(|_: &Clicks| false),
            drawn_unlabelled: Link::new(|_: &mut Clicks, _| {}).drawn_as_button(|_: &Clicks| ButtonOptions::new("")),
            framework: Container::new(buttons_view::Framework {
                inside: Link::new(|_: &mut Clicks, _| {}).drawn_as_button(save),
            })
            .look(|_: &Clicks| Look::BOOTSTRAP),
            count: Label::new(|clicks: &Clicks| clicks.count.to_string()).handle(COUNT),
        })
    }
}

#[template("templates/button_span.html")]
struct SpanView;

/// A page whose button is a `<span>`.
struct SpanPage;

impl Page for SpanPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(SpanView {
            button: Button::labelled(|_: &()| "Save".to_owned()),
        })
    }
}

fn app() -> App {
    App::builder()
        .mount::<ButtonsPage>("/buttons")
        .mount::<SpanPage>("/span")
        .widgets()
        .mode(Mode::Development)
        .build()
}

async fn page() -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<ButtonsPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The outer HTML of the button at `path`, without the paths of development.
fn written(tester: &Tester, path: &str) -> String {
    let html = tester.element(path).expect("the button is there").html().to_owned();
    html.replace(&format!(r#" bails:path="{path}""#), "")
}

#[tokio::test]
async fn a_button_writes_its_classes_its_type_and_its_label_escaped() {
    let tester = page().await;

    assert_eq!(
        written(&tester, "text"),
        concat!(
            r#"<button bails:id="text" class="ant-button ant-button--secondary ant-button--medium" type="button" "#,
            r#"id="bails-text"><span class="ant-button__label">Save &lt;&amp;&gt;</span></button>"#,
        )
    );
}

#[tokio::test]
async fn an_icon_only_button_names_itself_by_its_label() {
    let tester = page().await;

    let html = written(&tester, "icon_only");
    assert!(
        html.contains(r#"title="Save &lt;&amp;&gt;" aria-label="Save &lt;&amp;&gt;""#),
        "{html}"
    );
    assert!(html.contains("ant-button--icon-only"), "{html}");
    assert!(!html.contains("ant-button__label"), "{html}");
}

#[tokio::test]
async fn a_submit_keeps_its_type_and_font_awesome_draws_its_icon() {
    let tester = page().await;

    let html = written(&tester, "submit");
    assert!(html.contains(r#"type="submit""#), "{html}");
    assert!(!html.contains(r#"type="button""#), "{html}");
    assert!(
        html.contains(concat!(
            r#"<span class="ant-button__icon" aria-hidden="true"><svg class="antilia-svg-icon" aria-hidden="true" "#,
            r#"focusable="false" viewBox="0 0 448 512" width="0.875em" height="1em" fill="currentColor"><!--! Font "#,
            r#"Awesome Free 7.3.1"#,
        )),
        "{html}"
    );
}

#[tokio::test]
async fn a_button_in_bootstraps_look_takes_its_classes() {
    let tester = page().await;

    let html = written(&tester, "bootstrap");
    assert!(
        html.contains(
            r#"class="antilia-look-bootstrap ant-button btn ant-button--secondary btn-secondary ant-button--medium""#
        ),
        "{html}"
    );
}

#[tokio::test]
async fn a_click_reaches_the_handler_and_a_button_busy_while_calling_brings_the_module() {
    let mut tester = page().await;
    let html = tester.html().to_owned();
    assert!(html.contains("/widgets/modules/button-"), "{html}");
    assert!(html.contains("/widgets/button-"), "{html}");

    tester.click("calling").await;
    tester.assert_updated("count");
    tester.assert_text("count", "1");
}

#[tokio::test]
async fn a_button_that_is_no_button_nor_link_is_refused() {
    let mut span = Tester::new(app());
    span.start::<SpanPage>(()).await;
    span.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        span.html().contains("a Button is a &lt;button&gt; or an &lt;a&gt;"),
        "{}",
        span.html()
    );
}

#[tokio::test]
async fn a_button_the_state_makes_busy_says_so() {
    let mut tester = page().await;
    assert!(!written(&tester, "export").contains("busy"));

    tester.click("export").await;

    tester.assert_updated("export");
    let html = written(&tester, "export");
    assert!(html.contains("ant-button--medium ant-button--busy"), "{html}");
    assert!(html.contains(r#"aria-busy="true""#), "{html}");
}

#[tokio::test]
async fn a_forms_button_drawn_as_one_still_submits_it() {
    let mut tester = page().await;
    let html = written(&tester, "form:send");
    assert!(
        html.contains(r#"class="ant-button ant-button--primary ant-button--medium""#),
        "{html}"
    );
    assert!(!html.contains("type="), "{html}");
    assert!(html.contains("</svg></span>Send it</button>"), "{html}");
    let input = written(&tester, "form:send_input");
    assert!(
        input.contains(r#"class="ant-button ant-button--secondary ant-button--small""#),
        "{input}"
    );

    tester.form("form").submit_with("send").await;
    tester.assert_updated("count").assert_text("count", "10");
}

#[tokio::test]
async fn a_link_drawn_as_a_button_keeps_its_handler_and_takes_the_look_around_it() {
    let mut tester = page().await;
    let html = written(&tester, "drawn_link");
    assert!(
        html.contains(r#"</svg></span><span class="ant-button__label">Save &lt;&amp;&gt;</span></a>"#),
        "{html}"
    );
    tester.click("drawn_link").await;
    tester.assert_updated("count").assert_text("count", "100");

    let html = written(&tester, "drawn_button");
    assert!(html.contains(r#"type="button""#), "{html}");
    assert!(html.contains(r#"aria-label="Save &lt;&amp;&gt;""#), "{html}");
    assert!(!html.contains("ant-button__label"), "{html}");

    let html = written(&tester, "drawn_disabled_button");
    assert!(html.contains(r#"disabled="disabled""#), "{html}");
    let html = written(&tester, "drawn_disabled");
    assert!(html.contains(r#"aria-disabled="true""#), "{html}");
    assert!(!html.contains("href"), "{html}");
    let html = written(&tester, "drawn_unlabelled");
    assert!(html.ends_with(">Keep</button>"), "{html}");
    assert!(!html.contains("ant-button__label"), "{html}");

    let html = written(&tester, "framework:inside");
    assert!(html.contains("btn-secondary"), "{html}");
}

/// The states the server writes, each with a fixture of the contract and the button of the page that is it; `busy`
/// is the module's, which the browser test checks.
const WRITTEN: [(&str, &str, &str); 8] = [
    ("text", "text.html", "#bails-text"),
    ("icon-text", "icon-text.html", "#bails-icon_text"),
    ("icon-only", "icon-only.html", "#bails-icon_only"),
    ("font-icon", "font-icon.html", "#bails-font_icon"),
    ("disabled", "disabled.html", "#bails-disabled"),
    ("link", "link.html", "#bails-link"),
    ("disabled-link", "disabled-link.html", "#bails-disabled_link"),
    ("calling", "calling.html", "#bails-calling"),
];

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("button");
    let html = page().await.html().to_owned();

    for (state, fixture, element) in WRITTEN {
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, element),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                state == "busy" || WRITTEN.iter().any(|(s, f, _)| s == state && f == fixture),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}
