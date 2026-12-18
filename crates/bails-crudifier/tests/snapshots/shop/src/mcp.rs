//! The MCP server, at `/mcp`: the tables as tools of an agent, over HTTP. The agent sends the token of a role, of the
//! environment variable `BAILS_ADMIN_MCP_TOKENS`, and may do what `admin.toml` lets that role do; it only reads, unless
//! `BAILS_ADMIN_MCP_WRITES` names the writes it may make. Every write is in the audit log, as the pages' are.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use sqlx::postgres::{PgPool, PgRow, Postgres};
use sqlx::{QueryBuilder, Row, Transaction};

use crate::access::{Right, Rights, same};

mod tables;

pub use tables::TABLES;

/// The variable of the environment that names the tokens: `role:token`, several separated by commas.
pub const TOKENS: &str = "BAILS_ADMIN_MCP_TOKENS";

/// The variable of the environment that names the writes agents may make: `create`, `edit` and `delete`, separated by
/// commas; none without it.
pub const WRITES: &str = "BAILS_ADMIN_MCP_WRITES";

/// The fewest characters of a token.
const MIN_TOKEN: usize = 32;

/// The most bytes of a request.
const MAX_REQUEST: usize = 256 * 1024;

/// How many records a list gives unless asked for another number, and the most it gives.
const ROWS: u64 = 20;
const MAX_ROWS: u64 = 100;

/// The most records a list skips.
const MAX_OFFSET: u64 = 1_000_000;

/// The most characters of a value in a list, and in a record read; the rest is cut, and the answer says so.
const MAX_LISTED: usize = 200;
const MAX_READ: usize = 10_000;

/// The most characters of a value written, and of a search.
const MAX_WRITTEN: usize = 10_000;
const MAX_SEARCH: usize = 200;

/// The versions of the protocol the server speaks, the newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// A table the server has tools for.
pub struct Table {
    /// The end of its tools' names.
    pub tool: &'static str,
    /// Its name in `admin.toml`.
    pub name: &'static str,
    /// Its name in SQL.
    pub sql: &'static str,
    /// What it holds, as its comment in the database says.
    pub about: &'static str,
    /// Whether its records are only listed: a view's, or a table's without a key.
    pub read_only: bool,
    /// Its columns, but those that look like secrets.
    pub columns: &'static [Column],
}

/// A column of a [`Table`].
pub struct Column {
    /// Its name.
    pub name: &'static str,
    /// Its name in SQL.
    pub sql: &'static str,
    /// Its type in SQL, without a length.
    pub cast: &'static str,
    /// What its values are.
    pub kind: Kind,
    /// What it holds, as its comment in the database says.
    pub about: &'static str,
    /// Whether it is of the table's key.
    pub key: bool,
    /// Whether it is never null.
    pub filled: bool,
    /// Whether a new record must give it: it is never null, and the database gives it no value.
    pub required: bool,
    /// Whether it is written: not computed or numbered by the database.
    pub written: bool,
}

/// What the values of a [`Column`] are.
pub enum Kind {
    Bool,
    Integer,
    Float,
    /// An exact number, written as text.
    Decimal,
    Text,
    Date,
    Time,
    /// A date and a time without a zone.
    Timestamp,
    /// A moment.
    Moment,
    Uuid,
    Json,
    /// One of these values.
    Enum(&'static [&'static str]),
}

/// The tokens of agents, each of a role.
#[derive(Clone, Default)]
pub struct Tokens(Arc<[(String, String)]>);

