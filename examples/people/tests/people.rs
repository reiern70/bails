//! The people, driven with the tester as the table's script drives the table in a browser: the table's element, its
//! headers and the templates of its cells; its rows as JSON, fetched from the `dataUrl` of its options with the page's
//! state token; and its actions, sent to its `data-bails-on-action` with the row's key. Drawing the rows is the
//! browser's: the tests of `widgets/`, and of `crates/bails-browser-tests`.

use antilia_widgets::Widget;
use antilia_widgets::table::{ACTION_EVENT, DataTable, DataTableConfig, DataTableData, Navigation, Selection};
use bails::{HeadItem, Mode};
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;
use people::{COUNT, PeoplePage, Person, app, found, person, texts};
use serde_json::json;

async fn people() -> Tester {
    let mut tester = Tester::new(app(Mode::Development));
    tester.start::<PeoplePage>(()).await;
    tester
}

/// The table's options on the current page.
fn options(tester: &Tester) -> DataTableConfig {
    let options = tester
        .element("people")
        .and_then(|table| table.attribute("data-antilia-options").map(str::to_owned))
        .expect("the table has its options");
    serde_json::from_str(&options).expect("the options are JSON")
}

/// The token of the page's state, as the page has it now: its `bails-state` meta element.
fn state(tester: &Tester) -> String {
    const META: &str = "<meta name=\"bails-state\" content=\"";
    let html = tester.html();
    let start = html.find(META).expect("the page has its state") + META.len();
    let end = start + html[start..].find('"').expect("the meta element ends");
    html[start..end].to_owned()
}

/// The rows the table shows now, as its script loads them: from its `dataUrl`, with the page's state token.
async fn rows(tester: &mut Tester) -> DataTableData<Person> {
    let url = options(tester).data_url.expect("the options have the URL of the rows");
    let fetched = tester.fetch_url(format!("{url}&s={}", state(tester))).await;
    assert_eq!(fetched.status(), StatusCode::OK, "{}", fetched.text());
    fetched.json()
}

fn ids(data: &DataTableData<Person>) -> Vec<u32> {
    data.rows.iter().map(|row| row.data.id).collect()
}

/// Sends the table the action `action` of the row with `key`, as a click on an element of the row does; with no key
/// for the navigation's and the headers'.
async fn act(tester: &mut Tester, action: &str, key: &str) {
    tester
        .fire_with("people", ACTION_EVENT, &[("action", action), ("key", key)])
        .await;
}

/// The functions of the client the last Ajax answer calls, by name.
fn calls(tester: &Tester) -> Vec<String> {
    let answer = tester.ajax_answer().expect("an Ajax answer");
    answer.calls.iter().map(|call| call.name.clone()).collect()
}

#[tokio::test]
async fn the_page_writes_the_table_with_its_headers_and_the_templates_of_its_cells() {
    let tester = people().await;

    tester
        .assert_status(StatusCode::OK)
        .assert_attribute("people", "data-antilia", "data-table")
        .assert_attribute("people", "class", "ant-data-table")
        .assert_contains("<th class=\"name wicket_orderNone\" aria-sort=\"none\">")
        .assert_contains("<span class=\"ant-data-table-sort-title\">Name</span>")
        .assert_contains("<span class=\"ant-data-table-sort-title\">City</span>")
        .assert_contains("<span class=\"ant-data-table-sort-title\">Number</span>")
        .assert_contains("<span class=\"ant-data-table-sort-title\">Actions</span>")
        .assert_text("greeted", "Nobody greeted yet.");
    let options = options(&tester);
    assert_eq!(options.selection, Selection::Many);
    let templates: Vec<&str> = options.columns.iter().map(|column| column.template.as_str()).collect();
    assert_eq!(
        templates.len(),
        5,
        "the check boxes of the selection first: {templates:?}"
    );
    assert_eq!(templates[1..4], ["{{name}}", "{{city}}", "{{id}}"]);
    assert!(templates[4].contains("data-dt-action=\"greet\""), "{}", templates[4]);
    assert!(templates[4].contains(">Greet</button>"), "its text: {}", templates[4]);
    assert!(
        tester.head().contains(&HeadItem::script(DataTable::script().url())),
        "the page loads the table's script"
    );
}

