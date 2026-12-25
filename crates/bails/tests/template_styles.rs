//! Templates and assets in styles and variations (#245).

use bails::asset::Asset;
use bails::{
    App, AppBuilder, Component, ComponentExt, Handle, Label, Language, Link, Markup, Mode, Page, PageContext,
    RenderContext, Result, Style, Template, Texts, Variation, Varied, template,
};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use serde::{Deserialize, Serialize};

const NOTE_TEXT: Handle = Handle::new();
const CARD_LABEL: Handle = Handle::new();
const COUNT: Handle = Handle::new();

#[template("templates/styles/frame.html")]
struct Frame;

#[template("templates/styles/board.html")]
struct BoardView;

#[template("templates/styles/card.html")]
struct Card;

#[template("templates/styles/note.html")]
struct Note;

#[template("templates/styles/list.html")]
struct List;

#[template("templates/styles/shelf.html")]
struct ShelfView;

/// A sun, with its forms in the style `dark`, in Spanish, and in both.
static SUN: Asset = bails::asset!("assets/styles/sun.svg");

#[derive(Default, Serialize, Deserialize)]
struct Board {
    count: u32,
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(BoardView {
            layout: Frame {
                user: Label::new(|_: &Board| "Ana"),
            },
            count: Label::new(|board: &Board| board.count.to_string()).handle(COUNT),
            more: Link::new(|board: &mut Board, cx| {
                board.count += 1;
                cx.add(&COUNT);
            }),
            dark: Link::new(|_: &mut Board, cx| cx.set_style(Some(Style::new("dark").unwrap()))),
            bump: Link::new(|board: &mut Board, cx| {
                board.count += 1;
                cx.add(&CARD_LABEL);
            }),
            // The card in the variation `compact`, and the note inside it.
            card: Varied::new(
                Variation::new("compact").unwrap(),
                Card {
                    label: Label::new(|board: &Board| board.count.to_string()).handle(CARD_LABEL),
                    note: Note {
                        text: Label::new(|_: &Board| "inside"),
                    },
                },
            ),
            plain: Card {
                label: Sun,
                note: Note {
                    text: Label::new(|_: &Board| "plain"),
                },
            },
        })
    }
}

/// A component that writes the URL of the sun, in the page's style and language.
struct Sun;

impl Component<Board> for Sun {
    fn render(&self, markup: &Markup, _board: &Board, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        let url = cx.url_of_asset(&SUN);
        cx.out().text(&url);
        cx.close_tag(markup);
        Ok(())
    }
}

fn builder() -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "title = Board")
        .add("es", "title = Tablero")
        .default_language("en")
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<BoardPage>("/")
        .texts(texts)
        .asset(&SUN)
        .mode(Mode::Development)
}

/// A tester whose browser asks for `accept_language`.
fn english_or(accept_language: &str) -> Tester {
    let mut tester = Tester::new(builder().build());
    tester.set_header(ACCEPT_LANGUAGE, accept_language);
    tester
}

fn dark() -> Style {
    Style::new("dark").unwrap()
}