impl Tokens {
    /// The tokens `tokens` names as [`TOKENS`] does, of the roles of `rights`.
    ///
    /// # Errors
    ///
    /// When one is not `role:token` of a role of `rights`, is shorter than 32 characters, or is given twice.
    pub fn new(tokens: &str, rights: &Rights) -> Result<Self, String> {
        let mut read: Vec<(String, String)> = Vec::new();
        for pair in tokens.split(',').map(str::trim).filter(|pair| !pair.is_empty()) {
            let Some((role, token)) = pair.split_once(':') else {
                return Err(format!("{TOKENS}: a token is not role:token"));
            };
            if !rights.has_role(role) {
                return Err(format!("{TOKENS}: a role is not in admin.toml"));
            }
            if token.len() < MIN_TOKEN || !token.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(format!(
                    "{TOKENS}: the token of {role} is not {MIN_TOKEN} or more letters, digits and signs"
                ));
            }
            if read.iter().any(|(_, other)| other == token) {
                return Err(format!("{TOKENS}: the token of {role} is given twice"));
            }
            read.push((role.to_owned(), token.to_owned()));
        }
        Ok(Self(read.into()))
    }

    /// The role whose token the request of `headers` bears.
    fn role(&self, headers: &HeaderMap) -> Option<&str> {
        let header = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
        let (scheme, sent) = header.split_once(' ')?;
        if !scheme.eq_ignore_ascii_case("bearer") {
            return None;
        }
        let mut found = None;
        for (role, token) in self.0.iter() {
            if same(token.as_bytes(), sent.trim().as_bytes()) {
                found = Some(role.as_str());
            }
        }
        found
    }
}

/// The writes `writes` names, as [`WRITES`] does.
///
/// # Errors
///
/// When one is not `create`, `edit` or `delete`.
pub fn writes(writes: &str) -> Result<BTreeSet<Right>, String> {
    writes
        .split(',')
        .map(str::trim)
        .filter(|write| !write.is_empty())
        .map(|write| match write {
            "create" => Ok(Right::Create),
            "edit" => Ok(Right::Edit),
            "delete" => Ok(Right::Delete),
            _ => Err(format!("{WRITES}: a write is not create, edit or delete")),
        })
        .collect()
}

/// The server's state.
struct Server {
    pool: PgPool,
    rights: Rights,
    tokens: Tokens,
    writes: BTreeSet<Right>,
    /// The tables changed since the project was written, by `schema.table`: they have no tools.
    changed: Vec<String>,
}

/// The server on the database of `pool`, at `/mcp`: for the agents of `tokens`, with their roles' `rights`, who may
/// make `writes`; the tables `drift` says changed, or gone, get no tools.
pub fn router(
    pool: &PgPool,
    rights: &Rights,
    drift: &[bails_crudifier::drift::Drift],
    tokens: Tokens,
    writes: BTreeSet<Right>,
) -> Router {
    let server = Server {
        pool: pool.clone(),
        rights: rights.clone(),
        tokens,
        writes,
        changed: drift.iter().filter(|d| d.hides_pages()).map(|d| d.table()).collect(),
    };
    Router::new()
        .route("/mcp", axum::routing::post(answer))
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .with_state(Arc::new(server))
}

/// The server with the tokens and the writes the environment names, in [`TOKENS`] and [`WRITES`].
///
/// # Errors
///
/// When they do not read.
pub fn from_env(pool: &PgPool, rights: &Rights, drift: &[bails_crudifier::drift::Drift]) -> Result<Router, String> {
    let variable = |name: &str| std::env::var(name).unwrap_or_default();
    let tokens = Tokens::new(&variable(TOKENS), rights)?;
    Ok(router(pool, rights, drift, tokens, writes(&variable(WRITES))?))
}

/// Why a message has no result: its JSON-RPC code, and what is wrong.
type Refused = (i64, String);

