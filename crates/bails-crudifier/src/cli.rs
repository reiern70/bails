//! The command line of `cargo bails admin`: reads a database's schema and writes its admin project.

use std::path::PathBuf;
use std::time::Duration;

#[cfg(feature = "mysql")]
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};
use sqlx::postgres::{PgPool, PgPoolOptions};
#[cfg(feature = "sqlite")]
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};

use crate::drift::Drift;
use crate::drift::{self, SNAPSHOT};
use crate::migrations::{self, Baseline};
use crate::reader::{ReadError, SchemaPool};
use crate::update::{self, Updated};
use crate::writer::{Project, REPOSITORY, secrets};
use crate::{Database, ReadOptions, Source, THEMES, WriteOptions, plan, write};

/// How to call the command, shown by `--help` and after a wrong argument.
pub const USAGE: &str = "\
Writes an admin application on Bails for a PostgreSQL, MySQL, MariaDB or SQLite database.

Usage: cargo bails admin --from <URL> [OPTIONS]
       cargo bails admin --check --from <URL> --out <DIR>
       cargo bails admin --update --from <URL> --out <DIR>

Options:
      --from <URL>         The database, as postgres://user:password@host:port/name, or mysql:// for one of MySQL or
                           MariaDB, or sqlite://path/to/file.db [default: $DATABASE_URL]
      --out <DIR>          The folder to write the project into; it may exist, but none of its files [default: the name]
      --name <NAME>        The package's name [default: the folder's name, else admin]
      --schema <SCHEMA>    A schema to read, once per schema [default: all but PostgreSQL's and extensions';
                           of MySQL and MariaDB, the database of the URL;
                           of SQLite, the file, by its name without the extension]
      --bails-path <PATH>  Take Bails from this checkout, absolute or relative to the project
      --bails-git <URL>    Take Bails from this git repository [default: crates.io, at the version of this
                           cargo-bails, if it came from there; else https://github.com/reiern70/bails]
      --bails-rev <REV>    At this revision of the git repository
      --theme <NAME>       The style of the pages until a user chooses one: browser (light or dark, as the browser
                           prefers), default, blue, red, grey, green, navy, light-blue, magenta, rose, dark, bootstrap
                           or bootstrap-dark [default: browser]
      --mcp                Give the application an MCP server too, at /mcp, whose tools read the tables for agents with
                           the token of a role, and write them when it is told to; with --update, add it
      --no-views           Let users save no views of the lists, for a database in which the application may not create
                           the table bails_view that keeps them; with --update, take them out
      --show <COLUMN>      Show the values of this column, as schema.table.column, though it looks like a secret by its
                           name, once per column: the pages leave those out, and the audit log keeps no value of them;
                           with --update, besides those shown before. The MCP server gives none of them even so
      --check              Write nothing: compare the database with the schema.json of the project in --out, and
                           fail when a table or a view changed, is gone or is new
      --update             Write the project in --out anew from the database, of the schemas and with the options
                           it was written with: new tables get their files, the generator's changes are merged with
                           yours from the copy it kept in .bails-admin/, and conflicts are marked as in git
      --crates             With --update, split a project written as one crate, as they were before: a crate per schema
                           for its pages, which compile apart. The files you changed that move stay where they were
      --with-migrations    Write migrations/ too, with the whole database's schema as the baseline of sqlx migrate, and
                           the SQL that records it as applied; needs pg_dump, as new as the server or newer, or
                           mysqldump, or MariaDB's mariadb-dump; nothing for SQLite
  -h, --help               Print this help
";

/// The longest value an option takes.
const MAX_VALUE: usize = 4096;

/// What `cargo bails admin` was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the usage.
    Help,
    /// Write the project of a database.
    Admin(Box<Admin>),
}