#[tokio::test]
async fn a_page_renders_the_forms_of_its_style_of_its_components_variations_and_of_its_language() {
    let mut tester = english_or("en");
    tester.start::<BoardPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<nav class=\"frame\" bails:id=\"user\"");
    tester.assert_contains("<h1 class=\"board\">Board</h1>");
    tester.assert_contains("<div class=\"card-compact\"><b id=\"label-compact\" bails:id=\"label\"");
    tester.assert_contains("<div class=\"card\"><b id=\"label\" bails:id=\"label\"");
    // The note inside the card in `compact` inherits it.
    let inside =
        "<em id=\"text-compact\" class=\"note-compact\" bails:id=\"text\" bails:path=\"card:note:text\">inside</em>";
    tester.assert_contains(inside);
    tester
        .assert_contains("<em id=\"text\" class=\"note\" bails:id=\"text\" bails:path=\"plain:note:text\">plain</em>");

    // In the style `dark`, the page renders anew: the page's and its layout's forms in it, the card's in its variation
    // and in it, and the plain card's in it.
    tester.click("dark").await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("<nav class=\"frame-dark\" bails:id=\"user\"");
    tester.assert_contains("<h1 class=\"board-dark\">Board</h1>");
    tester.assert_contains("<span id=\"count-dark\" bails:id=\"count\"");
    tester.assert_contains("<div class=\"card-compact-dark\"><b id=\"label-compact-dark\"");
    tester.assert_contains("<div class=\"card-dark\"><b id=\"label-dark\"");
    tester.assert_contains(inside);

    // The style is the session's: the page renders in it again.
    tester.start::<BoardPage>(()).await;
    tester.assert_contains("<h1 class=\"board-dark\">Board</h1>");

    // In Spanish, the form in the style and the language; the layout's in the style alone, as it has no other.
    let mut spanish = english_or("es");
    spanish.start::<BoardPage>(()).await;
    spanish.assert_contains("<h1 class=\"board-es\">Tablero</h1>");
    spanish.assert_contains("<nav class=\"frame\" bails:id=\"user\"");
    spanish.click("dark").await;
    spanish.assert_contains("<h1 class=\"board-dark-es\">Tablero</h1>");
    spanish.assert_contains("<nav class=\"frame-dark\" bails:id=\"user\"");
    spanish.assert_contains("<div class=\"card-compact-dark\">");
}

#[tokio::test]
async fn an_ajax_update_renders_the_forms_of_the_pages_style_and_of_the_components_variation() {
    let mut tester = english_or("en");
    tester.start::<BoardPage>(()).await;
    tester.click("bump").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates[0].id, "label-compact", "{}", answer.updates[0].html);

    tester.click("dark").await;
    tester.click("more").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let html = &answer.updates[0].html;
    assert_eq!(answer.updates[0].id, "count-dark", "{html}");
    assert!(
        html.starts_with("<span id=\"count-dark\"") && html.ends_with(">2</span>"),
        "{html}"
    );

    tester.click("bump").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    let html = &answer.updates[0].html;
    assert_eq!(answer.updates[0].id, "label-compact-dark", "{html}");
    assert!(html.ends_with(">3</b>"), "{html}");
}

/// Cards in the variation `compact` whose notes inherit it, set their own or a language, and a card in none.
struct ShelfPage;

impl Page for ShelfPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        let compact = || Variation::new("compact").unwrap();
        let count = || Label::new(|board: &Board| board.count.to_string()).with_markup_id();
        Box::new(ShelfView {
            more: Link::new(|board: &mut Board, cx| {
                board.count += 1;
                cx.add(&NOTE_TEXT);
            }),
            inherited: Varied::new(
                compact(),
                Card {
                    label: count(),
                    note: Note {
                        text: count().handle(NOTE_TEXT),
                    },
                },
            ),
            own: Varied::new(
                compact(),
                Card {
                    label: count(),
                    note: Varied::new(
                        Variation::new("wide").unwrap(),
                        Note {
                            text: count().handle(NOTE_TEXT),
                        },
                    ),
                },
            ),
            spanish: Varied::new(
                compact(),
                Card {
                    label: count(),
                    note: Note {
                        text: count().handle(NOTE_TEXT),
                    }
                    .language(|_: &Board| Language::parse("es")),
                },
            ),
            plain: Card {
                label: count(),
                note: Note {
                    text: count().handle(NOTE_TEXT),
                },
            },
        })
    }
}