/// Answers a message of an agent.
async fn answer(State(server): State<Arc<Server>>, headers: HeaderMap, body: Bytes) -> Response {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(role) = server.tokens.role(&headers) else {
        return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")]).into_response();
    };
    let version = headers.get("mcp-protocol-version");
    if version.is_some_and(|version| !PROTOCOLS.iter().any(|known| version == known)) {
        return wrong(-32600, "the version of the protocol is not one the server speaks");
    }
    let Ok(message) = serde_json::from_slice::<Value>(&body) else {
        return wrong(-32700, "the message is not JSON");
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return wrong(-32600, "the message is not a request");
    };
    let id = match message.get("id") {
        None => return StatusCode::ACCEPTED.into_response(),
        Some(id) if id.is_string() || id.is_number() => id.clone(),
        Some(_) => return wrong(-32600, "the request's id is not a text or a number"),
    };
    let none = Value::Null;
    let params = message.get("params").unwrap_or(&none);
    let result = match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": server.tools(role) })),
        "tools/call" => server.call(role, params).await,
        _ => Err((-32601, "the server has no such method".to_owned())),
    };
    axum::Json(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    })
    .into_response()
}

/// The answer to what is not a request.
fn wrong(code: i64, message: &str) -> Response {
    let error = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": code, "message": message } });
    (StatusCode::BAD_REQUEST, axum::Json(error)).into_response()
}

/// Whether the request of `headers` comes from no page of another site.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers.get(header::HOST).and_then(|host| host.to_str().ok());
    let origin = origin.to_str().ok().and_then(|origin| origin.split_once("://"));
    matches!((origin, host), (Some((_, origin)), Some(host)) if origin.eq_ignore_ascii_case(host))
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOLS.iter().find(|known| asked == Some(**known)).unwrap_or(&PROTOCOLS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": env!("CARGO_PKG_NAME"), "title": crate::TITLE, "version": env!("CARGO_PKG_VERSION") },
    })
}

/// What a tool does with its table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verb {
    List,
    Read,
    Create,
    Edit,
    Delete,
}

impl Verb {
    const ALL: [Self; 5] = [Self::List, Self::Read, Self::Create, Self::Edit, Self::Delete];

    fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Read => "read",
            Self::Create => "create",
            Self::Edit => "edit",
            Self::Delete => "delete",
        }
    }

    /// The right it needs besides the one to read.
    fn right(self) -> Right {
        match self {
            Self::List | Self::Read => Right::Read,
            Self::Create => Right::Create,
            Self::Edit => Right::Edit,
            Self::Delete => Right::Delete,
        }
    }
}

impl Server {
    /// Whether agents of `role` have the tool that does `verb` with `table`.
    fn allows(&self, role: &str, table: &Table, verb: Verb) -> bool {
        let right = verb.right();
        !self.changed.iter().any(|changed| changed == table.name)
            && self.rights.role_allows(role, table.name, Right::Read)
            && self.rights.role_allows(role, table.name, right)
            && (verb == Verb::List || !table.read_only)
            && (right == Right::Read || self.writes.contains(&right))
    }

    /// The tools of agents of `role`.
    fn tools(&self, role: &str) -> Vec<Value> {
        let mut tools = Vec::new();
        for table in TABLES {
            for verb in Verb::ALL {
                if self.allows(role, table, verb) {
                    tools.push(table.described(verb));
                }
            }
        }
        tools
    }

