//! A table the application writes itself whose columns the user resizes and moves (#1189), as Advanced Widgets'
//! `ResizableColumnsBehavior` and `MovableColumnsBehavior` let them, kept in the page state through a lens.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use bails::form::FormPart;
use bails::{
    Announcement, Answer, BoxFuture, Child, Component, Error, ErrorKind, Event, EventContext, Head, Lens, Markup,
    Params, RenderContext, ResourceContext, Result, WithChildren,
};

use crate::table::columns::{moved, own_facts};
use crate::table::{
    ACTION_EVENT, ColumnsState, MIN_WIDTH, MOST_WIDTH, MOST_WIDTHS, MOVE_COLUMN_ACTION, RESIZE_COLUMNS_ACTION, Resizing,
};
use crate::{assets, modules};

/// The attribute of a header cell, a `<th>`, naming its column by its id.
pub const COLUMN_ATTRIBUTE: &str = "data-dt-column-id";

/// The attribute of a header cell with the fewest pixels its column gets.
pub const COLUMN_MIN_WIDTH_ATTRIBUTE: &str = "data-min-width";

/// The most columns a table arranges.
pub const MOST_COLUMNS: usize = 100;

/// The longest id of a column.
const MOST_ID: usize = 100;

type ColumnsHandler<S> = Arc<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A component on a `<table>` whose columns the user resizes by the edges of their headers and moves by their handles,
/// with a pointer or the arrow keys.
///
/// Each header cell, a `<th>` of the last row of the `<thead>`, names its column in [`COLUMN_ATTRIBUTE`]; one that
/// names none keeps its width and its place. The table writes its cells in the order [`ColumnsState::shown`] gives.
///
/// ```
/// use antilia_widgets::ArrangedColumns;
/// use antilia_widgets::table::{ColumnsState, Resizing};
/// use bails::Container;
///
/// #[derive(Default)]
/// struct Cities {
///     columns: ColumnsState,
/// }
///
/// let table = ArrangedColumns::new(Container::empty(), ["name", "country"], bails::lens!(Cities => columns))
///     .resizable(Resizing::Stretch)
///     .movable();
/// # let _: ArrangedColumns<Cities, _, _> = table;
/// ```
pub struct ArrangedColumns<S, C, L> {
    inner: C,
    columns: Vec<Cow<'static, str>>,
    state: L,
    resizing: Option<Resizing>,
    min_width: u16,
    shares: Vec<(Cow<'static, str>, f64)>,
    fill: bool,
    keep_widths: bool,
    moving: bool,
    fixed: Vec<Cow<'static, str>>,
    on_resize: Option<ColumnsHandler<S>>,
    on_move: Option<ColumnsHandler<S>>,
}

impl<S, C: Component<S>, L: Lens<S, Target = ColumnsState>> ArrangedColumns<S, C, L> {
    /// `inner`, a table of the columns of the ids `columns`, arranged as the page state says where `state` reaches. An
    /// id has letters of ASCII, digits, `-` and `_`, which it does not start with.
    pub fn new<I: Into<Cow<'static, str>>>(inner: C, columns: impl IntoIterator<Item = I>, state: L) -> Self {
        Self {
            inner,
            columns: columns.into_iter().map(Into::into).collect(),
            state,
            resizing: None,
            min_width: MIN_WIDTH,
            shares: Vec::new(),
            fill: false,
            keep_widths: false,
            moving: false,
            fixed: Vec::new(),
            on_resize: None,
            on_move: None,
        }
    }
}

impl<S, C, L> ArrangedColumns<S, C, L> {
    /// Lets the user resize the columns.
    pub fn resizable(mut self, resizing: Resizing) -> Self {
        self.resizing = Some(resizing);
        self
    }

    /// The fewest pixels a column is resized to, [`MIN_WIDTH`] by default.
    pub fn min_width(mut self, pixels: u16) -> Self {
        self.min_width = pixels.min(9999);
        self
    }

