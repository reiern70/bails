//! The JSON that `@antilia/core`'s data table reads: its options, and its rows (`data-table.ts`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Rows to show, as `@antilia/core` reads them (`DataTableData`): those of a page, or the next ones of an infinite
/// table, with how many rows there are in all and the page shown.
///
/// The table's resource `rows` answers with it, with each row's [`data`](DataTableRow::data) its row serialized with
/// `serde`; a test reads it back with the rows' own type, `DataTableData<Order>`, or as JSON values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataTableData<D = serde_json::Value> {
    /// The rows, in order.
    pub rows: Vec<DataTableRow<D>>,
    /// How many rows the filter keeps, in all the pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_count: Option<u64>,
    /// The page shown, counting from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_page: Option<u64>,
    /// Whether the table scrolls back to its first row.
    #[serde(default, skip_serializing_if = "is_false")]
    pub top: bool,
    /// The data the columns' footer templates are filled with, such as totals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<serde_json::Value>,
    /// What the navigation of a table shown a page at a time tells: Bails' own, which the browser side of the
    /// widget reads and `@antilia/core` does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigation: Option<Navigation>,
}

/// What the navigation of a table shown a page at a time tells, once its rows are loaded: which rows it shows, and
/// which page of how many. The browser side of the widget writes the label and enables the buttons of the pages.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Navigation {
    /// Which rows are shown, among how many, in the page's language: `Showing 21 to 40 of 900`, or that there are none.
    pub label: String,
    /// The page shown, counting from 0.
    pub page: u64,
    /// How many pages there are; 0 when there are no rows.
    pub pages: u64,
}

/// A row, as `@antilia/core` reads it (`DataTableRow`): its key, its number, whether it is selected, its data, and
/// the actions left out of it or disabled on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataTableRow<D = serde_json::Value> {
    /// The row's key, as the browser shows it: its element's `data-key`, and the key its actions send.
    pub key: String,
    /// The row's number among all the rows the filter keeps, counting from 1.
    #[serde(default)]
    pub number: u64,
    /// Whether the row is selected.
    #[serde(default)]
    pub selected: bool,
    /// The row, which the columns' templates show.
    pub data: D,
    /// The actions left out of the row: their elements are taken out of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_actions: Vec<String>,
    /// The actions disabled on the row, with the reason of each, which their elements show; an empty reason keeps
    /// the element's title.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub disabled_actions: BTreeMap<String, String>,
}

/// How a table loads and draws its rows, as `@antilia/core` reads it (`DataTableConfig`): the options of the table's
/// element. Those the table does not set are left out, so `@antilia/core` takes its defaults.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataTableConfig {
    /// The `id` of the table's element.
    pub id: String,
    /// The URL that answers with the rows shown, and with the next ones for `more=true`: the table's resource `rows`,
    /// without the token of the state, which the browser side adds as the page has it when it loads them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_url: Option<String>,
    /// The columns, in order.
    #[serde(default)]
    pub columns: Vec<DataTableColumn>,
    /// How many rows may be selected.
    #[serde(default)]
    pub selection: Selection,
    /// Whether the next rows are loaded when the last one comes into view, in one list that grows, instead of a page
    /// at a time.
    #[serde(default, skip_serializing_if = "is_false")]
    pub infinite: bool,
}

/// A column, as `@antilia/core` reads it (`DataTableColumn`): the template of its cells, their CSS class, and the
/// template of its cell in the footer row, if it has one there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataTableColumn {
    /// The template of the column's cells, filled with each row's data.
    pub template: String,
    /// The CSS class of the column's cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub css_class: Option<String>,
    /// The template of the column's cell in the footer row, filled with the rows' footer data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_template: Option<String>,
}

/// How many of a table's rows may be selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Selection {
    /// None.
    #[default]
    None,
    /// One at a time: selecting a row leaves the others unselected.
    One,
    /// Any number, a page at a time too.
    Many,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn rows_are_written_as_antilia_core_reads_them() {
        let data = DataTableData {
            rows: vec![DataTableRow {
                key: "42".into(),
                number: 3,
                selected: true,
                data: json!({ "name": "Ana" }),
                hidden_actions: vec!["pay".into()],
                disabled_actions: BTreeMap::from([("delete".into(), "Paid already".into())]),
            }],
            item_count: Some(1000),
            current_page: Some(0),
            top: false,
            footer: None,
            navigation: Some(Navigation {
                label: "Showing 1 to 1 of 1".into(),
                page: 0,
                pages: 1,
            }),
        };

        assert_eq!(
            serde_json::to_value(&data).unwrap(),
            json!({
                "rows": [{
                    "key": "42",
                    "number": 3,
                    "selected": true,
                    "data": { "name": "Ana" },
                    "hiddenActions": ["pay"],
                    "disabledActions": { "delete": "Paid already" }
                }],
                "itemCount": 1000,
                "currentPage": 0,
                "navigation": { "label": "Showing 1 to 1 of 1", "page": 0, "pages": 1 }
            })
        );
    }

    #[test]
    fn options_leave_out_what_the_table_does_not_set() {
        let config = DataTableConfig {
            id: "bails-orders".into(),
            data_url: Some("/orders?r=orders.rows".into()),
            selection: Selection::Many,
            ..DataTableConfig::default()
        };

        assert_eq!(
            serde_json::to_value(&config).unwrap(),
            json!({
                "id": "bails-orders",
                "dataUrl": "/orders?r=orders.rows",
                "columns": [],
                "selection": "many"
            })
        );
    }
}
