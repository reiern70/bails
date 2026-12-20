//! The columns of a table as the user arranges them (#410): chosen in its column chooser, moved, resized, kept in a
//! store beyond the page's state, and reset.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bails::data::Sort;
use bails::{EventContext, PageContext, SessionKey};
use serde::{Deserialize, Serialize};

use super::state::TableState;
use super::{MOST_PER_PAGE, Reading};

/// The id of the selection's column, among those whose widths a table keeps.
pub const SELECTION_COLUMN: &str = "_selection";

/// The id of the column a component built on the table adds, as the CRUD panel's actions, whose width a table keeps.
pub const EXTRAS_COLUMN: &str = "_actions";

/// The widest a column may be, in pixels.
pub const MOST_WIDTH: u32 = 9999;

/// The narrowest a column is resized to, in pixels, unless the table says otherwise.
pub const MIN_WIDTH: u16 = 80;

/// The most columns a state keeps.
const MOST_COLUMNS: usize = 100;

/// The longest id of a column, or key of a sort, a state keeps.
const MOST_ID: usize = 100;

/// The most states a [`SessionColumnStore`] keeps.
const MOST_KEPT: usize = 10_000;

/// The biggest file of a [`FileColumnStore`] it reads.
const MOST_FILE: u64 = 64 * 1024;

/// The longest key of a table a [`FileColumnStore`] keeps a file for.
const MOST_KEY: usize = 100;

/// How the columns of a table are resized, as Advanced Widgets' `ResizableColumnsBehavior` resizes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resizing {
    /// The table keeps its width: a column takes its new width from its right neighbour, so the last column has no
    /// edge of its own.
    Fit,
    /// The table is as wide as its columns, each of which grows or shrinks on its own.
    Stretch,
}

impl Resizing {
    /// Its name, which the table's module reads.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Fit => "fit",
            Self::Stretch => "stretch",
        }
    }
}

/// The columns of a table as the user arranged them, by their ids, the `bails:id`s of the table's HTML: their order,
/// those hidden and their widths; with the rows a page and the sort the user chose. A table keeps it in its [`TableState`] and in its store, when it has one
/// ([`KeptColumns`]); the columns it does not know take their places after those it does.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnsState {
    /// The ids of the columns in the order the user put them.
    #[serde(default)]
    pub order: Vec<String>,
    /// The ids of the columns hidden; `None` for those the table hides at first ([`Column::hidden`]).
    ///
    /// [`Column::hidden`]: super::Column::hidden
    #[serde(default)]
    pub hidden: Option<Vec<String>>,
    /// The widths of the columns in pixels, by their ids, those of the selection's column, [`SELECTION_COLUMN`], and
    /// of the CRUD panel's actions, [`EXTRAS_COLUMN`], among them.
    #[serde(default)]
    pub widths: BTreeMap<String, u32>,
    /// The rows a page the user chose, when the table has a store; `None` until they do.
    #[serde(default)]
    pub rows_per_page: Option<u64>,
    /// The sort the user chose, when the table has a store; `None` until they do.
    #[serde(default)]
    pub sort: Option<Sort>,
}

impl ColumnsState {
    /// Those of `columns` to show, in the order the user put them, the ones this state does not know after the others;
    /// all of them when it hides every one. A table of the application's own writes its header and data cells in it.
    pub fn shown<'a>(&self, columns: &[&'a str]) -> Vec<&'a str> {
        shown(&own_facts(columns), Some(self))
            .into_iter()
            .map(|index| columns[index])
            .collect()
    }

    /// The same state without what no table keeps: ids too long, too many, and widths of no pixels or wider than
    /// [`MOST_WIDTH`], and more rows a page than a table shows. A store reads its states through it.
    pub fn checked(mut self) -> Self {
        let fits = |id: &String| !id.is_empty() && id.len() <= MOST_ID;
        self.order.retain(fits);
        self.order.truncate(MOST_COLUMNS);
        if let Some(hidden) = &mut self.hidden {
            hidden.retain(fits);
            hidden.truncate(MOST_COLUMNS);
        }
        self.widths
            .retain(|id, width| fits(id) && (1..=MOST_WIDTH).contains(width));
        while self.widths.len() > MOST_COLUMNS {
            self.widths.pop_last();
        }
        self.rows_per_page = self.rows_per_page.filter(|rows| (1..=MOST_PER_PAGE).contains(rows));
        self.sort = self.sort.filter(|sort| fits(&sort.key));
        self
    }
}

