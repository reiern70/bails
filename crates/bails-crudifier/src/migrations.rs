//! The baseline of `sqlx migrate` (#940): the database's schema as `pg_dump`, or `mysqldump`, writes it, as the first migration of a
//! project whose database has no migration tool, and the SQL that records it as applied on that database.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha384};
use sqlx::PgPool;
use url::Url;

use crate::model::Engine;

#[cfg(feature = "mysql")]
mod mysql;
#[cfg(feature = "sqlite")]
mod sqlite;

/// The folder of a project's migrations, as `sqlx migrate` names it.
pub const FOLDER: &str = "migrations";

/// The file of [`FOLDER`] that records the baseline as applied, in a folder of its own, which sqlx does not read: among
/// the migrations it takes a `.sql` that is not named as one for a mistake, and runs none (#1686).
pub const MARK: &str = "baseline/mark-applied.sql";

/// The description of the baseline's migration.
const DESCRIPTION: &str = "baseline";

/// The first line of a baseline.
const COMMENT: &str = "-- The schema of the database when its admin application was generated.\n";

const MIGRATED: &str = "the database has migrations of sqlx already: leave out --with-migrations";

/// What `pg_dump` is asked for: no owners and grants, whose roles another server lacks, and no subscriptions, which
/// hold the passwords of their publishers.
const ARGS: [&str; 6] = [
    "--schema-only",
    "--no-owner",
    "--no-privileges",
    "--no-subscriptions",
    "--no-password",
    "--encoding=UTF8",
];

/// A database's baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
    /// The server of the database.
    pub engine: Engine,
    /// The migration's version, the time it was read as sqlx writes it.
    pub version: i64,
    /// The migration.
    pub sql: String,
    /// What the migration leaves out, a line each.
    pub notes: Vec<String>,
}

impl Baseline {
    /// Reads the schema of the database behind `pool`, at `url`, with `pg_dump`.
    ///
    /// # Errors
    ///
    /// When the database has migrations of sqlx, or `pg_dump` is missing, fails or writes only a part; the message never holds the URL.
    pub async fn read(pool: &PgPool, url: &str) -> Result<Self, String> {
        let (version, migrated): (i64, bool) = sqlx::query_as(
            "select to_char(now() at time zone 'utc', 'YYYYMMDDHH24MISS')::int8, \
             exists (select 1 from pg_class where relname = '_sqlx_migrations' and relkind = 'r')",
        )
        .fetch_one(pool)
        .await
        .map_err(|e| format!("cannot read the database: {e}"))?;
        if migrated {
            return Err(MIGRATED.to_owned());
        }
        let (sql, notes) = migration(&dump(url)?)?;
        Ok(Self {
            engine: Engine::Postgres,
            version,
            sql,
            notes,
        })
    }

    /// Reads the schema of the MySQL or MariaDB database behind `pool`, at `url`, with `mysqldump` or `mariadb-dump`.
    ///
    /// # Errors
    ///
    /// When the database has migrations of sqlx, or the tool is missing, fails or writes only a part; the message
    /// never holds the URL.
    #[cfg(feature = "mysql")]
    pub async fn read_mysql(pool: &sqlx::MySqlPool, url: &str) -> Result<Self, String> {
        mysql::read(pool, url).await
    }

    /// Reads the schema of the SQLite database behind `pool`.
    ///
    /// # Errors
    ///
    /// When the database has migrations of sqlx, or cannot be read.
    #[cfg(feature = "sqlite")]
    pub async fn read_sqlite(pool: &sqlx::SqlitePool) -> Result<Self, String> {
        sqlite::read(pool).await
    }

