//! What the generated code says of its database server: the names of its drivers, and which names its SQL quotes.

use super::RESERVED;
use crate::model::Engine;

/// The words MySQL or MariaDB reserves besides [`RESERVED`].
const RESERVED_MYSQL: &[&str] = &[
    "accessible",
    "add",
    "alter",
    "asensitive",
    "before",
    "between",
    "bigint",
    "blob",
    "by",
    "call",
    "cascade",
    "change",
    "char",
    "character",
    "condition",
    "continue",
    "convert",
    "cube",
    "cume_dist",
    "cursor",
    "database",
    "databases",
    "day_hour",
    "day_microsecond",
    "day_minute",
    "day_second",
    "dec",
    "decimal",
    "declare",
    "delayed",
    "delete",
    "delete_domain_id",
    "dense_rank",
    "describe",
    "deterministic",
    "distinctrow",
    "div",
    "do_domain_ids",
    "double",
    "drop",
    "dual",
    "each",
    "elseif",
    "empty",
    "enclosed",
    "escaped",
    "exists",
    "exit",
    "explain",
    "first_value",
    "float",
    "float4",
    "float8",
    "force",
    "fulltext",
    "function",
    "general",
    "generated",
    "get",
    "grouping",
    "groups",
    "high_priority",
    "hour_microsecond",
    "hour_minute",
    "hour_second",
    "if",
    "ignore",
    "ignore_domain_ids",
    "ignore_server_ids",
    "index",
    "infile",
    "inout",
    "insensitive",
    "insert",
    "int",
    "int1",
    "int2",
    "int3",
    "int4",
    "int8",
    "integer",
    "interval",
    "io_after_gtids",
    "io_before_gtids",
    "iterate",
    "json_table",
    "key",
    "keys",
    "kill",
    "lag",
    "last_value",
    "lead",
    "leave",
    "library",
    "linear",
    "lines",
    "load",
    "lock",
    "long",
    "longblob",
    "longtext",
    "loop",
    "low_priority",
    "manual",
    "master_bind",
    "master_heartbeat_period",
    "master_ssl_verify_server_cert",
    "match",
    "maxvalue",
    "mediumblob",
    "mediumint",
    "mediumtext",
    "middleint",
    "minute_microsecond",
    "minute_second",
    "mod",
    "modifies",
    "no_write_to_binlog",
    "nth_value",
    "ntile",
    "numeric",
    "of",
    "optimize",
    "optimizer_costs",
    "option",
    "optionally",
    "out",
    "outfile",
    "over",
    "page_checksum",
    "parallel",
    "parse_vcol_expr",
    "partition",
    "percent_rank",
    "position",
    "precision",
    "procedure",
    "purge",
    "qualify",
    "range",
    "rank",
    "read",
    "read_write",
    "reads",
    "real",
    "recursive",
    "ref_system_id",
    "regexp",
    "release",
    "rename",
    "repeat",
    "replace",
    "require",
    "resignal",
    "restrict",
    "return",
    "revoke",
    "rlike",
    "row",
    "row_number",
    "rownum",
    "rows",
    "schema",
    "schemas",
    "second_microsecond",
    "sensitive",
    "separator",
    "set",
    "show",
    "signal",
    "slow",
    "smallint",
    "spatial",
    "specific",
    "sql",
    "sql_big_result",
    "sql_calc_found_rows",
    "sql_small_result",
    "sqlexception",
    "sqlstate",
    "sqlwarning",
    "ssl",
    "starting",
    "stats_auto_recalc",
    "stats_persistent",
    "stats_sample_pages",
    "stored",
    "straight_join",
    "system",
    "terminated",
    "tinyblob",
    "tinyint",
    "tinytext",
    "trigger",
    "undo",
    "unlock",
    "unsigned",
    "update",
    "usage",
    "use",
    "utc_date",
    "utc_time",
    "utc_timestamp",
    "values",
    "varbinary",
    "varchar",
    "varcharacter",
    "varying",
    "vector",
    "virtual",
    "while",
    "write",
    "xor",
    "year_month",
    "zerofill",
];

