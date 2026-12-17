//! The command line of `cargo bails admin`: reads a PostgreSQL database's schema and writes its admin project.

use std::path::PathBuf;
use std::time::Duration;

use sqlx::postgres::PgPoolOptions;

use crate::drift::{self, SNAPSHOT};
use crate::{ReadOptions, Source, WriteOptions, plan, read_schema, write};

/// How to call the command, shown by `--help` and after a wrong argument.
pub const USAGE: &str = "\
Writes an admin application on Bails for a PostgreSQL database.

Usage: cargo bails admin --from <URL> [OPTIONS]
       cargo bails admin --check --from <URL> --out <DIR>

Options:
      --from <URL>         The database, as postgres://user:password@host:port/name [default: $DATABASE_URL]
      --out <DIR>          The folder to write the project into; it may exist, but none of its files [default: the name]
      --name <NAME>        The package's name [default: the folder's name, else admin]
      --schema <SCHEMA>    A schema to read, once per schema [default: all but PostgreSQL's and extensions']
      --bails-path <PATH>  Take Bails from this checkout, absolute or relative to the project
      --bails-git <URL>    Take Bails from this git repository [default: https://github.com/reiern70/bails]
      --bails-rev <REV>    At this revision of the git repository
      --check              Write nothing: compare the database with the schema.json of the project in --out, and
                           fail when a table or a view changed, is gone or is new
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
    Admin(Admin),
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
    let mut path = None;
    let mut git = None;
    let mut rev = None;
    let mut check = false;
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
        let slot = match flag.as_str() {
            "--from" => &mut from,
            "--out" => &mut out,
            "--name" => &mut name,
            "--bails-path" => &mut path,
            "--bails-git" => &mut git,
            "--bails-rev" => &mut rev,
            "--schema" => {
                schemas.push(value(&flag, inline, &mut args)?);
                continue;
            }
            _ => return Err(format!("unknown argument {:?}", shown(&flag))),
        };
        if slot.is_some() {
            return Err(format!("{flag} given twice"));
        }
        *slot = Some(value(&flag, inline, &mut args)?);
    }

    let from = from
        .or(database_url)
        .ok_or("no database: give --from, or set DATABASE_URL")?;
    if !from.starts_with("postgres://") && !from.starts_with("postgresql://") {
        return Err("--from is not a postgres:// URL".to_owned());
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
    let bails = match (path, git, rev) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            return Err("--bails-path goes without --bails-git and --bails-rev".to_owned());
        }
        (Some(path), None, None) => Source::Path(path),
        (None, git, rev) => match Source::default() {
            Source::Git { url, .. } => Source::Git {
                url: git.unwrap_or(url),
                rev,
            },
            Source::Path(_) => unreachable!("Bails comes by git by default"),
        },
    };
    Ok(Command::Admin(Admin {
        from,
        out: PathBuf::from(out.unwrap_or_else(|| name.clone())),
        schemas,
        options: WriteOptions { name, bails },
        check,
    }))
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
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&admin.from)
        .await
        .map_err(|e| format!("cannot reach the database: {e}"))?;
    let read = read_schema(
        &pool,
        &ReadOptions {
            schemas: admin.schemas.clone(),
        },
    )
    .await;
    pool.close().await;
    let database = read.map_err(|e| e.to_string())?;
    let project = write(&database, &plan(&database), &admin.options);
    project
        .save(&admin.out)
        .map_err(|e| format!("cannot write the project: {e}"))?;
    Ok(Written {
        files: project.files.len(),
        notes: project
            .notes
            .iter()
            .map(|n| {
                let column = n.column.as_deref().map(|c| format!(".{c}")).unwrap_or_default();
                format!("{}.{}{column}: {}", n.schema, n.relation, n.message)
            })
            .collect(),
    })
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
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&admin.from)
        .await
        .map_err(|e| format!("cannot reach the database: {e}"))?;
    let drift = drift::check(&pool, &snapshot).await;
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
            Ok(Command::Admin(admin)) => admin,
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
            "admin --from mysql://h/db",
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
    fn check_compares_instead_of_writing() {
        assert!(admin("admin --check --from postgres://h/db --out shop").check);
        assert!(!admin("admin --from postgres://h/db --out shop").check);
        assert!(parse(args("admin --check=yes --from postgres://h/db"), None).is_err());
    }

    #[test]
    fn help_is_asked_by_flag_or_nothing() {
        for line in ["", "bails", "--help", "admin -h", "admin --from postgres://h/db --help"] {
            assert_eq!(parse(args(line), None), Ok(Command::Help), "{line}");
        }
    }
}
