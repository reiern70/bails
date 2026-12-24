//! The users' grid that the JSON grid and the Bean grid share (#541): its navigation, selection, columns the user
//! chooses, moves, resizes and resets, exports, footer and texts, whichever cells each page draws and wherever its rows
//! come from.

use antilia_widgets::table::{AntiliaTable, BIN, Column, Export, ToolbarAction};
use antilia_widgets::{Dropdown, Icon, NotifyExt, fields};
use bails::form::Level;
use bails::{
    Answer, Component, Download, DownloadMode, Error, ErrorKind, EventContext, Handle, Params, Result, TextField, lens,
    template,
};

use crate::frame::text;
use crate::json_grid::{GridOptions, ROWS_PER_PAGE, SLOW};
use crate::users::{ADDRESS_MAX_LENGTH, MAX_LENGTH, User, UserRecords, countries, country_label, exported_day};

/// An hourglass, the icon of the slow action.
const HOURGLASS: Icon = Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M6 3h12 \
     M6 21h12 M7 3c0 5 10 6 10 9s-10 4-10 9 M17 3c0 5-10 6-10 9s10 4 10 9\"></path></svg>",
);

/// `table` as `options` set it, whatever its rows: the settings that every grid of the demo shares (#544).
pub fn shared_grid<S, R, F, C>(table: AntiliaTable<S, R, F, C>, options: &GridOptions) -> AntiliaTable<S, R, F, C>
where
    S: 'static,
{
    let table = table
        .navigation(options.navigation)
        .selection(options.selection)
        .clear_selection_on_navigation(options.clear)
        .selection_bar(options.bar)
        .body_height(options.body_height())
        .column_chooser()
        .movable_columns()
        .resizable_columns(options.resize)
        .full_width(options.full);
    if options.count {
        table.selection_count().selection_clear_icon(options.icons.clear(BIN))
    } else {
        table
    }
}

/// The users' table as `options` set it.
pub fn grid<S, C>(table: AntiliaTable<S, User, String, C>, options: &GridOptions) -> AntiliaTable<S, User, String, C>
where
    S: 'static,
{
    shared_grid(table, options)
        .rows_per_page(ROWS_PER_PAGE)
        .export(Export::csv(UserRecords::shared()).file_name("users.csv").with_footer())
        .export(
            Export::xlsx(UserRecords::shared())
                .file_name("users.xlsx")
                .with_footer(),
        )
        .waiting_toolbar_action(
            ToolbarAction::new("slow", "grid-slow", options.icons.slow(HOURGLASS)),
            |_: &mut S, cx: &mut EventContext<'_>| {
                Box::pin(async move {
                    tokio::time::sleep(SLOW).await;
                    cx.notify(Level::Info, text("grid-slow-done"));
                })
            },
        )
}

#[template("user_fields.html")]
struct UserFields;

/// The fields of the form of a user, the same in every dialog that edits one.
pub fn fields() -> impl Component<User> {
    UserFields {
        first_name: TextField::new(lens!(User => first_name))
            .required()
            .max_length(MAX_LENGTH),
        last_name: TextField::new(lens!(User => last_name))
            .required()
            .max_length(MAX_LENGTH),
        country: Dropdown::new(lens!(User => country), |user: &User| countries(&user.country))
            .renderer((|code: &String| code.clone(), |code: &String| country_label(code)))
            .required(),
        city: TextField::new(lens!(User => city)).required().max_length(MAX_LENGTH),
        address: TextField::new(lens!(User => address))
            .required()
            .max_length(ADDRESS_MAX_LENGTH),
    }
}

/// The resource of a grid that answers a user's jCard.
pub const JCARD: &str = "jcard";

/// Downloads the jCard of the user `id` from the resource of the component that carries `grid`.
pub fn download_jcard(grid: &Handle, id: u32, cx: &mut EventContext<'_>) {
    let download = Download::resource(grid, JCARD)
        .param("id", id.to_string())
        .mode(DownloadMode::SameWindow);
    if cx.download(download).is_err() {
        cx.keep_page();
    }
}

/// The jCard of the user that `params` name, as a file.
pub fn jcard(params: &Params) -> Result<Answer> {
    let user = params
        .get("id")
        .and_then(|id| id.parse().ok())
        .and_then(|id| UserRecords::shared().read(id))
        .ok_or_else(|| Error::new(ErrorKind::NotFound, "no such user"))?
        .record;
    Ok(
        Answer::bytes("application/vcard+json", user.jcard().to_string().into_bytes())
            .download(&format!("user-{}.json", user.id)),
    )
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

/// The user's progress, the `<progress>` of the cell's template, which the data table module fills too.
pub fn progress_filled(share: f64) -> Column<User> {
    arranged(
        Column::new(fields!(User: progress))
            .header("grid-progress")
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
