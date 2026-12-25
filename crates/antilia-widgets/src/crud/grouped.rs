//! The tab Groups of a CRUD panel (#883): the records the search and the filters keep, grouped by one column by the
//! records' provider, each group closed, with its count of rows and the sums of the panel's numbers; opening a group
//! shows its rows in the panel's own table, paged by the provider, under it. One group is open at a time.

use std::future::ready;
use std::sync::Arc;

use bails::data::Grouping;
use bails::data::group::Group;
use bails::{
    Args, BoxFuture, Button, Component, Container, DropDownChoice, Event, EventContext, Form, Lens, Markup,
    RenderContext, Result, Template,
};

use super::charts::{ByName, Charting, GroupsOf, More, Opened, caption};
use super::{CrudState, Within};
use crate::chart::{keyed_event, shown, unhex};
use crate::look::{self, Part};

#[bails::template("grouped.html")]
struct GroupedView;

/// The parts of the panel that show its groups: those up to the group opened, with the form that chooses the column,
/// and those after it.
pub(super) const GROUPS: &str = "groups";
pub(super) const REST: &str = "rest";

/// The prefix of the event of a group's link, before its value in hexadecimal.
const GROUP_EVENT: &str = "group-";

/// What a group without a value shows as.
const NONE: &str = "—";

/// The markup of the part `id` of `grouped.html`.
pub(super) fn markup_of(id: &str) -> &'static Markup {
    <GroupedView<(), ()> as Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("grouped.html has no `{id}`"))
}

/// The groups the page loaded, those up to the group opened, and its place among them; all of them while none is.
fn split<'g, R, F>(groups: &'g [Group], crud: Option<&CrudState<R, F>>) -> (&'g [Group], &'g [Group], Option<usize>) {
    let open = crud.and_then(CrudState::open_group).and_then(|value| {
        groups
            .iter()
            .position(|group| group.value.as_deref() == Some(value) && group.criterion.is_some())
    });
    match open {
        Some(at) => (&groups[..=at], &groups[at + 1..], Some(at)),
        None => (groups, &[], None),
    }
}

/// Whether the panel's table shows under the group opened: one the page loaded.
pub(super) fn opens<T, R, F>(state: &T, lens: &dyn Lens<T, Target = CrudState<R, F>>, groups: &GroupsOf<T>) -> bool {
    split(&groups(state).groups, lens.get(state)).2.is_some()
}

/// The part `id`, [`GROUPS`] or [`REST`], of the panel whose state `state` points at.
pub(super) fn part<T, R, F>(
    id: &str,
    state: &Arc<dyn Lens<T, Target = CrudState<R, F>>>,
    charting: &Arc<Charting>,
    groups: &Arc<GroupsOf<T>>,
) -> Option<(Box<dyn Component<T>>, &'static Markup)>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    let list = |rest: bool| GroupList {
        state: Arc::clone(state),
        groups: Arc::clone(groups),
        charting: Arc::clone(charting),
        rest,
    };
    match id {
        GROUPS => {
            let by = Within::new(
                state,
                |crud| Some(&crud.charted.grouped.by),
                |crud| Some(&mut crud.charted.grouped.by),
            );
            let choices = Arc::clone(charting);
            let chosen = Arc::clone(state);
            let grouping = Arc::clone(charting);
            let head = Container::new(grouped_view::Groups {
                form: Form::new(grouped_view::groups::Form {
                    by: DropDownChoice::new(by, move |_: &T| choices.choices_by())
                        .renderer(ByName(Arc::clone(charting))),
                    show: look::dressed(Button::new(|_: &mut T, _: &mut EventContext<'_>| {}), &[Part::BUTTON]),
                })
                // A form around the panel leaves this one alone (#163).
                .independent()
                .on_submit(move |state_: &mut T, cx: &mut EventContext<'_>| {
                    if let Some(crud) = chosen.get_mut(state_) {
                        let made = grouping.rows_grouping(&crud.charted.grouped.by);
                        if made.is_some() {
                            crud.charted.grouped.grouping = made;
                            crud.charted.grouped.open = None;
                            crud.table.set_page(0);
                        }
                    }
                    if cx.is_ajax() {
                        let crud = cx.around(GROUPS);
                        cx.add_path(&crud);
                    }
                }),
                list: list(false),
            });
            Some((Box::new(head), markup_of(GROUPS)))
        }
        REST => {
            let rest = Container::new(grouped_view::Rest {
                list: list(true),
                more: More(Arc::clone(groups)),
            });
            Some((Box::new(rest), markup_of(REST)))
        }
        _ => None,
    }
}

/// The groups of the panel, up to the one opened, or those after it: each with a link that opens it, or closes it.
struct GroupList<T, R, F> {
    state: Arc<dyn Lens<T, Target = CrudState<R, F>>>,
    groups: Arc<GroupsOf<T>>,
    charting: Arc<Charting>,
    rest: bool,
}

