//! The notifications (#63), rendered on the server (#229): their stacks, their templates and the form a browser
//! without JavaScript posts; the page's feedback messages written as notifications, in the markup Advanced Widgets'
//! style sheets draw, with their texts as text, in the page's language and look; an Ajax update that brings those of a
//! new render beside those shown; the notifications handlers send, as calls of the widgets' own module; a page
//! without JavaScript, which shows them and loads its next version without them; and the markup of each state the
//! server writes is that of the contract of `@antilia/rendered` (#400). A kind of the application's own, with its
//! class, icon and title, a notification of markup the server writes in the Ajax answer, or in the page after a
//! redirect or without JavaScript (#1025), and closing them all (#405). A notification the user cannot close, and a
//! kind without an icon (#442). A stack in each place, and a notification in a place of its own (#461).

mod markup_contract;

use std::collections::BTreeSet;

use antilia_widgets::{Kind, Look, Notification, Notifications, NotifyExt, Position, WidgetTextsExt, WidgetsExt};
use bails::form::Level;
use bails::html::TrustedHtml;
use bails::{
    App, Button, Component, ComponentExt, Form, Handle, Link, Mode, Page, PageContext, Result, SealedSessionStore,
    SealingKey, TextField, lens, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const NOTIFICATIONS: Handle = Handle::new();
const ORDER_INSIDE: Handle = Handle::new();

#[template("templates/notices.html")]
struct NoticesView;

/// How the page is set up, from its URL.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Setup {
    /// The notifications stack at the bottom.
    #[serde(default)]
    bottom: bool,
    /// They take Bootstrap's look.
    #[serde(default)]
    bootstrap: bool,
    /// They know the kind `note`; or one named `Note`, which is no name, when `bad`.
    #[serde(default)]
    kinds: bool,
    #[serde(default)]
    bad: bool,
    /// They leave out the feedback of the form `order`, which shows its own.
    #[serde(default)]
    apart: bool,
    /// The filter of their feedback.
    #[serde(default)]
    filter: Filter,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
enum Filter {
    #[default]
    None,
    Least,
    Only,
    Matching,
}

/// The icon of the kind `note`.
const BULB: &str = "M9 21c0 .55.45 1 1 1h4c.55 0 1-.45 1-1v-1H9v1z";

#[derive(Default, Serialize, Deserialize)]
struct Notices {
    setup: Setup,
    name: String,
    saved: u32,
    /// The notifications in the form show one of their own.
    pinned: bool,
}

struct NoticesPage;

impl Page for NoticesPage {
    type Params = Setup;
    type State = Notices;

    async fn init(setup: Setup, _cx: &PageContext<'_>) -> Result<Notices> {
        Ok(Notices {
            setup,
            ..Notices::default()
        })
    }

    fn build(notices: &Notices) -> Box<dyn Component<Notices>> {
        let position = if notices.setup.bottom {
            Position::BottomCenter
        } else {
            Position::TopRight
        };
        let mut notifications = Notifications::new();
        if notices.setup.kinds {
            notifications = notifications
                .kind(Kind::new("note", "Note").icon(BULB))
                .kind(Kind::new("bare", "Bare").without_icon());
        }
        if notices.setup.bad {
            notifications = notifications.kind(Kind::new("Note", "Note"));
        }
        if notices.setup.apart {
            notifications = notifications.feedback_without("order");
        }
        notifications = match notices.setup.filter {
            Filter::Least => notifications.feedback_at_least(Level::Warning),
            Filter::Only => notifications.feedback_only(Level::Success),
            Filter::Matching => notifications
                .feedback_matching(|message| message.text().plain() > Some("5"))
                .feedback_matching(|message| message.text().plain() != Some("7")),
            Filter::None => notifications,
        };
        if notices.setup.bootstrap {
            notifications = notifications.look(|_: &Notices| Look::BOOTSTRAP);
        }
        Box::new(NoticesView {
            notifications: notifications.feedback().position(position).handle(NOTIFICATIONS),
            greet: Link::new(|_: &mut Notices, cx| {
                cx.info("Hello <b>you</b>.");
                cx.add(&NOTIFICATIONS);
            }),
            warn: Link::new(|_: &mut Notices, cx| cx.message_for(cx.path().clone(), Level::Warning, "Careful.")),
            many: Link::new(|_: &mut Notices, cx| {
                for at in 1..=7 {
                    cx.success(at.to_string());
                }
                cx.error("Last.");
                cx.add(&NOTIFICATIONS);
            }),
            notify: Link::new(|_: &mut Notices, cx| cx.notify(Level::Error, "No <b>way</b>.")),
            noted: Link::new(|_: &mut Notices, cx| {
                cx.notify_with(Notification::new(Level::Warning, "Mind <b>it</b>.").kind("note"));
            }),
            tip: Link::new(|_: &mut Notices, cx| {
                cx.info("Hello.");
                let html = TrustedHtml::trust("Press <kbd>Escape</kbd>.");
                cx.notify_with(Notification::markup(Level::Info, html).kind("note"));
                let html = TrustedHtml::trust("<b>Failed</b>.");
                cx.notify_with(Notification::markup(Level::Error, html).title("<Oops>"));
                cx.notify_with(Notification::markup(Level::Info, TrustedHtml::trust("<i>Gone</i>")).kind("gone"));
            }),
            stay: Link::new(|_: &mut Notices, cx| {
                cx.notify_with(Notification::new(Level::Warning, "Wait <b>here</b>.").closable(false));
                let html = TrustedHtml::trust("<i>Bare</i>");
                cx.notify_with(Notification::markup(Level::Info, html).kind("bare").closable(false));
                cx.notify(Level::Info, "Closable.");
            }),
            away: Link::new(|_: &mut Notices, cx| {
                let html = TrustedHtml::trust("<b>Moved</b>.");
                cx.notify_with(Notification::markup(Level::Info, html).title("<Away>").kind("note"));
                cx.notify(Level::Info, "Plain <b>text</b>.");
                let setup = Setup {
                    kinds: true,
                    ..Setup::default()
                };
                if let Err(error) = cx.redirect::<NoticesPage>(setup) {
                    cx.fail(error);
                }
            }),
            placed: Link::new(|_: &mut Notices, cx| {
                cx.info("Hello <b>you</b>.");
                let html = TrustedHtml::trust("Mind the stairs.");
                cx.notify_with(Notification::markup(Level::Warning, html).position(Position::MiddleLeft));
            }),
            there: Link::new(|_: &mut Notices, cx| {
                cx.notify_with(Notification::new(Level::Success, "There.").position(Position::BottomLeft));
            }),
            close: Link::new(|_: &mut Notices, cx| {
                cx.notify(Level::Info, "After.");
                cx.close_notifications();
            }),
            aimed: Link::new(|_: &mut Notices, cx| {
                cx.info("Hello.");
                cx.add(&NOTIFICATIONS);
                cx.notify_in("order:inside", Notification::new(Level::Info, "Inside."));
            }),
            again: Link::new(|notices: &mut Notices, cx| {
                notices.pinned = true;
                cx.close_notifications();
                cx.add(&ORDER_INSIDE);
            }),
            order: Form::new(notices_view::Order {
                name: TextField::new(lens!(Notices => name)).required(),
                inside: Notifications::new()
                    .feedback_within("save")
                    .showing(|notices: &Notices| {
                        let pinned = Notification::new(Level::Warning, "Pinned.").title("Pin");
                        notices.pinned.then_some(pinned).into_iter().collect()
                    })
                    .handle(ORDER_INSIDE),
                save: Button::new(|notices: &mut Notices, cx| {
                    notices.saved += 1;
                    cx.success("Saved.");
                }),
            }),
        })
    }
}

fn app() -> App {
    App::builder()
        .mode(Mode::Development)
        .mount::<NoticesPage>("/notices")
        .widgets()
        .build()
}

async fn notices(setup: Setup) -> Tester {
    let mut tester = Tester::new(app());
    tester.start::<NoticesPage>(setup).await;
    tester
}

/// The outer HTML of the component at `path`.
fn html(tester: &Tester, path: &str) -> String {
    tester
        .element(path)
        .unwrap_or_else(|| panic!("no element at {path}"))
        .html()
        .to_owned()
}

/// The HTML of the stack of the render's notifications of the component at `path`.
fn incoming(tester: &Tester, path: &str) -> String {
    let form = format!("{path}:dismiss");
    let stack = if tester.element(&form).is_some() { &form } else { path };
    html(tester, &format!("{stack}:incoming"))
}

/// The notifications written in `html`, outside templates: their levels and their texts, in order.
fn written(html: &str) -> Vec<(String, String)> {
    let html = html.split("<template").next().unwrap_or_default();
    html.split("<div class=\"antilia-notification ")
        .skip(1)
        .map(|notification| {
            let level = between(notification, "data-type=\"", "\"");
            let body = between(notification, "class=\"antilia-notification-body\">", "</div>");
            (level.to_owned(), body.to_owned())
        })
        .collect()
}

/// What `text` holds between `start` and the next `end`; empty when it has no `start`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    text.split_once(start)
        .and_then(|(_, rest)| rest.split_once(end))
        .map_or("", |(inside, _)| inside)
}

