//! The application's component listeners (#181): what they hear of each component rendered, in a whole page and in an
//! Ajax answer, and how they change the start tags of the components' elements, but what Bails keeps: the attributes
//! it wrote on the tag, its own names, code, and URLs that could be code.

mod capture;

use std::fmt;
use std::sync::{Arc, Mutex};

use bails::lifecycle::{ComponentInfo, ComponentListener, ComponentTag};
use bails::{
    App, Button, Component, ComponentExt, Constant, Form, Handle, Label, Link, ListView, Markup, Mode, Page,
    PageContext, RenderContext, Result, TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use tracing::field::{self, Field};
use tracing::{Event, Level, Metadata, span};

const TITLE: Handle = Handle::new();

#[template("templates/component_listeners.html")]
struct RenderedView;

#[derive(Default, Deserialize, Serialize)]
struct Shown {
    name: String,
    clicks: u32,
}

/// An element alone, as an image's.
struct Bare;

impl Component<Shown> for Bare {
    fn render(&self, markup: &Markup, _state: &Shown, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }
}

/// A heading, a hidden label, two rows, a form, a link that counts, a plain link, an image, an SVG animation, a
/// `<meta>`, a `<base>` and a frame.
struct RenderedPage;

impl Page for RenderedPage {
    type Params = ();
    type State = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(RenderedView {
            title: Label::new(|state: &Shown| state.clicks).handle(TITLE),
            hidden: Label::new(Constant("Hidden")).visible_when(Constant(false)),
            rows: ListView::new(Constant(vec![1_u32, 2]), |key: u32| rendered_view::Rows {
                cell: Label::new(Constant(key)),
            }),
            form: Form::new(rendered_view::Form {
                name: TextField::new(lens!(Shown => name)),
                save: Button::new(|_: &mut Shown, _| {}),
            }),
            go: Link::new(|state: &mut Shown, cx| {
                state.clicks += 1;
                cx.add(&TITLE);
            }),
            plain: Label::new(Constant("Plain")),
            picture: Bare,
            animation: Bare,
            meta: Bare,
            base: Bare,
            frame: Bare,
        })
    }
}

/// What the listeners heard, in order.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// A listener that writes what it hears: the path, and the last part of the component's type.
#[derive(Clone, Default)]
struct Hearing(Heard);

/// The last part of a type's name, without its parameters: `Label` of `bails::components::Label<…>`.
fn short(type_name: &str) -> &str {
    let name = &type_name[..type_name.find('<').unwrap_or(type_name.len())];
    name.rsplit("::").next().unwrap_or(name)
}

impl ComponentListener for Hearing {
    fn render_started(&self, component: &ComponentInfo<'_>) {
        let line = format!("start {} {}", component.path(), short(component.component()));
        self.0.0.lock().unwrap().push(line);
    }

    fn render_finished(&self, component: &ComponentInfo<'_>) {
        let line = format!("finish {}", component.path());
        self.0.0.lock().unwrap().push(line);
    }
}

/// A listener that changes the tags with a function.
struct Tagging<F>(F);

impl<F> ComponentListener for Tagging<F>
where
    F: Fn(&ComponentInfo<'_>, &mut ComponentTag<'_>) + Send + Sync + 'static,
{
    fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
        (self.0)(component, tag);
    }
}

/// A listener that changes the tag at `path` with `change`, and nothing else.
fn at(
    path: &'static str,
    change: impl Fn(&mut ComponentTag<'_>) + Send + Sync + 'static,
) -> Tagging<impl Fn(&ComponentInfo<'_>, &mut ComponentTag<'_>) + Send + Sync + 'static> {
    Tagging(move |component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>| {
        if component.path().as_str() == path {
            change(tag);
        }
    })
}

/// A listener that panics, after a change, as it starts each component or changes its tag.
struct Panicking;

impl ComponentListener for Panicking {
    fn render_started(&self, component: &ComponentInfo<'_>) {
        if component.path().as_str() == "title" {
            panic!("a listener's own bug");
        }
    }

    fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
        if component.path().as_str() == "title" {
            tag.set("data-panicked", "yes");
            panic!("a listener's own bug");
        }
    }
}

fn app(mode: Mode, listen: impl FnOnce(bails::AppBuilder) -> bails::AppBuilder) -> App {
    listen(App::builder().mount::<RenderedPage>("/").mode(mode)).build()
}

/// The value of the attribute `name` of the element at `path`.
fn attribute(tester: &Tester, path: &str, name: &str) -> Option<String> {
    let element = tester.element(path).unwrap_or_else(|| panic!("no {path}"));
    element.attribute(name).map(str::to_owned)
}

// The log.

