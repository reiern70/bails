//! The tables of the generated MCP server (#979): its `src/mcp/tables.rs`, what its fixed `src/mcp.rs` works on.

use std::fmt::Write as _;

use super::{Page, lit};
use crate::model::{Column, Engine};
use crate::names::{Scope, words};
use crate::plan::{Note, SchemaPlan};
use crate::types::RustType;

/// The most characters of the end of a tool's name: with its verb and the name of the server an agent's program puts
/// before it, it stays within the 64 some take.
const MAX_TOOL: usize = 36;

/// What the name of a column that holds a secret has in it.
const SECRETS: [&str; 14] = [
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "passhash",
    "passkey",
    "secret",
    "token",
    "credential",
    // In Spanish, German and French.
    "contrasen",
    "credencial",
    "passwort",
    "kennwort",
    "motdepasse",
];

/// The words of which the name of a column that holds a secret has one.
const SECRET_WORDS: [&str; 18] = [
    "pass", "pwd", "pswd", "pw", "mdp", "pin", "salt", "pepper", "hash", "otp", "totp", "hotp", "mfa", "jwt", "bearer",
    "sessid", "cvv", "cvc",
];

/// The words that before `key` name a secret, apart or in one word.
const SECRET_KEYS: [&str; 12] = [
    "api",
    "private",
    "access",
    "encryption",
    "signing",
    "auth",
    "session",
    "master",
    "shared",
    "ssh",
    "webhook",
    "recovery",
];

/// The words that before `code` or `codes` name a secret that signs somebody in.
const SECRET_CODES: [&str; 6] = ["recovery", "backup", "security", "verification", "reset", "login"];

/// Whether the column `name` looks like a secret, which no tool gives: rather one too many than one too few. It is a
/// guess by the name; the list the project keeps, in its `src/mcp/tables.rs`, is what counts.
pub(super) fn secret(name: &str) -> bool {
    let words: Vec<String> = words(name).iter().map(|w| w.to_ascii_lowercase()).collect();
    let joined = words.concat();
    SECRETS.iter().any(|s| joined.contains(s))
        // Whose ñ is in no word.
        || name.to_lowercase().contains("contraseñ")
        || words.iter().any(|w| SECRET_WORDS.contains(&w.as_str()))
        || words
            .iter()
            .any(|w| w.strip_suffix("key").is_some_and(|w| SECRET_KEYS.contains(&w)))
        || words.windows(2).any(|w| match w[1].as_str() {
            "key" | "keys" => SECRET_KEYS.contains(&w[0].as_str()),
            "code" | "codes" => SECRET_CODES.contains(&w[0].as_str()),
            _ => false,
        })
}

