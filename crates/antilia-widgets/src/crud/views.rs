//! Saved views of a CRUD panel (#882): its search, filters, sort and columns kept under a name for a user, shared with
//! others or not, each at an address of its own.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::fmt;
use std::future::ready;
use std::sync::{Arc, Mutex, PoisonError};

use bails::data::{Filters, Sort, filter};
use bails::form::{FormPart, Level};
use bails::load::{Load, Loader, Loads};
use bails::{
    Args, BoxFuture, Button, CheckBox, Child, Component, ComponentPath, Container, DataPage, Error, ErrorKind, Event,
    EventContext, Form, Head, HtmlWriter, Lens, Markup, Model, PageContext, RenderContext, Result, Template, TextField,
    WithChildren,
};
use serde::{Deserialize, Serialize};

use super::facets::Chosen;
use super::filters::{Draft, Drafts};
use super::{CrudState, Records, below, say};
use crate::look::{self, Part};
use crate::table::ColumnsState;

#[bails::template("views.html")]
struct ViewsView;

/// The panel's part that holds its saved views, and its element.
pub(super) const SAVED: &str = "saved";

/// The most characters of a view's name.
pub const MOST_NAME: usize = 64;

/// The most views a user keeps of one panel.
pub const MOST_OWN: usize = 50;

/// The most views a panel lists: the user's, then those others share.
pub const MOST_LISTED: usize = 100;

/// The most views a [`MemoryViewStore`] keeps.
const MOST_KEPT: usize = 10_000;

/// The hexadecimal digits of a view's id.
const ID_DIGITS: usize = 32;

/// The prefixes of the events of a view's links.
const OPEN_EVENT: &str = "view-open-";
const DELETE_EVENT: &str = "view-delete-";

/// The element of the views' part.
pub(super) fn markup() -> &'static Markup {
    <ViewsView<()> as Template>::markup()
        .find(SAVED)
        .expect("views.html has `saved`")
}

/// A view of a panel as a user saved it: its search, the criteria of its filters and what was typed into them, its
/// sort and its columns, under a name, with who owns it and whether others see it. Its id is random, and its address
/// the page's with it ([`SavedViews::at`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedView {
    id: String,
    panel: String,
    owner: String,
    name: String,
    shared: bool,
    search: String,
    filters: Filters,
    #[serde(default)]
    drafts: Drafts,
    #[serde(default)]
    facets: Chosen,
    sort: Option<Sort>,
    columns: Option<ColumnsState>,
}

impl SavedView {
    /// Its id, the hexadecimal digits of 16 random bytes.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The key of the panel it is a view of.
    pub fn panel(&self) -> &str {
        &self.panel
    }

    /// Who saved it, as the application names its users.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether users other than its owner see it.
    pub fn is_shared(&self) -> bool {
        self.shared
    }

    /// Whether `user` may see it: its owner, or anyone when it is shared.
    fn readable_by(&self, user: Option<&str>) -> bool {
        self.shared || user == Some(self.owner.as_str())
    }

    /// What of it a panel takes, whatever its store kept: a search and texts cut to their limits, the criteria the
    /// panel's records take as `takes` says, and what was typed into those filters alone, a sort key no longer than
    /// a criterion's, and columns a table keeps.
    fn checked(&self, takes: impl Fn(&str, &filter::Criterion) -> bool) -> Shown {
        let mut filters = Filters::new().with_text(self.filters.text());
        for (key, criterion) in self.filters.criteria() {
            if let Some(criterion) = criterion.checked().filter(|criterion| takes(key, criterion)) {
                filters.set(key, Some(criterion));
            }
        }
        let drafts = self
            .drafts
            .iter()
            .filter(|(key, _)| filters.criterion(key).is_some())
            .map(|(key, draft)| (key.clone(), draft.clone().checked()))
            .collect();
        let facets = self.facets.checked(|key| filters.criterion(key).is_some());
        let sort = self
            .sort
            .clone()
            .filter(|sort| !sort.key.is_empty() && sort.key.chars().count() <= filter::MAX_KEY_CHARS);
        Shown {
            search: self.search.chars().take(filter::MAX_CHARS).collect(),
            filters,
            drafts,
            facets,
            sort,
            columns: self.columns.clone().map(ColumnsState::checked),
        }
    }
}