    /// Lays the columns of a [resizable](Self::resizable) table out by their shares of its width, by their ids, until
    /// the user resizes one: `[("name", 2.0)]` makes that column twice as wide as those given none, whose share is 1. A
    /// share is a positive number.
    pub fn proportions<I: Into<Cow<'static, str>>>(mut self, shares: impl IntoIterator<Item = (I, f64)>) -> Self {
        self.shares = shares.into_iter().map(|(id, share)| (id.into(), share)).collect();
        self
    }

    /// Makes a table its columns [stretch](Resizing::Stretch) as wide as its parent until the user resizes one.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Keeps the widths the columns took by their content as the table is rendered again with the same columns, rather
    /// than taking those of its new content. The widths the user gave are always kept.
    pub fn keep_widths(mut self) -> Self {
        self.keep_widths = true;
        self
    }

    /// Lets the user move the columns.
    pub fn movable(mut self) -> Self {
        self.moving = true;
        self
    }

    /// Keeps the columns `columns` in their places as the user moves the others.
    pub fn fixed<I: Into<Cow<'static, str>>>(mut self, columns: impl IntoIterator<Item = I>) -> Self {
        self.fixed = columns.into_iter().map(Into::into).collect();
        self
    }

    /// Runs `handler` once the widths the user gave are in the page state.
    pub fn on_resize(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_resize = Some(Arc::new(handler));
        self
    }

    /// Runs `handler` once the order the user gave is in the page state; the table is rendered again.
    pub fn on_move(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_move = Some(Arc::new(handler));
        self
    }

    fn ids(&self) -> Vec<&str> {
        self.columns.iter().map(AsRef::as_ref).collect()
    }

    fn check(&self) -> std::result::Result<(), String> {
        if self.columns.len() > MOST_COLUMNS {
            return Err(format!("a table arranges at most {MOST_COLUMNS} columns"));
        }
        let valid = |id: &str| {
            (1..=MOST_ID).contains(&id.len())
                && !id.starts_with('_')
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        };
        for (index, id) in self.columns.iter().enumerate() {
            if !valid(id) {
                return Err(format!("`{id}` is no id of a column"));
            }
            if self.columns[..index].contains(id) {
                return Err(format!("two columns have the id `{id}`"));
            }
        }
        for (index, (id, share)) in self.shares.iter().enumerate() {
            if !self.columns.contains(id) {
                return Err(format!("the table has no column `{id}` to give a share"));
            }
            if self.shares[..index].iter().any(|(other, _)| other == id) {
                return Err(format!("the column `{id}` has two shares"));
            }
            if !share.is_finite() || *share <= 0.0 {
                return Err(format!("the share of the column `{id}` is no positive number"));
            }
        }
        match self.fixed.iter().find(|id| !self.columns.contains(id)) {
            Some(id) => Err(format!("the table has no column `{id}` to keep in its place")),
            None => Ok(()),
        }
    }

    /// The shares of the columns, `<id>:<percent>,…`.
    fn written_shares(&self) -> String {
        let share = |column: &Cow<'static, str>| {
            let given = self.shares.iter().find(|(id, _)| id == column);
            given.map_or(1.0, |(_, share)| *share)
        };
        let most = self.columns.iter().map(share).fold(0.0, f64::max);
        let total: f64 = self.columns.iter().map(|id| share(id) / most).sum();
        let shares: Vec<String> = self
            .columns
            .iter()
            .map(|id| format!("{id}:{:.4}", share(id) / most / total * 100.0))
            .collect();
        shares.join(",")
    }

    /// The columns once their widths are as `value`, `<id>:<pixels>,…`, says.
    fn resized(&self, columns: &ColumnsState, value: &str) -> Option<ColumnsState> {
        self.resizing?;
        let mut columns = columns.clone();
        for pair in value.split(',') {
            let (id, pixels) = pair.split_once(':')?;
            let pixels = pixels.parse::<u32>().ok()?;
            if !self.columns.iter().any(|own| own == id) || !(1..=MOST_WIDTH).contains(&pixels) {
                return None;
            }
            columns.widths.insert(id.to_owned(), pixels);
        }
        Some(columns)
    }

    /// The columns once the move `value`, `<from>,<to>`, is made.
    fn moved(&self, columns: &ColumnsState, value: &str) -> Option<ColumnsState> {
        if !self.moving {
            return None;
        }
        let movable = |id: &str| !self.fixed.iter().any(|fixed| fixed == id);
        let order = moved(&own_facts(&self.ids()), columns, value, |facts| movable(facts.id))?;
        Some(ColumnsState {
            order,
            ..columns.clone()
        })
    }

    fn arrange(&self, action: &str, state: &mut S, cx: &mut EventContext<'_>) -> Result<()>
    where
        L: Lens<S, Target = ColumnsState>,
    {
        let value = cx.param::<String>("value")?.unwrap_or_default();
        let kept = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the table's columns is not there"))?;
        let moves = action == MOVE_COLUMN_ACTION;
        let arranged = if value.len() > MOST_WIDTHS {
            None
        } else if moves {
            self.moved(kept, &value)
        } else {
            self.resized(kept, &value)
        };
        *kept = arranged.ok_or_else(|| Error::new(ErrorKind::BadRequest, "the table's columns are not arranged so"))?;
        cx.keep_page();
        if moves {
            cx.add_self();
        }
        if let Some(handler) = if moves { &self.on_move } else { &self.on_resize } {
            handler(state, cx);
        }
        Ok(())
    }
}

impl<S, C: WithChildren, L> WithChildren for ArrangedColumns<S, C, L> {
    type Children = C::Children;
}

