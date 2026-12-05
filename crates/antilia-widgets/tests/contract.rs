//! The contract with the widgets' browser side, which Advanced Widgets builds (#119): the options each widget writes
//! into `data-antilia-options`, and the rows of a table, are the JSON of the fixtures in the vendored `@antilia/core`,
//! which `widgets/scripts/assets.mjs` copies into `tests/fixtures/` and the browser side's tests start the widgets
//! with there. Each case of a fixture is a struct built here: a field renamed, added or taken away on either side fails
//! this test, so a change to a widget's options is made on both sides together (`widgets/README.md`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use antilia_widgets::dialog::{DialogOptions, DialogSize};
use antilia_widgets::menu::{self, MenuOptions};
use antilia_widgets::notifications::{NotificationsOptions, Titles};
use antilia_widgets::table::{DataTableColumn, DataTableConfig, DataTableData, DataTableRow, Navigation, Selection};
use antilia_widgets::tabs::{Design, Orientation, TabsOptions};
use antilia_widgets::upload::UploaderOptions;
use antilia_widgets::{
    AutocompleteOptions, ChipsOptions, ChoiceItem, ClipboardOptions, CopyOn, DatePickerOptions, DropdownOptions,
    Notification, Position,
};
use bails::form::Level;
use serde::Serialize;
use serde_json::{Value, json};

/// The fixtures, by their names, as the browser side's build carries them.
const FIXTURES: &[(&str, &str)] = &[
    ("autocomplete", include_str!("fixtures/autocomplete.json")),
    ("chips", include_str!("fixtures/chips.json")),
    ("clipboard", include_str!("fixtures/clipboard.json")),
    ("data-table", include_str!("fixtures/data-table.json")),
    ("data-table-rows", include_str!("fixtures/data-table-rows.json")),
    ("date-picker", include_str!("fixtures/date-picker.json")),
    ("dialog", include_str!("fixtures/dialog.json")),
    ("dropdown", include_str!("fixtures/dropdown.json")),
    ("menu", include_str!("fixtures/menu.json")),
    ("notifications", include_str!("fixtures/notifications.json")),
    ("tabs", include_str!("fixtures/tabs.json")),
    ("uploader", include_str!("fixtures/uploader.json")),
];

/// The fixtures of widgets the vendored `@antilia/core` builds and whose Rust side comes later, which this test does not
/// check yet: none now.
const COMING: &[&str] = &[];

/// Checks that the cases of the fixture `name` are the JSON of `built`, each by its name, and that it has no others.
fn agrees<T: Serialize>(name: &str, built: &[(&str, T)]) {
    let (_, text) = FIXTURES
        .iter()
        .find(|(fixture, _)| *fixture == name)
        .unwrap_or_else(|| panic!("no fixture {name}"));
    let cases: BTreeMap<String, Value> =
        serde_json::from_str(text).unwrap_or_else(|error| panic!("the fixture {name} is not JSON: {error}"));
    let names: Vec<&str> = built.iter().map(|(case, _)| *case).collect();
    assert_eq!(
        cases.keys().map(String::as_str).collect::<Vec<_>>(),
        {
            let mut sorted = names.clone();
            sorted.sort_unstable();
            sorted
        },
        "the cases of the fixture {name}: one built here for each"
    );
    for (case, options) in built {
        let written = serde_json::to_value(options).unwrap();
        assert_eq!(
            written,
            cases[*case],
            "{name}, {case}: the struct writes\n{}\nthe fixture of Advanced Widgets is\n{}",
            serde_json::to_string_pretty(&written).unwrap(),
            serde_json::to_string_pretty(&cases[*case]).unwrap()
        );
    }
}