/// What a panel shows of a view, checked.
struct Shown {
    search: String,
    filters: Filters,
    drafts: Drafts,
    facets: Chosen,
    sort: Option<Sort>,
    columns: Option<ColumnsState>,
}

/// Where the views of panels are kept: [`MemoryViewStore`] in memory, or a database of the application's. It keeps
/// what it is given; [`SavedViews`] checks who reads, writes and deletes them.
pub trait ViewStore: Send + Sync {
    /// The views of the panel `panel` that `user` owns, and the views of others that are shared.
    fn list<'a>(&'a self, panel: &'a str, user: Option<&'a str>) -> BoxFuture<'a, Result<Vec<SavedView>>>;

    /// The view of the panel `panel` whose id is `id`, if any.
    fn find<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<Option<SavedView>>>;

    /// Keeps `view`, in place of the one of its panel with its id.
    fn put(&self, view: SavedView) -> BoxFuture<'_, Result<()>>;

    /// Forgets the view of the panel `panel` whose id is `id`.
    fn remove<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<()>>;
}

/// Keeps views in memory, as long as the server runs: for tests and examples. At most 10,000 of them, the oldest
/// given up first.
#[derive(Default)]
pub struct MemoryViewStore {
    views: Mutex<VecDeque<SavedView>>,
}

impl MemoryViewStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    fn views(&self) -> std::sync::MutexGuard<'_, VecDeque<SavedView>> {
        self.views.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for MemoryViewStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryViewStore")
            .field("views", &self.views().len())
            .finish()
    }
}

impl ViewStore for MemoryViewStore {
    fn list<'a>(&'a self, panel: &'a str, user: Option<&'a str>) -> BoxFuture<'a, Result<Vec<SavedView>>> {
        let listed = self
            .views()
            .iter()
            .filter(|view| view.panel == panel && view.readable_by(user))
            .cloned()
            .collect();
        Box::pin(ready(Ok(listed)))
    }

    fn find<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<Option<SavedView>>> {
        let found = self
            .views()
            .iter()
            .find(|view| view.panel == panel && view.id == id)
            .cloned();
        Box::pin(ready(Ok(found)))
    }

    fn put(&self, view: SavedView) -> BoxFuture<'_, Result<()>> {
        let mut views = self.views();
        if let Some(kept) = views
            .iter_mut()
            .find(|kept| kept.panel == view.panel && kept.id == view.id)
        {
            *kept = view;
        } else {
            while views.len() >= MOST_KEPT {
                views.pop_front();
            }
            views.push_back(view);
        }
        Box::pin(ready(Ok(())))
    }

    fn remove<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<()>> {
        self.views().retain(|view| view.panel != panel || view.id != id);
        Box::pin(ready(Ok(())))
    }
}

/// Keeps views in a table of the application's database, which
/// [`saved_view_table`](bails_sqlx::views::saved_view_table) creates, so that they outlive the server: SQLite,
/// PostgreSQL, MySQL or MariaDB, with the feature `sqlx`, which needs Rust 1.94. It lists at most [`MOST_LISTED`] views of a panel, the
/// user's first, and leaves out a row whose view it cannot read.
#[cfg(feature = "sqlx")]
#[derive(Debug)]
pub struct SqlViewStore<D: bails_sqlx::Dialect> {
    table: bails_sqlx::views::ViewTable<D>,
}

#[cfg(feature = "sqlx")]
impl<D: bails_sqlx::Dialect> SqlViewStore<D> {
    /// The views in the table `table` of `pool`'s database.
    ///
    /// # Panics
    ///
    /// When `table` is not letters, digits and underscores, starting with a letter or an underscore.
    pub fn new(pool: bails_sqlx::sqlx::Pool<D::Database>, table: &str) -> Self {
        Self {
            table: bails_sqlx::views::ViewTable::new(pool, table),
        }
    }