/// Where tables keep their columns as the user arranged them beyond the page's state, so that they come back when the
/// page is shown again: [`SessionColumnStore`] in the session, [`FileColumnStore`] in files, or a database of the
/// application's. A table reads its state once, when its page's state has none, and saves it whenever the user
/// chooses, moves or resizes its columns, sorts its rows or chooses how many a page shows.
pub trait ColumnStore: Send + Sync {
    /// The state kept for the table `table` in the session `session`, if any.
    fn load(&self, table: &str, session: Option<&SessionKey>) -> Option<ColumnsState>;

    /// Keeps `columns` for the table `table` in the session `session`, in place of what it kept.
    fn save(&self, table: &str, session: Option<&SessionKey>, columns: &ColumnsState);
}

/// Keeps the columns of the tables of each session in memory, as long as the server runs: they come back when the
/// page is shown again in the same session, never in another. At most 10,000 states, the oldest given up first.
#[derive(Default)]
pub struct SessionColumnStore {
    kept: Mutex<Kept>,
}

/// The states of a [`SessionColumnStore`], by session and table, and their keys in the order they were first kept.
#[derive(Default)]
struct Kept {
    states: HashMap<(SessionKey, String), ColumnsState>,
    order: std::collections::VecDeque<(SessionKey, String)>,
}

impl SessionColumnStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for SessionColumnStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kept = self.kept.lock().map_or(0, |kept| kept.states.len());
        f.debug_struct("SessionColumnStore").field("kept", &kept).finish()
    }
}

impl ColumnStore for SessionColumnStore {
    fn load(&self, table: &str, session: Option<&SessionKey>) -> Option<ColumnsState> {
        let key = (session?.clone(), table.to_owned());
        self.kept.lock().ok()?.states.get(&key).cloned()
    }

    fn save(&self, table: &str, session: Option<&SessionKey>, columns: &ColumnsState) {
        let (Some(session), Ok(mut kept)) = (session, self.kept.lock()) else {
            return;
        };
        let key = (session.clone(), table.to_owned());
        if !kept.states.contains_key(&key) {
            while kept.states.len() >= MOST_KEPT {
                let Some(oldest) = kept.order.pop_front() else {
                    break;
                };
                kept.states.remove(&oldest);
            }
            kept.order.push_back(key.clone());
        }
        kept.states.insert(key, columns.clone().checked());
    }
}

/// Keeps the columns of each table in a file of a folder, the same for every session, so that they survive restarts
/// of the server: `<folder>/columns-<key in hexadecimal>.json`. A key longer than 100 bytes keeps nothing.
#[derive(Clone, Debug)]
pub struct FileColumnStore {
    folder: PathBuf,
}

impl FileColumnStore {
    /// A store of files in `folder`, which it makes when it saves the first.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    /// The file of the table `table`, if its key is not too long.
    fn file(&self, table: &str) -> Option<PathBuf> {
        if table.is_empty() || table.len() > MOST_KEY {
            return None;
        }
        let name: String = table.bytes().map(|byte| format!("{byte:02x}")).collect();
        Some(self.folder.join(format!("columns-{name}.json")))
    }
}

