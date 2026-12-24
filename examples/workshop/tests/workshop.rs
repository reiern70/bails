//! The workshop, driven by the tester, with the client and without it: the reserve links carry their attributes, a
//! reservation reads the visitor's time zone typed and refuses one that is none, a full session's link is disabled,
//! the clock ticks, the page says what the browser told of itself, and the sign-up form checks what is typed as it
//! goes and takes it when it is sent, all of it in English, Spanish, French and German. What the client does with the
//! attributes, the indicator and the page script's parameters, is tested in a real Chromium by `bails-browser-tests`.

use std::time::{Duration, UNIX_EPOCH};

use bails::Mode;
use bails::ajax::{AJAX_ATTRIBUTE, TIMER_ATTRIBUTE};
use bails::asset::Asset;
use bails::client_info::CLIENT_INFO_EVENT;
use bails::head::{HeadItem, HeadKind};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use workshop::{FORM_STYLE, SCRIPT, SEATS, STYLE, THEME_COLOR, WorkshopPage, clock, texts};

async fn started() -> Tester {
    let mut tester = Tester::new(workshop::app(Mode::Development));
    tester.start::<WorkshopPage>(()).await;
    tester
}

#[tokio::test]
async fn each_session_has_its_seats_and_a_link_whose_calls_show_an_indicator_and_send_the_time_zone() {
    let tester = started().await;

    tester
        .assert_text("page:morning:left", &SEATS.to_string())
        .assert_text("page:afternoon:left", &SEATS.to_string())
        .assert_text("page:said", "No seat reserved yet.")
        .assert_attribute(
            "page:morning:reserve",
            AJAX_ATTRIBUTE,
            r#"{"click":{"dep":["zone"],"i":"reserving-morning"}}"#,
        )
        .assert_attribute(
            "page:afternoon:reserve",
            AJAX_ATTRIBUTE,
            r#"{"click":{"dep":["zone"],"i":"reserving-afternoon"}}"#,
        );
    assert!(
        tester
            .html()
            .contains(&format!("<script type=\"module\" src=\"{}\"", SCRIPT.url()))
    );
    assert!(
        tester
            .html()
            .contains("<span class=\"busy\" id=\"reserving-morning\" role=\"status\" hidden>")
    );
}

#[tokio::test]
async fn the_application_gives_the_page_its_metas_and_moves_its_script_to_the_end_of_the_body() {
    let mut tester = started().await;

    let head = tester.head();
    assert_eq!(
        head,
        [
            HeadItem::meta(
                "description",
                "Rust on the web: two sessions of a workshop, a seat reserved in a click"
            ),
            HeadItem::meta("theme-color", THEME_COLOR),
            HeadItem::style(STYLE.url()),
            HeadItem::style(FORM_STYLE.url()),
            HeadItem::script(SCRIPT.url()).at_body_end(),
        ]
    );
    let html = tester.html();
    assert!(html.find(SCRIPT.url()) > html.find("</head>"), "{html}");

    tester
        .fire_with("page:morning:reserve", "click", &[("zone", "Europe/Madrid")])
        .await;

    let answer = &tester.ajax_answer().unwrap().head;
    let metas = |items: &[HeadItem]| -> Vec<(String, Option<String>)> {
        let meta = |item: &HeadItem| (item.key().into_owned(), item.content().map(str::to_owned));
        items.iter().map(meta).collect()
    };
    assert_eq!(
        metas(answer),
        metas(&head[..2]),
        "an answer brings the application's items, which the page has"
    );
    assert!(answer.iter().all(HeadItem::is_kept), "{answer:?}");
    assert_eq!(tester.head(), head);
}

#[tokio::test]
async fn in_production_the_page_writes_its_two_style_sheets_as_one() {
    let mut tester = Tester::new(workshop::app(Mode::Production));
    tester.start::<WorkshopPage>(()).await;

    let styles: Vec<HeadItem> = tester
        .head()
        .into_iter()
        .filter(|item| item.kind == HeadKind::Style)
        .collect();
    assert_eq!(styles.len(), 1, "{styles:?}");
    assert!(styles[0].url.starts_with("/_bails/workshop/site-"), "{styles:?}");
    let sheet = tester.fetch_url(styles[0].url.clone()).await;
    assert_eq!(sheet.status(), StatusCode::OK);
    assert_eq!(
        sheet.bytes(),
        [STYLE.bytes(), b"\n", FORM_STYLE.bytes(), b"\n"].concat()
    );
}

