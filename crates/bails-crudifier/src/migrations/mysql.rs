//! The baseline of a MySQL or MariaDB database, as `mysqldump` or `mariadb-dump` writes it.

use std::io;
use std::process::{Command, Output, Stdio};

use sqlx::mysql::MySqlPool;
use url::Url;

use super::{Baseline, COMMENT, decoded};
use crate::model::Engine;

/// What the tools are asked for: no rows, and nothing the server needs more rights for than reading the schema.
const ARGS: [&str; 8] = [
    "--no-data",
    "--routines",
    "--triggers",
    "--events",
    "--skip-lock-tables",
    "--no-tablespaces",
    "--skip-dump-date",
    "--default-character-set=utf8mb4",
];

/// Reads the schema of the database behind `pool`, at `url`.
pub(super) async fn read(pool: &MySqlPool, url: &str) -> Result<Baseline, String> {
    let (version, server, migrated): (String, String, i64) = sqlx::query_as(
        "select cast(date_format(utc_timestamp(), '%Y%m%d%H%i%s') as char), cast(version() as char), \
         (select count(*) from information_schema.tables \
         where table_schema = database() and table_name = '_sqlx_migrations')",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| format!("cannot read the database: {e}"))?;
    if migrated > 0 {
        return Err(super::MIGRATED.to_owned());
    }
    Ok(Baseline {
        engine: Engine::MySql,
        version: version.parse().map_err(|_| "the database tells no time".to_owned())?,
        sql: migration(&dump(url, server.to_ascii_lowercase().contains("mariadb"))?)?,
        notes: Vec::new(),
    })
}

/// The schema of the database at `url`, of a server of MariaDB if `maria`, as its tool writes it.
fn dump(url: &str, maria: bool) -> Result<String, String> {
    let tools: &[&str] = if maria {
        &["mariadb-dump", "mysqldump"]
    } else {
        &["mysqldump"]
    };
    let connection = Connection::of(url)?;
    for tool in tools {
        let version = match Command::new(tool).arg("--version").stdin(Stdio::null()).output() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            version => version.map_err(|e| format!("cannot run {tool}: {e}"))?,
        };
        let maria = String::from_utf8_lossy(&version.stdout).contains("MariaDB");
        let output = connection
            .run(tool, maria)
            .map_err(|e| format!("cannot run {tool}: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "{tool} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        return String::from_utf8(output.stdout).map_err(|_| format!("{tool} wrote no UTF-8"));
    }
    Err(format!("cannot run {}: it is not installed", tools.join(" or ")))
}

/// A connection as the tools take it: its password by the environment, for every user of the machine can read the
/// command line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Connection {
    args: Vec<String>,
    mode: Option<String>,
    password: Option<String>,
    database: String,
}

impl Connection {
    fn of(url: &str) -> Result<Self, String> {
        let url = Url::parse(url).map_err(|e| format!("--from is not a URL: {e}"))?;
        let mut found = Self::default();
        let mut socket = None;
        for (key, value) in url.query_pairs() {
            let value = value.into_owned();
            match &*key {
                "socket" => socket = Some(value),
                "ssl-mode" | "sslmode" => found.mode = Some(value.to_ascii_uppercase().replace('-', "_")),
                "ssl-ca" | "sslca" => found.args.push(format!("--ssl-ca={value}")),
                "ssl-cert" | "sslcert" => found.args.push(format!("--ssl-cert={value}")),
                "ssl-key" | "sslkey" => found.args.push(format!("--ssl-key={value}")),
                _ => {}
            }
        }
        if let Some(socket) = socket {
            found.args.push(format!("--socket={socket}"));
        } else {
            let host = decoded(url.host_str().unwrap_or("localhost"))?;
            found.args.push(format!("--host={}", host.trim_matches(['[', ']'])));
            found.args.push(format!("--port={}", url.port().unwrap_or(3306)));
            found.args.push("--protocol=tcp".to_owned());
        }
        if !url.username().is_empty() {
            found.args.push(format!("--user={}", decoded(url.username())?));
        }
        found.password = url.password().map(decoded).transpose()?;
        found.database = decoded(url.path().trim_start_matches('/'))?;
        let texts = found.args.iter().chain(&found.password).chain([&found.database]);
        if texts.into_iter().any(|text| text.contains('\0')) {
            return Err("--from holds a NUL".to_owned());
        }
        Ok(found)
    }