    /// Calls the tool `params` names, for an agent of `role`.
    async fn call(&self, role: &str, params: &Value) -> Result<Value, Refused> {
        let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
        let tool = name.split_once('_').and_then(|(verb, tool)| {
            let verb = Verb::ALL.into_iter().find(|v| v.name() == verb)?;
            let table = TABLES.iter().find(|table| table.tool == tool)?;
            self.allows(role, table, verb).then_some((verb, table))
        });
        let Some((verb, table)) = tool else {
            return Err((-32602, "there is no such tool".to_owned()));
        };
        let empty = Map::new();
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(arguments)) => arguments,
            Some(_) => return Err((-32602, "the arguments are not an object".to_owned())),
        };
        let done = self.run(role, table, verb, arguments).await;
        let (text, failed) = match done {
            Ok(value) => (value.to_string(), false),
            Err(why) => (why, true),
        };
        Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
    }

    /// Does `verb` with `table`; what it gives, or why it did not, as the agent reads it.
    async fn run(&self, role: &str, table: &Table, verb: Verb, arguments: &Map<String, Value>) -> Result<Value, String> {
        let mut transaction = self.pool.begin().await.map_err(failed)?;
        if verb.right() == Right::Read {
            sqlx::query("set transaction read only")
                .execute(&mut *transaction)
                .await
                .map_err(failed)?;
        }
        sqlx::query("set local statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await
            .map_err(failed)?;
        let given = match verb {
            Verb::List => table.list(&mut transaction, arguments).await?,
            Verb::Read => {
                let mut sql = table.select();
                table.of_key(&mut sql, arguments, |_| false)?;
                let row = sql.build().fetch_optional(&mut *transaction).await.map_err(failed)?;
                read(&row.ok_or(NO_RECORD)?)?
            }
            Verb::Create => {
                let mut sql = table.insert(arguments)?;
                let after = sql.build().fetch_one(&mut *transaction).await.map_err(failed)?;
                log(&mut transaction, role, table, "insert", None, Some(&after)).await?;
                read(&after)?
            }
            Verb::Edit => {
                let before = table.locked(&mut transaction, arguments, |c| c.written && !c.key).await?;
                let mut sql = table.update(arguments)?;
                let after = sql.build().fetch_optional(&mut *transaction).await.map_err(failed)?;
                let after = after.ok_or(NO_RECORD)?;
                log(&mut transaction, role, table, "update", Some(&before), Some(&after)).await?;
                read(&after)?
            }
            Verb::Delete => {
                let before = table.locked(&mut transaction, arguments, |_| false).await?;
                let mut sql = QueryBuilder::new(format!("delete from {} as t", table.sql));
                table.of_key(&mut sql, arguments, |_| false)?;
                let deleted = sql.build().execute(&mut *transaction).await.map_err(failed)?;
                if deleted.rows_affected() != 1 {
                    return Err(NO_RECORD.to_owned());
                }
                log(&mut transaction, role, table, "delete", Some(&before), None).await?;
                json!({ "deleted": true })
            }
        };
        transaction.commit().await.map_err(failed)?;
        Ok(given)
    }
}

const NO_RECORD: &str = "there is no record with that key";