    /// The baseline's files, by their names in [`FOLDER`].
    #[must_use]
    pub fn files(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            (format!("{}_{DESCRIPTION}.sql", self.version), self.sql.clone()),
            (MARK.to_owned(), self.mark()),
        ])
    }

    /// Writes the baseline into the [`FOLDER`] of the project in `dir`.
    ///
    /// # Errors
    ///
    /// When a file cannot be written.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let folder = dir.join(FOLDER);
        for (name, content) in self.files() {
            let file = folder.join(name);
            fs::create_dir_all(file.parent().unwrap_or(&folder))?;
            fs::write(file, content)?;
        }
        Ok(())
    }

    /// The SQL that records the migration as applied, as sqlx does after it ran one.
    fn mark(&self) -> String {
        let checksum = Sha384::digest(self.sql.as_bytes())
            .iter()
            .fold(String::new(), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");
                hex
            });
        let insert = match self.engine {
            Engine::Postgres => None,
            Engine::MySql => Some("INSERT IGNORE"),
            Engine::Sqlite => Some("INSERT OR IGNORE"),
        };
        if let Some(insert) = insert {
            return format!(
                "-- Records the baseline as applied on the database it was read from, where sqlx must not run it.
CREATE TABLE IF NOT EXISTS _sqlx_migrations (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success BOOLEAN NOT NULL,
    checksum BLOB NOT NULL,
    execution_time BIGINT NOT NULL
);
{insert} INTO _sqlx_migrations (version, description, success, checksum, execution_time)
VALUES ({}, '{DESCRIPTION}', TRUE, x'{checksum}', 0);
",
                self.version
            );
        }
        format!(
            "-- Records the baseline as applied on the database it was read from, where sqlx must not run it.
CREATE TABLE IF NOT EXISTS _sqlx_migrations (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMPTZ NOT NULL DEFAULT now(),
    success BOOLEAN NOT NULL,
    checksum BYTEA NOT NULL,
    execution_time BIGINT NOT NULL
);
INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
VALUES ({}, '{DESCRIPTION}', TRUE, '\\x{checksum}', 0)
ON CONFLICT (version) DO NOTHING;
",
            self.version
        )
    }
}

/// The schema of the database at `url` as `pg_dump` writes it.
fn dump(url: &str) -> Result<String, String> {
    let output = Command::new("pg_dump")
        .args(ARGS)
        .envs(environment(url)?)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run pg_dump, of PostgreSQL's client tools: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "pg_dump failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| "pg_dump wrote no UTF-8".to_owned())
}

/// The connection of `url` as the environment variables of PostgreSQL's tools: the command line, which every user of
/// the machine can read, never holds it.
fn environment(url: &str) -> Result<BTreeMap<&'static str, String>, String> {
    let url = Url::parse(url).map_err(|e| format!("--from is not a URL: {e}"))?;
    let mut found = BTreeMap::new();
    if let Some(host) = url.host_str() {
        found.insert("PGHOST", decoded(host)?.trim_matches(['[', ']']).to_owned());
    }
    if let Some(port) = url.port() {
        found.insert("PGPORT", port.to_string());
    }
    if !url.username().is_empty() {
        found.insert("PGUSER", decoded(url.username())?);
    }
    if let Some(password) = url.password() {
        found.insert("PGPASSWORD", decoded(password)?);
    }
    let name = url.path().trim_start_matches('/');
    if !name.is_empty() {
        found.insert("PGDATABASE", decoded(name)?);
    }
    for (key, value) in url.query_pairs() {
        let variable = match &*key {
            "host" => "PGHOST",
            "hostaddr" => "PGHOSTADDR",
            "port" => "PGPORT",
            "user" => "PGUSER",
            "password" => "PGPASSWORD",
            "dbname" => "PGDATABASE",
            "sslmode" | "ssl-mode" => "PGSSLMODE",
            "sslrootcert" | "ssl-root-cert" | "ssl-ca" => "PGSSLROOTCERT",
            "sslcert" | "ssl-cert" => "PGSSLCERT",
            "sslkey" | "ssl-key" => "PGSSLKEY",
            "options" => "PGOPTIONS",
            _ => continue,
        };
        found.insert(variable, value.into_owned());
    }
    if found.values().any(|v| v.contains('\0')) {
        return Err("--from holds a NUL".to_owned());
    }
    Ok(found)
}

/// A part of the URL `--from` as it reads without its escapes.
fn decoded(text: &str) -> Result<String, String> {
    percent_decode_str(text)
        .decode_utf8()
        .map(|t| t.into_owned())
        .map_err(|_| "--from is not UTF-8".to_owned())
}

/// The comment that ends what `pg_dump` writes: without it, a part is missing, whatever the status it ended with.
const COMPLETE: &str = "\n-- PostgreSQL database dump complete\n";

/// What starts the comment `pg_dump` writes above each object.
const OBJECT: &str = "--\n-- Name: ";

