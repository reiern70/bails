//! The audit log, at `/audit`: every change the pages made, who made it and when, the row, and its values before and
//! after; it only lists them.

use antilia_widgets::crud::{Columns, Crud, CrudState, ReadOnly};
use antilia_widgets::fields;
use antilia_widgets::table::{Column, TableData};
use bails::data::{Filters, InRequest};
use bails::{Component, ComponentPath, DataPage, InState, Loaded, PageContext, lens, template};
use bails_sqlx::records::{AuditEntry, SqlCrud, create_audit_log};
use sqlx::postgres::PgPool;

/// The table of the log, in the first schema of the application's.
pub const LOG: &str = "bails_audit";

/// The changes of the log.
pub type Records = SqlCrud<bails_sqlx::Postgres, AuditEntry>;

/// The [`Records`] of the log in the database of `pool`.
pub fn records(pool: PgPool) -> Records {
    SqlCrud::new(pool, AuditEntry::table(LOG))
}

/// Creates the log in the database of `pool`, unless it is there; only then does the user of the database need the right
/// to create tables.
///
/// # Errors
///
/// When the log is not there and the database refuses to create it, or does not answer.
pub async fn create(pool: &PgPool) -> bails::Result<()> {
    create_audit_log::<bails_sqlx::Postgres>(pool, LOG).await
}

#[template("audit.html")]
struct View;

/// The changes of the request, which the application puts into its extensions; the panel only lists them.
pub const RECORDS: ReadOnly<InRequest<Records>> = ReadOnly(InRequest::new());

/// How many changes a page of the list shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: the panel's state, never a page of changes.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    /// The panel's state.
    pub crud: CrudState<AuditEntry, Filters>,
}

/// What the page loads for each request.
pub struct Shown {
    /// The changes of the page of the list shown.
    pub rows: TableData<AuditEntry>,
}

/// The page of the log.
pub struct Page;

impl DataPage for Page {
    type Params = ();
    type State = State;
    type Data = Shown;

    async fn init((): (), _cx: &PageContext<'_>) -> bails::Result<State> {
        Ok(State::default())
    }

    async fn load(state: &State, cx: &PageContext<'_>) -> bails::Result<Shown> {
        Ok(Shown {
            rows: state.crud.rows(&RECORDS, PER_PAGE, cx).await?,
        })
    }

    async fn load_for_event(
        state: &State,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> bails::Result<Option<Shown>> {
        let rows = state.crud.rows_for_event(&RECORDS, PER_PAGE, "crud", target, cx).await?;
        Ok(rows.map(|rows| Shown { rows }))
    }

    fn build(_page: &Loaded<State, Shown>) -> Box<dyn Component<Loaded<State, Shown>>> {
        Box::new(View {
            layout: crate::layout::layout(),
            crud: Crud::new(RECORDS, InState(lens!(State => crud)), |page: &Loaded<State, Shown>| {
                &page.data().rows
            })
            .rows_per_page(PER_PAGE)
            .with_children(view::Crud {
                columns: Columns::new(view::crud::Columns {
                    changed_at: Column::new(fields!(AuditEntry: changed_at))
                        .shown(|entry: &AuditEntry| crate::shown::moment(&entry.changed_at))
                        .sortable("changed_at"),
                    changed_by: Column::new(fields!(AuditEntry: changed_by)).sortable("changed_by"),
                    changed_table: Column::new(fields!(AuditEntry: changed_table)).sortable("changed_table"),
                    changed_key: Column::new(fields!(AuditEntry: changed_key)).sortable("changed_key"),
                    action: Column::new(fields!(AuditEntry: action))
                        .shown(|entry: &AuditEntry| action(&entry.action))
                        .sortable("action"),
                    before: Column::new(fields!(AuditEntry: before)),
                    after: Column::new(fields!(AuditEntry: after)),
                }),
            }),
        })
    }
}

/// The change `name` of the log, in the language of the request.
fn action(name: &str) -> String {
    match name {
        "create" | "insert" => crate::layout::text("audit-create"),
        "update" => crate::layout::text("audit-update"),
        "delete" => crate::layout::text("audit-delete"),
        other => other.to_owned(),
    }
}