impl Table {
    fn keys(&self) -> impl Iterator<Item = &'static Column> {
        self.columns.iter().filter(|column| column.key)
    }

    /// The tool that does `verb`, as `tools/list` gives it.
    fn described(&self, verb: Verb) -> Value {
        let name = self.name;
        let what = match verb {
            Verb::List => format!(
                "Lists the records of {name}, {ROWS} unless asked for up to {MAX_ROWS}, with values cut at {MAX_LISTED} \
                 characters: those whose texts contain a search, and whose columns are the values of where."
            ),
            Verb::Read => format!("Reads a record of {name} by its key."),
            Verb::Create => format!("Creates a record of {name}."),
            Verb::Edit => format!("Changes the columns given of the record of {name} with that key."),
            Verb::Delete => format!("Deletes the record of {name} with that key."),
        };
        let about = if self.about.is_empty() {
            what
        } else {
            format!("{what} The table: {}", self.about)
        };
        let mut properties = Map::new();
        let mut required = Vec::new();
        match verb {
            Verb::List => {
                let compared: Map<String, Value> = self
                    .columns
                    .iter()
                    .filter(|column| !matches!(column.kind, Kind::Json))
                    .map(|column| (column.name.to_owned(), column.schema(true)))
                    .collect();
                properties.insert("search".to_owned(), json!({ "type": "string", "maxLength": MAX_SEARCH }));
                properties.insert(
                    "where".to_owned(),
                    json!({ "type": "object", "properties": compared, "additionalProperties": false }),
                );
                properties.insert(
                    "limit".to_owned(),
                    json!({ "type": "integer", "minimum": 1, "maximum": MAX_ROWS }),
                );
                properties.insert(
                    "offset".to_owned(),
                    json!({ "type": "integer", "minimum": 0, "maximum": MAX_OFFSET }),
                );
            }
            Verb::Read | Verb::Edit | Verb::Delete => {
                for column in self.columns {
                    if column.key {
                        properties.insert(column.name.to_owned(), column.schema(false));
                        required.push(column.name);
                    } else if verb == Verb::Edit && column.written {
                        properties.insert(column.name.to_owned(), column.schema(!column.filled));
                    }
                }
            }
            Verb::Create => {
                for column in self.columns.iter().filter(|column| column.written) {
                    properties.insert(column.name.to_owned(), column.schema(!column.filled));
                    if column.required {
                        required.push(column.name);
                    }
                }
            }
        }
        json!({
            "name": format!("{}_{}", verb.name(), self.tool),
            "description": about,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
            "annotations": {
                "readOnlyHint": verb.right() == Right::Read,
                "destructiveHint": matches!(verb, Verb::Edit | Verb::Delete),
                "openWorldHint": false,
            },
        })
    }

    /// The columns of a select of the records `t`: each as the agent reads it, `shown`, its values cut after `most`
    /// characters; as the audit log keeps it, `logged`; and its key as the log writes it, `key`.
    fn selected(&self, most: usize) -> String {
        let shown: Vec<String> = self.columns.iter().map(|column| column.shown(most)).collect();
        let logged: Vec<String> = self
            .columns
            .iter()
            .map(|column| format!("t.{0}::text as {0}", column.sql))
            .collect();
        let key: Vec<String> = self
            .keys()
            .map(|column| {
                let text = format!("t.{}::text", column.sql);
                if self.keys().count() > 1 {
                    format!(r"replace(replace({text}, '\', '\\'), ',', '\,')")
                } else {
                    text
                }
            })
            .collect();
        let key = if key.is_empty() { "''".to_owned() } else { key.join(" || ',' || ") };
        format!(
            "(select to_jsonb(r) from (select {}) r) as shown, \
             (select to_jsonb(r) from (select {}) r)::text as logged, {key} as key",
            shown.join(", "),
            logged.join(", ")
        )
    }

    /// The select of the records, before its conditions.
    fn select(&self) -> QueryBuilder<'static, Postgres> {
        QueryBuilder::new(format!("select {} from {} t", self.selected(MAX_READ), self.sql))
    }

    /// Adds to `sql` the condition that keeps the record whose key `arguments` give, which hold nothing else but the
    /// columns `others` takes.
    fn of_key(
        &self,
        sql: &mut QueryBuilder<'static, Postgres>,
        arguments: &Map<String, Value>,
        others: fn(&Column) -> bool,
    ) -> Result<(), String> {
        self.only(arguments, |column| column.key || others(column))?;
        for (n, column) in self.keys().enumerate() {
            let value = arguments
                .get(column.name)
                .ok_or_else(|| format!("{} is missing", column.name))?;
            sql.push(if n == 0 { " where " } else { " and " });
            sql.push(format!("t.{} = ", column.sql));
            column.bind(sql, column.text(value, false)?);
        }
        Ok(())
    }

    /// Refuses `arguments` that are not of the columns `takes` takes.
    fn only(&self, arguments: &Map<String, Value>, takes: impl Fn(&Column) -> bool) -> Result<(), String> {
        for name in arguments.keys() {
            if !self.columns.iter().any(|column| column.name == name && takes(column)) {
                return Err(format!("{:?} is not an argument", name.chars().take(64).collect::<String>()));
            }
        }
        Ok(())
    }

    /// The record whose key `arguments` give, kept as it is until the transaction ends.
    async fn locked(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        arguments: &Map<String, Value>,
        others: fn(&Column) -> bool,
    ) -> Result<PgRow, String> {
        let mut sql = self.select();
        self.of_key(&mut sql, arguments, others)?;
        sql.push(" for update of t");
        let row = sql.build().fetch_optional(&mut **transaction).await.map_err(failed)?;
        row.ok_or_else(|| NO_RECORD.to_owned())
    }

    /// The insert of the record of `arguments`, which gives it.
    fn insert(&self, arguments: &Map<String, Value>) -> Result<QueryBuilder<'static, Postgres>, String> {
        self.only(arguments, |column| column.written)?;
        if let Some(missing) = self
            .columns
            .iter()
            .find(|column| column.required && !arguments.contains_key(column.name))
        {
            return Err(format!("{} is missing", missing.name));
        }
        let mut given = Vec::new();
        for column in self.columns {
            if let Some(value) = arguments.get(column.name) {
                given.push((column, column.text(value, !column.filled)?));
            }
        }
        let mut sql = QueryBuilder::new(format!("with w as (insert into {}", self.sql));
        if given.is_empty() {
            sql.push(" default values");
        } else {
            let names: Vec<&str> = given.iter().map(|(column, _)| column.sql).collect();
            sql.push(format!(" ({}) values (", names.join(", ")));
            for (n, (column, text)) in given.into_iter().enumerate() {
                if n > 0 {
                    sql.push(", ");
                }
                column.bind(&mut sql, text);
            }
            sql.push(")");
        }
        sql.push(format!(" returning *) select {} from w t", self.selected(MAX_READ)));
        Ok(sql)
    }

    /// The update of the record whose key `arguments` give with their other columns, which gives it.
    fn update(&self, arguments: &Map<String, Value>) -> Result<QueryBuilder<'static, Postgres>, String> {
        let mut sql = QueryBuilder::new(format!("with w as (update {} as t set ", self.sql));
        let mut changed = false;
        for column in self.columns.iter().filter(|column| column.written && !column.key) {
            if let Some(value) = arguments.get(column.name) {
                sql.push(if changed { ", " } else { "" });
                sql.push(format!("{} = ", column.sql));
                column.bind(&mut sql, column.text(value, !column.filled)?);
                changed = true;
            }
        }
        if !changed {
            return Err("there is no column to change".to_owned());
        }
        self.of_key(&mut sql, arguments, |column| column.written && !column.key)?;
        sql.push(format!(" returning t.*) select {} from w t", self.selected(MAX_READ)));
        Ok(sql)
    }

    /// The records `arguments` ask for.
    async fn list(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        arguments: &Map<String, Value>,
    ) -> Result<Value, String> {
        if let Some(name) = arguments
            .keys()
            .find(|name| !["search", "where", "limit", "offset"].contains(&name.as_str()))
        {
            return Err(format!("{:?} is not an argument", name.chars().take(64).collect::<String>()));
        }
        let number = |name: &str, default: u64, least: u64, most: u64| match arguments.get(name) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => value
                .as_u64()
                .filter(|n| (least..=most).contains(n))
                .ok_or_else(|| format!("{name} is not a number from {least} to {most}")),
        };
        let limit = number("limit", ROWS, 1, MAX_ROWS)?;
        let offset = number("offset", 0, 0, MAX_OFFSET)?;
        let mut sql = QueryBuilder::new(format!("select {} from {} t where true", self.selected(MAX_LISTED), self.sql));
        match arguments.get("search") {
            None | Some(Value::Null) => {}
            Some(Value::String(search)) if search.chars().count() <= MAX_SEARCH => {
                let pattern = search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                let pattern = format!("%{pattern}%");
                sql.push(" and (false");
                for column in self.columns.iter().filter(|column| matches!(column.kind, Kind::Text)) {
                    sql.push(format!(" or t.{}::text ilike ", column.sql));
                    sql.push_bind(pattern.clone());
                }
                sql.push(")");
            }
            Some(_) => return Err(format!("search is not a text of up to {MAX_SEARCH} characters")),
        }
        match arguments.get("where") {
            None | Some(Value::Null) => {}
            Some(Value::Object(values)) => {
                self.only(values, |column| !matches!(column.kind, Kind::Json))?;
                for column in self.columns {
                    let Some(value) = values.get(column.name) else {
                        continue;
                    };
                    sql.push(format!(" and t.{}", column.sql));
                    match column.text(value, true)? {
                        None => {
                            sql.push(" is null");
                        }
                        text => {
                            sql.push(" = ");
                            column.bind(&mut sql, text);
                        }
                    }
                }
            }
            Some(_) => return Err("where is not an object".to_owned()),
        }
        let keyed = self.keys().next().is_some();
        let order: Vec<String> = self
            .columns
            .iter()
            .filter(|column| column.key || (!keyed && !matches!(column.kind, Kind::Json)))
            .map(|column| format!("t.{}", column.sql))
            .collect();
        if !order.is_empty() {
            sql.push(format!(" order by {}", order.join(", ")));
        }
        sql.push(format!(" limit {} offset {offset}", limit + 1));
        let rows = sql.build().fetch_all(&mut **transaction).await.map_err(failed)?;
        let more = rows.len() as u64 > limit;
        let mut records = Vec::new();
        for row in rows.iter().take(limit as usize) {
            records.push(cut(row, MAX_LISTED)?);
        }
        let mut given = json!({ "records": records });
        if more {
            given["next_offset"] = json!(offset + limit);
        }
        Ok(given)
    }
}

