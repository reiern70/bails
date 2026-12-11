//! The users' grid that the JSON grid and the Bean grid share (#541): its navigation, selection, columns the user
//! chooses, moves, resizes and resets, exports, footer and texts, whichever cells each page draws and wherever its rows
//! come from.

use antilia_widgets::table::{AntiliaTable, Column, Export, KeptColumns, ToolbarAction};
use antilia_widgets::{Icon, NotifyExt, fields};
use bails::EventContext;
use bails::form::Level;

use crate::frame::text;
use crate::json_grid::{GridOptions, ROWS_PER_PAGE, SLOW};
use crate::users::{User, UserRecords, exported_day};

/// An hourglass, the icon of the slow action.
const HOURGLASS: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M6 3h12 \
     M6 21h12 M7 3c0 5 10 6 10 9s-10 4-10 9 M17 3c0 5-10 6-10 9s10 4 10 9\"></path></svg>",
);

/// The users' table as `options` set it, whose columns are kept in `kept`.
pub fn grid<S, C>(
    table: AntiliaTable<S, User, String, C>,
    options: &GridOptions,
    kept: KeptColumns,
) -> AntiliaTable<S, User, String, C>
where
    S: 'static,
{
    let table = table
        .rows_per_page(ROWS_PER_PAGE)
        .navigation(options.navigation)
        .selection(options.selection)
        .clear_selection_on_navigation(options.clear)
        .selection_bar(options.bar)
        .body_height(options.body_height())
        .column_chooser()
        .movable_columns()
        .resizable_columns(options.resize)
        .full_width(options.full)
        .keep_columns(kept)
        .export(Export::csv(UserRecords::shared()).file_name("users.csv").with_footer())
        .export(
            Export::xlsx(UserRecords::shared())
                .file_name("users.xlsx")
                .with_footer(),
        )
        .waiting_toolbar_action(
            ToolbarAction::new("slow", "grid-slow", HOURGLASS),
            |_: &mut S, cx: &mut EventContext<'_>| {
                Box::pin(async move {
                    tokio::time::sleep(SLOW).await;
                    cx.notify(Level::Info, text("grid-slow-done"));
                })
            },
        );
    if options.count { table.selection_count() } else { table }
}

/// A column whose share of the grid's width is `share`, none when it is 0.
fn shared(column: Column<User>, share: f64) -> Column<User> {
    column.proportion(share)
}

/// A column the user hides, moves and resizes, whose share of the grid's width is `share`.
pub fn arranged(column: Column<User>, share: f64) -> Column<User> {
    shared(column.hideable().movable(), share)
}

/// The row's number on the page.
pub fn number(share: f64) -> Column<User> {
    shared(
        Column::new(fields!(User: id))
            .header("grid-number")
            .fixed_width()
            .not_exported(),
        share,
    )
}

pub fn id(share: f64) -> Column<User> {
    shared(Column::new(fields!(User: id)).header("grid-id").fixed_width(), share)
}

pub fn first_name(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: first_name))
            .header("grid-first-name")
            .sortable("first_name")
            .footer_export("users"),
        share,
    )
}

pub fn last_name(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: last_name))
            .header("grid-last-name")
            .sortable("last_name"),
        share,
    )
}

pub fn born(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: born))
            .header("grid-born")
            .sortable("born")
            .export(|user: &User| user.born.map(exported_day))
            .footer_export("age"),
        share,
    )
}

pub fn address(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: address, city, country_name)).header("grid-address"),
        share,
    )
}

pub fn phones(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: home_phone, cell_phone))
            .header("grid-phones")
            .export(|user: &User| format!("{} / {}", user.home_phone, user.cell_phone)),
        share,
    )
}

/// The user's progress, a bar the pushes of the grid move.
pub fn progress(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: progress))
            .header("grid-progress")
            .progress_bar()
            .export_format("0\"%\""),
        share,
    )
}

pub fn home_phone(share: f64) -> Column<User> {
    arranged(Column::new(fields!(User: home_phone)).header("grid-home-phone"), share).hidden()
}

pub fn cell_phone(share: f64) -> Column<User> {
    arranged(Column::new(fields!(User: cell_phone)).header("grid-cell-phone"), share).hidden()
}

pub fn city(share: f64) -> Column<User> {
    arranged(Column::new(fields!(User: city)).header("grid-city"), share).hidden()
}

pub fn country(share: f64) -> Column<User> {
    arranged(Column::new(fields!(User: country_name)).header("grid-country"), share).hidden()
}