impl ColumnStore for FileColumnStore {
    fn load(&self, table: &str, _session: Option<&SessionKey>) -> Option<ColumnsState> {
        let file = self.file(table)?;
        if std::fs::metadata(&file).ok()?.len() > MOST_FILE {
            return None;
        }
        let read = std::fs::read(&file).ok()?;
        serde_json::from_slice::<ColumnsState>(&read)
            .ok()
            .map(ColumnsState::checked)
    }

    fn save(&self, table: &str, _session: Option<&SessionKey>, columns: &ColumnsState) {
        let Some(file) = self.file(table) else {
            return;
        };
        let Ok(json) = serde_json::to_vec(&columns.clone().checked()) else {
            return;
        };
        let written = file.with_extension("json.part");
        // a file written whole, then put in place of the one before, so that a load never reads half of it
        let _ = std::fs::create_dir_all(&self.folder)
            .and_then(|()| std::fs::write(&written, json))
            .and_then(|()| std::fs::rename(&written, &file));
    }
}

/// A table's columns kept in a store under a key: what [`AntiliaTable::keep_columns`] takes, and what puts the columns
/// back as they were at first ([`reset`](Self::reset)).
///
/// [`AntiliaTable::keep_columns`]: super::AntiliaTable::keep_columns
#[derive(Clone)]
pub struct KeptColumns {
    store: Arc<dyn ColumnStore>,
    key: Cow<'static, str>,
}

impl KeptColumns {
    /// The columns of the table kept in `store` under `key`, the same for the tables that share them.
    pub fn new(store: Arc<dyn ColumnStore>, key: impl Into<Cow<'static, str>>) -> Self {
        Self { store, key: key.into() }
    }

    /// The key the table's columns are kept under.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The state kept in the session `session`, if any.
    pub fn load(&self, session: Option<&SessionKey>) -> Option<ColumnsState> {
        self.store.load(&self.key, session).map(ColumnsState::checked)
    }

    /// Keeps `columns` in the session `session`.
    pub fn save(&self, session: Option<&SessionKey>, columns: &ColumnsState) {
        self.store.save(&self.key, session, columns);
    }

    /// Gives the table of `table` what the session of `cx` keeps: its columns, the rows a page when `rows` offers them,
    /// the choices of [`AntiliaTable::rows_per_page`], and the sort when `reading` takes it ([`Reading::sortable`]).
    /// Call it from the page's [`init`](bails::DataPage::init), as the rows are read before the table renders.
    ///
    /// [`AntiliaTable::rows_per_page`]: super::AntiliaTable::rows_per_page
    pub fn restore<F>(&self, table: &mut TableState<F>, reading: &Reading, rows: &[u64], cx: &PageContext<'_>) {
        let Some(columns) = self.load(cx.session_key().as_ref()) else {
            return;
        };
        if let Some(chosen) = columns.rows_per_page.filter(|chosen| rows.contains(chosen)) {
            table.set_per_page(chosen);
        }
        if let Some(sort) = columns.sort.clone().filter(|sort| reading.sorts_by(&sort.key)) {
            table.set_sort(Some(sort));
        }
        table.set_columns(Some(columns));
    }

    /// Gives the table of `table` its columns as they are at first, their order, the columns it hides at first and
    /// the widths of their content, in the page's state and in the store, for the session of `cx`. Render the table
    /// again for the change to show. The store forgets the rows a page and the sort; the page shown keeps them.
    pub fn reset<F>(&self, table: &mut TableState<F>, cx: &EventContext<'_>) {
        table.reset_columns();
        self.save(cx.page_context().session_key().as_ref(), &ColumnsState::default());
    }
}

impl fmt::Debug for KeptColumns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeptColumns")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// What the arrangement of a table's columns needs to know of one of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Facts<'a> {
    pub(crate) id: &'a str,
    pub(crate) hideable: bool,
    pub(crate) hidden: bool,
    pub(crate) movable: bool,
}