    fn views(rows: Vec<String>) -> Vec<SavedView> {
        rows.iter()
            .filter_map(|row| match serde_json::from_str(row) {
                Ok(view) => Some(view),
                Err(error) => {
                    tracing::warn!(%error, "the view store leaves out a view it cannot read");
                    None
                }
            })
            .collect()
    }
}

#[cfg(feature = "sqlx")]
impl<D: bails_sqlx::Dialect> ViewStore for SqlViewStore<D> {
    fn list<'a>(&'a self, panel: &'a str, user: Option<&'a str>) -> BoxFuture<'a, Result<Vec<SavedView>>> {
        Box::pin(async move { Ok(Self::views(self.table.list(panel, user, MOST_LISTED).await?)) })
    }

    fn find<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<Option<SavedView>>> {
        Box::pin(async move {
            let rows = self.table.find(panel, id).await?.into_iter().collect();
            Ok(Self::views(rows).into_iter().next())
        })
    }

    fn put(&self, view: SavedView) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let saved = serde_json::to_string(&view).map_err(|error| Error::internal("a view is not JSON", error))?;
            self.table
                .put(bails_sqlx::views::SavedRow {
                    panel: view.panel,
                    id: view.id,
                    owner: view.owner,
                    name: view.name,
                    shared: view.shared,
                    saved,
                })
                .await
        })
    }

    fn remove<'a>(&'a self, panel: &'a str, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(self.table.remove(panel, id))
    }
}

