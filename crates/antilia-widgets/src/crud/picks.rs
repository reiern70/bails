//! A panel that picks (#897): its records in a dialog, ticked to choose the values of a facet of another panel, as
//! [`Facet::picker`](super::Facet::picker) says.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use bails::data::{Searched, filter};
use bails::{
    Announcement, Child, Component, ComponentPath, EachChild, EventContext, Keyed, Label, Lens, Link, Markup, Model,
    Reach, RenderContext, Result, Template, Text,
};
use serde::{Deserialize, Serialize};

use super::{Crud, CrudPart, CrudState, Records, RowsOf, Within, ancestor, below};
use crate::dialog::{Dialog, DialogSize};
use crate::look::{self, Part};
use crate::table::{Selection, TableData};

#[bails::template("picks.html")]
struct PickView;

/// The panel's dialog, its part.
pub(super) const PICK: &str = "pick";

/// How many characters of a row's label a picker keeps.
const MAX_LABEL: usize = 200;

/// The element of the dialog.
fn markup() -> &'static Markup {
    <PickView<()> as Template>::markup()
        .find(PICK)
        .unwrap_or_else(|| panic!("picks.html has no `{PICK}`"))
}

/// What labels a row a panel picks.
pub(super) type LabelOf<R> = dyn Fn(&R) -> String + Send + Sync;

/// What makes a panel one that picks: its name, which the facets it picks for give, and the labels of its rows.
pub(super) struct Picker<R> {
    name: Cow<'static, str>,
    label: Arc<LabelOf<R>>,
}

/// The facet a panel picks for, while its dialog is open: kept in its state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Picking {
    /// The path of the panel of the facet.
    from: String,
    facet: String,
    caption: String,
    /// The labels of the rows ticked, as their pages showed them.
    labels: BTreeMap<String, String>,
}

/// What a facet's button announces to open the dialog of the panel that picks as `picker`.
pub(super) struct Pick {
    pub(super) picker: String,
    pub(super) from: ComponentPath,
    pub(super) facet: String,
    pub(super) caption: String,
    pub(super) chosen: Vec<String>,
}

/// What a panel that picks announces to the panel of the facet once its rows are chosen: their keys and labels.
pub(super) struct Picked {
    pub(super) facet: String,
    pub(super) values: Vec<(String, Option<String>)>,
}

/// Keeps the labels of the rows of the page shown that are ticked, as the table's selection changes.
fn keep_labels<T, R: Keyed>(
    state: &dyn Lens<T, Target = CrudState<R, impl Sized>>,
    rows: &RowsOf<T, R>,
    label: &LabelOf<R>,
    tree: &mut T,
) {
    let labels: Vec<(String, String)> = {
        let Some(crud) = state.get(tree) else {
            return;
        };
        let shown: &TableData<R> = rows(tree);
        crud.table
            .selected()
            .iter()
            .filter_map(|key| {
                let row = shown.find(key)?;
                Some((key.clone(), label(row).chars().take(MAX_LABEL).collect()))
            })
            .collect()
    };
    let Some(crud) = state.get_mut(tree) else {
        return;
    };
    let selected = crud.table.selected().to_vec();
    if let Some(picking) = &mut crud.picking {
        picking.labels.extend(labels);
        picking.labels.retain(|key, _| selected.contains(key));
    }
}

impl<T, P, K> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
{
    /// The same panel, showing only a dialog of its records, a check box each, that picks the values of the facets
    /// whose [`picker`](super::Facet::picker) is `name` (#897): their button opens it with their values ticked, and
    /// «Choose» makes the rows ticked their values, labelled by `label`, such as the name. The panel keeps its search,
    /// filters, facets and pages, so a picker's facets can have pickers too; it creates, edits and deletes nothing.
    /// The page's [`load`](bails::DataPage::load) reads its rows with [`CrudState::rows`] while
    /// [`CrudState::is_picking`].
    pub fn picks(
        mut self,
        name: impl Into<Cow<'static, str>>,
        label: impl Fn(&P::Row) -> String + Send + Sync + 'static,
    ) -> Self
    where
        P::Row: 'static,
    {
        let label: Arc<LabelOf<P::Row>> = Arc::new(label);
        let state = Arc::clone(&self.state);
        let rows = Arc::clone(&self.rows);
        let labels = Arc::clone(&label);
        self.table =
            self.table
                .selection(Selection::Many)
                .on_selection(move |tree: &mut T, _: &mut EventContext<'_>| {
                    keep_labels(&*state, &*rows, &*labels, tree);
                });
        self.picks = Some(Picker {
            name: name.into(),
            label,
        });
        self.size = Some(DialogSize::Large);
        self
    }
}

