//! The Rust type of a column, by its type in the database.

use serde::{Deserialize, Serialize};

use crate::model::{DataType, Database, TypeKind};

/// The schema of MySQL's and MariaDB's own types.
pub(crate) const MYSQL: &str = "mysql";

/// The schema of the types a column of SQLite declares.
pub(crate) const SQLITE: &str = "sqlite";

/// The Rust type a column is read into and written from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "of")]
pub enum RustType {
    /// `bool`.
    Bool,
    /// `i8`, of MySQL's `tinyint`.
    I8,
    /// `u8`, of MySQL's `tinyint unsigned`.
    U8,
    /// `u16`, of MySQL's `smallint unsigned` and `year`.
    U16,
    /// `u32`, of MySQL's `int unsigned`.
    U32,
    /// `u64`, of MySQL's `bigint unsigned`.
    U64,
    /// `i16`, of `smallint`.
    I16,
    /// `i32`, of `integer`.
    I32,
    /// `i64`, of `bigint`.
    I64,
    /// `f32`, of `real`.
    F32,
    /// `f64`, of `double precision`.
    F64,
    /// `rust_decimal::Decimal`, of `numeric`.
    Decimal,
    /// `String`, of the text types.
    Text,
    /// `chrono::NaiveDate`, of `date`.
    Date,
    /// `chrono::NaiveTime`, of `time`.
    Time,
    /// `bails_sqlx::TimeSpan`, of MySQL's `time`, which may be of a day or more, or negative.
    TimeSpan,
    /// `chrono::NaiveDateTime`, of `timestamp`, MySQL's `datetime`.
    Timestamp,
    /// `chrono::DateTime<chrono::Utc>`, of `timestamp with time zone`, MySQL's `timestamp`.
    TimestampTz,
    /// `uuid::Uuid`.
    Uuid,
    /// `serde_json::Value`, of `json` and `jsonb`.
    Json,
    /// The generated enum of an enum of a schema read: its schema and name.
    Enum(String, String),
}

impl RustType {
    /// Whether it is a whole number.
    pub fn is_whole(&self) -> bool {
        matches!(
            self,
            Self::I8 | Self::U8 | Self::I16 | Self::U16 | Self::I32 | Self::U32 | Self::I64 | Self::U64
        )
    }

    /// The type as the generated code writes it, an enum by its `enum_path`.
    pub fn path<'a>(&'a self, enum_path: &'a str) -> &'a str {
        match self {
            Self::Bool => "bool",
            Self::I8 => "i8",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::Decimal => "rust_decimal::Decimal",
            Self::Text => "String",
            Self::Date => "chrono::NaiveDate",
            Self::Time => "chrono::NaiveTime",
            Self::TimeSpan => "bails_sqlx::TimeSpan",
            Self::Timestamp => "chrono::NaiveDateTime",
            Self::TimestampTz => "chrono::DateTime<chrono::Utc>",
            Self::Uuid => "uuid::Uuid",
            Self::Json => "serde_json::Value",
            Self::Enum(..) => enum_path,
        }
    }
}

/// How a column is read and written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mapping {
    /// Its Rust type.
    pub rust: RustType,
    /// The type the column is cast to in SQL to read it, and from to write it, where the driver knows the column's
    /// own type by no Rust type: `text` for `citext`.
    pub cast: Option<String>,
    /// How it is shown, if its type has no field: then it is never written, and its Rust type is that of what is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<Shown>,
}

/// How a column whose type has no field is shown (#1764).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    /// As the text the database writes it as.
    Text,
    /// Its size in bytes.
    Size,
    /// The digits of its bits.
    Bits,
    /// The text of a geometry.
    Geometry,
}

impl Shown {
    /// Its name in `bails_sqlx::records::ShownAs`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Size => "Size",
            Self::Bits => "Bits",
            Self::Geometry => "Geometry",
        }
    }
}

/// The mapping of a column of type `data_type`, which has no field, to show it, unless it is not worth showing: the
/// words of a `tsvector` are those of other columns.
pub fn shown(data_type: &DataType) -> Option<Mapping> {
    let data_type = data_type.base();
    let name = data_type.name.as_str();
    let shown = match data_type.schema.as_str() {
        "pg_catalog" if name == "tsvector" => return None,
        "pg_catalog" if name == "bytea" => Shown::Size,
        MYSQL => match name {
            "tinyblob" | "blob" | "mediumblob" | "longblob" | "binary" | "varbinary" | "vector" => Shown::Size,
            "bit" => Shown::Bits,
            "geometry" | "point" | "linestring" | "polygon" | "multipoint" | "multilinestring" | "multipolygon"
            | "geometrycollection" | "geomcollection" => Shown::Geometry,
            _ => Shown::Text,
        },
        SQLITE if name.contains("blob") => Shown::Size,
        _ => Shown::Text,
    };
    let rust = if shown == Shown::Size {
        RustType::I64
    } else {
        RustType::Text
    };
    Some(Mapping {
        rust,
        cast: None,
        shown: Some(shown),
    })
}