/// The arguments of `cargo bails admin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admin {
    /// The database's URL.
    pub from: String,
    /// Where the project is written.
    pub out: PathBuf,
    /// The schemas read, or none for all.
    pub schemas: Vec<String>,
    /// The package's name and where it takes Bails from.
    pub options: WriteOptions,
    /// Whether to compare the database with the project's schema instead of writing it.
    pub check: bool,
    /// Whether to update the project written before instead of writing a new one.
    pub update: bool,
    /// Whether the update splits a project of one crate into crates by schema.
    pub crates: bool,
    /// Whether to write the baseline of its migrations too.
    pub with_migrations: bool,
}

/// Reads the arguments after the program's name, `bails` first when Cargo runs `cargo-bails` as `cargo bails`;
/// `database_url` is the default of `--from`.
///
/// # Errors
///
/// What is wrong with them, to show above [`USAGE`].
pub fn parse<I>(args: I, database_url: Option<String>) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter().peekable();
    if args.peek().map(String::as_str) == Some("bails") {
        args.next();
    }
    match args.next().as_deref() {
        Some("admin") => {}
        Some("-h" | "--help") | None => return Ok(Command::Help),
        Some(other) => return Err(format!("unknown command {:?}", shown(other))),
    }

    let mut from = None;
    let mut out = None;
    let mut name = None;
    let mut schemas = Vec::new();
    let mut shown_columns = Vec::new();
    let mut path = None;
    let mut git = None;
    let mut rev = None;
    let mut theme = None;
    let mut check = false;
    let mut update = false;
    let mut with_migrations = false;
    let mut mcp = false;
    let mut crates = false;
    let mut views = true;
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
            _ => (arg, None),
        };
        if flag == "-h" || flag == "--help" {
            return Ok(Command::Help);
        }
        if flag == "--check" && inline.is_none() {
            check = true;
            continue;
        }
        if flag == "--update" && inline.is_none() {
            update = true;
            continue;
        }
        if flag == "--with-migrations" && inline.is_none() {
            with_migrations = true;
            continue;
        }
        if flag == "--crates" && inline.is_none() {
            crates = true;
            continue;
        }
        if flag == "--no-views" && inline.is_none() {
            views = false;
            continue;
        }
        if flag == "--mcp" && inline.is_none() {
            mcp = true;
            continue;
        }
        let slot = match flag.as_str() {
            "--from" => &mut from,
            "--out" => &mut out,
            "--name" => &mut name,
            "--bails-path" => &mut path,
            "--bails-git" => &mut git,
            "--bails-rev" => &mut rev,
            "--theme" => &mut theme,
            "--schema" => {
                schemas.push(value(&flag, inline, &mut args)?);
                continue;
            }
            "--show" => {
                shown_columns.push(value(&flag, inline, &mut args)?);
                continue;
            }
            _ => return Err(format!("unknown argument {:?}", shown(&flag))),
        };
        if slot.is_some() {
            return Err(format!("{flag} given twice"));
        }
        *slot = Some(value(&flag, inline, &mut args)?);
    }

    if check && update {
        return Err("--check goes without --update".to_owned());
    }
    if with_migrations && (check || update) {
        return Err("--with-migrations goes without --check and --update".to_owned());
    }
    if crates && !update {
        return Err("--crates goes with --update: a new project has them".to_owned());
    }
    let from = from
        .or(database_url)
        .ok_or("no database: give --from, or set DATABASE_URL")?;
    if !is_mysql(&from) && !is_sqlite(&from) && !from.starts_with("postgres://") && !from.starts_with("postgresql://") {
        return Err("--from is not a postgres://, mysql:// or sqlite:// URL".to_owned());
    }
    let name = match (name, &out) {
        (Some(name), _) => name,
        (None, Some(out)) => PathBuf::from(out)
            .file_name()
            .map_or_else(|| "admin".to_owned(), |n| n.to_string_lossy().into_owned()),
        (None, None) => "admin".to_owned(),
    };
    if !package_name(&name) {
        return Err(format!(
            "{:?} is not a package name: letters, digits, - and _, starting with a letter; give --name",
            shown(&name)
        ));
    }
    let theme = theme.unwrap_or_else(|| WriteOptions::default().theme);
    if !THEMES.contains(&theme.as_str()) {
        return Err(format!("{:?} is not a style: {}", shown(&theme), THEMES.join(", ")));
    }
    let bails = match (path, git, rev) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            return Err("--bails-path goes without --bails-git and --bails-rev".to_owned());
        }
        (Some(path), None, None) => Source::Path(path),
        (None, None, None) => Source::default(),
        (None, git, rev) => Source::Git {
            url: git.unwrap_or_else(|| REPOSITORY.to_owned()),
            rev,
        },
    };
    Ok(Command::Admin(Box::new(Admin {
        from,
        out: PathBuf::from(out.unwrap_or_else(|| name.clone())),
        schemas,
        options: WriteOptions {
            name,
            bails,
            theme,
            mcp,
            views,
            shown: shown_columns,
            ..WriteOptions::default()
        },
        check,
        update,
        crates,
        with_migrations,
    })))
}

