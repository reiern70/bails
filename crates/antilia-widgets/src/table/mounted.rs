//! The JSON rows of a table at an application path (#673), as Advanced Widgets' `JsonRowsResource`: a request that
//! reads no page, with the page, the sort and the filter in its URL.

use std::marker::PhantomData;

use bails::access::{Access, AccessContext};
use bails::data::{DataProvider, Sort, SortOrder};
use bails::{Answer, Error, ErrorKind, Params, RenderContext, Resource, ResourceContext, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::RowActions;
use super::json::{self, Json, JsonRows, MOST_ROWS_ASKED};

/// The longest filter of a request, as JSON, in characters.
const MOST_FILTER: usize = 2048;

/// The filter of the rows of `M`.
type FilterOf<M> = <<M as MountedRows>::Provider as DataProvider>::Filter;

/// The row of `M`.
type RowOf<M> = <<M as MountedRows>::Provider as DataProvider>::Row;

/// The JSON rows [`JsonRowsResource<Self>`] answers, for the tables whose [`JsonRows`] are
/// [`mounted`](JsonRows::mounted) on it. Anyone who knows its URL may ask for any filter: a resource of private rows
/// checks the request in [`access`](Self::access) and narrows its [`filter`](Self::filter).
pub trait MountedRows: Send + Sync + 'static {
    /// The provider of the rows.
    type Provider: DataProvider<Row: Serialize, Filter: Serialize + DeserializeOwned + Default> + 'static;

    /// The rows: their provider, its [`Reading`](super::Reading)'s rows a page and sorts, and their footer.
    fn rows() -> JsonRows<Self::Provider>;

    /// The filter of a request as the resource reads it; an error refuses the request.
    fn filter(filter: FilterOf<Self>, cx: &ResourceContext<'_>) -> Result<FilterOf<Self>> {
        let _ = cx;
        Ok(filter)
    }

    /// The actions left out of `row`, and disabled on it, as the table's
    /// [`row_actions`](super::AntiliaTable::row_actions) has them.
    fn row_actions(row: &RowOf<Self>) -> RowActions {
        let _ = row;
        RowActions::new()
    }

    /// Whether the request may read the rows: [`Allow`](Access::Allow) by default.
    fn access(cx: &AccessContext<'_>) -> Access {
        let _ = cx;
        Access::Allow
    }
}

/// The rows of `M` as the contract's `rows.schema.json` has them, mounted with
/// [`mount_resource`](bails::AppBuilder::mount_resource) at a path without `{…}` segments.
pub struct JsonRowsResource<M>(PhantomData<fn() -> M>);

/// The query of [`JsonRowsResource`]: the schema's request, and the filter as JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowsQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ascending: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filter: Option<String>,
}

impl RowsQuery {
    fn params(&self) -> Params {
        [
            ("first", &self.first),
            ("count", &self.count),
            ("key", &self.key),
            ("sort", &self.sort),
            ("ascending", &self.ascending),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value.clone()?)))
        .collect()
    }
}

impl<M: MountedRows> Resource for JsonRowsResource<M> {
    type Params = RowsQuery;

    /// The window of rows the table's script asks for.
    const CLEAR_QUERY: &'static [&'static str] = &["first", "count", "key"];

    async fn respond(query: RowsQuery, cx: &ResourceContext<'_>) -> Result<Answer> {
        let asked = json::asked(&query.params())?;
        let rows: Json<RowOf<M>, FilterOf<M>> = M::rows().into();
        let sort = match query.sort.as_deref().filter(|key| !key.is_empty()) {
            Some(key)
                if rows
                    .reading
                    .sortable
                    .as_ref()
                    .is_none_or(|keys| keys.iter().any(|each| each == key)) =>
            {
                Some(match query.ascending.as_deref() {
                    Some("false") => Sort::descending(key),
                    _ => Sort::ascending(key),
                })
            }
            Some(_) => return Err(json::refused("sort")),
            None => None,
        };
        let filter = match &query.filter {
            Some(text) if text.chars().count() > MOST_FILTER => return Err(json::refused("filter")),
            Some(text) => serde_json::from_str(text).map_err(|error| {
                Error::new(
                    ErrorKind::BadRequest,
                    format!("the filter of the rows does not fit: {error}"),
                )
            })?,
            None => FilterOf::<M>::default(),
        };
        let filter = M::filter(filter, cx)?;
        let count = asked.count.unwrap_or(rows.reading.per_page).min(MOST_ROWS_ASKED);
        let page = cx.page_context();
        let window = rows
            .window(asked.first, count, rows.listed(u64::MAX), sort.as_ref(), &filter, &page)
            .await?;
        rows.answer(&asked, count, window, |row, number| {
            let mut entry = json::entry(row, number, false, M::row_actions(row), &|key| cx.text(key))?.to_json();
            if let Some(entry) = entry.as_object_mut() {
                entry.remove("selected");
            }
            Ok(entry)
        })
    }

    fn access(_query: &RowsQuery, cx: &AccessContext<'_>) -> Access {
        M::access(cx)
    }
}

/// The URL of the rows of `M` in `sort` and `filter`.
pub(super) fn url<M: MountedRows>(sort: Option<&Sort>, filter: &FilterOf<M>, cx: &RenderContext<'_>) -> Result<String> {
    let filter = serde_json::to_string(filter)
        .map_err(|error| Error::internal("the filter of the rows does not serialize", error))?;
    let query = RowsQuery {
        sort: sort.map(|sort| sort.key.clone()),
        ascending: sort.map(|sort| (sort.order == SortOrder::Ascending).to_string()),
        filter: (filter != "null").then_some(filter),
        ..RowsQuery::default()
    };
    cx.url_of_resource::<JsonRowsResource<M>>(&query)
}