impl Column {
    /// The JSON schema of its values, and of null if `nullable`.
    fn schema(&self, nullable: bool) -> Value {
        let (kind, format) = match self.kind {
            Kind::Bool => ("boolean", None),
            Kind::Integer => ("integer", None),
            Kind::Float => ("number", None),
            Kind::Date => ("string", Some("date")),
            Kind::Time => ("string", Some("time")),
            Kind::Moment => ("string", Some("date-time")),
            Kind::Uuid => ("string", Some("uuid")),
            Kind::Decimal | Kind::Text | Kind::Timestamp | Kind::Enum(_) => ("string", None),
            Kind::Json => ("", None),
        };
        let mut schema = Map::new();
        if !kind.is_empty() {
            let kind = if nullable { json!([kind, "null"]) } else { json!(kind) };
            schema.insert("type".to_owned(), kind);
        }
        if let Some(format) = format {
            schema.insert("format".to_owned(), json!(format));
        }
        if let Kind::Enum(values) = self.kind {
            let mut values: Vec<Value> = values.iter().map(|value| json!(value)).collect();
            if nullable {
                values.push(Value::Null);
            }
            schema.insert("enum".to_owned(), Value::Array(values));
        }
        let hint = match self.kind {
            Kind::Decimal => "An exact number, as text.",
            Kind::Timestamp => "A date and a time, as 2026-12-31T14:30:00.",
            Kind::Json => "A JSON document.",
            _ => "",
        };
        let about = format!("{} {hint}", self.about);
        if !about.trim().is_empty() {
            schema.insert("description".to_owned(), json!(about.trim()));
        }
        Value::Object(schema)
    }

