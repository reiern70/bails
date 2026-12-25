//! What the generator writes for a [`Database`]: a module per schema holding its enums and a module per table or
//! view, each name a Rust identifier; and the report of what it could not map.

use serde::{Deserialize, Serialize};

use crate::model::{Database, Relation};
use crate::names::{Scope, camel_case, snake_case};
use crate::types::{Mapping, map, shown};

/// The generated project's layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// A module per schema read, in the schemas' order.
    pub schemas: Vec<SchemaPlan>,
    /// What the generator could not map, for its report.
    pub notes: Vec<Note>,
}

/// A schema's module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaPlan {
    /// The schema.
    pub schema: String,
    /// Its module's name.
    pub module: String,
    /// Its enums, in their order in [`Database::enums`].
    pub enums: Vec<EnumPlan>,
    /// Its tables and views, in their order in [`Database::relations`].
    pub relations: Vec<RelationPlan>,
}

/// An enum, generated in its schema's module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumPlan {
    /// The enum's name in the database.
    pub name: String,
    /// The Rust enum's name.
    pub type_name: String,
    /// Its values and their variants' names, in their order.
    pub variants: Vec<(String, String)>,
}

/// A table's or a view's module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationPlan {
    /// The table's or the view's name.
    pub name: String,
    /// Its module's name.
    pub module: String,
    /// Its record's name.
    pub type_name: String,
    /// Why its rows are only listed, if they are.
    pub read_only: Option<String>,
    /// A field per column, in the columns' order.
    pub fields: Vec<FieldPlan>,
}

/// A column's field of the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldPlan {
    /// The column.
    pub column: String,
    /// The field's name.
    pub ident: String,
    /// How it is read and written, or only shown, or why it is left out of the record.
    pub mapping: Result<Mapping, String>,
}

impl FieldPlan {
    /// Whether a value of it is written: its type has a field.
    fn is_field(&self) -> bool {
        self.mapping.as_ref().is_ok_and(|mapping| mapping.shown.is_none())
    }
}

/// Something the generator left out or made read-only, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// The schema.
    pub schema: String,
    /// The table or view.
    pub relation: String,
    /// The column, when the note is about one.
    pub column: Option<String>,
    /// What and why.
    pub message: String,
}

/// The names the generated project's own modules take at its root.
const ROOT_MODULES: &[&str] = &[
    "main",
    "admin",
    "app",
    "pages",
    "texts",
    "audit",
    "roles",
    "home",
    "json_text",
    "layout",
    "mcp",
    "shown",
    "access",
    "sign_in",
    "views",
];

/// The table of the generated application's audit log, which it creates: not one of the database's own.
pub const AUDIT_LOG: &str = "bails_audit";

/// The table of the views users of the generated application save of its lists, which it creates.
pub const SAVED_VIEWS: &str = "bails_view";

/// Whether `relation` is a table the generated application creates for itself.
pub fn is_own(relation: &Relation) -> bool {
    [AUDIT_LOG, SAVED_VIEWS].contains(&relation.name.as_str())
}

/// The names of the generator's own items and imports in a table's module, and of the prelude, which records and enums
/// do not take.
const RELATION_ITEMS: &[&str] = &[
    "Record",
    "Page",
    "Opened",
    "TABLE",
    "Records",
    "State",
    "Shown",
    "View",
    "Column",
    "ColumnFilter",
    "Columns",
    "Crud",
    "CrudState",
    "TableData",
    "Filters",
    "Identifiable",
    "InRequest",
    "Component",
    "Container",
    "DataPage",
    "InState",
    "Loaded",
    "PageContext",
    "Filtered",
    "SqlCrud",
    "Table",
    "TableRecord",
    "Values",
    "PgPool",
    "PgRow",
    "MySqlPool",
    "MySqlRow",
    "SqlitePool",
    "SqliteRow",
    "FromRow",
    "Row",
    "DatePicker",
    "Dropdown",
    "CheckBox",
    "TextField",
    "Option",
    "Result",
    "String",
    "Vec",
    "Box",
    "Some",
    "None",
    "Ok",
    "Err",
    "Default",
    "Clone",
    "Copy",
    "Debug",
    "PartialEq",
    "Eq",
    "Hash",
    "Send",
    "Sync",
    "Sized",
    "ToString",
    "Iterator",
    "Fn",
];