/// The mapping of a column of type `data_type`, or why it has none yet: such a column is only [`shown`].
pub fn map(data_type: &DataType, database: &Database) -> Result<Mapping, String> {
    let data_type = data_type.base();
    let plain = |rust| {
        Ok(Mapping {
            rust,
            cast: None,
            shown: None,
        })
    };
    match &data_type.kind {
        TypeKind::Enum => match database.enum_type(&data_type.schema, &data_type.name) {
            Some(e) => plain(RustType::Enum(e.schema.clone(), e.name.clone())),
            None => Err(format!("the enum {} is of a schema not read", data_type.sql)),
        },
        TypeKind::Array(_) => Err(format!("arrays ({}) have no field yet", data_type.sql)),
        TypeKind::Range => Err(format!("ranges ({}) have no field yet", data_type.sql)),
        TypeKind::Composite => Err(format!("row types ({}) have no field yet", data_type.sql)),
        TypeKind::Domain(_) | TypeKind::Other => Err(format!("{} has no field", data_type.sql)),
        TypeKind::Base => match (data_type.schema.as_str(), data_type.name.as_str()) {
            ("pg_catalog", "bool") => plain(RustType::Bool),
            ("pg_catalog", "int2") => plain(RustType::I16),
            ("pg_catalog", "int4") => plain(RustType::I32),
            ("pg_catalog", "int8") => plain(RustType::I64),
            ("pg_catalog", "float4") => plain(RustType::F32),
            ("pg_catalog", "float8") => plain(RustType::F64),
            ("pg_catalog", "numeric") => plain(RustType::Decimal),
            ("pg_catalog", "text" | "varchar" | "bpchar" | "name") => plain(RustType::Text),
            ("pg_catalog", "date") => plain(RustType::Date),
            ("pg_catalog", "time") => plain(RustType::Time),
            ("pg_catalog", "timestamp") => plain(RustType::Timestamp),
            ("pg_catalog", "timestamptz") => plain(RustType::TimestampTz),
            ("pg_catalog", "uuid") => plain(RustType::Uuid),
            ("pg_catalog", "json" | "jsonb") => plain(RustType::Json),
            (_, "citext") => Ok(Mapping {
                rust: RustType::Text,
                cast: Some("text".to_owned()),
                shown: None,
            }),
            (MYSQL, name) => match mysql(name) {
                Some(rust) => plain(rust),
                None => Err(format!("{} has no field yet", data_type.sql)),
            },
            (SQLITE, name) => match sqlite(name) {
                Some(rust) => plain(rust),
                None if data_type.sql.is_empty() => Err("it declares no type".to_owned()),
                None => Err(format!("{} has no field yet", data_type.sql)),
            },
            _ => Err(format!("{} has no field yet", data_type.sql)),
        },
    }
}

/// The Rust type of MySQL's or MariaDB's type `name`, as the reader names it.
fn mysql(name: &str) -> Option<RustType> {
    Some(match name {
        "bool" => RustType::Bool,
        "tinyint" => RustType::I8,
        "tinyint unsigned" => RustType::U8,
        "smallint" => RustType::I16,
        "smallint unsigned" | "year" => RustType::U16,
        "mediumint" | "int" => RustType::I32,
        "mediumint unsigned" | "int unsigned" => RustType::U32,
        "bigint" => RustType::I64,
        "bigint unsigned" => RustType::U64,
        "float" => RustType::F32,
        "double" => RustType::F64,
        "decimal" => RustType::Decimal,
        // MariaDB sends an uuid as its text.
        "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" | "uuid" => RustType::Text,
        "date" => RustType::Date,
        "time" => RustType::TimeSpan,
        "datetime" => RustType::Timestamp,
        "timestamp" => RustType::TimestampTz,
        "json" => RustType::Json,
        _ => return None,
    })
}

/// The Rust type of a column of SQLite declared as `name`, without its size: SQLite takes any name, and the affinity it
/// gives a column decides where the name does not.
pub(crate) fn sqlite(name: &str) -> Option<RustType> {
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    Some(match name {
        "bool" | "boolean" | "bit" => RustType::Bool,
        "date" => RustType::Date,
        "time" | "time without time zone" => RustType::Time,
        "datetime" | "datetime2" | "smalldatetime" | "timestamp" | "timestamp without time zone" => RustType::Timestamp,
        "timestamptz" | "timestamp with time zone" | "datetimeoffset" => RustType::TimestampTz,
        "json" | "jsonb" => RustType::Json,
        // The reader's name of a column without a type whose rows are only read.
        "untyped" | "string" | "uuid" | "guid" | "uniqueidentifier" => RustType::Text,
        "numeric" | "decimal" | "dec" | "number" | "num" | "money" | "smallmoney" | "currency" => RustType::F64,
        _ if has(&["int"]) => RustType::I64,
        _ if has(&["char", "clob", "text"]) => RustType::Text,
        _ if has(&["blob"]) => return None,
        _ if has(&["real", "floa", "doub"]) => RustType::F64,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_a_column_of_sqlite_declares_decides_its_field() {
        for (name, rust) in [
            ("integer", Some(RustType::I64)),
            ("unsigned big int", Some(RustType::I64)),
            ("nvarchar", Some(RustType::Text)),
            ("double precision", Some(RustType::F64)),
            ("numeric", Some(RustType::F64)),
            ("boolean", Some(RustType::Bool)),
            ("datetime", Some(RustType::Timestamp)),
            ("blob", None),
            ("geometry", None),
            ("any", None),
            ("", None),
        ] {
            assert_eq!(sqlite(name), rust, "{name}");
        }
    }
}