/// The version of the live stack of the component at `path`, which updates leave alone while it stays the same.
fn live_version(tester: &Tester, path: &str) -> String {
    let html = html(tester, path);
    let live = between(&html, "data-antilia-notifications-live=\"", ">");
    between(live, "data-bails-widget=\"", "\"").to_owned()
}

/// The notifications the calls of the answer or of the page show.
fn shown(tester: &Tester) -> Vec<Value> {
    tester
        .calls()
        .into_iter()
        .filter(|call| call.name == "antilia.notifications.show")
        .map(|call| {
            assert_eq!(call.args.len(), 1);
            call.args[0].clone()
        })
        .collect()
}

#[tokio::test]
async fn the_notifications_are_a_live_stack_a_stack_of_the_render_and_templates() {
    let tester = notices(Setup::default()).await;
    tester
        .assert_attribute("notifications", "class", "antilia-notifications")
        .assert_attribute("notifications", "data-antilia-notifications", "top-right")
        .assert_attribute("notifications", "data-max", "5")
        .assert_attribute("notifications", "data-pause-on-hover", "true")
        .assert_no_attribute("notifications", "data-antilia")
        .assert_no_attribute("notifications", "data-bails-widget");
    let html = html(&tester, "notifications");

    // The live stacks, which updates leave alone, empty: one in each place, its own first.
    assert!(
        html.contains(
            "<section class=\"antilia-notifications-stack antilia-notifications-stack-top-right\" \
             aria-label=\"Notifications\" aria-live=\"polite\" aria-relevant=\"additions\" \
             popover=\"manual\" data-antilia-notifications-live=\"top-right\" data-bails-widget=\""
        ),
        "{html}"
    );
    assert_eq!(live_version(&tester, "notifications").len(), 8);
    let places: Vec<&str> = html
        .split("data-antilia-notifications-live=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap_or_default())
        .collect();
    assert_eq!(
        places,
        [
            "top-right",
            "top-left",
            "top-center",
            "middle-left",
            "middle-right",
            "bottom-left",
            "bottom-center",
            "bottom-right"
        ]
    );
    let versions: BTreeSet<&str> = html
        .split("data-antilia-notifications-live=\"")
        .skip(1)
        .map(|rest| between(rest, "data-bails-widget=\"", "\""))
        .collect();
    assert_eq!(versions.len(), 8, "a version of each stack's own");

    // The stack of the render, empty, without the form a browser without JavaScript posts (#1529).
    assert!(tester.element("notifications:dismiss").is_none(), "{html}");
    tester
        .assert_attribute(
            "notifications:incoming",
            "class",
            "antilia-notifications-stack antilia-notifications-stack-top-right",
        )
        .assert_attribute("notifications:incoming", "aria-label", "Notifications")
        .assert_attribute("notifications:incoming", "data-antilia-notifications-incoming", "")
        .assert_no_attribute("notifications:incoming", "aria-live");
    assert!(written(&html).is_empty(), "{html}");

    // A template of each level, titled by its level, whose button submits nothing.
    for (level, title, role, timeout) in [
        ("success", "Success", "status", "5000"),
        ("info", "Information", "status", "5000"),
        ("warning", "Warning", "alert", "5000"),
        ("error", "Error", "alert", "0"),
    ] {
        let template = between(
            &html,
            &format!("<template data-antilia-notification=\"{level}\">"),
            "</template>",
        );
        assert!(
            template.starts_with(&format!(
                "<div class=\"antilia-notification antilia-notification-{level}\" role=\"{role}\" \
                 aria-atomic=\"true\" data-type=\"{level}\" data-timeout=\"{timeout}\">"
            )),
            "{template}"
        );
        assert!(
            template.contains(&format!("<span class=\"antilia-notification-title\">{title}</span>")),
            "{template}"
        );
        assert!(
            template.contains(
                "<button type=\"button\" class=\"antilia-notification-close\" title=\"Close\" aria-label=\"Close\">\
                 \u{d7}</button>"
            ),
            "{template}"
        );
        assert!(
            template.contains("<div class=\"antilia-notification-body\"></div>"),
            "{template}"
        );
        assert!(
            template.contains("<svg class=\"antilia-notification-icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\""),
            "{template}"
        );
    }
}

#[tokio::test]
async fn the_page_asks_for_the_widgets_own_module_and_advanced_widgets_style_sheets_not_its_script() {
    let tester = notices(Setup::default()).await;
    let head = tester.head();
    let asks = |start: &str, end: &str| {
        head.iter()
            .any(|item| item.url.starts_with(start) && item.url.ends_with(end))
    };
    assert!(asks("/_bails/widgets/modules/notifications-", ".js"), "{head:?}");
    assert!(asks("/_bails/widgets/notifications-", ".css"), "{head:?}");
    assert!(asks("/_bails/widgets/themes-", ".css"), "{head:?}");
    assert!(asks("/_bails/widgets/look-", ".css"), "{head:?}");
    assert!(
        !asks("/_bails/widgets/notifications-", ".js"),
        "Advanced Widgets' script draws them no more: {head:?}"
    );
    let module = head
        .iter()
        .find(|item| item.url.starts_with("/_bails/widgets/modules/notifications-"))
        .unwrap();
    let mut tester = tester;
    let fetched = tester.fetch_url(module.url.clone()).await;
    assert_eq!(fetched.status(), StatusCode::OK);
    assert!(
        fetched.text().contains("antilia.notifications.show"),
        "the page gets the module"
    );
}

#[tokio::test]
async fn the_feedback_messages_come_in_the_stack_of_the_render_as_text_and_the_live_stack_stays() {
    let mut tester = notices(Setup::default()).await;
    let live = live_version(&tester, "notifications");

    tester.click("greet").await;
    tester.assert_updated("notifications");
    let first = incoming(&tester, "notifications");
    assert_eq!(
        written(&first),
        [("info".to_owned(), "Hello &lt;b&gt;you&lt;/b&gt;.".to_owned())],
        "{first}"
    );
    assert!(
        first.contains("class=\"antilia-notification antilia-notification-info\" id=\"bails-notifications~"),
        "{first}"
    );
    assert!(
        first.contains("role=\"status\" aria-atomic=\"true\" aria-labelledby=\"bails-notifications~"),
        "{first}"
    );
    assert!(first.contains("data-timeout=\"5000\""), "{first}");
    assert!(
        first.contains("<span class=\"antilia-notification-title\" id=\"bails-notifications~"),
        "{first}"
    );
    assert!(
        first.contains("-title\">Information</span><button type=\"submit\" class=\"antilia-notification-close\""),
        "{first}"
    );
    assert!(
        first.contains("<div class=\"antilia-notification-countdown\" hidden=\"\"></div>"),
        "{first}"
    );
    assert_eq!(
        live_version(&tester, "notifications"),
        live,
        "the client leaves the live stack, and what it shows, alone"
    );
    let id = between(&first, "antilia-notification-info\" id=\"", "\"").to_owned();

    tester.click("greet").await;
    let second = incoming(&tester, "notifications");
    assert_eq!(written(&second).len(), 1);
    assert_ne!(
        between(&second, "antilia-notification-info\" id=\"", "\""),
        id,
        "the same message of another event is another notification, which the client adds"
    );
    assert_eq!(live_version(&tester, "notifications"), live);

    tester.reload().await;
    assert_eq!(
        written(&incoming(&tester, "notifications")).len(),
        1,
        "the version shown again shows the messages of the event that made it"
    );
}

#[tokio::test]
async fn a_stack_shows_the_newest_first_at_the_top_and_last_at_the_bottom_as_many_as_it_shows() {
    let mut tester = notices(Setup::default()).await;
    tester.click("many").await;
    let levels_and_texts = written(&incoming(&tester, "notifications"));
    assert_eq!(
        levels_and_texts,
        [
            ("error", "Last."),
            ("success", "7"),
            ("success", "6"),
            ("success", "5"),
            ("success", "4")
        ]
        .map(|(level, text)| (level.to_owned(), text.to_owned()))
    );
    let html = incoming(&tester, "notifications");
    assert!(
        html.contains("role=\"alert\" aria-atomic=\"true\""),
        "an error is an alert: {html}"
    );
    assert!(
        html.contains("data-type=\"error\" data-timeout=\"0\""),
        "an error stays: {html}"
    );

    let mut tester = notices(Setup {
        bottom: true,
        ..Setup::default()
    })
    .await;
    tester.assert_attribute("notifications", "data-antilia-notifications", "bottom-center");
    tester.click("many").await;
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [
            ("success", "4"),
            ("success", "5"),
            ("success", "6"),
            ("success", "7"),
            ("error", "Last.")
        ]
        .map(|(level, text)| (level.to_owned(), text.to_owned()))
    );
    assert!(
        self::html(&tester, "notifications")
            .contains("antilia-notifications-stack antilia-notifications-stack-bottom-center")
    );
}