/// The facts of the columns `ids` of a table of the application's own, any of which may be hidden and take any place.
pub(crate) fn own_facts<'a>(ids: &[&'a str]) -> Vec<Facts<'a>> {
    ids.iter()
        .map(|id| Facts {
            id,
            hideable: true,
            hidden: false,
            movable: true,
        })
        .collect()
}

/// The indexes of `columns` in the order `state` gives them: the movable ones in the state's order among the places of
/// the movable ones, those it does not know after those it does; the others in their places.
pub(crate) fn ordered(columns: &[Facts<'_>], state: Option<&ColumnsState>) -> Vec<usize> {
    let order = state.map_or(&[][..], |state| &state.order[..]);
    let rank = |index: &usize| {
        order
            .iter()
            .position(|id| id == columns[*index].id)
            .unwrap_or(order.len())
    };
    let mut movable: Vec<usize> = (0..columns.len()).filter(|index| columns[*index].movable).collect();
    movable.sort_by_key(rank);
    let mut placed = movable.into_iter();
    (0..columns.len())
        .map(|index| {
            if columns[index].movable {
                placed.next().unwrap_or(index)
            } else {
                index
            }
        })
        .collect()
}

/// Whether `state` hides the column: one that may be hidden, which it names, or which the table hides at first when it
/// names none.
pub(crate) fn is_hidden(column: &Facts<'_>, state: Option<&ColumnsState>) -> bool {
    column.hideable
        && match state.and_then(|state| state.hidden.as_ref()) {
            Some(hidden) => hidden.iter().any(|id| id == column.id),
            None => column.hidden,
        }
}

/// The indexes of the columns shown, in their order: all of them when `state` would hide every one.
pub(crate) fn shown(columns: &[Facts<'_>], state: Option<&ColumnsState>) -> Vec<usize> {
    let order = ordered(columns, state);
    let shown: Vec<usize> = order
        .iter()
        .copied()
        .filter(|index| !is_hidden(&columns[*index], state))
        .collect();
    if shown.is_empty() { order } else { shown }
}

/// The ids of `columns` in their order once the move `value`, `<from>,<to>` among those shown, is made, if it moves a
/// column `movable` tells may move and leaves those that may not in their places.
pub(crate) fn moved(
    columns: &[Facts<'_>],
    state: &ColumnsState,
    value: &str,
    movable: impl Fn(&Facts<'_>) -> bool,
) -> Option<Vec<String>> {
    let (from, to) = value.split_once(',')?;
    let (from, to) = (from.parse::<usize>().ok()?, to.parse::<usize>().ok()?);
    let shown = shown(columns, Some(state));
    let moving: Vec<bool> = shown.iter().map(|index| movable(&columns[*index])).collect();
    if !is_valid_move(&moving, from, to) {
        return None;
    }
    let mut order: Vec<&str> = ordered(columns, Some(state))
        .into_iter()
        .map(|index| columns[index].id)
        .collect();
    let moved = columns[shown[from]].id;
    order.retain(|id| *id != moved);
    let place = match shown.get(to) {
        Some(index) => order.iter().position(|id| *id == columns[*index].id),
        None => shown
            .last()
            .and_then(|last| order.iter().position(|id| *id == columns[*last].id))
            .map(|place| place + 1),
    }
    .unwrap_or(order.len());
    order.insert(place, moved);
    Some(order.into_iter().map(str::to_owned).collect())
}

/// Whether moving the column at `from` in front of the one at `to`, or to the end when `to` is their number, moves a
/// movable column and leaves every one that is not in its place.
pub(crate) fn is_valid_move(movable: &[bool], from: usize, to: usize) -> bool {
    if from >= movable.len() || to > movable.len() || to == from || to == from + 1 || !movable[from] {
        return false;
    }
    let mut order: Vec<usize> = (0..movable.len()).filter(|index| *index != from).collect();
    order.insert(if to > from { to - 1 } else { to }, from);
    order
        .iter()
        .enumerate()
        .all(|(place, index)| movable[*index] || *index == place)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(ids: &[&'a str], movable: &[bool]) -> Vec<Facts<'a>> {
        ids.iter()
            .zip(movable)
            .map(|(id, movable)| Facts {
                id,
                hideable: *movable,
                hidden: false,
                movable: *movable,
            })
            .collect()
    }

    #[test]
    fn the_movable_columns_take_the_order_of_the_state_among_their_places() {
        let columns = facts(&["n", "a", "b", "c"], &[false, true, true, true]);
        let state = ColumnsState {
            order: vec!["c".into(), "n".into(), "a".into()],
            ..ColumnsState::default()
        };
        assert_eq!(ordered(&columns, Some(&state)), [0, 3, 1, 2]);
        assert_eq!(ordered(&columns, None), [0, 1, 2, 3]);
    }

    #[test]
    fn a_move_leaves_the_columns_that_do_not_move_in_their_places() {
        let movable = [false, true, true, true];
        assert!(is_valid_move(&movable, 1, 4));
        assert!(is_valid_move(&movable, 3, 1));
        assert!(!is_valid_move(&movable, 1, 0));
        assert!(!is_valid_move(&movable, 0, 2));
        assert!(!is_valid_move(&movable, 1, 2));
        assert!(!is_valid_move(&movable, 1, 5));
    }

    #[test]
    fn the_columns_hidden_are_those_the_state_names_or_else_those_hidden_at_first() {
        let mut columns = facts(&["a", "b"], &[true, true]);
        columns[1].hidden = true;
        assert_eq!(shown(&columns, None), [0]);
        let state = ColumnsState {
            hidden: Some(vec!["a".into()]),
            ..ColumnsState::default()
        };
        assert_eq!(shown(&columns, Some(&state)), [1]);
        let all = ColumnsState {
            hidden: Some(vec!["a".into(), "b".into()]),
            ..ColumnsState::default()
        };
        assert_eq!(shown(&columns, Some(&all)), [0, 1]);
    }

    #[test]
    fn a_store_keeps_nothing_beyond_its_limits() {
        let state = ColumnsState {
            order: vec![String::new(), "x".repeat(101), "a".into()],
            hidden: None,
            widths: BTreeMap::from([("a".into(), 0), ("b".into(), 120), ("c".into(), MOST_WIDTH + 1)]),
            rows_per_page: Some(MOST_PER_PAGE + 1),
            sort: Some(Sort::ascending("x".repeat(101))),
        }
        .checked();
        assert_eq!(state.order, ["a"]);
        assert_eq!(state.widths, BTreeMap::from([("b".into(), 120)]));
        assert_eq!((state.rows_per_page, state.sort), (None, None));
    }

    #[test]
    fn a_state_written_before_the_rows_and_the_sort_were_kept_has_neither() {
        let state: ColumnsState =
            serde_json::from_str(r#"{"order":["a"],"hidden":null,"widths":{}}"#).expect("a state");
        assert_eq!((state.rows_per_page, state.sort), (None, None));
    }

    #[test]
    fn a_file_store_keeps_a_state_by_its_key() {
        let folder = std::env::temp_dir().join(format!("bails-columns-{}", std::process::id()));
        let store = FileColumnStore::new(&folder);
        let state = ColumnsState {
            order: vec!["b".into(), "a".into()],
            hidden: Some(vec!["c".into()]),
            widths: BTreeMap::from([("a".into(), 90)]),
            rows_per_page: Some(50),
            sort: Some(Sort::descending("name")),
        };
        assert_eq!(store.load("grid", None), None);
        store.save("grid", None, &state);
        assert_eq!(store.load("grid", None), Some(state));
        assert_eq!(store.load("other", None), None);
        store.save(&"k".repeat(MOST_KEY + 1), None, &ColumnsState::default());
        assert_eq!(store.load(&"k".repeat(MOST_KEY + 1), None), None);
        let _ = std::fs::remove_dir_all(folder);
    }
}