impl<S, C, L> Component<S> for ArrangedColumns<S, C, L>
where
    S: Send + Sync,
    C: Component<S>,
    L: Lens<S, Target = ColumnsState>,
{
    fn deaf() -> bool {
        <C as Component<S>>::deaf()
    }

    fn is_deaf(&self) -> bool {
        self.inner.is_deaf()
    }

    fn loadless() -> bool {
        <C as Component<S>>::loadless()
    }

    fn is_loadless(&self) -> bool {
        self.inner.is_loadless()
    }

    fn handleless() -> bool {
        <C as Component<S>>::handleless()
    }

    fn is_handleless(&self) -> bool {
        self.inner.is_handleless()
    }

    fn carries(&self, handle: bails::Handle) -> bool {
        self.inner.carries(handle)
    }

    fn timers(&self) -> usize {
        self.inner.timers()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let refused = |why: &str| Error::new(ErrorKind::Internal, format!("{}: {why}", markup.location()));
        let own = markup
            .element()
            .is_some_and(|element| markup.has_tag() && element.is("table"));
        if !own || cx.markup_id(markup).is_none() {
            return Err(refused("ArrangedColumns needs a `<table>` of its own"));
        }
        self.check().map_err(|why| refused(&why))?;
        let columns = self.state.get(state);
        cx.set_attribute("data-antilia-columns", "own");
        if let Some(resizing) = self.resizing {
            cx.append_attribute("class", "antilia-resizable-columns", " ");
            cx.set_attribute("data-dt-resize", resizing.name());
            cx.set_attribute("data-dt-min-width", &self.min_width.to_string());
            if self.fill && resizing == Resizing::Stretch {
                cx.set_attribute("data-dt-fill", "");
            }
            if self.keep_widths {
                cx.set_attribute("data-antilia-keep-widths", "");
            }
            if !self.shares.is_empty() {
                cx.set_attribute("data-antilia-shares", &self.written_shares());
            }
            let widths: Vec<String> = columns
                .into_iter()
                .flat_map(|columns| &columns.widths)
                .filter(|(id, width)| self.columns.iter().any(|own| own == *id) && (1..=MOST_WIDTH).contains(*width))
                .map(|(id, width)| format!("{id}:{width}"))
                .collect();
            if !widths.is_empty() {
                cx.set_attribute("data-antilia-widths", &widths.join(","));
            }
        }
        if cx.is_enabled() {
            if self.resizing.is_some() {
                let label = cx.text("antilia-table-resize-column")?;
                cx.set_attribute("data-antilia-resize-label", &label);
            }
            if self.moving {
                let label = cx.text("antilia-table-move-column")?;
                cx.set_attribute("data-antilia-move-label", &label);
                if !self.fixed.is_empty() {
                    cx.set_attribute("data-antilia-fixed", &self.fixed.join(","));
                }
            }
            let url = cx.event_url(ACTION_EVENT);
            cx.set_attribute(format!("{}{ACTION_EVENT}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
        }
        self.inner.render(markup, state, cx)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.inner.is_visible(state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &S) -> bool {
        self.inner.is_required(state)
    }

    fn field_label(&self, state: &S) -> Option<bails::form::MessageText> {
        self.inner.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, S>> {
        self.inner.form_submitter(event)
    }

    fn loaders(&self, state: &S, loads: &mut bails::load::Loads<'_>) {
        self.inner.loaders(state, loads);
    }

    fn configure(&self, state: &S, configure: &mut bails::configure::Configure) {
        self.inner.configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.inner.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<S>> {
        self.inner.row_presence()
    }

    fn presence(&self, state: &S, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.inner.presence(state, presence, cx);
    }

    fn rendering(&self, state: &S, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.inner.rendering(state, stage, cx);
    }

    fn placeholder(&self) -> bool {
        self.inner.placeholder()
    }

    fn is_lazy(&self) -> bool {
        self.inner.is_lazy()
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.inner.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.inner.child_ids(markup)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_closed_child(markup, state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        if event.name() == ACTION_EVENT {
            let action = event.form().get("action");
            if let Some(action) = action.filter(|it| [MOVE_COLUMN_ACTION, RESIZE_COLUMNS_ACTION].contains(it)) {
                return Box::pin(std::future::ready(self.arrange(action, state, cx)));
            }
        }
        self.inner.on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.inner.on_announcement(announcement);
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        self.inner.on_resource(name, params, state, cx)
    }

    fn resource_body(&self, name: &str) -> bails::ResourceBody {
        self.inner.resource_body(name)
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.inner.head(state, head)?;
        head.script(modules::COLUMNS_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::MOVABLE_COLUMNS_CSS,
            &assets::RESIZABLE_COLUMNS_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn control_id(&self, id: String) -> String {
        self.inner.control_id(id)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn feedback_panel(&self) -> Option<&bails::form::FeedbackPanel> {
        self.inner.feedback_panel()
    }

    fn type_name(&self) -> &'static str {
        self.inner.type_name()
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.inner.provide(state, given);
    }
}

impl<S, C, L> fmt::Debug for ArrangedColumns<S, C, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArrangedColumns")
            .field("columns", &self.columns)
            .field("resizing", &self.resizing)
            .field("shares", &self.shares)
            .field("moving", &self.moving)
            .field("fixed", &self.fixed)
            .finish_non_exhaustive()
    }
}