#[tokio::test]
async fn the_notifications_take_the_classes_of_their_look() {
    let mut tester = notices(Setup {
        bootstrap: true,
        ..Setup::default()
    })
    .await;
    tester.click("greet").await;
    let html = incoming(&tester, "notifications");
    assert!(
        html.contains("class=\"antilia-notification alert antilia-notification-info alert-info\""),
        "{html}"
    );
    assert!(
        html.contains("class=\"antilia-notification-title alert-heading\""),
        "{html}"
    );
    assert!(
        html.contains("class=\"antilia-notification-close btn-close\""),
        "{html}"
    );
    let all = self::html(&tester, "notifications");
    assert!(
        all.contains(
            "<div class=\"antilia-notification alert antilia-notification-error alert-danger\" role=\"alert\""
        ),
        "the templates too: {all}"
    );
}

#[tokio::test]
async fn the_texts_are_in_the_page_language() {
    let app = App::builder()
        .mode(Mode::Development)
        .mount::<NoticesPage>("/notices")
        .widgets()
        .texts(bails::Texts::builder().widget_texts(&["es"]).build().unwrap())
        .build();
    let mut tester = Tester::new(app);
    tester.set_header(http::header::ACCEPT_LANGUAGE, "es");
    tester.start::<NoticesPage>(Setup::default()).await;
    tester.click("greet").await;

    let html = html(&tester, "notifications");
    assert!(html.contains("aria-label=\"Notificaciones\""), "{html}");
    assert!(html.contains("title=\"Cerrar\" aria-label=\"Cerrar\""), "{html}");
    assert!(html.contains("-title\">Información</span>"), "{html}");
    assert!(
        html.contains("<span class=\"antilia-notification-title\">Éxito</span>"),
        "{html}"
    );
}