/// An event logged: its level and its fields, the message among them.
#[derive(Debug)]
struct Logged {
    level: Level,
    fields: Vec<(String, String)>,
}

impl Logged {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value.as_str())
    }
}

impl field::Visit for Logged {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields.push((field.name().to_owned(), value.to_owned()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields.push((field.name().to_owned(), format!("{value:?}")));
    }
}

/// What this thread logs while the test runs.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<Logged>>>);

impl Logs {
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let logs = Self::default();
        let guard = capture::set_default(logs.clone());
        (logs, guard)
    }

    /// What was logged at `level`, which it forgets.
    fn take(&self, level: Level) -> Vec<Logged> {
        let mut all = self.0.lock().unwrap();
        let (taken, others): (Vec<_>, Vec<_>) = all.drain(..).partition(|logged| logged.level == level);
        *all = others;
        taken
    }

    fn text(&self) -> String {
        format!("{:?}", self.0.lock().unwrap())
    }
}

impl tracing::Subscriber for Logs {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut logged = Logged {
            level: *event.metadata().level(),
            fields: Vec::new(),
        };
        event.record(&mut logged);
        self.0.lock().unwrap().push(logged);
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

// The tests.

#[tokio::test]
async fn each_visible_component_is_heard_as_it_renders_in_a_page_and_in_an_ajax_answer() {
    let hearing = Hearing::default();
    let heard = hearing.0.clone();
    let mut tester = Tester::new(app(Mode::Development, |app| app.component_listener(hearing)));

    tester.start::<RenderedPage>(()).await.assert_status(StatusCode::OK);
    assert_eq!(
        heard.take(),
        [
            "start title Label",
            "finish title",
            "start rows ListView",
            "start rows:1 Container",
            "start rows:1:cell Label",
            "finish rows:1:cell",
            "finish rows:1",
            "start rows:2 Container",
            "start rows:2:cell Label",
            "finish rows:2:cell",
            "finish rows:2",
            "finish rows",
            "start form Form",
            "start form:name TextField",
            "finish form:name",
            "start form:save Button",
            "finish form:save",
            "finish form",
            "start go Link",
            "finish go",
            "start plain Label",
            "finish plain",
            "start picture Bare",
            "finish picture",
            "start animation Bare",
            "finish animation",
            "start meta Bare",
            "finish meta",
            "start base Bare",
            "finish base",
            "start frame Bare",
            "finish frame",
        ],
        "the hidden label is not heard, and each row is, in the container a list puts it in"
    );

    tester.click("go").await.assert_text("title", "1");
    assert_eq!(heard.take(), ["start title Label", "finish title"]);
}

#[tokio::test]
async fn a_listener_adds_a_test_id_appends_a_class_and_removes_an_attribute_and_the_next_sees_it() {
    let seen = Heard::default();
    let saw = seen.clone();
    let mut tester = Tester::new(app(Mode::Development, |app| {
        app.component_listener(Tagging(|component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>| {
            tag.set("data-testid", component.path().as_str());
            if tag.element() == "h1" {
                tag.append("class", "tracked", " ").remove("title");
            }
        }))
        .component_listener(Tagging(
            move |component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>| {
                if component.path().as_str() == "title" {
                    let line = format!(
                        "{:?} {:?} {:?}",
                        tag.attribute("class"),
                        tag.attribute("title"),
                        tag.attribute("data-testid")
                    );
                    saw.0.lock().unwrap().push(line);
                }
            },
        ))
    }));

    tester.start::<RenderedPage>(()).await.assert_status(StatusCode::OK);
    assert_eq!(attribute(&tester, "title", "data-testid").as_deref(), Some("title"));
    assert_eq!(attribute(&tester, "title", "class").as_deref(), Some("heading tracked"));
    assert_eq!(attribute(&tester, "title", "title"), None);
    assert_eq!(
        attribute(&tester, "rows:2:cell", "data-testid").as_deref(),
        Some("rows:2:cell")
    );
    assert_eq!(
        attribute(&tester, "form:name", "data-testid").as_deref(),
        Some("form:name")
    );
    assert_eq!(
        seen.take(),
        [r#"Some("heading tracked") None Some("title")"#],
        "the second listener reads the first one's changes"
    );

    tester.click("go").await.assert_text("title", "1");
    assert_eq!(
        attribute(&tester, "title", "data-testid").as_deref(),
        Some("title"),
        "an Ajax answer's elements are changed too"
    );
}

/// A change a listener makes to a tag.
type Change = fn(&mut ComponentTag<'_>);

/// The changes Bails refuses, at the path of the element they are made to: what it keeps for itself, code, and what it
/// wrote on the tag.
fn kept() -> Vec<(&'static str, &'static str, Change)> {
    vec![
        ("id", "title", |tag| {
            tag.set("id", "other");
        }),
        ("ID", "title", |tag| {
            tag.remove("ID");
        }),
        ("nonce", "title", |tag| {
            tag.set("nonce", "guessed");
        }),
        ("style", "title", |tag| {
            tag.set("style", "color: red");
        }),
        ("srcdoc", "title", |tag| {
            tag.set("srcdoc", "<script>alert(1)</script>");
        }),
        ("onclick", "title", |tag| {
            tag.set("onclick", "alert(1)");
        }),
        ("OnMouseOver", "plain", |tag| {
            tag.append("OnMouseOver", "alert(1)", ";");
        }),
        ("data-bails-on-click", "plain", |tag| {
            tag.set("data-bails-on-click", "/elsewhere");
        }),
        ("data-bails-ajax", "go", |tag| {
            tag.remove("data-bails-ajax");
        }),
        ("bails:id", "title", |tag| {
            tag.set_flag("bails:id");
        }),
        ("a b", "title", |tag| {
            tag.set("a b", "x");
        }),
        ("x\"><script>", "title", |tag| {
            tag.set_flag("x\"><script>");
        }),
        // What Bails wrote on the tag: the event URLs, a form's method and enctype, a control's name.
        ("href", "go", |tag| {
            tag.set("href", "/elsewhere");
        }),
        ("action", "form", |tag| {
            tag.set("action", "/elsewhere");
        }),
        ("method", "form", |tag| {
            tag.set("method", "get");
        }),
        ("enctype", "form", |tag| {
            tag.set("enctype", "text/plain");
        }),
        ("name", "form:name", |tag| {
            tag.remove("name");
        }),
        ("name", "form:save", |tag| {
            tag.set("name", "other");
        }),
        // What drives another attribute, sends the page elsewhere, or opens a frame.
        ("to", "animation", |tag| {
            tag.set("to", "javascript:alert(1)");
        }),
        ("from", "animation", |tag| {
            tag.set("from", "javascript:alert(1)");
        }),
        ("values", "animation", |tag| {
            tag.set("values", "javascript:alert(1);/x");
        }),
        ("by", "animation", |tag| {
            tag.set("by", "1");
        }),
        ("attributeName", "animation", |tag| {
            tag.set("attributeName", "href");
        }),
        ("content", "meta", |tag| {
            tag.set("content", "0;url=https://evil.example/");
        }),
        ("http-equiv", "meta", |tag| {
            tag.set("http-equiv", "refresh");
        }),
        ("href", "base", |tag| {
            tag.set("href", "https://evil.example/");
        }),
        ("sandbox", "frame", |tag| {
            tag.remove("sandbox");
        }),
        ("allow", "frame", |tag| {
            tag.set("allow", "camera");
        }),
    ]
}

#[tokio::test]
async fn what_bails_keeps_fails_the_render_in_development_naming_the_listener_and_the_attribute() {
    for (attribute, path, change) in kept() {
        let mut tester = Tester::new(app(Mode::Development, |app| app.component_listener(at(path, change))));
        tester.start::<RenderedPage>(()).await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        let html = tester.html();
        assert!(html.contains("Tagging"), "{attribute}: the listener is named: {html}");
        if attribute
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':'))
        {
            let named = format!("`{attribute}`");
            assert!(html.contains(&named), "{attribute}: the attribute is named: {html}");
        }
    }
}

#[tokio::test]
async fn what_bails_keeps_is_left_out_in_production_with_a_warning_without_the_value() {
    let (logs, _guard) = Logs::capture();
    let before = {
        let mut tester = Tester::new(app(Mode::Production, |app| app));
        tester.start::<RenderedPage>(()).await;
        tester.html().to_owned()
    };
    for (attribute, path, change) in kept() {
        let mut tester = Tester::new(app(Mode::Production, |app| app.component_listener(at(path, change))));
        tester.start::<RenderedPage>(()).await.assert_status(StatusCode::OK);
        assert_eq!(
            strip_secrets(tester.html()),
            strip_secrets(&before),
            "{attribute}: the page is as without the listener"
        );
        let warnings = logs.take(Level::WARN);
        assert_eq!(warnings.len(), 1, "{attribute}: {warnings:#?}");
        let warned = &warnings[0];
        assert!(warned.field("listener").unwrap().contains("Tagging"), "{warned:?}");
        assert_eq!(
            warned.field("attribute"),
            Some(attribute.escape_debug().to_string().as_str()),
            "{warned:?}"
        );
        assert_eq!(warned.field("component"), Some(path), "{warned:?}");
    }
    let text = logs.text();
    for value in [
        "other",
        "guessed",
        "color: red",
        "alert(1)",
        "/elsewhere",
        "text/plain",
        "evil.example",
        "refresh",
        "camera",
    ] {
        assert!(!text.contains(value), "no value is logged: {value} in {text}");
    }
}

/// The page's HTML without what changes from one visit to the next: the tokens, the state and the event URLs' keys.
fn strip_secrets(html: &str) -> String {
    let mut stripped = String::with_capacity(html.len());
    let mut in_value = false;
    let mut value = String::new();
    for c in html.chars() {
        if in_value {
            if c == '"' {
                in_value = false;
                let secret = value.len() > 20 || value.contains('~') || value.contains("s=");
                stripped.push_str(if secret { "…" } else { &value });
                stripped.push('"');
                value.clear();
            } else {
                value.push(c);
            }
        } else {
            stripped.push(c);
            if c == '"' {
                in_value = true;
            }
        }
    }
    stripped
}

/// A URL a listener writes, at the path and into the attribute, and whether Bails takes it.
const URLS: &[(&str, &str, &str, bool)] = &[
    ("plain", "href", "https://example.com/a", true),
    ("plain", "href", "mailto:ana@example.com", true),
    ("plain", "href", "/a?b=c#d", true),
    ("plain", "href", "javascript:alert(1)", false),
    ("plain", "href", "JavaScript:alert(1)", false),
    ("plain", "href", "java%73cript:alert(1)", false),
    ("plain", "href", "java\tscript:alert(1)", false),
    ("plain", "href", "data:image/png;base64,AAAA", false),
    ("plain", "href", "https://ana@evil.example/", false),
    ("plain", "href", "/\\evil.example", false),
    ("plain", "xlink:href", "javascript:alert(1)", false),
    ("plain", "ping", "https://a.example/p /q", true),
    ("plain", "ping", "https://a.example/p javascript:alert(1)", false),
    ("title", "cite", "vbscript:x", false),
    ("picture", "src", "data:image/png;base64,AAAA", true),
    ("picture", "src", "data:text/html,alert(1)", false),
    ("picture", "srcset", "/a.png 1x, data:image/png;base64,AA,BB 2x", true),
    ("picture", "srcset", "/a.png 1x, javascript:alert(1) 2x", false),
    ("picture", "srcset", "/a.png 1x,javascript:alert(1)", false),
    ("form:save", "formaction", "javascript:alert(1)", false),
];

#[tokio::test]
async fn the_urls_a_listener_writes_are_checked() {
    for &(path, name, url, taken) in URLS {
        for mode in [Mode::Development, Mode::Production] {
            let mut tester = Tester::new(app(mode, |app| {
                app.component_listener(at(path, move |tag| {
                    tag.set(name, url);
                }))
            }));
            tester.start::<RenderedPage>(()).await;
            let case = format!("{path} {name}={url:?} in {mode:?}");
            if taken {
                tester.assert_status(StatusCode::OK);
                let written = format!("{name}=\"{url}\"");
                assert!(tester.html().contains(&written), "{case}: {}", tester.html());
            } else if mode == Mode::Development {
                tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
                assert!(!tester.html().contains("alert(1)"), "{case}: no value shown");
            } else {
                tester.assert_status(StatusCode::OK);
                assert!(!tester.html().contains(url), "{case}: left out");
            }
        }
    }
}

#[tokio::test]
async fn a_url_appended_is_checked_whole() {
    let mut tester = Tester::new(app(Mode::Production, |app| {
        app.component_listener(at("picture", |tag| {
            tag.append("srcset", "javascript:alert(1) 2x", ", ");
        }))
        .component_listener(at("plain", |tag| {
            tag.append("href", "?from=menu", "");
        }))
    }));
    tester.start::<RenderedPage>(()).await.assert_status(StatusCode::OK);
    let html = tester.html();
    assert!(html.contains(r#"srcset="/a.png 1x""#), "{html}");
    assert!(html.contains(r#"href="/start?from=menu""#), "{html}");
}

#[tokio::test]
async fn a_listener_that_panics_is_logged_its_changes_are_left_out_and_the_page_is_served() {
    let (logs, _guard) = Logs::capture();
    let mut tester = Tester::new(app(Mode::Development, |app| {
        app.component_listener(Panicking).component_listener(at("title", |tag| {
            tag.set("data-after", "yes");
        }))
    }));

    tester.start::<RenderedPage>(()).await.assert_status(StatusCode::OK);
    assert_eq!(attribute(&tester, "title", "data-panicked"), None);
    assert_eq!(attribute(&tester, "title", "data-after").as_deref(), Some("yes"));
    let errors = logs.take(Level::ERROR);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert!(
        errors
            .iter()
            .all(|logged| logged.field("listener").is_some_and(|name| name.ends_with("Panicking"))),
        "{errors:#?}"
    );
}