#[tokio::test]
async fn a_reservation_says_when_the_reminder_goes_in_the_visitor_s_time_zone() {
    let mut tester = started().await;

    tester
        .fire_with("page:morning:reserve", "click", &[("zone", "Europe/Madrid")])
        .await;

    tester
        .assert_updated("page:morning")
        .assert_text("page:morning:left", "11")
        .assert_text("page:afternoon:left", "12")
        .assert_text(
            "page:said",
            "A seat is yours in the morning session. The reminder goes the day before, at 9:00 your time, Europe/Madrid.",
        );

    // A call without it, from a page whose script did not load, says the workshop's time.
    tester.click("page:afternoon:reserve").await;
    tester.assert_text("page:afternoon:left", "11").assert_text(
        "page:said",
        "A seat is yours in the afternoon session. The reminder goes the day before, at 9:00 the workshop's time.",
    );
}

#[tokio::test]
async fn a_time_zone_that_is_none_fails_the_call_as_a_bad_request() {
    for zone in ["Europe/Madrid<script>", "", &"A".repeat(65)] {
        let mut tester = started().await;

        tester
            .fire_with("page:morning:reserve", "click", &[("zone", zone)])
            .await;

        tester
            .assert_status(StatusCode::BAD_REQUEST)
            .assert_contains("the parameter `zone` is no workshop::Zone");
        tester.start::<WorkshopPage>(()).await;
        tester.assert_text("page:morning:left", "12");
    }
}

#[tokio::test]
async fn a_full_session_s_link_is_disabled() {
    let mut tester = started().await;

    for _ in 0..SEATS {
        tester.click("page:morning:reserve").await;
    }

    tester
        .assert_text("page:morning:left", "0")
        .assert_attribute("page:morning:reserve", "aria-disabled", "true");
}

#[tokio::test]
async fn without_javascript_the_links_reserve_as_links() {
    let mut tester = started().await;
    tester.set_javascript(false);

    tester.click("page:afternoon:reserve").await;

    tester.assert_text("page:afternoon:left", "11").assert_text(
        "page:said",
        "A seat is yours in the afternoon session. The reminder goes the day before, at 9:00 the workshop's time.",
    );
}

#[tokio::test]
async fn the_page_says_what_the_browser_told_of_itself() {
    let mut tester = started().await;
    tester.assert_text("page:browser", "Your browser has told nothing of itself yet.");

    tester
        .fire_with(
            "page:browser",
            CLIENT_INFO_EVENT,
            &[
                ("time-zone", "Europe/Madrid"),
                ("language", "es-ES"),
                ("language", "en"),
                ("language", "ca"),
                ("window-width", "1280"),
                ("window-height", "720"),
                ("dark", "true"),
            ],
        )
        .await;

    tester.assert_updated("page:browser").assert_text(
        "page:browser",
        "Your browser told of the time zone Europe/Madrid, the languages es-ES, en and ca, a window of 1280 × 720, \
         a dark scheme.",
    );
    tester.fire_with("page:browser", CLIENT_INFO_EVENT, &[]).await;
    tester.assert_text("page:browser", "Your browser told nothing of itself.");
}

#[tokio::test]
async fn the_clock_renders_itself_again_every_second() {
    let mut tester = started().await;
    tester.assert_attribute("page:clock", TIMER_ATTRIBUTE, "1000");

    tester.fire("page:clock", "timer").await;

    tester.assert_updated("page:clock");
    let shown = tester.element("page:clock").expect("the clock shows").text().to_owned();
    assert_eq!(shown.len(), "00:00:00 UTC".len(), "{shown}");
    assert!(shown.ends_with(" UTC"), "{shown}");
}

