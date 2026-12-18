//! The people, driven with the tester as the table's module drives the table in a browser: the table, rendered on
//! the server (#229), with its headers, its rows, its navigation and its footer; and its actions, sent to its
//! `data-bails-on-action` with the row's key, or followed as links without JavaScript.

use antilia_widgets::table::{ACTION_EVENT, TOP_CALL, link_event};
use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use people::{COUNT, PeoplePage, app, found, person, texts};

async fn people() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<PeoplePage>(()).await;
    tester
}

/// The rows the table shows now: the key of each, and whether its check box is checked.
fn rows(tester: &Tester) -> Vec<(u32, bool)> {
    const ROW: &str = "<tr id=\"bails-people-row-";
    let html = tester.html();
    html.match_indices(ROW)
        .map(|(at, _)| {
            let rest = &html[at + ROW.len()..];
            let key = rest[..rest.find('"').expect("the row's id ends")]
                .parse()
                .expect("a key");
            let row = &rest[..rest.find("</tr>").expect("the row ends")];
            (key, row.contains("aria-label=\"Select row\" checked>"))
        })
        .collect()
}

/// The numbers of the people the table shows now.
fn ids(tester: &Tester) -> Vec<u32> {
    rows(tester).into_iter().map(|(key, _)| key).collect()
}

/// What the navigation says the table shows.
fn label(tester: &Tester) -> String {
    const LABEL: &str = "<div data-bails-navigation=\"label\" role=\"status\">";
    let html = tester.html();
    let start = html.find(LABEL).expect("the table has its navigation") + LABEL.len();
    html[start..start + html[start..].find('<').expect("the label ends")].to_owned()
}

/// What the footer's cell of the names says.
fn footer(tester: &Tester) -> String {
    const CELL: &str =
        "<tr class=\"ant-data-table-footer\"><td class=\"ant-data-table-selection\"></td><td class=\"name\">";
    let html = tester.html();
    let start = html.find(CELL).expect("the table has its footer") + CELL.len();
    html[start..start + html[start..].find('<').expect("the cell ends")].to_owned()
}