impl<T, R, F> GroupList<T, R, F> {
    /// The groups this part shows, and the place of the one opened among them.
    fn shown<'s>(&self, state: &'s T) -> (&'s [Group], Option<usize>) {
        let (before, after, open) = split(&(self.groups)(state).groups, self.state.get(state));
        if self.rest { (after, None) } else { (before, open) }
    }

    /// The text of the sums of `group`, by the column each sums.
    fn sums(&self, group: &Group, grouping: Option<&Grouping>, cx: &RenderContext<'_>) -> Vec<String> {
        let Some(grouping) = grouping else {
            return Vec::new();
        };
        grouping
            .sums()
            .iter()
            .zip(&group.sums)
            .map(|(key, sum)| {
                let column = self
                    .charting
                    .numbers()
                    .find(|(other, _)| other == key)
                    .map_or_else(|| key.clone(), |(_, name)| caption(cx, name));
                let summed = cx
                    .text_with("antilia-crud-chart-sum", &Args::new().with("column", column.as_str()))
                    .unwrap_or(column);
                format!("{summed}: {}", sum.map_or_else(|| NONE.to_owned(), shown))
            })
            .collect()
    }
}

impl<T, R, F> Component<T> for GroupList<T, R, F>
where
    T: Send + Sync + 'static,
    R: Send + Sync + 'static,
    F: Send + Sync + 'static,
{
    fn render(&self, markup: &Markup, state: &T, cx: &mut RenderContext<'_>) -> Result<()> {
        let (groups, open) = self.shown(state);
        let grouping = self.state.get(state).and_then(CrudState::rows_grouping);
        let empty = (!self.rest && groups.is_empty())
            .then(|| cx.text("antilia-crud-groups-empty"))
            .transpose()?;
        let mut items = Vec::with_capacity(groups.len());
        for (at, group) in groups.iter().enumerate() {
            let rows = cx.text_with("antilia-crud-groups-rows", &Args::new().with("count", group.count))?;
            let link = match (&group.value, &group.criterion) {
                (Some(value), Some(_)) if cx.is_enabled() => {
                    let event = keyed_event(GROUP_EVENT, value);
                    Some((cx.link_url(&event), cx.event_url(&event)))
                }
                _ => None,
            };
            items.push((group, open == Some(at), rows, self.sums(group, grouping, cx), link));
        }
        cx.open_tag(markup);
        let out = cx.out();
        if let Some(empty) = empty {
            out.markup("<li class=\"antilia-crud-group antilia-crud-group--empty\">");
            out.text(&empty);
            out.markup("</li>");
        }
        for (group, open, rows, sums, link) in items {
            out.markup(if open {
                "<li class=\"antilia-crud-group antilia-crud-group--open\">"
            } else {
                "<li class=\"antilia-crud-group\">"
            });
            let name = group.shown().unwrap_or(NONE);
            match &link {
                Some((href, url)) => {
                    out.markup("<a class=\"antilia-crud-group-name\"");
                    out.attribute("href", href);
                    // A link of the page with its value holds its event's URL; the client takes it from there.
                    if href == url {
                        out.attribute("data-bails-on-click", url);
                    } else {
                        out.markup(" data-bails-on-click");
                    }
                    out.attribute("aria-expanded", if open { "true" } else { "false" });
                    out.markup(">");
                    out.text(name);
                    out.markup("</a>");
                }
                None => {
                    out.markup("<span class=\"antilia-crud-group-name\">");
                    out.text(name);
                    out.markup("</span>");
                }
            }
            out.markup(" <span class=\"antilia-crud-group-count\">");
            out.text(&rows);
            out.markup("</span>");
            for sum in &sums {
                out.markup(" <span class=\"antilia-crud-group-sum\">");
                out.text(sum);
                out.markup("</span>");
            }
            out.markup("</li>");
        }
        cx.close_tag(markup);
        Ok(())
    }

    /// Opens the group whose value the event sends, one the page loaded, or closes it when it is open.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut T,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let Some(value) = event.name().strip_prefix(GROUP_EVENT).and_then(unhex) else {
            return Box::pin(ready(Err(bails::Error::new(
                bails::ErrorKind::BadRequest,
                format!("`{}` is no event of the groups", event.name()),
            ))));
        };
        let crud = cx.around(if self.rest { REST } else { GROUPS });
        let found = (self.groups)(state)
            .find(&value)
            .and_then(|group| group.criterion.clone())
            .zip(
                self.state
                    .get(state)
                    .and_then(CrudState::rows_grouping)
                    .map(|g| g.by().to_owned()),
            );
        // A group no longer shown, as after another user's change, only shows the groups again.
        if let (Some((criterion, by)), Some(panel)) = (found, self.state.get_mut(state)) {
            let grouped = &mut panel.charted.grouped;
            grouped.open = if grouped.open.as_ref().is_some_and(|open| open.value == value) {
                None
            } else {
                Some(Opened { value, by, criterion })
            };
            panel.table.set_page(0);
        }
        if cx.is_ajax() {
            cx.add_path(crud.as_str());
        }
        Box::pin(ready(Ok(())))
    }
}