fn text(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn map(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn the_fixtures_are_those_this_test_knows() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut found: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    let mut known: Vec<String> = FIXTURES
        .iter()
        .map(|(name, _)| *name)
        .chain(COMING.iter().copied())
        .map(|name| format!("{name}.json"))
        .collect();
    known.sort();
    assert_eq!(
        found, known,
        "a fixture of the vendored @antilia/core this test does not check, or one gone"
    );
}

#[test]
fn autocomplete() {
    agrees(
        "autocomplete",
        &[
            (
                "one",
                AutocompleteOptions {
                    url: "/orders?r=form:customer.choices".into(),
                    ..AutocompleteOptions::default()
                },
            ),
            (
                "many",
                AutocompleteOptions {
                    url: "/orders?r=form:tags.choices".into(),
                    multiple: true,
                    chosen: vec![ChoiceItem {
                        id: "7".into(),
                        label: "Ana Pérez".into(),
                    }],
                    min_length: Some(2),
                    highlight_match: true,
                    placeholder: text("Search"),
                    no_match: text("No match"),
                    searching: text("Searching…"),
                    remove: text("Remove {0}"),
                },
            ),
        ],
    );
}

#[test]
fn chips() {
    agrees(
        "chips",
        &[
            ("typed", ChipsOptions::default()),
            (
                "suggested",
                ChipsOptions {
                    chosen: vec!["rust".into()],
                    suggestions: vec!["rust".into(), "wicket".into()],
                    free: true,
                    min_length: Some(1),
                    placeholder: text("Tags"),
                    no_match: text("No match"),
                    remove: text("Remove {0}"),
                },
            ),
        ],
    );
}

#[test]
fn clipboard() {
    agrees(
        "clipboard",
        &[
            ("click", ClipboardOptions::new("INV-0042")),
            (
                "dblclick",
                ClipboardOptions::new("INV-0042")
                    .on(CopyOn::DoubleClick)
                    .copied("Copiado"),
            ),
        ],
    );
}

#[test]
fn data_table() {
    agrees(
        "data-table",
        &[
            (
                "paged",
                DataTableConfig {
                    id: "bails-orders".into(),
                    data_url: text("/orders?r=orders.rows"),
                    columns: vec![
                        DataTableColumn {
                            template: "{{number}}".into(),
                            css_class: None,
                            footer_template: None,
                        },
                        DataTableColumn {
                            template: "{{total}}".into(),
                            css_class: text("amount"),
                            footer_template: text("{{total}}"),
                        },
                    ],
                    selection: Selection::None,
                    infinite: false,
                },
            ),
            (
                "infinite",
                DataTableConfig {
                    id: "bails-people".into(),
                    data_url: text("/people?r=people.rows"),
                    columns: vec![DataTableColumn {
                        template: "{{name}}".into(),
                        css_class: text("name"),
                        footer_template: None,
                    }],
                    selection: Selection::Many,
                    infinite: true,
                },
            ),
        ],
    );
}

#[test]
fn data_table_rows() {
    agrees(
        "data-table-rows",
        &[
            (
                "page",
                DataTableData {
                    rows: vec![
                        DataTableRow {
                            key: "42".into(),
                            number: 21,
                            selected: true,
                            data: json!({ "number": "INV-0042", "total": "12.50" }),
                            hidden_actions: vec!["delete".into()],
                            disabled_actions: map(&[("send", "Already sent")]),
                        },
                        DataTableRow {
                            key: "43".into(),
                            number: 22,
                            selected: false,
                            data: json!({ "number": "INV-0043", "total": "7.00" }),
                            hidden_actions: Vec::new(),
                            disabled_actions: BTreeMap::new(),
                        },
                    ],
                    item_count: Some(900),
                    current_page: Some(1),
                    top: true,
                    footer: Some(json!({ "total": "19.50" })),
                    navigation: Some(Navigation {
                        label: "Showing 21 to 40 of 900".into(),
                        page: 1,
                        pages: 45,
                    }),
                },
            ),
            (
                "more",
                DataTableData {
                    rows: vec![DataTableRow {
                        key: "44".into(),
                        number: 41,
                        selected: false,
                        data: json!({ "number": "INV-0044", "total": "3.25" }),
                        hidden_actions: Vec::new(),
                        disabled_actions: BTreeMap::new(),
                    }],
                    item_count: None,
                    current_page: None,
                    top: false,
                    footer: None,
                    navigation: None,
                },
            ),
        ],
    );
}

#[test]
fn date_picker() {
    agrees(
        "date-picker",
        &[
            ("date", DatePickerOptions::default()),
            (
                "time",
                DatePickerOptions {
                    locale: text("es-PA"),
                    time: true,
                    min: text("2026-01-01T08:00"),
                    max: text("2026-12-31T18:00"),
                    minute_step: Some(15),
                    first_day_of_week: Some(1),
                    hour12: Some(false),
                    placeholder: text("dd/mm/aaaa hh:mm"),
                    symbols: text("d m a h min"),
                    open: text("Elegir fecha y hora"),
                    previous_month: text("Mes anterior"),
                    next_month: text("Mes siguiente"),
                    previous_year: text("Año anterior"),
                    next_year: text("Año siguiente"),
                    previous_years: text("Años anteriores"),
                    next_years: text("Años siguientes"),
                    choose_month: text("Elegir mes"),
                    choose_year: text("Elegir año"),
                    today: text("Hoy"),
                    now: text("Ahora"),
                    clear: text("Borrar"),
                    close: text("Cerrar"),
                    hour: text("Hora"),
                    minute: text("Minuto"),
                },
            ),
        ],
    );
}

#[test]
fn dialog() {
    agrees(
        "dialog",
        &[
            ("closed", DialogOptions::default()),
            (
                "open",
                DialogOptions {
                    open: true,
                    close_on_escape: false,
                    close_on_click: true,
                    trap_focus: false,
                    draggable: false,
                    foldable: false,
                    size: Some(DialogSize::Medium),
                    width: text("40em"),
                    close_label: text("Close"),
                },
            ),
        ],
    );
}

#[test]
fn dropdown() {
    agrees(
        "dropdown",
        &[
            ("plain", DropdownOptions::default()),
            (
                "texts",
                DropdownOptions {
                    placeholder: text("Choose"),
                    filter: text("Filter"),
                    no_match: text("No match"),
                    more: text("+{0}"),
                    remove: text("Remove {0}"),
                    filter_threshold: Some(5),
                },
            ),
        ],
    );
}

#[test]
fn menu() {
    agrees(
        "menu",
        &[
            (
                "bar",
                MenuOptions {
                    orientation: menu::Orientation::Horizontal,
                    design: menu::Design::Bar,
                    inline: false,
                    open_on_hover: false,
                    label: "Menu".into(),
                },
            ),
            (
                "hover",
                MenuOptions {
                    orientation: menu::Orientation::Horizontal,
                    design: menu::Design::Pills,
                    inline: false,
                    open_on_hover: true,
                    label: "Shop".into(),
                },
            ),
            (
                "side",
                MenuOptions {
                    orientation: menu::Orientation::Vertical,
                    design: menu::Design::Sidebar,
                    inline: true,
                    open_on_hover: false,
                    label: "Sections".into(),
                },
            ),
        ],
    );
}

#[test]
fn notifications() {
    let titles = || Titles {
        success: "Success".into(),
        error: "Error".into(),
        warning: "Warning".into(),
        info: "Information".into(),
    };
    agrees(
        "notifications",
        &[
            (
                "quiet",
                NotificationsOptions {
                    position: Position::TopRight,
                    timeout: 5000,
                    error_timeout: 0,
                    max: 5,
                    pause_on_hover: true,
                    close_label: "Close".into(),
                    label: "Notifications".into(),
                    titles: titles(),
                    show: Vec::new(),
                },
            ),
            (
                "messages",
                NotificationsOptions {
                    position: Position::BottomCenter,
                    timeout: 3000,
                    error_timeout: 10_000,
                    max: 3,
                    pause_on_hover: false,
                    close_label: "Close".into(),
                    label: "Notifications".into(),
                    titles: titles(),
                    show: vec![
                        Notification::new(Level::Success, "The order was saved."),
                        Notification::new(Level::Error, "The mail server did not answer.")
                            .title("Not sent")
                            .timeout(Duration::ZERO),
                    ],
                },
            ),
        ],
    );
}

#[test]
fn tabs() {
    agrees(
        "tabs",
        &[
            (
                "top",
                TabsOptions {
                    selected: "profile".into(),
                    orientation: Orientation::Horizontal,
                    design: Design::Tabs,
                    all: "All tabs".into(),
                },
            ),
            (
                "side",
                TabsOptions {
                    selected: "billing".into(),
                    orientation: Orientation::Vertical,
                    design: Design::Sidebar,
                    all: "All tabs".into(),
                },
            ),
        ],
    );
}

#[test]
fn uploader() {
    agrees(
        "uploader",
        &[
            (
                "one",
                UploaderOptions {
                    endpoint: "/_bails/uploads".into(),
                    name: "photo".into(),
                    multiple: false,
                    max_files: 1,
                    accept: None,
                    file_max_size: 10_485_760,
                    chunk_size: 1_048_576,
                    remembered_as: "form:photo".into(),
                    disabled: false,
                    locale: "en".into(),
                    texts: map(&[("list", "Uploads"), ("remove", "Remove {0}")]),
                    picker_texts: map(&[("choose", "Choose a file")]),
                    error_texts: map(&[("antilia-upload-too-large", "The file is too large.")]),
                },
            ),
            (
                "many",
                UploaderOptions {
                    endpoint: "/_bails/uploads".into(),
                    name: "photos".into(),
                    multiple: true,
                    max_files: 5,
                    accept: text("image/*"),
                    file_max_size: 10_485_760,
                    chunk_size: 1_048_576,
                    remembered_as: "form:photos".into(),
                    disabled: true,
                    locale: "es".into(),
                    texts: map(&[("list", "Subidas"), ("remove", "Quitar {0}")]),
                    picker_texts: map(&[("chooseMany", "Elegir archivos")]),
                    error_texts: map(&[("antilia-upload-wrong-type", "Este tipo de archivo no se acepta.")]),
                },
            ),
        ],
    );
}