    /// Its value of the record `t`, cut after one character more than `most`, which tells it was.
    fn shown(&self, most: usize) -> String {
        let (sql, most) = (self.sql, most + 1);
        match self.kind {
            Kind::Text => format!("left(t.{sql}::text, {most}) as {sql}"),
            Kind::Decimal => format!("t.{sql}::text as {sql}"),
            Kind::Json => format!(
                "case when length(t.{sql}::text) >= {most} then to_jsonb(left(t.{sql}::text, {most})) \
                 else to_jsonb(t.{sql}) end as {sql}"
            ),
            _ => format!("t.{sql} as {sql}"),
        }
    }

    /// `value`, of an agent, as the text the database reads it from, none for null; refused when it is not of its
    /// kind, is too long, or is null or blank where it may not be.
    fn text(&self, value: &Value, nullable: bool) -> Result<Option<String>, String> {
        if value.is_null() {
            return if nullable { Ok(None) } else { Err(format!("{} is null", self.name)) };
        }
        let fits = match self.kind {
            Kind::Bool => value.is_boolean(),
            Kind::Integer => value.is_i64(),
            Kind::Float => value.is_number(),
            Kind::Decimal => value.is_number() || value.is_string(),
            Kind::Json => true,
            Kind::Enum(values) => value.as_str().is_some_and(|value| values.contains(&value)),
            _ => value.is_string(),
        };
        if !fits {
            return Err(format!("{} is not {}", self.name, self.schema(false)));
        }
        let text = match (&self.kind, value) {
            (Kind::Json, value) => value.to_string(),
            (_, Value::String(text)) => text.clone(),
            (_, value) => value.to_string(),
        };
        if text.chars().count() > MAX_WRITTEN {
            return Err(format!("{} is longer than {MAX_WRITTEN} characters", self.name));
        }
        if self.filled && matches!(self.kind, Kind::Text) && text.trim().is_empty() {
            return Err(format!("{} is blank", self.name));
        }
        Ok(Some(text))
    }

