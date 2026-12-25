//! Fragments (#157): markup written inside a template, not rendered where it is written but by a component the code
//! puts in a slot, one fragment or another as the state says. Its struct is written by `#[template]`, its paths,
//! events and Ajax updates are a panel's, and its texts and head are the template's.

mod common;

use bails::{
    App, Button, Component, ComponentExt, ComponentPath, EventContext, Form, Handle, HeadItem, Label, Language, Link,
    Markup, Mode, Page, PageContext, RenderContext, Result, Template, TextField, Texts, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const PERSON: Handle = Handle::new();
const PERSON_FORM: Handle = Handle::new();

#[template("templates/fragments/people.html")]
struct PeopleView;

#[derive(Default, Serialize, Deserialize)]
struct People {
    name: Option<String>,
    editing: bool,
    /// The name the form edits.
    draft: String,
}

/// What the slot `person` shows: a fragment chosen by the state, as the tree is built for each request.
fn person(people: &People) -> Box<dyn Component<People>> {
    match (&people.name, people.editing) {
        (None, _) => Box::new(people_view::Nobody),
        (Some(_), false) => Box::new(people_view::Show {
            // An id, to show that the paths of a fragment's components are below its slot's.
            name: Label::new(|people: &People| people.name.clone().unwrap_or_default()).with_markup_id(),
            edit: Link::new(|people: &mut People, cx: &mut EventContext<'_>| {
                people.editing = true;
                people.draft = people.name.clone().unwrap_or_default();
                cx.add(&PERSON);
            }),
        }),
        (Some(_), true) => Box::new(people_view::Edit {
            form: Form::new(people_view::edit::Form {
                name: TextField::new(lens!(People => draft)),
                save: Button::new(|people: &mut People, cx: &mut EventContext<'_>| {
                    people.name = Some(people.draft.clone());
                    people.editing = false;
                    cx.add(&PERSON);
                }),
                reset: Link::new(|people: &mut People, cx: &mut EventContext<'_>| {
                    people.draft = people.name.clone().unwrap_or_default();
                    cx.add(&PERSON_FORM);
                }),
            })
            .handle(PERSON_FORM),
        }),
    }
}

struct PeoplePage;

impl Page for PeoplePage {
    type Params = ();
    type State = People;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<People> {
        Ok(People::default())
    }

    fn build(people: &People) -> Box<dyn Component<People>> {
        Box::new(PeopleView {
            person: person(people).handle(PERSON),
            add: Link::new(|people: &mut People, cx: &mut EventContext<'_>| {
                people.name = Some("Ana".into());
                cx.add(&PERSON);
            }),
        })
    }
}

/// The texts of the template: `form-hint` is found only after the path from the fragment's component, as for a panel.
fn texts() -> Texts {
    Texts::builder()
        .add_template(
            "people",
            "en",
            "title = People\nedit = Edit the name\nform-hint = Type the new name.",
        )
        .default_language("en")
        .build()
        .unwrap()
}

fn app(mode: Mode) -> App {
    App::builder()
        .mount::<PeoplePage>("/people")
        .texts(texts())
        .mode(mode)
        // The tests compare the whole body, without the notice a page shows when JavaScript is off (#835).
        .noscript_notice(false)
        .build()
}

async fn people(mode: Mode) -> Tester {
    let mut tester = Tester::new(app(mode));
    tester.start::<PeoplePage>(()).await;
    tester
}

/// The page's `<body>`, with the version and the key of each link's URL as `…`.
fn body(html: &str) -> String {
    let body = &html[html.find("<body>").expect("a body")..];
    let mut out = String::new();
    for (at, part) in body.split("href=\"").enumerate() {
        if at > 0 {
            out.push_str("href=\"");
        }
        let (url, rest) = part.split_at(part.find('"').unwrap_or(0));
        // The key follows the event's `~`; the version may hold one of its own.
        let event = url.find("&amp;e=");
        let key = event.and_then(|e| url[e..].find('~').map(|key| e + key));
        match (url.find("?s="), event, key) {
            (Some(s), Some(e), Some(key)) if at > 0 => {
                out.push_str(&url[..s]);
                out.push_str("?s=…");
                out.push_str(&url[e..=key]);
                out.push('…');
            }
            _ => out.push_str(url),
        }
        out.push_str(rest);
    }
    out
}