/// A `dump` as sqlx can run it, and what it leaves out: without `psql`'s own commands, the setting servers before
/// PostgreSQL 17 lack, and user mappings, which hold passwords. Refused when its end is missing.
fn migration(dump: &str) -> Result<(String, Vec<String>), String> {
    if !dump.contains(COMPLETE) {
        return Err("pg_dump wrote only a part of the schema: try again".to_owned());
    }
    let mut sql = COMMENT.to_owned();
    let mut notes = Vec::new();
    let mut starts: Vec<usize> = dump.match_indices(OBJECT).map(|(at, _)| at).collect();
    starts.push(dump.len());
    let head = &dump[..starts[0]];
    let key = head.lines().find_map(|line| line.strip_prefix("\\restrict "));
    for line in head.lines() {
        if !line.starts_with("\\restrict ") && line != "SET transaction_timeout = 0;" {
            sql.push_str(line);
            sql.push('\n');
        }
    }
    for object in starts.windows(2) {
        let object = &dump[object[0]..object[1]];
        let header = object[OBJECT.len()..].lines().next().unwrap_or_default();
        if header.contains("; Type: USER MAPPING; ") {
            let name = header.split(';').next().unwrap_or_default();
            notes.push(format!("{name}: left out of the baseline, it may hold a password"));
        } else {
            sql.push_str(object);
        }
    }
    if let Some(key) = key {
        sql = sql.replace(&format!("\n\\unrestrict {key}\n"), "\n");
    }
    // pg_dump empties the search path of the session, in which sqlx then looks for its own table.
    sql.truncate(sql.trim_end().len());
    sql.push_str("\n\nRESET ALL;\n");
    Ok((sql, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connection_goes_by_the_environment() {
        let found = environment("postgres://ana:p%40ss@db.example:5433/my%20shop?sslmode=require&foo=1").unwrap();
        let expected = [
            ("PGDATABASE", "my shop"),
            ("PGHOST", "db.example"),
            ("PGPASSWORD", "p@ss"),
            ("PGPORT", "5433"),
            ("PGSSLMODE", "require"),
            ("PGUSER", "ana"),
        ];
        assert_eq!(found, expected.map(|(k, v)| (k, v.to_owned())).into());
        let socket = environment("postgres://%2Frun%2Fpostgresql/shop").unwrap();
        assert_eq!(socket["PGHOST"], "/run/postgresql");
        assert_eq!(environment("postgres://[::1]/shop").unwrap()["PGHOST"], "::1");
        // The address is the one connected to, and the host still the name TLS checks, as sqlx has them.
        let both = environment("postgres://db.example/shop?hostaddr=10.0.0.7&sslmode=verify-full").unwrap();
        assert_eq!((&*both["PGHOST"], &*both["PGHOSTADDR"]), ("db.example", "10.0.0.7"));
        assert!(environment("postgres://h/a%00b").is_err());
    }

    #[test]
    fn a_dump_becomes_a_migration_without_psql_s_commands_and_passwords() {
        let dump = "--\n-- PostgreSQL database dump\n--\n\n\\restrict k3y\n\nSET statement_timeout = 0;\n\
                    SET transaction_timeout = 0;\n\n\
                    --\n-- Name: film; Type: TABLE; Schema: public; Owner: -\n--\n\nCREATE TABLE public.film ();\n\n\n\
                    --\n-- Name: USER MAPPING ana SERVER far; Type: USER MAPPING; Schema: -; Owner: -\n--\n\n\
                    CREATE USER MAPPING FOR ana SERVER far OPTIONS (\n    password 'secret);\nmore'\n);\n\n\n\
                    --\n-- Name: actor; Type: TABLE; Schema: public; Owner: -\n--\n\nCREATE TABLE public.actor ();\n\n\n\
                    --\n-- PostgreSQL database dump complete\n--\n\n\\unrestrict k3y\n\n";
        let (sql, notes) = migration(dump).unwrap();
        assert_eq!(
            sql,
            "-- The schema of the database when its admin application was generated.\n\
             --\n-- PostgreSQL database dump\n--\n\n\nSET statement_timeout = 0;\n\n\
             --\n-- Name: film; Type: TABLE; Schema: public; Owner: -\n--\n\nCREATE TABLE public.film ();\n\n\n\
             --\n-- Name: actor; Type: TABLE; Schema: public; Owner: -\n--\n\nCREATE TABLE public.actor ();\n\n\n\
             --\n-- PostgreSQL database dump complete\n--\n\nRESET ALL;\n"
        );
        assert_eq!(
            notes,
            ["USER MAPPING ana SERVER far: left out of the baseline, it may hold a password"]
        );
        let part = &dump[..dump.find("-- Name: actor").unwrap()];
        assert!(migration(part).is_err(), "its end is missing");
    }
}