/// Who the user of a request is, as the application names its users; `None` for nobody signed in.
type UserOf = dyn Fn(&PageContext<'_>) -> Result<Option<String>> + Send + Sync;

/// Sends the browser to the address of the view whose id it is given.
type AddressOf = dyn Fn(&mut EventContext<'_>, &str) -> Result<()> + Send + Sync;

/// The views of one panel, kept in a [`ViewStore`] under the panel's key, for the user `user` gives each request,
/// which [`Crud::views`](super::Crud::views) shows above its table and [`CrudState::open_view`] opens from a page's
/// address. A user sees their own views and those others share, saves and deletes their own, and saves nothing while
/// no one is signed in.
#[derive(Clone)]
pub struct SavedViews {
    store: Arc<dyn ViewStore>,
    panel: Cow<'static, str>,
    user: Arc<UserOf>,
    address: Option<Arc<AddressOf>>,
}

impl fmt::Debug for SavedViews {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SavedViews")
            .field("panel", &self.panel)
            .field("address", &self.address.is_some())
            .finish_non_exhaustive()
    }
}

impl SavedViews {
    /// The views of the panel `panel` kept in `store`, for the user `user` finds in each request.
    pub fn new<U>(store: Arc<dyn ViewStore>, panel: impl Into<Cow<'static, str>>, user: U) -> Self
    where
        U: Fn(&PageContext<'_>) -> Result<Option<String>> + Send + Sync + 'static,
    {
        Self {
            store,
            panel: panel.into(),
            user: Arc::new(user),
            address: None,
        }
    }

    /// The same views, each at an address of the page `G`, with the parameters `to` gives for its id: a page whose
    /// [`init`](bails::Page::init) opens it with [`CrudState::open_view`]. Opening a view in the panel goes there.
    /// Without it, the panel opens a view in place.
    pub fn at<G, U>(mut self, to: U) -> Self
    where
        G: DataPage,
        U: Fn(&str) -> G::Params + Send + Sync + 'static,
    {
        self.address = Some(Arc::new(move |cx: &mut EventContext<'_>, id: &str| {
            cx.redirect::<G>(to(id))
        }));
        self
    }

    /// The key of the panel whose views these are.
    pub fn panel(&self) -> &str {
        &self.panel
    }

    fn user(&self, cx: &PageContext<'_>) -> Result<Option<String>> {
        (self.user)(cx)
    }

    /// The views the user of `cx` sees: their own by name, then those others share by name, at most
    /// [`MOST_LISTED`].
    pub async fn list(&self, cx: &PageContext<'_>) -> Result<Vec<SavedView>> {
        let user = self.user(cx)?;
        let mut views: Vec<SavedView> = self
            .store
            .list(&self.panel, user.as_deref())
            .await?
            .into_iter()
            .filter(|view| view.panel == self.panel && view.readable_by(user.as_deref()))
            .collect();
        views.sort_by(|a, b| {
            let mine = |view: &SavedView| user.as_deref() != Some(view.owner.as_str());
            (mine(a), &a.name, &a.id).cmp(&(mine(b), &b.name, &b.id))
        });
        views.truncate(MOST_LISTED);
        Ok(views)
    }

    /// The view whose id is `id`, when the user of `cx` may see it; `None` as well when there is no such view. One of
    /// another user's names the rows its filters refer to by their keys, for its reader may not read their table.
    pub async fn read(&self, id: &str, cx: &PageContext<'_>) -> Result<Option<SavedView>> {
        if !is_id(id) {
            return Ok(None);
        }
        let user = self.user(cx)?;
        let found = self.store.find(&self.panel, id).await?;
        Ok(found
            .filter(|view| view.panel == self.panel && view.readable_by(user.as_deref()))
            .map(|mut view| {
                if user.as_deref() != Some(view.owner.as_str()) {
                    view.drafts.values_mut().for_each(Draft::unlabel);
                }
                view
            }))
    }

    /// Saves what `state` shows as the user's view `name`, shared or not, in place of their view of that name: `None`
    /// while no one is signed in, for an empty name, or for a new one past [`MOST_OWN`].
    async fn save<R>(
        &self,
        name: &str,
        shared: bool,
        state: &CrudState<R, Filters>,
        cx: &PageContext<'_>,
    ) -> Result<Option<SavedView>> {
        let name: String = name.trim().chars().take(MOST_NAME).collect();
        let Some(owner) = self.user(cx)?.filter(|_| !name.is_empty()) else {
            return Ok(None);
        };
        let own: Vec<SavedView> = self
            .store
            .list(&self.panel, Some(&owner))
            .await?
            .into_iter()
            .filter(|view| view.panel == self.panel && view.owner == owner)
            .collect();
        let id = match own.iter().find(|view| view.name == name) {
            Some(view) => view.id.clone(),
            None if own.len() >= MOST_OWN => return Ok(None),
            None => new_id(),
        };
        let table = state.table();
        let view = SavedView {
            id,
            panel: self.panel.clone().into_owned(),
            owner,
            name,
            shared,
            search: state.search().to_owned(),
            filters: table.filter().clone(),
            drafts: state.filtering.clone(),
            facets: state.faceting.clone(),
            sort: table.sort().cloned(),
            columns: table.columns().cloned(),
        };
        self.store.put(view.clone()).await?;
        Ok(Some(view))
    }

    /// Deletes the view whose id is `id`, when the user of `cx` owns it; its name, or `None` when it was not theirs or
    /// is gone.
    async fn delete(&self, id: &str, cx: &PageContext<'_>) -> Result<Option<String>> {
        let Some(user) = self.user(cx)? else {
            return Ok(None);
        };
        let Some(view) = self.read(id, cx).await?.filter(|view| view.owner == user) else {
            return Ok(None);
        };
        self.store.remove(&self.panel, &view.id).await?;
        Ok(Some(view.name))
    }
}

/// 16 random bytes in hexadecimal digits.
fn new_id() -> String {
    let mut bytes = [0u8; ID_DIGITS / 2];
    getrandom::fill(&mut bytes).expect("the operating system gives random bytes");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Whether `id` is one [`new_id`] could have made.
fn is_id(id: &str) -> bool {
    id.len() == ID_DIGITS && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl<R> CrudState<R, Filters> {
    /// Shows the view of `views` whose id is `id`, as its address asks from the page's [`init`](bails::Page::init)
    /// ([`SavedViews::at`]): its search, the criteria `records` take, what was typed into those filters, its sort and
    /// its columns, from the first page. `false`, nothing changed, when there is no such view or the user may not see
    /// it.
    pub async fn open_view<P>(
        &mut self,
        records: &P,
        views: &SavedViews,
        id: &str,
        cx: &PageContext<'_>,
    ) -> Result<bool>
    where
        P: Records<Filter = Filters>,
    {
        let Some(view) = views.read(id, cx).await? else {
            return Ok(false);
        };
        self.show(view.checked(|key, criterion| records.takes_criterion(key, criterion, cx)));
        Ok(true)
    }

    fn show(&mut self, shown: Shown) {
        self.search = shown.search;
        self.filtering = shown.drafts;
        self.faceting = shown.facets;
        self.table.set_filter(shown.filters);
        self.table.set_sort(shown.sort);
        self.table.set_columns(Some(shown.columns.unwrap_or_default()));
        self.table.set_page(0);
    }
}

/// What the views' form keeps: the name and the choice to share, as typed, and whether it was just sent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Naming {
    name: String,
    shared: bool,
    #[serde(skip)]
    saving: bool,
}

/// A part of the panel's [`Naming`], through the panel's lens.
struct NamingPart<T, R, X> {
    state: Arc<dyn Lens<T, Target = CrudState<R, Filters>>>,
    get: fn(&Naming) -> &X,
    get_mut: fn(&mut Naming) -> &mut X,
}

impl<T, R: 'static, X> Lens<T> for NamingPart<T, R, X> {
    type Target = X;

    fn get<'s>(&self, state: &'s T) -> Option<&'s X> {
        self.state.get(state).map(|crud| (self.get)(&crud.naming))
    }

    fn get_mut<'s>(&self, state: &'s mut T) -> Option<&'s mut X> {
        self.state.get_mut(state).map(|crud| (self.get_mut)(&mut crud.naming))
    }
}