/// The module of the tables of `schemas`' pages, and what it leaves out.
pub(super) fn tables_rs(schemas: &[(&SchemaPlan, Vec<Page<'_>>)]) -> (String, Vec<Note>) {
    let mut rs = String::from(
        "//! The tables of the MCP server, and their columns but those that look like secrets by their names, which
//! no tool gives. Look it over: what is listed here is what an agent can read, so take out any column that it must not,
//! whatever its name. An update of the project keeps that.

use super::{Column, Kind, Table};

/// The tables the server has tools for.
pub const TABLES: &[Table] = &[
",
    );
    let mut notes = Vec::new();
    let mut tools = Scope::default();
    for (schema, pages) in schemas {
        for page in pages {
            let mut note = |column: &Column| {
                notes.push(Note {
                    schema: schema.schema.clone(),
                    relation: page.relation.name.clone(),
                    column: Some(column.name.clone()),
                    message: "looks like a secret: the MCP server never gives it".to_owned(),
                });
            };
            if let Some(key) = page.key_fields().find(|f| secret(&f.column.name)) {
                note(key.column);
                continue;
            }
            let mut tool = format!("{}_{}", schema.module, page.plan.module);
            tool.truncate(MAX_TOOL);
            let _ = writeln!(
                rs,
                "    Table {{
        tool: {},
        name: {},
        sql: {},
        about: {},
        read_only: {},
        creates: {},
        columns: &[",
                lit(&tools.claim(tool)),
                lit(&page.rights_name()),
                lit(&page.raw_name()),
                lit(page.relation.comment.as_deref().unwrap_or_default()),
                page.read_only,
                !page.read_only && page.unwritable.is_none()
            );
            for (n, f) in page.fields.iter().enumerate() {
                let column = f.column;
                if f.only_shown() {
                    continue;
                }
                if f.secret || secret(&column.name) {
                    note(column);
                    continue;
                }
                let numbered = column.generated_key || column.computed;
                let key = page.key.contains(&n);
                let (schema, name) = (&column.data_type.schema, &column.data_type.name);
                let cast = match page.engine {
                    Engine::Postgres => format!("{}.{}", page.engine.ident(schema), page.engine.ident(name)),
                    // The type says nothing of a date SQLite holds as a number.
                    Engine::MySql | Engine::Sqlite => column
                        .counted
                        .map_or_else(|| name.clone(), |counted| counted.names().1.to_owned()),
                };
                // MySQL tells the key it numbered, and none it gave by a default.
                let default = column.default.is_some() && !(key && page.engine == Engine::MySql);
                let _ = writeln!(
                    rs,
                    "            Column {{
                name: {},
                sql: {},
                cast: {},
                kind: {},
                about: {},
                key: {},
                filled: {},
                required: {},
                written: {},
            }},",
                    lit(&column.name),
                    lit(&page.engine.raw_ident(&column.name)),
                    lit(&cast),
                    kind(&f.mapping.rust, schemas),
                    lit(column.comment.as_deref().unwrap_or_default()),
                    key,
                    column.not_null,
                    column.not_null && !numbered && !default,
                    !page.read_only && !numbered,
                );
            }
            rs.push_str("        ],\n    },\n");
        }
    }
    rs.push_str("];\n");
    (rs, notes)
}

/// The `Kind` of the values of a column read as `rust`.
fn kind(rust: &RustType, schemas: &[(&SchemaPlan, Vec<Page<'_>>)]) -> String {
    let name = match rust {
        RustType::Bool => "Bool",
        whole if whole.is_whole() => "Integer",
        RustType::F32 | RustType::F64 => "Float",
        RustType::Decimal => "Decimal",
        RustType::Text => "Text",
        RustType::Date => "Date",
        RustType::Time | RustType::TimeSpan => "Time",
        RustType::Timestamp => "Timestamp",
        RustType::TimestampTz => "Moment",
        RustType::Uuid => "Uuid",
        RustType::Json => "Json",
        RustType::Enum(schema, name) => {
            let values: Vec<String> = schemas
                .iter()
                .filter(|(s, _)| &s.schema == schema)
                .flat_map(|(s, _)| &s.enums)
                .filter(|e| &e.name == name)
                .flat_map(|e| e.variants.iter().map(|(value, _)| lit(value)))
                .collect();
            return format!("Kind::Enum(&[{}])", values.join(", "));
        }
        _ => unreachable!("a whole number"),
    };
    format!("Kind::{name}")
}

#[cfg(test)]
mod tests {
    use super::secret;

    #[test]
    fn columns_that_look_like_secrets_are_known_by_their_names() {
        for name in [
            "password",
            "PasswordHash",
            "passwordsalt",
            "user_pass",
            "api_key",
            "apiKey",
            "access_token",
            "pin",
            "client_secret",
            "CVV",
            "jwt",
            "session_jwt",
            "passhash",
            "contrasena",
            "contraseña",
            "Kennwort",
            "mot_de_passe",
            "apikey",
            "sshKey",
            "session_key",
            "recovery_codes",
            "mfa_seed",
        ] {
            assert!(secret(name), "{name}");
        }
        for name in [
            "name",
            "passenger",
            "key",
            "film_key",
            "shipping",
            "compass",
            "hashtag",
            "spin",
            "session_id",
            "monkey",
            "postal_code",
            "code",
        ] {
            assert!(!secret(name), "{name}");
        }
    }
}