#[tokio::test]
async fn a_handler_s_notification_is_written_by_the_server_with_its_texts_escaped() {
    let mut tester = notices(Setup::default()).await;
    tester.click("notify").await;
    assert_eq!(shown(&tester), Vec::<Value>::new(), "no call shows it (#278)");
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [("error".to_owned(), "No &lt;b&gt;way&lt;/b&gt;.".to_owned())]
    );

    tester.reload().await;
    assert!(written(&incoming(&tester, "notifications")).is_empty(), "once");
}

#[tokio::test]
async fn a_kind_of_the_application_s_own_has_a_template_with_its_class_icon_and_title_and_calls_name_it() {
    let mut tester = notices(Setup {
        kinds: true,
        ..Setup::default()
    })
    .await;
    let html = html(&tester, "notifications");
    let template = between(&html, "<template data-antilia-notification=\"note\">", "</template>");
    assert!(
        template.starts_with(
            "<div class=\"antilia-notification antilia-notification-note\" role=\"status\" aria-atomic=\"true\" \
             data-type=\"note\" data-timeout=\"5000\">"
        ),
        "{html}"
    );
    assert!(template.contains(&format!("<path d=\"{BULB}\"></path>")), "{template}");
    assert!(
        template.contains("<span class=\"antilia-notification-title\">Note</span>"),
        "{template}"
    );
    assert!(
        html.find("data-antilia-notification=\"error\"") < html.find("data-antilia-notification=\"note\""),
        "after the levels': {html}"
    );

    tester.click("noted").await;
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [("note".to_owned(), "Mind &lt;b&gt;it&lt;/b&gt;.".to_owned())]
    );
}

