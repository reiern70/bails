//! The widgets that need no event of their own on a stateless page (#1529), and the notifications of its layout.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use antilia_widgets::{
    Breadcrumb, Clipboard, ClipboardOptions, Crumb, Icon, Notification, Notifications, NotifyExt, ProgressBar,
    ProgressOptions, RichTextPolicy, RichTextView, WidgetTextsExt, WidgetsExt,
};
use bails::form::Level;
use bails::lifecycle::{PageInfo, PageListener};
use bails::{App, Component, Link, Mode, Page, PageContext, Result, Texts, template};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/stateless_page.html")]
struct PublicView;

#[template("templates/stateless_page_leaving.html")]
struct LeavingView;

#[derive(Default, Serialize, Deserialize)]
struct Public {
    #[serde(default)]
    notice: Option<String>,
}

struct PublicPage;

impl Page for PublicPage {
    type Params = Public;
    type State = Public;

    async fn init(params: Public, _cx: &PageContext<'_>) -> Result<Public> {
        Ok(params)
    }

    fn build(_public: &Public) -> Box<dyn Component<Public>> {
        Box::new(PublicView {
            notifications: Notifications::new().feedback().showing(|public: &Public| {
                let notice = public.notice.as_ref();
                notice
                    .map(|text| Notification::new(Level::Info, text))
                    .into_iter()
                    .collect()
            }),
            trail: Breadcrumb::new(|_: &Public| {
                vec![
                    Crumb::link("home", "/").labelled("Home"),
                    Crumb::text("public").labelled("Public"),
                ]
            }),
            progress: ProgressBar::new(|_: &Public| ProgressOptions::new(Some(40.0))),
            copy: Clipboard::new(|_: &Public| ClipboardOptions::new("A-1")),
            icon: Icon::font("fa-solid fa-house"),
            text: RichTextView::new(
                |_: &Public| "<p>Some <b>text</b></p>".to_owned(),
                RichTextPolicy::default(),
            ),
        })
    }

    fn stateless() -> bool {
        true
    }
}

/// A page whose link notifies and goes to the public one.
struct LeavingPage;

impl Page for LeavingPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LeavingView {
            leave: Link::new(|_: &mut (), cx| {
                cx.notify(Level::Success, "Signed out.");
                if let Err(error) = cx.redirect::<PublicPage>(Public::default()) {
                    cx.fail(error);
                }
            }),
        })
    }
}

/// How many versions of the public page were saved.
#[derive(Clone, Default)]
struct Saved(Arc<AtomicUsize>);

impl PageListener for Saved {
    fn saved(&self, page: &PageInfo<'_>) {
        self.0.fetch_add(usize::from(page.is::<PublicPage>()), Relaxed);
    }
}

fn app() -> (App, Saved) {
    let saved = Saved::default();
    let texts = Texts::builder()
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .texts(texts)
        .mode(Mode::Development)
        .mount::<PublicPage>("/public")
        .mount::<LeavingPage>("/leaving")
        .page_listener(saved.clone())
        .widgets()
        .build();
    (app, saved)
}

#[track_caller]
fn assert_formless(tester: &Tester) {
    tester.assert_status(StatusCode::OK).assert_not_contains("<form");
    assert!(tester.element("notifications:incoming").is_some());
}

/// The HTML of the stack of the render's notifications.
fn stack(tester: &Tester) -> String {
    tester
        .element("notifications:incoming")
        .expect("the stack of the render")
        .html()
        .to_owned()
}

#[tokio::test]
async fn a_stateless_page_with_notifications_and_widgets_without_events_stores_nothing() {
    let (app, saved) = app();
    let mut tester = Tester::new(app);
    tester.start::<PublicPage>(Public::default()).await;

    assert_formless(&tester);
    assert!(!stack(&tester).contains("antilia-notification-body"));
    for written in ["Home", "40%", "A-1", "fa-house", "<p>Some <b>text</b></p>"] {
        tester.assert_contains(written);
    }
    assert!(tester.take_set_cookies().is_empty());
    assert_eq!(saved.0.load(Relaxed), 0);
}

#[tokio::test]
async fn a_stateless_page_shows_a_notification_only_the_module_closes() {
    let (app, saved) = app();
    let mut tester = Tester::new(app);
    let notice = Some("Closed on Monday.".to_owned());
    tester.start::<PublicPage>(Public { notice }).await;

    assert_formless(&tester);
    let stack = stack(&tester);
    assert!(stack.contains("Closed on Monday."), "{stack}");
    assert!(
        stack.contains("<button type=\"button\" class=\"antilia-notification-close\""),
        "{stack}"
    );
    assert!(tester.take_set_cookies().is_empty());
    assert_eq!(saved.0.load(Relaxed), 0);
}

#[tokio::test]
async fn a_stateless_page_shows_the_notification_of_the_page_before_once() {
    let (app, saved) = app();
    let mut tester = Tester::new(app);
    tester.start::<LeavingPage>(()).await;

    tester.click("leave").await;
    assert_formless(&tester);
    assert!(stack(&tester).contains("Signed out."));
    tester.start::<PublicPage>(Public::default()).await;
    assert_formless(&tester);
    assert!(!stack(&tester).contains("Signed out."));
    assert_eq!(saved.0.load(Relaxed), 0);
}