/// The layout of the project generated from `database`.
pub fn plan(database: &Database) -> Plan {
    let mut schema_modules = Scope::with(ROOT_MODULES.iter().copied());
    let mut notes = Vec::new();
    let schemas = database
        .schemas
        .iter()
        .map(|schema| {
            let module = schema_modules.claim(snake_case(schema));
            let mut modules = Scope::default();
            let mut types = Scope::with(RELATION_ITEMS.iter().copied());
            let enums = database
                .enums
                .iter()
                .filter(|e| &e.schema == schema)
                .map(|e| {
                    let mut variants = Scope::default();
                    EnumPlan {
                        name: e.name.clone(),
                        type_name: types.claim(camel_case(&e.name)),
                        variants: e
                            .labels
                            .iter()
                            .map(|l| (l.clone(), variants.claim(camel_case(l))))
                            .collect(),
                    }
                })
                .collect();
            let relations = database
                .relations
                .iter()
                .filter(|r| &r.schema == schema && !is_own(r))
                .map(|r| relation_plan(r, database, modules.claim(snake_case(&r.name)), &mut types, &mut notes))
                .collect();
            SchemaPlan {
                schema: schema.clone(),
                module,
                enums,
                relations,
            }
        })
        .collect();
    Plan { schemas, notes }
}