#[tokio::test]
async fn a_kind_whose_name_is_no_name_fails_the_render() {
    let mut tester = Tester::new(app());
    tester
        .start::<NoticesPage>(Setup {
            bad: true,
            ..Setup::default()
        })
        .await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn a_notification_of_markup_is_written_by_the_server_in_the_ajax_answer_once() {
    let mut tester = notices(Setup {
        kinds: true,
        ..Setup::default()
    })
    .await;
    let live = live_version(&tester, "notifications");
    tester.click("tip").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.redirect.is_none() && !answer.reload);
    assert!(shown(&tester).is_empty(), "no call: {:?}", tester.calls());
    let written_now = incoming(&tester, "notifications");
    assert_eq!(
        written(&written_now),
        [
            ("info".to_owned(), "<i>Gone</i>".to_owned()),
            ("error".to_owned(), "<b>Failed</b>.".to_owned()),
            ("note".to_owned(), "Press <kbd>Escape</kbd>.".to_owned()),
            ("info".to_owned(), "Hello.".to_owned()),
        ],
        "the newest first, a kind it does not know as its level: {written_now}"
    );
    assert!(
        written_now.contains("class=\"antilia-notification antilia-notification-note\""),
        "{written_now}"
    );
    assert!(
        written_now.contains(&format!("<path d=\"{BULB}\"></path>")),
        "{written_now}"
    );
    assert!(written_now.contains(">Note</span>"), "{written_now}");
    assert!(written_now.contains(">&lt;Oops&gt;</span>"), "{written_now}");
    assert!(written_now.contains("role=\"alert\""), "{written_now}");
    assert_eq!(live_version(&tester, "notifications"), live);

    // The version shown again shows the feedback message, not the notifications of markup, which were the answer's.
    tester.reload().await;
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [("info".to_owned(), "Hello.".to_owned())]
    );
}

/// What the page after the redirect of `away` shows, once.
async fn assert_shown_after_a_redirect(mut tester: Tester) {
    tester.click("away").await;
    let html = incoming(&tester, "notifications");
    assert_eq!(
        written(&html),
        [
            ("info".to_owned(), "Plain &lt;b&gt;text&lt;/b&gt;.".to_owned()),
            ("note".to_owned(), "<b>Moved</b>.".to_owned()),
        ],
        "{html}"
    );
    assert!(html.contains(">&lt;Away&gt;</span>"), "{html}");
    tester.reload().await;
    assert!(written(&incoming(&tester, "notifications")).is_empty(), "once");
}

#[tokio::test]
async fn a_notification_of_markup_shows_in_the_page_after_a_redirect_once() {
    assert_shown_after_a_redirect(notices(Setup::default()).await).await;

    let mut tester = notices(Setup::default()).await;
    tester.set_javascript(false);
    assert_shown_after_a_redirect(tester).await;
}