    /// Adds to `sql` the value `text` of the column.
    fn bind(&self, sql: &mut QueryBuilder<'static, Postgres>, text: Option<String>) {
        sql.push("cast(");
        sql.push_bind(text);
        sql.push(format!("::text as {})", self.cast));
    }
}

/// The record of `row`, as a tool gives it.
fn read(row: &PgRow) -> Result<Value, String> {
    cut(row, MAX_READ)
}

/// The record of `row`, its values cut after `most` characters, and the names of those that were.
fn cut(row: &PgRow, most: usize) -> Result<Value, String> {
    let mut record: Value = row.try_get("shown").map_err(failed)?;
    let mut names = Vec::new();
    for (name, value) in record.as_object_mut().into_iter().flatten() {
        if let Value::String(text) = value
            && let Some((at, _)) = text.char_indices().nth(most)
        {
            text.truncate(at);
            names.push(json!(name));
        }
    }
    Ok(if names.is_empty() {
        json!({ "record": record })
    } else {
        json!({ "record": record, "cut": names })
    })
}

/// Writes the change `action` of a record of `table`, from `before` to `after`, by an agent of `role`, into the audit
/// log.
async fn log(
    transaction: &mut Transaction<'_, Postgres>,
    role: &str,
    table: &Table,
    action: &str,
    before: Option<&PgRow>,
    after: Option<&PgRow>,
) -> Result<(), String> {
    let text = |row: Option<&PgRow>, name: &str| -> Result<Option<String>, String> {
        row.map(|row| row.try_get(name)).transpose().map_err(failed)
    };
    sqlx::query(&format!(
        "insert into {} (changed_at, changed_by, changed_table, changed_key, action, before, after) \
         values (cast(current_timestamp as text), $1, $2, $3, $4, $5, $6)",
        crate::audit::LOG
    ))
    .bind(format!("mcp:{role}"))
    .bind(table.sql)
    .bind(text(before.or(after), "key")?)
    .bind(action)
    .bind(text(before, "logged")?)
    .bind(text(after, "logged")?)
    .execute(&mut **transaction)
    .await
    .map_err(failed)?;
    Ok(())
}

/// What an agent is told of `error`: what the database says of its values, and of nothing else.
fn failed(error: sqlx::Error) -> String {
    if let Some(error) = error.as_database_error() {
        match error.code().as_deref() {
            // Wrong values, broken constraints, and what a trigger raises.
            Some(code) if code.starts_with("22") || code.starts_with("23") || code == "P0001" => {
                return error.message().to_owned();
            }
            Some("57014") => return "the database took too long".to_owned(),
            _ => {}
        }
    }
    eprintln!("error: the MCP server: {error}");
    "the database failed".to_owned()
}