#[test]
fn the_clock_tells_the_time_of_day_in_utc() {
    assert_eq!(clock(UNIX_EPOCH), "00:00:00 UTC");
    assert_eq!(
        clock(UNIX_EPOCH + Duration::from_secs(86_400 * 3 + 13 * 3600 + 5 * 60 + 9)),
        "13:05:09 UTC"
    );
}

#[tokio::test]
async fn the_sign_up_form_checks_what_is_typed_as_it_goes_and_takes_it_when_it_is_sent() {
    let mut tester = started().await;
    tester.assert_attribute(
        "page:signup",
        AJAX_ATTRIBUTE,
        r#"{"input":{"tr":{"d":300,"p":true},"f":true}}"#,
    );

    tester.form("page:signup").fill("name", "A").validate().await;
    tester
        .assert_updated("page:signup")
        .assert_feedback(
            "page:signup:feedback",
            &[
                "Your name must be between 2 and 40 characters long.",
                "Please choose how much Rust you know.",
                "Please choose what you want to learn.",
            ],
        )
        .assert_value("page:signup:name", "A")
        .assert_attribute("page:signup:level", "aria-invalid", "true");

    tester
        .form("page:signup")
        .fill("name", "Ana")
        .select("level", "some")
        .select_many("topics", &["async", "ownership"])
        .validate()
        .await;
    tester.assert_feedback("page:signup:feedback", &[]);

    tester
        .form("page:signup")
        .fill("name", "Ana")
        .select("level", "some")
        .select_many("topics", &["async", "ownership"])
        .submit_with("send")
        .await;
    tester.assert_feedback(
        "page:signup:feedback",
        &["Thank you, Ana: see you at the workshop. Your topics: Ownership, Async."],
    );
}

#[tokio::test]
async fn the_note_says_how_many_characters_are_left_as_it_is_typed() {
    let mut tester = started().await;
    tester.assert_text("page:signup:left", "140 characters left");

    tester
        .fire_with("page:signup:note", "input", &[("note", "Ownership, please")])
        .await;
    tester
        .assert_updated("page:signup:left")
        .assert_text("page:signup:left", "123 characters left");

    let long = "x".repeat(141);
    tester
        .fire_with("page:signup:note", "input", &[("note", long.as_str())])
        .await;
    tester.assert_updated("page:signup:feedback").assert_feedback(
        "page:signup:feedback",
        &["The note must be at most 140 characters long."],
    );
}