#[tokio::test]
async fn a_component_inherits_the_variation_around_it_unless_it_sets_its_own() {
    let mut tester = Tester::new(builder().mount::<ShelfPage>("/shelf").build());
    tester.start::<ShelfPage>(()).await;
    tester.assert_status(StatusCode::OK);
    let cards = [
        ("inherited", "text-compact", "note-compact"),
        ("own", "text", "note"),
        ("spanish", "text-compact-es", "note-compact-es"),
        ("plain", "text", "note"),
    ];
    for (card, id, class) in cards {
        tester.assert_contains(&format!(
            "<em id=\"{id}\" class=\"{class}\" bails:id=\"text\" bails:path=\"{card}:note:text\" bails:handle=\"{}\">0</em>", NOTE_TEXT.name()
        ));
    }

    // An Ajax update renders each in the form the page shows.
    tester.click("more").await;
    let answer = tester.ajax_answer().expect("an Ajax answer");
    assert_eq!(answer.updates.len(), cards.len());
    for (update, (_, id, class)) in answer.updates.iter().zip(cards) {
        assert_eq!(update.id, id, "{}", update.html);
        let start = format!("<em id=\"{id}\" class=\"{class}\"");
        assert!(
            update.html.starts_with(&start) && update.html.ends_with(">1</em>"),
            "{}",
            update.html
        );
    }
}

#[tokio::test]
async fn an_asset_takes_its_form_in_the_pages_style_and_language() {
    let english = Language::parse("en").unwrap();
    let spanish = Language::parse("es-PA").unwrap();
    let in_form = |style: Option<&Style>, language: &Language| SUN.in_form(style, language).name().to_owned();
    assert!(in_form(None, &english).ends_with("/sun.svg"));
    assert!(in_form(None, &spanish).ends_with("/sun.es.svg"));
    assert!(in_form(Some(&dark()), &english).ends_with("/sun.style-dark.svg"));
    assert!(in_form(Some(&dark()), &spanish).ends_with("/sun.style-dark.es.svg"));
    assert!(in_form(Some(&Style::new("light").unwrap()), &english).ends_with("/sun.svg"));

    let mut tester = english_or("en");
    tester.start::<BoardPage>(()).await;
    tester.assert_contains(SUN.url());
    tester.click("dark").await;
    let moon = SUN.in_form(Some(&dark()), &english);
    tester.assert_contains(moon.url());
    tester.get(moon.url()).await;
    tester.assert_status(StatusCode::OK);
    tester.assert_contains("Moon");

    // The head's `bails:asset="board.css"` takes `board.style-dark.css`.
    tester.start::<BoardPage>(()).await;
    let html = tester.html().to_owned();
    let href = html
        .split("<link rel=\"stylesheet\" href=\"")
        .filter_map(|rest| rest.split('"').next())
        .find(|href| href.contains("board"))
        .expect("the board's style sheet")
        .to_owned();
    assert!(href.contains("board.style-dark-"), "{href}");
    tester.get(&href).await;
    tester.assert_contains("white");
}

#[test]
fn a_form_is_compiled_in_once_for_the_keys_it_serves() {
    let board = <BoardView<Frame<()>, (), (), (), (), (), ()> as Template>::markup();
    let forms = board.template().and_then(|info| info.forms()).expect("its forms");
    assert_eq!(forms.keys().collect::<Vec<_>>(), ["es", "style-dark", "style-dark.es"]);
    let card = <Card<(), ()> as Template>::markup();
    let forms = card.template().and_then(|info| info.forms()).expect("its forms");
    assert_eq!(
        forms.keys().collect::<Vec<_>>(),
        ["style-dark", "variation-compact", "variation-compact.style-dark"]
    );

    // `list.style-dark.html` in `frame.style-dark.html` serves the style in English and in Spanish alike, as the list
    // has no form in both: one form for both keys.
    let list = <List<Frame<()>, ()> as Template>::markup();
    let english = Language::parse("en").unwrap();
    let spanish = Language::parse("es").unwrap();
    let in_dark = |language| list.in_form(None, Some(&dark()), language);
    assert!(std::ptr::eq(in_dark(&english), in_dark(&spanish)));
    assert!(!std::ptr::eq(in_dark(&english), list.in_language(&spanish)));
    assert!(!std::ptr::eq(in_dark(&english), list));
    let compact = Variation::new("compact").unwrap();
    assert!(std::ptr::eq(list.in_form(Some(&compact), None, &english), list));
}