/// Loads the views a panel lists for the request's user, by the panel's key.
#[derive(Clone)]
struct Listing(SavedViews);

/// A view as the panel lists it.
#[derive(Clone)]
struct Entry {
    id: String,
    name: String,
    shared: bool,
    mine: bool,
}

impl<S: ?Sized> Loader<S> for Listing {
    type Key = String;
    type Value = Vec<Entry>;

    fn key(&self, _state: &S) -> String {
        self.0.panel.clone().into_owned()
    }

    async fn load(&self, _panel: &String, cx: &PageContext<'_>) -> Result<Vec<Entry>> {
        let user = self.0.user(cx)?;
        Ok(self
            .0
            .list(cx)
            .await?
            .into_iter()
            .map(|view| Entry {
                mine: user.as_deref() == Some(view.owner.as_str()),
                id: view.id,
                name: view.name,
                shared: view.shared,
            })
            .collect())
    }
}

/// The views of a panel.
pub(super) struct Viewing {
    views: SavedViews,
}

impl Viewing {
    pub(super) fn new(views: SavedViews) -> Self {
        Self { views }
    }

    /// The part of the panel of `records` whose state `state` points at: the views' list and the form that saves one.
    pub(super) fn part<T, P>(
        &self,
        records: &P,
        state: &Arc<dyn Lens<T, Target = CrudState<P::Row, Filters>>>,
    ) -> impl Component<T> + use<T, P>
    where
        T: Send + Sync + 'static,
        P: Records<Filter = Filters> + Clone + 'static,
        P::Row: Send + Sync + 'static,
    {
        let submitted = Arc::clone(state);
        let form = Form::new(views_view::saved::Form {
            list: List {
                listing: Listing(self.views.clone()),
            },
            name: TextField::new(NamingPart {
                state: Arc::clone(state),
                get: |naming| &naming.name,
                get_mut: |naming| &mut naming.name,
            }),
            shared: CheckBox::new(NamingPart {
                state: Arc::clone(state),
                get: |naming| &naming.shared,
                get_mut: |naming| &mut naming.shared,
            }),
            save: look::dressed(Button::new(|_: &mut T, _: &mut EventContext<'_>| {}), &[Part::BUTTON]),
        })
        // A form around the panel leaves the views alone (#163).
        .independent()
        .on_submit(move |state: &mut T, _: &mut EventContext<'_>| {
            if let Some(crud) = submitted.get_mut(state) {
                crud.naming.saving = true;
            }
        });
        let handled = Handled {
            form,
            views: self.views.clone(),
            records: records.clone(),
            state: Arc::clone(state),
        };
        Container::new(views_view::Saved { form: handled })
    }
}

/// The views' form, which saves the view once Bails took its input, and answers the links of the views it lists.
struct Handled<T, P: Records, C> {
    form: C,
    views: SavedViews,
    records: P,
    state: Arc<dyn Lens<T, Target = CrudState<P::Row, Filters>>>,
}

impl<T, P: Records, C: WithChildren> WithChildren for Handled<T, P, C> {
    type Children = C::Children;
}

/// What a link of a view asks.
enum Asked {
    Open,
    Delete,
}

/// What the link's event `name` asks of which view; `None` for another event.
fn asked(name: &str) -> Option<(Asked, &str)> {
    if let Some(id) = name.strip_prefix(OPEN_EVENT) {
        return Some((Asked::Open, id));
    }
    name.strip_prefix(DELETE_EVENT).map(|id| (Asked::Delete, id))
}

impl<T, P, C> Handled<T, P, C>
where
    T: Send + Sync + 'static,
    P: Records<Filter = Filters> + Clone + 'static,
    P::Row: Send + Sync + 'static,
    C: Component<T>,
{
    fn crud<'s>(&self, state: &'s mut T) -> Result<&'s mut CrudState<P::Row, Filters>> {
        self.state.get_mut(state).ok_or_else(super::missing_state)
    }

    /// Saves the view the form asks for, once Bails took its input.
    async fn saved(&self, state: &mut T, cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
        let panel = self.crud(state)?;
        if !std::mem::take(&mut panel.naming.saving) {
            return Ok(());
        }
        let (name, shared) = (panel.naming.name.clone(), panel.naming.shared);
        let saved = self.views.save(&name, shared, panel, &cx.page_context()).await?;
        match saved {
            Some(view) => {
                self.crud(state)?.naming = Naming::default();
                let text = cx.text_with(
                    "antilia-crud-saved-view-saved",
                    &Args::new().with("view", view.name.as_str()),
                )?;
                say(cx, crud, Level::Success, text);
            }
            None => {
                let text = cx.text("antilia-crud-saved-view-not-saved")?;
                say(cx, crud, Level::Warning, text);
            }
        }
        if cx.is_ajax() {
            cx.add_path(below(crud, &[SAVED, "form"]));
        }
        Ok(())
    }

    /// Opens or deletes the view `id` a link asks for, among those the user sees.
    async fn linked(
        &self,
        asked: Asked,
        id: &str,
        state: &mut T,
        cx: &mut EventContext<'_>,
        crud: &ComponentPath,
    ) -> Result<()> {
        cx.keep_page();
        match asked {
            Asked::Open => {
                let Some(view) = self.views.read(id, &cx.page_context()).await? else {
                    return gone(cx, crud);
                };
                if let Some(address) = &self.views.address {
                    return address(cx, &view.id);
                }
                let shown = {
                    let page = cx.page_context();
                    view.checked(|key, criterion| self.records.takes_criterion(key, criterion, &page))
                };
                self.crud(state)?.show(shown);
                // The search, the filters, the facets and the table all change: the whole panel renders again.
                if cx.is_ajax() {
                    cx.add_path(crud);
                }
                Ok(())
            }
            Asked::Delete => {
                let Some(name) = self.views.delete(id, &cx.page_context()).await? else {
                    return gone(cx, crud);
                };
                let text = cx.text_with(
                    "antilia-crud-saved-view-deleted",
                    &Args::new().with("view", name.as_str()),
                )?;
                say(cx, crud, Level::Success, text);
                if cx.is_ajax() {
                    cx.add_path(below(crud, &[SAVED, "form"]));
                }
                Ok(())
            }
        }
    }
}