/// The words SQLite reserves, or takes for its own where a name may be, besides [`RESERVED`].
const RESERVED_SQLITE: &[&str] = &[
    "abort",
    "action",
    "add",
    "after",
    "alter",
    "always",
    "attach",
    "autoincrement",
    "before",
    "begin",
    "between",
    "by",
    "cascade",
    "commit",
    "conflict",
    "current",
    "database",
    "delete",
    "detach",
    "drop",
    "each",
    "escape",
    "exclude",
    "exclusive",
    "exists",
    "explain",
    "fail",
    "filter",
    "first",
    "following",
    "generated",
    "glob",
    "groups",
    "if",
    "ignore",
    "immediate",
    "index",
    "indexed",
    "insert",
    "instead",
    "key",
    "last",
    "match",
    "materialized",
    "no",
    "nothing",
    "nulls",
    "of",
    "others",
    "over",
    "partition",
    "plan",
    "pragma",
    "preceding",
    "query",
    "raise",
    "range",
    "recursive",
    "regexp",
    "reindex",
    "release",
    "rename",
    "replace",
    "restrict",
    "rollback",
    "row",
    "rowid",
    "rows",
    "savepoint",
    "set",
    "temp",
    "temporary",
    "ties",
    "transaction",
    "trigger",
    "unbounded",
    "update",
    "vacuum",
    "values",
    "view",
    "virtual",
    "without",
];

impl Engine {
    /// Its name, as the generated code's comments give it.
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Postgres => "PostgreSQL",
            Self::MySql => "MySQL or MariaDB",
            Self::Sqlite => "SQLite",
        }
    }

    /// Its URL, as an example.
    pub(super) fn url(self) -> &'static str {
        match self {
            Self::Postgres => "postgres://user:password@host/name",
            Self::MySql => "mysql://user:password@host/name",
            Self::Sqlite => "sqlite://path/to/file.db",
        }
    }

    /// The module of sqlx of its driver, and the feature of that and of Bails' crates.
    pub(super) fn module(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
            Self::MySql => "mysql",
            Self::Sqlite => "sqlite",
        }
    }

    /// The type of its driver, in `sqlx` and in `bails_sqlx`.
    pub(super) fn driver(self) -> &'static str {
        match self {
            Self::Postgres => "Postgres",
            Self::MySql => "MySql",
            Self::Sqlite => "Sqlite",
        }
    }

    /// The type of its pools.
    pub(super) fn pool(self) -> &'static str {
        match self {
            Self::Postgres => "PgPool",
            Self::MySql => "MySqlPool",
            Self::Sqlite => "SqlitePool",
        }
    }

    /// The type of its rows.
    pub(super) fn row(self) -> &'static str {
        match self {
            Self::Postgres => "PgRow",
            Self::MySql => "MySqlRow",
            Self::Sqlite => "SqliteRow",
        }
    }

    /// `code`, which is written for PostgreSQL and holds nothing of the database, for this server.
    pub(super) fn code(self, code: &str) -> String {
        match self {
            Self::Postgres => code.to_owned(),
            Self::MySql => code
                .replace("sqlx::postgres::", "sqlx::mysql::")
                .replace("sqlx::Postgres", "sqlx::MySql")
                .replace("PgPool", "MySqlPool")
                .replace("PgConnection", "MySqlConnection"),
            Self::Sqlite => code
                .replace("sqlx::postgres::", "sqlx::sqlite::")
                .replace("sqlx::Postgres", "sqlx::Sqlite")
                .replace("PgPool", "SqlitePool")
                .replace("PgConnection", "SqliteConnection"),
        }
    }

    /// Whether `name` can be written unquoted: lower case letters, digits and underscores, not a reserved word; in
    /// SQLite, which takes a name in any case, letters of both.
    pub(super) fn plain(self, name: &str) -> bool {
        if self == Self::Sqlite {
            let lower = name.to_ascii_lowercase();
            return Self::Postgres.plain(&lower) && !RESERVED_SQLITE.contains(&lower.as_str());
        }
        name.len() < 64
            && name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && !RESERVED.contains(&name)
            && !(self == Self::MySql && RESERVED_MYSQL.contains(&name))
    }

    /// `name` as an SQL identifier, in double quotes unless [`plain`](Self::plain): `bails-sqlx` writes them as each
    /// database does.
    pub(super) fn ident(self, name: &str) -> String {
        if self.plain(name) {
            name.to_owned()
        } else {
            format!("\"{}\"", name.replace('"', "\"\""))
        }
    }

    /// `name` as an SQL identifier, as the server itself reads it.
    pub(super) fn raw_ident(self, name: &str) -> String {
        match self {
            Self::MySql if !self.plain(name) => format!("`{}`", name.replace('`', "``")),
            _ => self.ident(name),
        }
    }
}