/// Sends the table the action `action` of the row with `key`, as a click on an element of the row does; with no key
/// for the navigation's and the headers'.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("people", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// The link of the table's action `action`, as a browser without JavaScript follows it.
fn link(tester: &Tester, action: &str) -> String {
    let target = format!("e=people.{}~", link_event(action, None));
    let html = tester.html();
    html.match_indices("href=\"")
        .map(|(at, start)| {
            let rest = &html[at + start.len()..];
            rest[..rest.find('"').expect("the href ends")].replace("&amp;", "&")
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {action}"))
}

/// The functions of the client the last Ajax answer calls, by name.
fn calls(tester: &Tester) -> Vec<String> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.append.iter().map(|call| call.name.clone()).collect()
}

#[tokio::test]
async fn the_page_writes_the_table_with_its_headers_and_its_rows() {
    let tester = people().await;

    tester
        .assert_status(StatusCode::OK)
        .assert_attribute("people", "data-antilia-table", "")
        .assert_attribute("people", "class", "ant-data-table antilia-resizable-columns")
        .assert_no_attribute("people", "data-antilia-options")
        .assert_contains("<th class=\"name wicket_orderNone\" data-dt-column-id=\"name\" aria-sort=\"none\">")
        .assert_contains("<span class=\"ant-data-table-sort-title\">Name</span>")
        .assert_contains("<span class=\"ant-data-table-sort-title\">City</span>")
        .assert_contains("<span class=\"ant-data-table-sort-title\">Number</span>")
        .assert_contains("<span class=\"ant-data-table-sort-title\">Actions</span>")
        .assert_contains(
            "<tr id=\"bails-people-row-1\" data-key=\"1\" data-number=\"1\" class=\"even\">\
             <td class=\"ant-data-table-selection\"><input type=\"checkbox\" class=\"ant-data-table-select\" \
             data-dt-action=\"_antilia-select\" data-dt-action-unchecked=\"_antilia-deselect\" \
             aria-label=\"Select row\"></td><td class=\"name\">Alan Hamilton</td><td class=\"city\">Cairo</td>\
             <td class=\"number\">1</td><td><button type=\"button\" data-dt-action=\"greet\">Greet</button></td>\
             <td class=\"ant-data-table-filler\" aria-hidden=\"true\"></td></tr>",
        )
        .assert_text("greeted", "Nobody greeted yet.");
    assert_eq!(person(1).name, "Alan Hamilton");
    assert!(
        tester
            .head()
            .iter()
            .any(|item| item.url.contains("/widgets/modules/data-table-")),
        "the page loads the table's module"
    );
}

#[tokio::test]
async fn the_thousand_people_come_twenty_at_a_time_with_the_navigation_and_the_footer() {
    let tester = people().await;

    assert_eq!(ids(&tester), (1..=20).collect::<Vec<_>>());
    assert_eq!(label(&tester), format!("Showing 1 to 20 of {COUNT}"));
    assert_eq!(footer(&tester), "1000 people");
}

#[tokio::test]
async fn the_navigation_turns_the_pages() {
    let mut tester = people().await;

    act(&mut tester, "_bails-last", "").await;

    tester.assert_updated("people");
    assert_eq!(calls(&tester), [TOP_CALL]);
    assert_eq!(ids(&tester), (981..=1000).collect::<Vec<_>>());
    assert_eq!(label(&tester), "Showing 981 to 1000 of 1000");

    act(&mut tester, "_bails-previous", "").await;
    assert_eq!(ids(&tester)[0], 961);
}

#[tokio::test]
async fn the_headers_sort_the_people_by_name_and_by_city_up_and_then_down() {
    let mut tester = people().await;
    let mut everyone = found("");

    act(&mut tester, "_bails-sort:name", "").await;

    tester
        .assert_updated("people")
        .assert_contains("<th class=\"name wicket_orderUp\" data-dt-column-id=\"name\" aria-sort=\"ascending\">");
    everyone.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    assert_eq!(
        ids(&tester)[..4],
        [460, 920, 240, 700],
        "Ada Allen twice, then Ada Backus"
    );
    assert_eq!(
        ids(&tester),
        everyone[..20].iter().map(|person| person.id).collect::<Vec<_>>()
    );

    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_contains("<th class=\"name wicket_orderDown\" data-dt-column-id=\"name\" aria-sort=\"descending\">");
    assert_eq!(ids(&tester)[0], everyone.last().unwrap().id);

    act(&mut tester, "_bails-sort:city", "").await;
    tester
        .assert_contains("<th class=\"name wicket_orderNone\" data-dt-column-id=\"name\" aria-sort=\"none\">")
        .assert_contains("<th class=\"city wicket_orderUp\" data-dt-column-id=\"city\" aria-sort=\"ascending\">");
    assert!(ids(&tester).into_iter().all(|id| person(id).city == "Amsterdam"));
}

#[tokio::test]
async fn the_search_keeps_the_people_whose_name_or_city_holds_it_from_the_first_page() {
    let mut tester = people().await;
    act(&mut tester, "_bails-next", "").await;

    tester.form("search").fill("text", " lima ").submit_with("find").await;

    assert_eq!(calls(&tester), [TOP_CALL]);
    assert_eq!(label(&tester), "Showing 1 to 20 of 91");
    assert_eq!(found("lima").len(), 91);
    assert!(ids(&tester).into_iter().all(|id| person(id).city == "Lima"));
    assert_eq!(footer(&tester), "91 people");

    tester.form("search").fill("text", "Grace").submit().await;
    assert!(ids(&tester).into_iter().all(|id| person(id).name.starts_with("Grace ")));
    assert_eq!(label(&tester), "Showing 1 to 20 of 50", "one person in twenty");
}

#[tokio::test]
async fn a_row_greets_its_person() {
    let mut tester = people().await;

    act(&mut tester, "greet", "3").await;

    tester
        .assert_updated("greeted")
        .assert_text("greeted", &format!("Hello, {}!", person(3).name));
}

#[tokio::test]
async fn the_people_selected_are_kept_in_the_page() {
    let mut tester = people().await;

    act(&mut tester, "_antilia-select", "5").await;
    act(&mut tester, "_antilia-select", "7").await;
    act(&mut tester, "_antilia-deselect", "5").await;
    act(&mut tester, "_antilia-select", "12").await;
    tester.click("count").await;

    tester.assert_text("selected", "2");
    tester.reload().await;
    let selected: Vec<u32> = rows(&tester)
        .into_iter()
        .filter(|(_, checked)| *checked)
        .map(|(key, _)| key)
        .collect();
    assert_eq!(selected, [7, 12]);
}

#[tokio::test]
async fn without_javascript_the_links_turn_the_pages_and_sort() {
    let mut tester = people().await;
    tester.set_javascript(false);

    tester.get(&link(&tester, "_bails-next")).await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(ids(&tester)[0], 21);

    tester.get(&link(&tester, "_bails-sort:city")).await;
    assert_eq!(label(&tester), "Showing 1 to 20 of 1000", "a new sort starts over");
    assert!(ids(&tester).into_iter().all(|id| person(id).city == "Amsterdam"));
}

#[tokio::test]
async fn the_export_downloads_the_people_the_search_keeps_without_leaving_the_page() {
    let mut tester = people().await;
    tester.click("export").await;

    let file = tester.downloaded().expect("the export downloads a file").clone();
    assert_eq!(file.file_name().as_deref(), Some("people.csv"));
    assert_eq!(file.content_type(), Some("text/csv; charset=utf-8"));
    assert_eq!(file.text(), people::csv(&found("")));
    assert!(
        file.text()
            .starts_with(&format!("number,name,city\n1,{},{}\n", person(1).name, person(1).city))
    );
    tester
        .assert_updated("exported")
        .assert_text("exported", &format!("Exported {COUNT} people to people.csv."));

    tester.form("search").fill("text", "lima").submit_with("find").await;
    tester.click("export").await;
    let file = tester.downloaded().expect("the export downloads a file");
    assert_eq!(file.text(), people::csv(&found("lima")));
    tester.assert_text(
        "exported",
        &format!("Exported {} people to people.csv.", found("lima").len()),
    );
}

#[tokio::test]
async fn without_javascript_the_export_is_the_answer_and_the_page_stays() {
    let mut tester = people().await;
    tester.set_javascript(false);
    let url = tester.url().to_owned();
    tester.click("export").await;

    let file = tester.downloaded().expect("the export downloads a file");
    assert_eq!(file.file_name().as_deref(), Some("people.csv"));
    assert_eq!(file.text(), people::csv(&found("")));
    assert_eq!(tester.url(), url);
}

#[tokio::test]
async fn the_people_speak_english_spanish_french_and_german() {
    for (language, title, header, greet, nobody, label, footer, hello) in [
        (
            "en",
            "People",
            "Name",
            "Greet",
            "Nobody greeted yet.",
            "Showing 1 to 20 of 1000",
            "1000 people",
            "Hello, {}!",
        ),
        (
            "es",
            "Personas",
            "Nombre",
            "Saludar",
            "Aún no ha saludado a nadie.",
            "Mostrando de 1 a 20 de 1000",
            "1000 personas",
            "¡Hola, {}!",
        ),
        (
            "fr",
            "Personnes",
            "Nom",
            "Saluer",
            "Personne n’a encore été salué.",
            "Affichage de 1 à 20 sur 1000",
            "1000 personnes",
            "Bonjour, {} !",
        ),
        (
            "de",
            "Personen",
            "Name",
            "Grüßen",
            "Noch niemand wurde gegrüßt.",
            "Zeige 1 bis 20 von 1000",
            "1000 Personen",
            "Hallo, {}!",
        ),
    ] {
        let mut tester = Tester::new(app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester.start::<PeoplePage>(()).await;
        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(&format!("<span class=\"ant-data-table-sort-title\">{header}</span>"))
            .assert_text("greeted", nobody);
        tester.assert_contains(&format!(">{greet}</button>"));
        assert_eq!(self::label(&tester), label);
        assert_eq!(self::footer(&tester), footer);

        act(&mut tester, "greet", "3").await;
        tester.assert_text("greeted", &hello.replace("{}", &person(3).name));
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