/// Says that a view is not there, or not the user's: the same for both.
fn gone(cx: &mut EventContext<'_>, crud: &ComponentPath) -> Result<()> {
    let text = cx.text("antilia-crud-saved-view-gone")?;
    say(cx, crud, Level::Warning, text);
    if cx.is_ajax() {
        cx.add_path(below(crud, &[SAVED, "form"]));
    }
    Ok(())
}

impl<T, P, C> Component<T> for Handled<T, P, C>
where
    T: Send + Sync + 'static,
    P: Records<Filter = Filters> + Clone + 'static,
    P::Row: Send + Sync + 'static,
    C: Component<T>,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        self.form.render(markup, state, cx)
    }

    fn has_markup_id(&self) -> bool {
        self.form.has_markup_id()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.form.carries(handle)
    }

    fn timers(&self) -> usize {
        self.form.timers()
    }

    fn control_id(&self, id: String) -> String {
        self.form.control_id(id)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &T, id: &str) -> Option<Child<'a, T>> {
        self.form.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        self.form.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.form.child_ids(markup)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut T,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let crud = cx.around(SAVED);
            if let Some((asked, id)) = asked(event.name()) {
                if !is_id(id) {
                    return Err(Error::new(ErrorKind::BadRequest, "no view has such an id"));
                }
                return self.linked(asked, id, state, cx, &crud).await;
            }
            self.form.on_event(event, state, cx).await?;
            self.saved(state, cx, &crud).await
        })
    }

    fn form_part(&self) -> Option<FormPart<'_, T>> {
        self.form.form_part()
    }

    fn provide(&self, state: &T, given: &mut bails::Given<'_>) {
        self.form.provide(state, given);
    }

    fn head(&self, state: &T, head: &mut Head<'_>) -> Result<()> {
        self.form.head(state, head)
    }
}