#[tokio::test]
async fn a_fragment_renders_in_its_slot_and_not_where_it_is_written() {
    let tester = people(Mode::Production).await;

    assert_eq!(
        body(tester.html()),
        "<body>\n<h1>People</h1>\n<p id=\"bails-person\"><i>Nobody yet</i></p>\n\
         <a href=\"/people?s=…&amp;e=add.click~…\" data-bails-on-click>Add</a>\n\n\n\n</body>\n</html>\n",
        "the slot's element with the fragment's markup; the fragments leave only what was around them"
    );
}

#[test]
fn the_components_of_a_fragment_are_below_the_slot_s_id_and_its_texts_the_template_s() {
    let state = People {
        name: Some("Ana".into()),
        ..People::default()
    };
    let page = PeoplePage::build(&state);
    let texts = texts();
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &common::Urls)
        .with_texts(&texts, Language::parse("en").unwrap());

    page.render(Markup::empty(), &state, &mut cx).unwrap();

    let html = cx.finish();
    assert!(
        html.contains(
            "<p id=\"bails-person\"><b id=\"bails-person:name\">Ana</b> \
             <a href=\"/e/person:edit/click\" data-bails-on-click=\"/e/person:edit/click\">\
             Edit the name</a>\n<script>document.body.dataset.person = 'shown';</script></p>"
        ),
        "{html}"
    );
}

#[tokio::test]
async fn a_script_in_a_fragment_gets_the_page_s_nonce() {
    let mut tester = people(Mode::Development).await;

    // A whole page: the tester fails a page whose inline script lacks the nonce its policy names (#183).
    tester.set_javascript(false).click("add").await;

    assert!(tester.nonce().is_some());
    tester.assert_contains("<script nonce=\"\">document.body.dataset.person = 'shown';</script>");

    // An Ajax answer carries no nonce: the client gives its scripts the page's.
    tester.set_javascript(true).click("person:edit").await;
    tester.form("person:form").submit_with("save").await;
    let html = &tester.ajax_answer().unwrap().updates[0].html;
    assert!(
        html.contains("<script>document.body.dataset.person = 'shown';</script>"),
        "{html}"
    );
}

#[tokio::test]
async fn the_tester_finds_the_components_of_a_fragment_by_their_paths() {
    let mut tester = people(Mode::Development).await;
    tester.assert_visible("person").assert_invisible("person:name");

    tester.click("add").await;
    tester
        .assert_updated("person")
        .assert_text("person:name", "Ana")
        .assert_text("person:edit", "Edit the name")
        .assert_invisible("person:form");

    tester.click("person:edit").await;
    tester
        .assert_updated("person")
        .assert_visible("person:form")
        .assert_value("person:form:name", "Ana")
        .assert_invisible("person:name")
        .assert_invisible("person:edit");
}

#[tokio::test]
async fn an_ajax_answer_swaps_one_fragment_for_another_in_a_slot() {
    let mut tester = people(Mode::Development).await;
    tester.click("add").await;

    tester.click("person:edit").await;

    let answer = tester.ajax_answer().unwrap();
    assert_eq!(answer.updates.len(), 1);
    assert_eq!(answer.updates[0].id, "bails-person");
    let html = &answer.updates[0].html;
    assert!(
        html.starts_with(&format!(
            "<p bails:id=\"person\" id=\"bails-person\" bails:path=\"person\" bails:handle=\"{}\"><form ",
            PERSON.name()
        )),
        "{html}"
    );
    assert!(html.contains("Type the new name."), "{html}");
    assert_eq!(
        answer.head,
        [HeadItem::style("/people.css")],
        "a fragment brings its template's head"
    );

    tester
        .form("person:form")
        .fill("name", "Luis")
        .submit_with("save")
        .await;

    tester
        .assert_updated("person")
        .assert_text("person:name", "Luis")
        .assert_invisible("person:form");
}

#[tokio::test]
async fn a_fragment_finds_the_same_texts_whether_the_page_renders_or_an_ajax_answer_renders_part_of_it() {
    let mut tester = people(Mode::Development).await;
    tester.click("add").await;
    tester.click("person:edit").await;
    tester.assert_contains("Type the new name.");

    // The form alone, inside the fragment: the walk to it enters the template's texts at the fragment's component, as
    // rendering does, though the fragment is in the same file as the page.
    tester.click("person:form:reset").await;

    tester.assert_updated("person:form");
    let html = &tester.ajax_answer().unwrap().updates[0].html;
    assert!(html.contains("Type the new name."), "{html}");
}