    /// The argument of the mode of TLS, which the tool of MariaDB, if it is `maria`'s, takes in other words.
    fn tls(&self, maria: bool) -> Vec<String> {
        let Some(mode) = &self.mode else { return Vec::new() };
        let args: &[&str] = match (maria, mode.as_str()) {
            (false, _) => return vec![format!("--ssl-mode={mode}")],
            (true, "DISABLED") => &["--skip-ssl"],
            (true, "REQUIRED") => &["--ssl"],
            (true, "VERIFY_CA" | "VERIFY_IDENTITY") => &["--ssl", "--ssl-verify-server-cert"],
            (true, _) => &[],
        };
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    fn run(&self, tool: &str, maria: bool) -> io::Result<Output> {
        let mut command = Command::new(tool);
        command.args(ARGS).args(&self.args).args(self.tls(maria));
        if !maria {
            command.args(["--set-gtid-purged=OFF", "--column-statistics=0"]);
        }
        if let Some(password) = &self.password {
            command.env("MYSQL_PWD", password);
        }
        command.arg("--").arg(&self.database).stdin(Stdio::null()).output()
    }
}

/// The comment that ends what the tools write: without it, a part is missing, whatever the status they ended with.
const COMPLETE: &str = "\n-- Dump completed";

/// A `dump` as sqlx can run it on a database of any name and by any user: without the commands of the tools' own
/// client, the users that defined its views and routines, the name of the server and the numbers its keys reached.
/// Refused when its end is missing.
fn migration(dump: &str) -> Result<String, String> {
    if !dump.contains(COMPLETE) {
        return Err("the schema was written only in part: try again".to_owned());
    }
    let mut sql = COMMENT.to_owned();
    let mut delimited = false;
    for line in dump.lines() {
        if let Some(delimiter) = line.strip_prefix("DELIMITER ") {
            delimited = delimiter.trim() == ";;";
            continue;
        }
        if line.starts_with("-- Host: ") || line.contains("enable the sandbox mode") {
            continue;
        }
        let line = match line.strip_suffix(";;") {
            Some(statement) if delimited => format!("{statement};"),
            _ => line.to_owned(),
        };
        sql.push_str(&portable(line));
        sql.push('\n');
    }
    Ok(sql)
}

/// A line of a dump without what is of its server or its database alone.
fn portable(line: String) -> String {
    let definer = [
        "CREATE DEFINER=",
        "/*!50013 DEFINER=",
        "/*!50003 CREATE*/ /*!50017 DEFINER=",
        "/*!50106 CREATE*/ /*!50117 DEFINER=",
    ]
    .iter()
    .find(|start| line.starts_with(**start));
    if let Some(start) = definer {
        let start = start.len() - "DEFINER=".len();
        let user = start + "DEFINER=".len();
        // `user`@`host`, each quoted.
        let end = quoted(&line[user..])
            .and_then(|at| Some(at + 1 + quoted(line[user + at..].strip_prefix('@')?)?))
            .map(|length| user + length);
        if let Some(end) = end {
            return format!("{}{}", &line[..start], line[end..].trim_start());
        }
    }
    if let Some(rest) = line.strip_prefix("ALTER DATABASE ")
        && let Some(end) = quoted(rest)
    {
        return format!("ALTER DATABASE{}", &rest[end..]);
    }
    if line.starts_with(") ENGINE=")
        && let Some((before, after)) = line.split_once(" AUTO_INCREMENT=")
    {
        return format!("{before}{}", after.trim_start_matches(|c: char| c.is_ascii_digit()));
    }
    line
}

/// The length of the name in backticks that `text` starts with.
fn quoted(text: &str) -> Option<usize> {
    let mut chars = text.strip_prefix('`')?.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == '`' && chars.next_if(|(_, next)| *next == '`').is_none() {
            return Some(at + 2);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_goes_by_the_environment() {
        let found = Connection::of("mysql://ana:p%40ss@db.example/my%20shop?ssl-mode=required").unwrap();
        assert_eq!(
            found.args,
            ["--host=db.example", "--port=3306", "--protocol=tcp", "--user=ana"]
        );
        assert_eq!(found.password.as_deref(), Some("p@ss"));
        assert_eq!(found.database, "my shop");
        assert_eq!(found.tls(false), ["--ssl-mode=REQUIRED"]);
        assert_eq!(found.tls(true), ["--ssl"]);
        let socket = Connection::of("mysql://ana@localhost/shop?socket=/run/mysqld.sock").unwrap();
        assert_eq!(socket.args, ["--socket=/run/mysqld.sock", "--user=ana"]);
        assert!(Connection::of("mysql://h/a%00b").is_err());
    }

    #[test]
    fn a_dump_becomes_a_migration_of_no_server() {
        let dump = "/*!999999\\- enable the sandbox mode */ \n-- MySQL dump 10.13\n--\n\
                    -- Host: db.example    Database: shop\n\
                    CREATE TABLE `film` (\n  `id` int NOT NULL AUTO_INCREMENT\n\
                    ) ENGINE=InnoDB AUTO_INCREMENT=201 DEFAULT CHARSET=utf8mb4;\n\
                    DELIMITER ;;\n\
                    /*!50003 CREATE*/ /*!50017 DEFINER=`ro``ot`@`%`*/ /*!50003 TRIGGER `t` BEFORE INSERT ON `film` \
                    FOR EACH ROW BEGIN\n  SET @a = 1;\nEND */;;\n\
                    DELIMITER ;\n\
                    ALTER DATABASE `shop` CHARACTER SET latin1 COLLATE latin1_swedish_ci ;\n\
                    /*!50013 DEFINER=`root`@`localhost` SQL SECURITY DEFINER */\n\
                    -- Dump completed\n";
        assert_eq!(
            migration(dump).unwrap(),
            "-- The schema of the database when its admin application was generated.\n\
             -- MySQL dump 10.13\n--\n\
             CREATE TABLE `film` (\n  `id` int NOT NULL AUTO_INCREMENT\n\
             ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\
             /*!50003 CREATE*/ /*!50017 */ /*!50003 TRIGGER `t` BEFORE INSERT ON `film` \
             FOR EACH ROW BEGIN\n  SET @a = 1;\nEND */;\n\
             ALTER DATABASE CHARACTER SET latin1 COLLATE latin1_swedish_ci ;\n\
             /*!50013 SQL SECURITY DEFINER */\n\
             -- Dump completed\n"
        );
        assert!(migration(&dump[..dump.find("-- Dump").unwrap()]).is_err());
    }
}