/// The list of the views the user sees, each a link that opens it, and their own each with a link that deletes it,
/// whose events go to the form around it.
struct List {
    listing: Listing,
}

impl<T: 'static> Component<T> for List {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loaders(&self, state: &T, loads: &mut Loads<'_>) {
        loads.load(&self.listing, state);
    }

    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let entries = Load::new(self.listing.clone(), Vec::clone).get(state);
        let form = cx.path().parent().unwrap_or_default();
        let enabled = cx.is_enabled();
        let shared = cx.text("antilia-crud-saved-view-shared-mark")?;
        let delete = cx.text("antilia-crud-saved-view-delete")?;
        cx.open_tag(markup);
        for entry in &entries {
            let link = |cx: &RenderContext<'_>, prefix: &str| {
                let event = format!("{prefix}{}", entry.id);
                (cx.link_url_at(&form, &event), cx.event_url_at(&form, &event))
            };
            let open = enabled.then(|| link(cx, OPEN_EVENT));
            let remove = (enabled && entry.mine).then(|| link(cx, DELETE_EVENT));
            let out = cx.out();
            out.markup("<li class=\"antilia-crud-saved-view\">");
            match &open {
                Some((href, url)) => {
                    out.markup("<a class=\"antilia-crud-saved-open\"");
                    clicked(out, href, url);
                    out.markup(">");
                    out.text(&entry.name);
                    out.markup("</a>");
                }
                None => {
                    out.markup("<span class=\"antilia-crud-saved-open\">");
                    out.text(&entry.name);
                    out.markup("</span>");
                }
            }
            if entry.shared {
                out.markup(" <span class=\"antilia-crud-saved-shared\">");
                out.text(&shared);
                out.markup("</span>");
            }
            if let Some((href, url)) = &remove {
                out.markup(" <a class=\"antilia-crud-saved-delete\"");
                clicked(out, href, url);
                out.attribute("aria-label", &format!("{delete}: {}", entry.name));
                out.markup(">");
                out.text(&delete);
                out.markup("</a>");
            }
            out.markup("</li>");
        }
        cx.close_tag(markup);
        Ok(())
    }
}

/// Writes a link's `href` and the event the client sends for it, which the link's URL holds in a page (#140).
fn clicked(out: &mut HtmlWriter, href: &str, url: &str) {
    out.attribute("href", href);
    out.attribute("data-bails-on-click", if href == url { url } else { "" });
}

#[cfg(test)]
mod tests {
    use bails::data::filter::{Criterion, Date, Number};
    use bails::data::{Reference, SortOrder};

    use super::*;