impl<T, P, K> Crud<T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    /// The dialog of a panel that picks, its records' list inside it at `list`, of the panel's element `markup`.
    pub(super) fn pick_dialog<'a>(&'a self, markup: &'a Markup) -> (Box<dyn Component<T> + 'a>, &'static Markup) {
        let open = Within::new(&self.state, |crud| Some(&crud.pick), |crud| Some(&mut crud.pick));
        let close = {
            let state = Arc::clone(&self.state);
            move |tree: &mut T, _: &mut EventContext<'_>| {
                if let Some(crud) = state.get_mut(tree) {
                    crud.picking = None;
                }
            }
        };
        let cancel = {
            let state = Arc::clone(&self.state);
            Link::new(move |tree: &mut T, cx: &mut EventContext<'_>| {
                let crud = ancestor(cx.path(), 2);
                if let Some(panel) = state.get_mut(tree) {
                    panel.picking = None;
                    panel.pick.close(cx, below(&crud, &[PICK]));
                }
            })
        };
        let confirm = {
            let state = Arc::clone(&self.state);
            let rows = Arc::clone(&self.rows);
            let label = self.picks.as_ref().map(|picker| Arc::clone(&picker.label));
            Link::new(move |tree: &mut T, cx: &mut EventContext<'_>| {
                if let Some(label) = &label {
                    keep_labels(&*state, &*rows, &**label, tree);
                }
                let crud = ancestor(cx.path(), 2);
                let shown: Vec<String> = rows(tree).rows().iter().map(|row| row.key().to_string()).collect();
                let Some(panel) = state.get_mut(tree) else {
                    return;
                };
                let Some(picking) = panel.picking.take() else {
                    panel.pick.close(cx, below(&crud, &[PICK]));
                    return;
                };
                // Every row the filter keeps is more than a facet takes: those of the page shown.
                let keys = if panel.table.is_all_selected() {
                    shown
                } else {
                    panel.table.selected().to_vec()
                };
                let values = keys
                    .into_iter()
                    .take(filter::MAX_VALUES)
                    .map(|key| {
                        let label = picking.labels.get(&key).cloned();
                        (key, label)
                    })
                    .collect();
                panel.table.clear_selection();
                panel.pick.close(cx, below(&crud, &[PICK]));
                if let Ok(from) = ComponentPath::parse(&picking.from) {
                    cx.announce_to(
                        Reach::Component(from),
                        Picked {
                            facet: picking.facet,
                            values,
                        },
                    );
                }
            })
        };
        let dialog = Dialog::new(open)
            .size(self.size.unwrap_or(DialogSize::Large))
            .on_close(close)
            .with_children(pick_view::Pick {
                title: Label::new(Caption {
                    state: Arc::clone(&self.state),
                }),
                list: PickList { crud: self, markup },
                confirm: look::dressed(confirm, &[Part::BUTTON, Part::BUTTON_PRIMARY]),
                cancel: look::dressed(cancel, &[Part::BUTTON]),
            });
        (Box::new(dialog), self::markup())
    }

    /// Opens the dialog of a panel that picks, when a facet's button asks for its name, with the facet's values ticked.
    pub(super) fn hear_pick(&self, announcement: &mut Announcement<'_, T>) {
        let Some(picker) = &self.picks else {
            return;
        };
        announcement.hear(|pick: &Pick, tree: &mut T, cx: &mut EventContext<'_>| {
            if pick.picker != picker.name {
                return Ok(());
            }
            let crud = cx.path().clone();
            if let Some(panel) = self.state.get_mut(tree) {
                panel.table.clear_selection();
                for value in pick.chosen.iter().take(filter::MAX_VALUES) {
                    panel.table.select(value);
                }
                panel.picking = Some(Picking {
                    from: pick.from.as_str().to_owned(),
                    facet: pick.facet.clone(),
                    caption: pick.caption.clone(),
                    labels: BTreeMap::new(),
                });
                panel.pick.open(cx, below(&crud, &[PICK]));
            }
            Ok(())
        });
    }
}

/// The title of the dialog: the caption of the facet it picks for.
struct Caption<T, R, F> {
    state: Arc<dyn Lens<T, Target = CrudState<R, F>>>,
}

impl<T: 'static, R: 'static, F: 'static> Model<T> for Caption<T, R, F> {
    type Value = Text;

    fn get(&self, tree: &T) -> Text {
        let caption = self
            .state
            .get(tree)
            .and_then(|crud| crud.picking.as_ref())
            .map(|picking| picking.caption.clone())
            .unwrap_or_default();
        Text::new(caption)
    }
}

/// The list of a panel that picks, inside its dialog: its search, filters, facets and table, as a panel shows them,
/// at the paths below the list's.
struct PickList<'a, T, P: Records, K> {
    crud: &'a Crud<T, P, K>,
    /// The panel's element.
    markup: &'a Markup,
}

impl<T, P, K> Component<T> for PickList<'_, T, P, K>
where
    T: Send + Sync + 'static,
    P: Records<Filter: Searched> + Clone + 'static,
    P::Row: Clone + Default + Serialize + 'static,
    K: EachChild<dyn CrudPart<P::Row>> + Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        self.crud.render_list(self.markup, state, cx)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'b>(&'b self, _markup: &'b Markup, state: &T, id: &str) -> Option<Child<'b, T>> {
        self.crud.list_part(self.markup, state, id).ok().flatten()
    }

    /// The values a picker of the panel's own facets chose, announced to the list, where its facets are.
    fn on_announcement(&self, announcement: &mut Announcement<'_, T>) {
        if let Some(faceting) = &self.crud.faceting {
            (faceting.picked)(&faceting.faceting, announcement);
        }
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &T,
        visit: &mut dyn FnMut(&str, Child<'_, T>) -> Result<()>,
    ) -> Result<()> {
        self.crud.each_list_part(self.markup, state, visit)
    }
}