#[test]
fn a_fragment_s_markup_belongs_to_a_template_of_its_own_in_the_same_file() {
    let page = <PeopleView<(), ()> as Template>::markup();
    let edit = <people_view::Edit<()> as Template>::markup();
    let nobody = <people_view::Nobody as Template>::markup();

    assert_eq!(page.location(), "templates/fragments/people.html");
    assert_eq!(edit.location(), "templates/fragments/people.html:11:1");
    assert_eq!(
        <people_view::Show<(), ()> as Template>::markup().location(),
        "templates/fragments/people.html:9:1"
    );
    assert_eq!(nobody.location(), "templates/fragments/people.html:13:1");
    let ids: Vec<&str> = page.children().map(|child| child.id()).collect();
    assert_eq!(ids, ["person", "add"], "the fragments' ids are not the page's");
    assert_eq!(
        edit.find("form").unwrap().location(),
        "templates/fragments/people.html:11:29"
    );
    assert_eq!(edit.template_file(), "templates/fragments/people.html");
    assert_eq!(
        edit.find("form").unwrap().template_file(),
        "templates/fragments/people.html"
    );
    let (page_template, edit_template) = (page.template().unwrap(), edit.template().unwrap());
    assert!(!std::ptr::eq(page_template, edit_template));
    assert!(std::ptr::eq(
        edit.find("form").unwrap().template().unwrap(),
        edit_template
    ));
    assert_eq!(edit_template.location(), page_template.location());
    assert_eq!(
        edit.head().len(),
        2,
        "the template's head: its title, and its style sheet"
    );
}

#[test]
fn a_fragment_renders_alone_with_its_template_s_head_and_texts() {
    let show = people_view::Show {
        name: Label::new(|_: &People| "Ana"),
        edit: Label::new(|_: &People| "edit"),
    };
    let texts = texts();
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &common::Urls)
        .with_texts(&texts, Language::parse("en").unwrap());

    show.render(Markup::empty(), &People::default(), &mut cx).unwrap();

    assert_eq!(cx.head(), [HeadItem::style("/people.css")]);
    assert_eq!(
        cx.finish(),
        "<b>Ana</b> <a>edit</a>\n\
         <script>document.body.dataset.person = 'shown';</script>"
    );
}

#[test]
fn the_check_finds_the_texts_a_fragment_uses_that_are_missing() {
    texts().check().unwrap();

    let without = Texts::builder()
        .add_template("people", "en", "title = People\nedit = Edit")
        .default_language("en")
        .build()
        .unwrap();
    let report = without.check().unwrap_err().to_string();

    assert!(
        report.contains(
            "templates/fragments/people.html:11:51 uses the text `hint`, missing in en; looked for `form-hint` in \
             `people`, `hint` in `people`, `hint` in the application's texts"
        ),
        "the key after the path from the fragment's component: {report}"
    );
}

/// A component in a `Box<dyn Component<S>>` is the component it holds, for every method of `Component`: a test of
/// the crate checks the impl lists them all, and this one that they reach the boxed component.
#[test]
fn a_boxed_component_is_the_component_it_holds() {
    let boxed: Box<dyn Component<People>> = Box::new(people_view::Show {
        name: Label::new(|_: &People| "Ana"),
        edit: Label::new(|_: &People| "edit").visible_when(|people: &People| people.editing),
    });
    let state = People::default();
    let markup = <people_view::Show<(), ()> as Template>::markup();

    let child = boxed.child(markup, &state, "edit").expect("the fragment's child");
    assert!(!child.component().is_visible(&state));
    let mut ids = Vec::new();
    boxed
        .for_each_child(markup, &state, &mut |id, _| {
            ids.push(id.to_owned());
            Ok(())
        })
        .unwrap();
    assert_eq!(ids, ["name", "edit"]);
    assert!(boxed.is_visible(&state) && boxed.is_enabled(&state) && !boxed.placeholder());
    assert!(boxed.form_part().is_none());
}

#[template("templates/fragments/keywords.html")]
struct Keywords;

#[test]
fn a_fragment_named_after_a_keyword_has_a_module_of_a_raw_name() {
    let slot = keywords::Type {
        form: bails::Container::new(keywords::r#type::Form {
            kind: bails::Container::empty(),
        }),
    };
    let page = Keywords { slot };

    assert_eq!(
        common::render(&page, &(), Mode::Production),
        "<p><form><input></form></p>\n\n"
    );
}