    fn view(filters: Filters, drafts: Drafts) -> SavedView {
        SavedView {
            id: new_id(),
            panel: "items".to_owned(),
            owner: "ann".to_owned(),
            name: "Some".to_owned(),
            shared: false,
            search: "x".repeat(1000),
            filters,
            drafts,
            facets: Chosen::default(),
            sort: Some(Sort {
                key: "name".to_owned(),
                order: SortOrder::Descending,
            }),
            columns: Some(ColumnsState {
                order: vec![String::new(), "name".to_owned()],
                hidden: None,
                ..ColumnsState::default()
            }),
        }
    }

    #[test]
    fn a_view_read_keeps_what_the_records_take_cut_to_its_limits() {
        let filters = Filters::new()
            .with_text("e")
            .with("name", Criterion::contains("an"))
            .with("price", Criterion::Between(Some(Number::Whole(10)), None))
            .with("gone", Criterion::contains("old"));
        let mut drafts = Drafts::new();
        for key in ["name", "gone"] {
            drafts.insert(key.to_owned(), Draft::default());
        }
        let shown = view(filters, drafts).checked(|key, _| key != "gone");

        assert_eq!(shown.filters.text(), "e");
        assert_eq!(shown.filters.criterion("name"), Some(&Criterion::contains("an")));
        assert!(shown.filters.criterion("price").is_some());
        assert_eq!(shown.filters.criterion("gone"), None);
        assert_eq!(shown.drafts.keys().collect::<Vec<_>>(), ["name"]);
        assert_eq!(shown.search.chars().count(), filter::MAX_CHARS);
        assert_eq!(shown.sort.map(|sort| sort.key), Some("name".to_owned()));
        assert_eq!(
            shown.columns.map(|columns| columns.order),
            Some(vec!["name".to_owned()])
        );
    }

    #[test]
    fn a_criterion_no_form_could_send_is_left_out() {
        let read: Filters = serde_json::from_str(
            r#"{"text":"","criteria":{"added":{"Dates":["2026-02-30",null]},"name":{"Contains":"  an  "}}}"#,
        )
        .expect("filters read");
        let shown = view(read, Drafts::new()).checked(|_, _| true);
        assert_eq!(shown.filters.criterion("added"), None);
        assert_eq!(shown.filters.criterion("name"), Some(&Criterion::contains("an")));
        assert_eq!(
            Criterion::Dates(Date::parse("2026-02-28"), None).checked(),
            Some(Criterion::Dates(Date::parse("2026-02-28"), None))
        );
    }

    #[test]
    fn a_view_is_read_by_its_owner_and_when_shared_by_anyone() {
        let mut view = view(Filters::new(), Drafts::new());
        assert!(view.readable_by(Some("ann")));
        assert!(!view.readable_by(Some("bob")));
        assert!(!view.readable_by(None));
        view.shared = true;
        assert!(view.readable_by(Some("bob")));
        assert!(view.readable_by(None));
    }

    #[test]
    fn an_id_is_32_hexadecimal_digits() {
        assert!(is_id(&new_id()));
        assert_ne!(new_id(), new_id());
        assert!(!is_id("F".repeat(32).as_str()));
        assert!(!is_id("0123"));
    }

    #[test]
    fn a_draft_of_another_user_names_a_row_by_its_key() {
        let mut draft: Draft = serde_json::from_value(
            serde_json::json!({ "from": "", "to": "", "values": [], "refers": Reference::new("7", "Acme") }),
        )
        .expect("a draft reads");
        draft.unlabel();
        let draft = serde_json::to_string(&draft).expect("a draft writes");
        assert!(draft.contains('7') && !draft.contains("Acme"), "{draft}");
    }

    #[test]
    fn a_draft_read_is_cut() {
        let long = "y".repeat(1000);
        let draft: Draft = serde_json::from_value(serde_json::json!({
            "from": long, "to": "", "values": vec!["v"; 500], "refers": Reference::new(long.clone(), long),
        }))
        .expect("a draft reads");
        let draft = serde_json::to_value(draft.checked()).expect("a draft writes");
        assert_eq!(draft["from"].as_str().map(str::len), Some(filter::MAX_CHARS));
        assert_eq!(draft["values"].as_array().map(Vec::len), Some(filter::MAX_VALUES));
    }
}