/// Whether `url` is one of a MySQL or MariaDB database.
fn is_mysql(url: &str) -> bool {
    url.starts_with("mysql://") || url.starts_with("mariadb://")
}

/// Whether `url` is one of a SQLite database.
fn is_sqlite(url: &str) -> bool {
    url.starts_with("sqlite:")
}

/// The value of `flag`, from `--flag=value` or the next argument.
fn value(flag: &str, inline: Option<String>, args: &mut impl Iterator<Item = String>) -> Result<String, String> {
    let value = inline
        .or_else(|| args.next())
        .ok_or_else(|| format!("{flag} needs a value"))?;
    if value.is_empty() || value.len() > MAX_VALUE {
        return Err(format!("{flag} needs a value of 1 to {MAX_VALUE} bytes"));
    }
    Ok(value)
}

/// An argument as an error shows it: its first characters, without control characters.
fn shown(arg: &str) -> String {
    arg.chars().filter(|c| !c.is_control()).take(64).collect()
}

/// Whether Cargo takes `name` as a package's name.
fn package_name(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The connection to the database of `--from`.
enum Pool {
    Postgres(PgPool),
    #[cfg(feature = "mysql")]
    MySql(MySqlPool),
    #[cfg(feature = "sqlite")]
    Sqlite(SqlitePool),
}

impl Pool {
    async fn connect(url: &str) -> Result<Self, String> {
        let wait = Duration::from_secs(10);
        if is_mysql(url) {
            #[cfg(feature = "mysql")]
            return MySqlPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(wait)
                .connect(url)
                .await
                .map(Self::MySql)
                .map_err(|e| format!("cannot reach the database: {e}"));
            #[cfg(not(feature = "mysql"))]
            return Err("this cargo-bails is built without the feature mysql".to_owned());
        }
        if is_sqlite(url) {
            #[cfg(feature = "sqlite")]
            {
                let options: Result<SqliteConnectOptions, _> = url.parse();
                let options = options.map_err(|_| "--from is not a sqlite:// URL".to_owned())?;
                return SqlitePoolOptions::new()
                    .max_connections(1)
                    .acquire_timeout(wait)
                    .connect_with(options.create_if_missing(false))
                    .await
                    .map(Self::Sqlite)
                    .map_err(|e| format!("cannot open the database: {e}"));
            }
            #[cfg(not(feature = "sqlite"))]
            return Err("this cargo-bails is built without the feature sqlite".to_owned());
        }
        PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(wait)
            .connect(url)
            .await
            .map(Self::Postgres)
            .map_err(|e| format!("cannot reach the database: {e}"))
    }

    async fn read(&self, options: &ReadOptions) -> Result<Database, ReadError> {
        match self {
            Self::Postgres(pool) => pool.read(options).await,
            #[cfg(feature = "mysql")]
            Self::MySql(pool) => pool.read(options).await,
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.read(options).await,
        }
    }

    async fn read_again(&self, schemas: &[String]) -> Result<Database, ReadError> {
        match self {
            Self::Postgres(pool) => pool.read_again(schemas).await,
            #[cfg(feature = "mysql")]
            Self::MySql(pool) => pool.read_again(schemas).await,
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.read_again(schemas).await,
        }
    }

    async fn drift(&self, snapshot: &str) -> Result<Vec<Drift>, String> {
        match self {
            Self::Postgres(pool) => drift::check(pool, snapshot).await,
            #[cfg(feature = "mysql")]
            Self::MySql(pool) => drift::check(pool, snapshot).await,
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => drift::check(pool, snapshot).await,
        }
    }

    async fn baseline(&self, url: &str) -> Result<Baseline, String> {
        match self {
            Self::Postgres(pool) => Baseline::read(pool, url).await,
            #[cfg(feature = "mysql")]
            Self::MySql(pool) => Baseline::read_mysql(pool, url).await,
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => Baseline::read_sqlite(pool).await,
        }
    }

    async fn close(&self) {
        match self {
            Self::Postgres(pool) => pool.close().await,
            #[cfg(feature = "mysql")]
            Self::MySql(pool) => pool.close().await,
            #[cfg(feature = "sqlite")]
            Self::Sqlite(pool) => pool.close().await,
        }
    }
}

/// What `cargo bails admin` wrote.
#[derive(Debug)]
pub struct Written {
    /// How many files.
    pub files: usize,
    /// The plan's and the writer's notes, a line each.
    pub notes: Vec<String>,
}

/// Reads the database's schema and writes its project into `admin.out`, writing nothing if one of its files is there.
///
/// # Errors
///
/// When the database cannot be reached or read, or the project cannot be written; the message never holds the URL.
pub async fn run(admin: &Admin) -> Result<Written, String> {
    let folder = admin.out.join(migrations::FOLDER);
    if admin.with_migrations && folder.exists() {
        return Err(format!("{} is already there", folder.display()));
    }
    let pool = Pool::connect(&admin.from).await?;
    let options = ReadOptions {
        schemas: admin.schemas.clone(),
    };
    let read = pool.read(&options).await;
    let baseline = match &read {
        Ok(_) if admin.with_migrations => pool.baseline(&admin.from).await.map(Some),
        _ => Ok(None),
    };
    pool.close().await;
    let database = read.map_err(|e| e.to_string())?;
    let baseline = baseline?;
    check_shown(&database, &admin.options.shown)?;
    let plan = plan(&database);
    let mut options = admin.options.clone();
    options.place(&plan);
    let project = write(&database, &plan, &options);
    project
        .save(&admin.out)
        .map_err(|e| format!("cannot write the project: {e}"))?;
    update::keep_base(&admin.out, &project, &options).map_err(|e| format!("cannot write the project: {e}"))?;
    let mut written = Written {
        files: project.files.len(),
        notes: notes(&project),
    };
    if let Some(baseline) = baseline {
        baseline
            .save(&admin.out)
            .map_err(|e| format!("cannot write the migrations: {e}"))?;
        written.files += baseline.files().len();
        written.notes.extend(baseline.notes);
    }
    Ok(written)
}

/// Refuses a column of `--show` that `database` does not have: written wrong, it would stay hidden without a word.
fn check_shown(database: &Database, columns: &[String]) -> Result<(), String> {
    match secrets::unknown(database, columns) {
        Some(column) => Err(format!(
            "--show {:?} is not a column of the database, as schema.table.column",
            shown(column)
        )),
        None => Ok(()),
    }
}

/// The plan's and the writer's notes of `project`, a line each.
fn notes(project: &Project) -> Vec<String> {
    project
        .notes
        .iter()
        .map(|n| {
            let column = n.column.as_deref().map(|c| format!(".{c}")).unwrap_or_default();
            format!("{}.{}{column}: {}", n.schema, n.relation, n.message)
        })
        .collect()
}

/// Reads the database's schema, of the schemas the project in `admin.out` was written from unless `admin` names
/// others, writes the project anew with the options it was written with, and merges it into the project: see
/// [`update::update`]. Gives what it did, and the notes.
///
/// # Errors
///
/// When the project has no untouched copy, the database cannot be reached or read, or a file cannot be merged; the
/// message never holds the URL.
pub async fn update(admin: &Admin) -> Result<(Updated, Vec<String>), String> {
    let mut options = update::options(&admin.out)?;
    options.mcp |= admin.options.mcp;
    options.views &= admin.options.views;
    options.shown.extend(admin.options.shown.iter().cloned());
    options.shown.sort_unstable();
    options.shown.dedup();
    if admin.crates {
        options.crates.get_or_insert_default();
    }
    let path = admin.out.join(update::BASE).join(SNAPSHOT);
    let snapshot = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let snapshot: Database =
        serde_json::from_str(&snapshot).map_err(|e| format!("{} is not a schema: {e}", path.display()))?;
    let pool = Pool::connect(&admin.from).await?;
    let read = if admin.schemas.is_empty() {
        pool.read_again(&snapshot.schemas).await
    } else {
        let schemas = admin.schemas.clone();
        pool.read(&ReadOptions { schemas }).await
    };
    pool.close().await;
    let database = read.map_err(|e| e.to_string())?;
    if database.engine != snapshot.engine {
        return Err(drift::OTHER_SERVER.to_owned());
    }
    check_shown(&database, &admin.options.shown)?;
    let plan = plan(&database);
    options.place(&plan);
    let project = write(&database, &plan, &options);
    let updated = update::update(&admin.out, &project, &options)?;
    Ok((updated, notes(&project)))
}

/// What changed in the database since the project in `admin.out` was written, as its `schema.json` keeps it, a
/// line each; none when nothing did.
///
/// # Errors
///
/// When the project has no schema, or the database cannot be reached or read; the message never holds the URL.
pub async fn check(admin: &Admin) -> Result<Vec<String>, String> {
    let path = admin.out.join(SNAPSHOT);
    let snapshot = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let pool = Pool::connect(&admin.from).await?;
    let drift = pool.drift(&snapshot).await;
    pool.close().await;
    Ok(drift?.iter().map(ToString::to_string).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn admin(line: &str) -> Admin {
        match parse(args(line), None) {
            Ok(Command::Admin(admin)) => *admin,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn cargo_s_bails_first_is_skipped_and_the_folder_names_the_package() {
        let a = admin("bails admin --from postgres://u@h/db --out ../shop-admin --schema public --schema sales");
        assert_eq!(a.from, "postgres://u@h/db");
        assert_eq!(a.out, PathBuf::from("../shop-admin"));
        assert_eq!(a.schemas, ["public", "sales"]);
        assert_eq!(a.options.name, "shop-admin");
        assert_eq!(a.options.bails, Source::default());
    }

    #[test]
    fn without_out_the_name_is_the_folder() {
        let a = admin("admin --from=postgresql://h/db --name films");
        assert_eq!(a.out, PathBuf::from("films"));
        assert_eq!(a.options.name, "films");
        assert_eq!(a.options.theme, "browser");
        assert_eq!(admin("admin --from postgres://h/db --theme navy").options.theme, "navy");
        assert!(parse(args("admin --from postgres://h/db --theme neon"), None).is_err());
        let a = admin("admin --from postgres://h/db");
        assert_eq!(a.out, PathBuf::from("admin"));
    }

    #[test]
    fn bails_comes_from_a_path_or_a_git_revision() {
        let a = admin("admin --from postgres://h/db --bails-path ../bails");
        assert_eq!(a.options.bails, Source::Path("../bails".to_owned()));
        let a = admin("admin --from postgres://h/db --bails-rev abc --bails-git https://example.com/b");
        assert_eq!(
            a.options.bails,
            Source::Git {
                url: "https://example.com/b".to_owned(),
                rev: Some("abc".to_owned())
            }
        );
        let a = admin("admin --from postgres://h/db --bails-rev abc");
        assert_eq!(
            a.options.bails,
            Source::Git {
                url: REPOSITORY.to_owned(),
                rev: Some("abc".to_owned())
            }
        );
        assert!(parse(args("admin --from postgres://h/db --bails-path p --bails-rev r"), None).is_err());
    }

    #[test]
    fn the_database_url_comes_from_the_environment_unless_given() {
        let env = Some("postgres://env/db".to_owned());
        let Ok(Command::Admin(a)) = parse(args("admin"), env.clone()) else {
            panic!()
        };
        assert_eq!(a.from, "postgres://env/db");
        let Ok(Command::Admin(a)) = parse(args("admin --from postgres://arg/db"), env) else {
            panic!()
        };
        assert_eq!(a.from, "postgres://arg/db");
    }

    #[test]
    fn wrong_arguments_are_refused() {
        for line in [
            "admin",
            "admin --from oracle://h/db",
            "admin --from postgres://h/db --out",
            "admin --from postgres://h/db --frm x",
            "admin --from postgres://h/db --from postgres://h/other",
            "admin --from postgres://h/db --name 1st",
            "admin --from postgres://h/db --schema=",
            "serve",
        ] {
            assert!(parse(args(line), None).is_err(), "{line}");
        }
        assert!(
            parse(
                vec!["admin".to_owned(), "--from".to_owned(), "x".repeat(MAX_VALUE + 1)],
                None
            )
            .is_err()
        );
    }

    #[test]
    fn a_database_of_mysql_or_mariadb_is_taken_too() {
        for url in ["mysql://u@h/db", "mariadb://u@h/db"] {
            assert_eq!(admin(&format!("admin --from {url}")).from, url);
        }
    }

    #[test]
    fn a_file_of_sqlite_is_taken_too() {
        assert_eq!(admin("admin --from sqlite://shop.db").from, "sqlite://shop.db");
    }

    #[test]
    fn check_compares_instead_of_writing() {
        assert!(admin("admin --check --from postgres://h/db --out shop").check);
        assert!(!admin("admin --from postgres://h/db --out shop").check);
        assert!(parse(args("admin --check=yes --from postgres://h/db"), None).is_err());
    }

    #[test]
    fn update_merges_instead_of_writing_and_goes_without_check() {
        assert!(admin("admin --update --from postgres://h/db --out shop").update);
        assert!(!admin("admin --from postgres://h/db --out shop").update);
        assert!(parse(args("admin --update --check --from postgres://h/db"), None).is_err());
    }

    #[test]
    fn a_column_is_shown_as_often_as_asked() {
        let a = admin("admin --from postgres://h/db --show public.film.hash --show=sales.badge.pin");
        assert_eq!(a.options.shown, ["public.film.hash", "sales.badge.pin"]);
        assert!(parse(args("admin --from postgres://h/db --show"), None).is_err());
    }

    #[test]
    fn a_project_is_split_into_crates_only_by_an_update() {
        assert!(admin("admin --update --crates --from postgres://h/db").crates);
        assert!(!admin("admin --update --from postgres://h/db").crates);
        assert!(parse(args("admin --crates --from postgres://h/db"), None).is_err());
    }

    #[test]
    fn migrations_are_written_only_with_a_new_project() {
        assert!(admin("admin --with-migrations --from postgres://h/db").with_migrations);
        assert!(!admin("admin --from postgres://h/db").with_migrations);
        for other in ["--check", "--update"] {
            let line = format!("admin --with-migrations {other} --from postgres://h/db");
            assert!(parse(args(&line), None).is_err(), "{line}");
        }
    }

    #[test]
    fn the_mcp_server_is_asked_for() {
        assert!(admin("admin --mcp --from postgres://h/db").options.mcp);
        assert!(admin("admin --update --mcp --from postgres://h/db").options.mcp);
        assert!(!admin("admin --from postgres://h/db").options.mcp);
        assert!(admin("admin --from postgres://h/db").options.views);
        assert!(!admin("admin --no-views --from postgres://h/db").options.views);
    }

    #[test]
    fn help_is_asked_by_flag_or_nothing() {
        for line in ["", "bails", "--help", "admin -h", "admin --from postgres://h/db --help"] {
            assert_eq!(parse(args(line), None), Ok(Command::Help), "{line}");
        }
    }
}