#[tokio::test]
async fn a_notification_of_markup_kept_in_a_sealed_cookie_shows_after_a_redirect() {
    let app = App::builder()
        .mode(Mode::Development)
        .session_store(SealedSessionStore::signed(vec![SealingKey::generate(1)]))
        .mount::<NoticesPage>("/notices")
        .widgets()
        .build();
    let mut tester = Tester::new(app);
    tester.start::<NoticesPage>(Setup::default()).await;
    assert_shown_after_a_redirect(tester).await;
}

#[tokio::test]
async fn without_javascript_a_notification_of_markup_shows_in_the_page_s_next_version() {
    let mut tester = notices(Setup::default()).await;
    tester.set_javascript(false);
    tester.click("placed").await;
    let html = incoming(&tester, "notifications");
    assert!(
        written(&html).contains(&("warning".to_owned(), "Mind the stairs.".to_owned())),
        "{html}"
    );
}

#[tokio::test]
async fn closing_them_all_is_a_call_before_the_answer_s_updates_and_its_own_notifications() {
    let mut tester = notices(Setup::default()).await;
    tester.click("close").await;
    let prepended: Vec<_> = tester
        .prepended()
        .into_iter()
        .map(|call| (call.name, call.args))
        .collect();
    assert_eq!(
        prepended,
        [("antilia.notifications.close-all".to_owned(), Vec::<Value>::new())]
    );
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [("info".to_owned(), "After.".to_owned())]
    );
}

#[tokio::test]
async fn without_javascript_the_page_shows_them_and_their_buttons_load_its_next_version_without_them() {
    let mut tester = notices(Setup::default()).await;
    tester.set_javascript(false);

    tester.click("warn").await;
    assert!(tester.ajax_answer().is_none());
    let html = incoming(&tester, "notifications");
    assert_eq!(
        written(&html),
        [("warning".to_owned(), "Careful.".to_owned())],
        "{html}"
    );
    assert!(
        html.contains("<button type=\"submit\" class=\"antilia-notification-close\""),
        "its button posts the component's form: {html}"
    );
    assert!(!html.contains("formaction"), "{html}");

    tester.assert_attribute("notifications:dismiss", "method", "post");
    tester.form("notifications:dismiss").submit().await;
    tester.assert_status(StatusCode::OK);
    assert!(
        written(&incoming(&tester, "notifications")).is_empty(),
        "the page's next version shows none"
    );

    // The form takes no field: whatever comes is left alone.
    tester.click("warn").await;
    tester.set_javascript(true);
    tester
        .fire_with(
            "notifications:dismiss",
            "submit",
            &[("close", "1'; drop"), ("bails-child", "x")],
        )
        .await;
    tester.assert_status(StatusCode::OK);
    tester.set_javascript(false);
    tester.reload().await;
    tester.assert_status(StatusCode::OK);
    assert!(written(&incoming(&tester, "notifications")).is_empty());
}

#[tokio::test]
async fn without_javascript_the_notifications_in_a_form_post_their_own_form_and_leave_the_other_alone() {
    let mut tester = notices(Setup::default()).await;
    tester.set_javascript(false);

    tester.form("order").fill("name", "Tea").submit_with("save").await;
    let html = incoming(&tester, "order:inside");
    assert_eq!(written(&html), [("success".to_owned(), "Saved.".to_owned())], "{html}");
    let element = tester.element("order:inside:dismiss").unwrap();
    assert_eq!(element.name(), "div", "HTML has no form inside a form (#142)");
    let action = between(&html, "formaction=\"", "\"");
    assert!(
        action.contains("dismiss") && action.contains("submit"),
        "the close button posts the outer form to the notifications' own: {action}"
    );
}

#[tokio::test]
async fn notifications_can_leave_out_the_feedback_of_a_component_and_of_what_is_in_it() {
    let mut tester = notices(Setup::default()).await;
    tester.form("order").submit_with("save").await;
    let all = written(&incoming(&tester, "notifications"));
    assert_eq!(all.len(), 1, "the refused field's message: {all:?}");
    assert_eq!(all[0].0, "error");

    let mut tester = notices(Setup {
        apart: true,
        ..Setup::default()
    })
    .await;
    tester.form("order").submit_with("save").await;
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [],
        "the field is in the form left out"
    );
    tester.form("order").fill("name", "Tea").submit_with("save").await;
    assert_eq!(written(&incoming(&tester, "notifications")), [], "so is its button");
    assert_eq!(
        written(&incoming(&tester, "order:inside")),
        [("success".to_owned(), "Saved.".to_owned())]
    );
    tester.click("greet").await;
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [("info".to_owned(), "Hello &lt;b&gt;you&lt;/b&gt;.".to_owned())],
        "the messages of the others stay"
    );
}