#[tokio::test]
async fn the_workshop_speaks_english_spanish_french_and_german() {
    for (language, [title, description, said, browser, left, seats, level, required, thanks]) in [
        (
            "en",
            [
                "A workshop",
                "Rust on the web: two sessions of a workshop, a seat reserved in a click",
                "A seat is yours in the morning session. The reminder goes the day before, at 9:00 your time, \
                 Europe/Madrid.",
                "Your browser told of the time zone Europe/Madrid, the languages es-ES and en, a window of 1280 × 720, \
                 a dark scheme.",
                "1 character left",
                "seats left",
                "Some Rust",
                "Please write your name.",
                "Thank you, Ana: see you at the workshop. Your topics: Ownership, Web pages.",
            ],
        ),
        (
            "es",
            [
                "Un taller",
                "Rust en la web: dos sesiones de un taller, una plaza reservada con un clic",
                "Tiene una plaza en la sesión de la mañana. El recordatorio le llega el día anterior a las 9:00, en su \
                 hora (Europe/Madrid).",
                "Su navegador indicó la zona horaria Europe/Madrid, los idiomas es-ES y en, una ventana de 1280 × 720, \
                 un esquema de color oscuro.",
                "Queda 1 carácter",
                "plazas libres",
                "Algo de Rust",
                "Escriba su nombre.",
                "Gracias, Ana: nos vemos en el taller. Sus temas: Propiedad, Páginas web.",
            ],
        ),
        (
            "fr",
            [
                "Un atelier",
                "Rust sur le web\u{a0}: deux séances d’un atelier, une place réservée en un clic",
                // The tester's texts collapse white space, the no-break spaces of French too, but not the head's.
                "Une place vous attend à la séance du matin. Le rappel part la veille à 9 h, à votre heure \
                 (Europe/Madrid).",
                "Votre navigateur a indiqué le fuseau horaire Europe/Madrid, les langues es-ES et en, une fenêtre de \
                 1280 × 720, un thème sombre.",
                "1 caractère restant",
                "places libres",
                "Un peu de Rust",
                "Saisissez votre nom.",
                "Merci, Ana : à bientôt à l’atelier. Vos sujets : Possession, Pages web.",
            ],
        ),
        (
            "de",
            [
                "Ein Workshop",
                "Rust im Web: zwei Termine eines Workshops, ein Platz mit einem Klick reserviert",
                "Sie haben einen Platz im Vormittagstermin. Die Erinnerung kommt am Vortag um 9:00 Uhr Ihrer Zeit \
                 (Europe/Madrid).",
                "Ihr Browser hat Folgendes verraten: die Zeitzone Europe/Madrid, die Sprachen es-ES und en, ein Fenster \
                 von 1280 × 720, ein dunkles Farbschema.",
                "Noch 1 Zeichen",
                "Plätze frei",
                "Etwas Rust",
                "Bitte geben Sie Ihren Namen ein.",
                "Danke, Ana: bis bald im Workshop. Ihre Themen: Ownership, Webseiten.",
            ],
        ),
    ] {
        let mut tester = Tester::new(workshop::app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<WorkshopPage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\">"))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_text("page:morning:seats", seats)
            .assert_contains(level);
        assert!(
            tester.head().contains(&HeadItem::meta("description", description)),
            "{language}: {:?}",
            tester.head()
        );

        tester
            .fire_with("page:morning:reserve", "click", &[("zone", "Europe/Madrid")])
            .await;
        tester.assert_text("page:said", said);
        tester
            .fire_with(
                "page:browser",
                CLIENT_INFO_EVENT,
                &[
                    ("time-zone", "Europe/Madrid"),
                    ("language", "es-ES"),
                    ("language", "en"),
                    ("window-width", "1280"),
                    ("window-height", "720"),
                    ("dark", "true"),
                ],
            )
            .await;
        tester.assert_text("page:browser", browser);
        tester
            .fire_with("page:signup:note", "input", &[("note", "x".repeat(139).as_str())])
            .await;
        tester.assert_text("page:signup:left", left);

        tester.form("page:signup").submit_with("send").await;
        assert!(
            tester
                .element("page:signup:feedback")
                .expect("the feedback shows")
                .text()
                .contains(required),
            "{language}: {}",
            tester.html()
        );
        tester
            .form("page:signup")
            .fill("name", "Ana")
            .select("level", "some")
            .select_many("topics", &["ownership", "web"])
            .fill("note", "")
            .submit_with("send")
            .await;
        tester.assert_feedback("page:signup:feedback", &[thanks]);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}

/// The page's files, as they were made by hand before `asset!` made them (#255).
static BY_HAND: [Asset; 3] = [
    Asset::new(
        "workshop/page.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../src/page.js"),
    ),
    Asset::new(
        "workshop/page.css",
        "text/css; charset=utf-8",
        include_bytes!("../src/page.css"),
    ),
    Asset::new(
        "workshop/form.css",
        "text/css; charset=utf-8",
        include_bytes!("../src/form.css"),
    ),
];

#[tokio::test]
async fn production_serves_the_assets_of_asset_at_the_urls_of_those_made_by_hand() {
    let mut tester = Tester::new(workshop::app(Mode::Production));
    tester.start::<WorkshopPage>(()).await;

    for (made, by_hand) in [&SCRIPT, &STYLE, &FORM_STYLE].into_iter().zip(&BY_HAND) {
        assert_eq!(made.name(), by_hand.name());
        assert_eq!(made.content_type(), by_hand.content_type());
        assert_eq!(made.bytes(), by_hand.bytes());
        assert_eq!(made.url(), by_hand.url());
        assert_eq!(made.integrity(), by_hand.integrity());

        let fetched = tester.fetch_url(by_hand.url()).await;
        assert_eq!(fetched.status(), StatusCode::OK, "{}", by_hand.url());
        assert_eq!(fetched.bytes(), by_hand.bytes());
        assert_eq!(
            fetched.header("cache-control"),
            Some("public, max-age=31536000, immutable")
        );
    }
}