fn relation_plan(
    relation: &Relation,
    database: &Database,
    module: String,
    types: &mut Scope,
    notes: &mut Vec<Note>,
) -> RelationPlan {
    let note = |column: Option<&str>, message: String| Note {
        schema: relation.schema.clone(),
        relation: relation.name.clone(),
        column: column.map(str::to_owned),
        message,
    };
    let mut idents = Scope::default();
    let fields: Vec<FieldPlan> = relation
        .columns
        .iter()
        .map(|c| {
            let mapping = map(&c.data_type, database).or_else(|why| {
                let shown = shown(&c.data_type);
                let how = if shown.is_some() {
                    "shown, not written"
                } else {
                    "left out"
                };
                notes.push(note(Some(&c.name), format!("{how}: {why}")));
                shown.ok_or(why)
            });
            FieldPlan {
                column: c.name.clone(),
                ident: idents.claim(snake_case(&c.name)),
                mapping,
            }
        })
        .collect();
    let unmapped_key = relation.primary_key.as_ref().and_then(|key| {
        key.columns
            .iter()
            .find(|k| fields.iter().any(|f| &&f.column == k && !f.is_field()))
    });
    let read_only = if !relation.kind.is_table() {
        Some("a view".to_owned())
    } else if relation.primary_key.is_none() {
        Some("it has no primary key".to_owned())
    } else {
        unmapped_key.map(|k| format!("its key column {k} has no field"))
    };
    if let Some(why) = &read_only
        && relation.kind.is_table()
    {
        notes.push(note(None, format!("listed read-only: {why}")));
    }
    RelationPlan {
        name: relation.name.clone(),
        type_name: types.claim(camel_case(&relation.name)),
        module,
        read_only,
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Column, DataType, Engine, EnumType, Key, RelationKind, TypeKind};
    use crate::types::RustType;

    fn column(name: &str, type_name: &str, kind: TypeKind) -> Column {
        Column {
            name: name.to_owned(),
            data_type: DataType {
                schema: if kind == TypeKind::Base { "pg_catalog" } else { "public" }.to_owned(),
                name: type_name.to_owned(),
                sql: type_name.to_owned(),
                kind,
            },
            not_null: true,
            default: None,
            generated_key: false,
            computed: false,
            comment: None,
            few_values: false,
            counted: None,
        }
    }

    fn relation(name: &str, kind: RelationKind, key: Option<&str>, columns: Vec<Column>) -> Relation {
        Relation {
            schema: "public".to_owned(),
            name: name.to_owned(),
            kind,
            comment: None,
            columns,
            primary_key: key.map(|k| Key {
                name: format!("{name}_pkey"),
                columns: vec![k.to_owned()],
            }),
            uniques: Vec::new(),
            foreign_keys: Vec::new(),
            checks: Vec::new(),
            large: false,
        }
    }

    fn database() -> Database {
        let array = TypeKind::Array(Box::new(DataType {
            schema: "pg_catalog".to_owned(),
            name: "text".to_owned(),
            sql: "text".to_owned(),
            kind: TypeKind::Base,
        }));
        Database {
            engine: Engine::Postgres,
            schemas: vec!["public".to_owned(), "main".to_owned()],
            relations: vec![
                relation(
                    "film",
                    RelationKind::Table,
                    Some("film_id"),
                    vec![
                        column("film_id", "int4", TypeKind::Base),
                        column("type", "text", TypeKind::Base),
                        column("Type", "text", TypeKind::Base),
                        column("rating", "mpaa_rating", TypeKind::Enum),
                        column("features", "text[]", array),
                        column("rate", "numeric", TypeKind::Base),
                    ],
                ),
                relation(
                    "Film",
                    RelationKind::Table,
                    None,
                    vec![column("line", "text", TypeKind::Base)],
                ),
                relation(
                    "tagged",
                    RelationKind::Table,
                    Some("tags"),
                    vec![column("tags", "tsvector", TypeKind::Base)],
                ),
                relation(
                    "film_list",
                    RelationKind::View,
                    None,
                    vec![column("title", "text", TypeKind::Base)],
                ),
            ],
            domains: Vec::new(),
            enums: vec![EnumType {
                schema: "public".to_owned(),
                name: "mpaa_rating".to_owned(),
                labels: ["G", "PG", "PG-13", "PG 13"].map(str::to_owned).to_vec(),
                comment: None,
            }],
        }
    }

    #[test]
    fn it_names_modules_types_and_fields() {
        let plan = plan(&database());
        let modules: Vec<&str> = plan.schemas.iter().map(|s| s.module.as_str()).collect();
        assert_eq!(modules, ["public", "main_2"], "main is the project's own");

        let public = &plan.schemas[0];
        let rating = &public.enums[0];
        assert_eq!(rating.type_name, "MpaaRating");
        let variants: Vec<&str> = rating.variants.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(variants, ["G", "Pg", "Pg13", "Pg13N2"]);

        let names: Vec<(&str, &str)> = public
            .relations
            .iter()
            .map(|r| (r.module.as_str(), r.type_name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("film", "Film"),
                ("film_2", "Film2"),
                ("tagged", "Tagged"),
                ("film_list", "FilmList")
            ]
        );

        let fields: Vec<&str> = public.relations[0].fields.iter().map(|f| f.ident.as_str()).collect();
        assert_eq!(
            fields,
            ["film_id", "the_type", "the_type_2", "rating", "features", "rate"]
        );
    }

    #[test]
    fn it_maps_columns_and_notes_what_it_cannot() {
        let plan = plan(&database());
        let film = &plan.schemas[0].relations[0];
        assert_eq!(film.read_only, None);
        let rust: Vec<Option<RustType>> = film
            .fields
            .iter()
            .map(|f| f.mapping.clone().ok().map(|m| m.rust))
            .collect();
        assert_eq!(
            rust,
            [
                Some(RustType::I32),
                Some(RustType::Text),
                Some(RustType::Text),
                Some(RustType::Enum("public".to_owned(), "mpaa_rating".to_owned())),
                Some(RustType::Text),
                Some(RustType::Decimal)
            ]
        );

        let read_only: Vec<Option<&str>> = plan.schemas[0]
            .relations
            .iter()
            .map(|r| r.read_only.as_deref())
            .collect();
        assert_eq!(
            read_only,
            [
                None,
                Some("it has no primary key"),
                Some("its key column tags has no field"),
                Some("a view")
            ]
        );

        let notes: Vec<(&str, Option<&str>, &str)> = plan
            .notes
            .iter()
            .map(|n| (n.relation.as_str(), n.column.as_deref(), n.message.as_str()))
            .collect();
        assert_eq!(
            notes,
            [
                (
                    "film",
                    Some("features"),
                    "shown, not written: arrays (text[]) have no field yet"
                ),
                ("Film", None, "listed read-only: it has no primary key"),
                ("tagged", Some("tags"), "left out: tsvector has no field yet"),
                ("tagged", None, "listed read-only: its key column tags has no field"),
            ]
        );
    }

    #[test]
    fn it_leaves_out_the_tables_of_the_application_it_wrote() {
        let mut database = database();
        for own in [AUDIT_LOG, SAVED_VIEWS] {
            database.relations.push(relation(
                own,
                RelationKind::Table,
                Some("id"),
                vec![column("id", "int8", TypeKind::Base)],
            ));
        }
        let plan = plan(&database);
        assert!(
            plan.schemas[0]
                .relations
                .iter()
                .all(|r| ![AUDIT_LOG, SAVED_VIEWS].contains(&r.name.as_str())),
            "they are the application's"
        );
    }
}