#[tokio::test]
async fn notifications_write_those_of_the_state_in_each_of_their_renders() {
    let mut tester = notices(Setup::default()).await;
    assert_eq!(written(&incoming(&tester, "order:inside")), []);

    tester.click("again").await;
    tester.assert_updated("order:inside");
    let html = incoming(&tester, "order:inside");
    assert_eq!(written(&html), [("warning".to_owned(), "Pinned.".to_owned())], "{html}");
    assert!(html.contains("-title\">Pin</span>"), "{html}");
    assert_eq!(
        tester.prepended().first().map(|call| call.name.as_str()),
        Some("antilia.notifications.close-all"),
        "closed first, they show again"
    );
    assert_eq!(written(&incoming(&tester, "notifications")), []);

    tester.reload().await;
    assert_eq!(
        written(&incoming(&tester, "order:inside")),
        [("warning".to_owned(), "Pinned.".to_owned())],
        "the page's render writes them too"
    );
}

#[tokio::test]
async fn a_handler_chooses_the_notifications_that_show_its_notification() {
    let mut tester = notices(Setup::default()).await;
    tester.click("aimed").await;
    tester.assert_updated("order:inside").assert_updated("notifications");
    assert_eq!(
        written(&incoming(&tester, "order:inside")),
        [("info".to_owned(), "Inside.".to_owned())],
        "the server writes it in the Notifications chosen"
    );
    assert_eq!(
        written(&incoming(&tester, "notifications")),
        [("info".to_owned(), "Hello.".to_owned())],
        "and in no other"
    );
    assert_eq!(shown(&tester), Vec::<Value>::new(), "no call shows it");
}

/// The states the server writes, each with a fixture of the contract, the page's setup and the link clicked first; the
/// others are the module's, which the browser test checks.
const WRITTEN: [(&str, &str, Setup, Option<&str>); 4] = [
    (
        "empty",
        "empty.html",
        Setup {
            bottom: false,
            bootstrap: false,
            kinds: false,
            bad: false,
            apart: false,
            filter: Filter::None,
        },
        None,
    ),
    (
        "written",
        "written.html",
        Setup {
            bottom: false,
            bootstrap: false,
            kinds: false,
            bad: false,
            apart: false,
            filter: Filter::None,
        },
        Some("greet"),
    ),
    (
        "written",
        "written-bottom.html",
        Setup {
            bottom: true,
            bootstrap: false,
            kinds: false,
            bad: false,
            apart: false,
            filter: Filter::None,
        },
        Some("many"),
    ),
    (
        "written-placed",
        "written-placed.html",
        Setup {
            bottom: false,
            bootstrap: false,
            kinds: false,
            bad: false,
            apart: false,
            filter: Filter::None,
        },
        Some("placed"),
    ),
];

/// The states of the contract the module makes in the browser.
#[tokio::test]
async fn a_notification_of_a_place_of_its_own_says_it_in_its_call_or_where_the_server_writes_it() {
    let mut tester = notices(Setup::default()).await;
    let live = live_version(&tester, "notifications");
    tester.click("there").await;
    let there = incoming(&tester, "notifications");
    assert_eq!(written(&there), [("success".to_owned(), "There.".to_owned())]);
    assert!(
        there.contains("data-type=\"success\" data-timeout=\"5000\" data-position=\"bottom-left\">"),
        "{there}"
    );

    tester.click("placed").await;
    let written_now = incoming(&tester, "notifications");
    assert_eq!(
        written(&written_now),
        [
            ("warning".to_owned(), "Mind the stairs.".to_owned()),
            ("info".to_owned(), "Hello &lt;b&gt;you&lt;/b&gt;.".to_owned()),
        ],
        "{written_now}"
    );
    assert_eq!(written_now.matches("data-position=").count(), 1, "{written_now}");
    assert!(
        written_now.contains("data-type=\"warning\" data-timeout=\"5000\" data-position=\"middle-left\">"),
        "{written_now}"
    );
    assert_eq!(live_version(&tester, "notifications"), live);
}

#[tokio::test]
async fn a_notification_the_user_cannot_close_is_written_by_the_server_without_a_close_button() {
    let mut tester = notices(Setup {
        kinds: true,
        ..Setup::default()
    })
    .await;
    let html = html(&tester, "notifications");
    let bare = between(&html, "<template data-antilia-notification=\"bare\">", "</template>");
    assert!(
        bare.contains("antilia-notification-close") && !bare.contains("<svg"),
        "{bare}"
    );
    tester.click("stay").await;

    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert!(answer.redirect.is_none() && !answer.reload);
    let written_now = incoming(&tester, "notifications");
    assert_eq!(
        written(&written_now),
        [
            ("info".to_owned(), "Closable.".to_owned()),
            ("bare".to_owned(), "<i>Bare</i>".to_owned()),
            ("warning".to_owned(), "Wait &lt;b&gt;here&lt;/b&gt;.".to_owned()),
        ],
        "{written_now}"
    );
    let unclosable = &written_now[written_now.find("Closable.").expect("the closable one")..];
    assert!(
        !unclosable.contains("<button") && unclosable.matches("<svg").count() == 1,
        "{written_now}"
    );
    let contract = markup_contract::contract("notifications");
    assert_eq!(
        markup_contract::parts(
            &contract,
            &["root", "live", "incoming", "written"],
            &self::html(&tester, "notifications"),
            HOST
        ),
        Vec::<String>::new()
    );
}