#[tokio::test]
async fn the_thousand_people_come_twenty_at_a_time_with_the_navigation_and_the_footer() {
    let mut tester = people().await;

    let data = rows(&mut tester).await;

    assert_eq!(data.item_count, Some(u64::from(COUNT)));
    assert_eq!(ids(&data), (1..=20).collect::<Vec<_>>());
    assert_eq!(data.rows[0].data, person(1));
    assert_eq!(data.rows[0].data.name, "Alan Hamilton");
    assert_eq!(data.rows[0].data.city, "Cairo");
    assert_eq!(
        data.navigation,
        Some(Navigation {
            label: "Showing 1 to 20 of 1000".into(),
            page: 0,
            pages: 50
        })
    );
    assert_eq!(data.footer, Some(json!({ "count": 1000, "said": "1000 people" })));
}

#[tokio::test]
async fn the_navigation_turns_the_pages_and_the_browser_loads_their_rows() {
    let mut tester = people().await;

    act(&mut tester, "_bails-last", "").await;

    assert_eq!(calls(&tester), ["antilia.data-table.reload"]);
    let data = rows(&mut tester).await;
    assert_eq!(data.current_page, Some(49));
    assert_eq!(ids(&data), (981..=1000).collect::<Vec<_>>());
    assert_eq!(
        data.navigation.map(|navigation| navigation.label).as_deref(),
        Some("Showing 981 to 1000 of 1000")
    );

    act(&mut tester, "_bails-previous", "").await;
    assert_eq!(ids(&rows(&mut tester).await)[0], 961);
}

#[tokio::test]
async fn the_headers_sort_the_people_by_name_and_by_city_up_and_then_down() {
    let mut tester = people().await;
    let mut everyone = found("");

    act(&mut tester, "_bails-sort:name", "").await;

    tester
        .assert_updated("people")
        .assert_contains("<th class=\"name wicket_orderUp\" aria-sort=\"ascending\">");
    everyone.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let data = rows(&mut tester).await;
    assert_eq!(
        ids(&data)[..4],
        [460, 920, 240, 700],
        "Ada Allen twice, then Ada Backus"
    );
    assert_eq!(
        ids(&data),
        everyone[..20].iter().map(|person| person.id).collect::<Vec<_>>()
    );

    act(&mut tester, "_bails-sort:name", "").await;
    tester.assert_contains("<th class=\"name wicket_orderDown\" aria-sort=\"descending\">");
    let data = rows(&mut tester).await;
    assert_eq!(data.rows[0].data, *everyone.last().unwrap());

    act(&mut tester, "_bails-sort:city", "").await;
    tester
        .assert_contains("<th class=\"name wicket_orderNone\" aria-sort=\"none\">")
        .assert_contains("<th class=\"city wicket_orderUp\" aria-sort=\"ascending\">");
    let data = rows(&mut tester).await;
    assert!(data.rows.iter().all(|row| row.data.city == "Amsterdam"));
}

#[tokio::test]
async fn the_search_keeps_the_people_whose_name_or_city_holds_it_from_the_first_page() {
    let mut tester = people().await;
    act(&mut tester, "_bails-next", "").await;

    tester.form("search").fill("text", " lima ").submit_with("find").await;

    assert_eq!(calls(&tester), ["antilia.data-table.reload"]);
    let data = rows(&mut tester).await;
    assert_eq!(data.current_page, Some(0));
    assert_eq!(data.item_count, Some(91));
    assert_eq!(found("lima").len(), 91);
    assert!(data.rows.iter().all(|row| row.data.city == "Lima"));
    assert_eq!(data.footer, Some(json!({ "count": 91, "said": "91 people" })));

    tester.form("search").fill("text", "Grace").submit().await;
    let data = rows(&mut tester).await;
    assert!(data.rows.iter().all(|row| row.data.name.starts_with("Grace ")));
    assert_eq!(data.item_count, Some(50), "one person in twenty");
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
    let selected: Vec<u32> = rows(&mut tester)
        .await
        .rows
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.data.id)
        .collect();
    assert_eq!(selected, [7, 12]);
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
        let templates: Vec<String> = options(&tester)
            .columns
            .iter()
            .map(|column| column.template.clone())
            .collect();
        assert!(templates[4].contains(&format!(">{greet}</button>")), "{}", templates[4]);

        let data = rows(&mut tester).await;
        assert_eq!(data.navigation.expect("the navigation").label, label);
        assert_eq!(data.footer, Some(json!({ "count": 1000, "said": footer })));

        act(&mut tester, "greet", "3").await;
        tester.assert_text("greeted", &hello.replace("{}", &person(3).name));
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}