const MODULE_STATES: [&str; 5] = ["shown", "paused", "leaving", "called", "placed"];

/// The element of the notifications.
const HOST: &str = "[data-antilia-notifications]";

/// The markup of the notifications of the page set up as `setup`, once `clicked` is clicked, if any.
async fn contract_markup(setup: Setup, clicked: Option<&str>) -> String {
    let mut tester = notices(setup).await;
    if let Some(link) = clicked {
        tester.click(link).await;
    }
    html(&tester, "notifications")
}

/// `html` with the form of the contract around the empty stack of the render, which Bails leaves out (#1529).
fn with_the_form_left_out(html: &str) -> String {
    assert!(!html.contains("<form"), "{html}");
    let at = html
        .find("data-antilia-notifications-incoming")
        .expect("the stack of the render");
    let start = html[..at].rfind("<section").expect("its element");
    let end = at + html[at..].find("</section>").expect("its end") + "</section>".len();
    let (before, stack, after) = (&html[..start], &html[start..end], &html[end..]);
    format!("{before}<form method=\"post\">{stack}</form>{after}")
}

#[tokio::test]
async fn the_markup_of_each_state_the_server_writes_keeps_the_contract_of_advanced_widgets() {
    let contract = markup_contract::contract("notifications");

    for (state, fixture, setup, clicked) in WRITTEN {
        let mut html = contract_markup(setup, clicked).await;
        if state == "empty" {
            html = with_the_form_left_out(&html);
        }
        assert_eq!(
            markup_contract::check(&contract, state, fixture, &html, HOST),
            Vec::<String>::new(),
            "{state}: {fixture} in {html}"
        );
    }
    let written: BTreeSet<(&str, &str)> = WRITTEN.iter().map(|(state, fixture, ..)| (*state, *fixture)).collect();
    for (state, expected) in &contract.states {
        for fixture in &expected.fixtures {
            assert!(
                MODULE_STATES.contains(&state.as_str()) || written.contains(&(state.as_str(), fixture.as_str())),
                "the contract's {state}: {fixture} is checked"
            );
        }
    }
}

#[tokio::test]
async fn markup_that_breaks_the_contract_fails_its_check() {
    let contract = markup_contract::contract("notifications");
    let html = contract_markup(Setup::default(), Some("greet")).await;
    let check = |page: &str| markup_contract::check(&contract, "written", "written.html", page, HOST);
    let notification = "<div> 9:<form> 1:<section> 1:<div>";
    let attributes = r#"{"aria-atomic": "true", "aria-labelledby": "notifications~1-title", "class": "antilia-notification antilia-notification-info", "data-timeout": "5000", "data-type": "info", "id": "notifications~1""#;
    let title = between(&html, "<span class=\"antilia-notification-title\" id=\"", "\"");
    let action = between(&html, " action=\"", "\"");

    assert_eq!(
        check(&html.replacen(
            r#"data-antilia-notifications="top-right""#,
            r#"data-antilia-notifications="middle""#,
            1
        ))[0],
        r#"root has data-antilia-notifications="middle", which the contract does not take"#
    );
    assert_eq!(
        check(&html.replacen(r#" role="status""#, "", 1)),
        [format!(
            "{notification} has the attributes {attributes}}}, not {attributes}, \"role\": \"status\"}}"
        )]
    );
    // An id stands for one of the fixture's, the same everywhere: the notification is not labelled by the host.
    assert_eq!(
        check(&html.replacen(
            &format!(r#"aria-labelledby="{title}""#),
            r#"aria-labelledby="bails-notifications""#,
            1
        )),
        [format!(
            "{notification} has the attributes {}, \"role\": \"status\"}}, not {attributes}, \"role\": \"status\"}}",
            attributes.replace("notifications~1-title", "notifications")
        )]
    );
    // An action that is not the URL of the form's event, and a hidden input that is not Bails' own, are the page's.
    assert_eq!(
        check(&html.replacen(&format!(r#" action="{action}""#), r#" action="/elsewhere""#, 1)),
        [r#"<div> 9:<form> has the attributes {"action": "/elsewhere", "method": "post"}, not {"method": "post"}"#]
    );
    assert_eq!(
        check(&html.replacen(r#"name="bails-token""#, r#"name="token""#, 1)),
        ["<div> 9:<form> holds 2 nodes, not 1"]
    );
}

#[tokio::test]
async fn they_show_the_feedback_their_filter_takes() {
    for (filter, texts) in [
        (Filter::Least, &["Last."][..]),
        (Filter::Only, &["7", "6", "5", "4", "3"]),
        (Filter::Matching, &["Last.", "6"]),
    ] {
        let mut tester = notices(Setup {
            filter,
            ..Setup::default()
        })
        .await;
        tester.click("many").await;
        let shown: Vec<String> = written(&incoming(&tester, "notifications"))
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        assert_eq!(shown, texts, "{filter:?}");
    }
}
