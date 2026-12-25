//! The crates of a generated project (#1512): one of what the pages share, the records of all tables among it; per
//! schema one of its pages, or several when it has many tables; and the application's, which mounts them. The crates of
//! the pages do not need each other, so that a change of a page compiles its crate and the application's alone.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{
    BUILT, DRIFT, JSON_TEXT, KEYS, Page, VISIT, WriteOptions, connect_rs, connect_uses, crudifier_features,
    engine_features, lit, menu_rs, mounts, source, texts_rs, widgets_features,
};
use crate::model::Engine;
use crate::names::Scope;
use crate::plan::{Plan, SchemaPlan};

/// The folder of the crate of what the pages share.
pub(super) const SHARED: &str = "crates/shared/";

/// The layout, from the template of a page.
pub(super) const LAYOUT: &str = "../../../shared/src/layout.html";

/// The most tables whose pages are in one crate: the compiler's memory grows with them.
const MAX_TABLES: usize = 16;

/// The crates of other projects that the generated ones use, but Bails', with their versions and features, of
/// PostgreSQL.
const DEPENDENCIES: [(&str, &str); 10] = [
    ("axum", "\"0.8\""),
    (
        "chrono",
        "{ version = \"0.4\", default-features = false, features = [\"serde\", \"std\"] }",
    ),
    (
        "chrono-tz",
        "{ version = \"0.10\", default-features = false, features = [\"std\"] }",
    ),
    ("rust_decimal", "{ version = \"1\", features = [\"serde-with-str\"] }"),
    ("serde", "{ version = \"1\", features = [\"derive\"] }"),
    ("serde_json", "\"1\""),
    (
        "sqlx",
        "{ version = \"0.9.1\", default-features = false, features = [\"chrono\", \"derive\", \"json\", \"postgres\", \"runtime-tokio\", \"rust_decimal\", \"tls-rustls-ring-native-roots\", \"uuid\"] }",
    ),
    (
        "tokio",
        "{ version = \"1\", features = [\"macros\", \"net\", \"rt-multi-thread\"] }",
    ),
    ("toml", "\"0.8\""),
    ("uuid", "{ version = \"1\", features = [\"serde\"] }"),
];

/// Bails' crates that the generated ones use, with their features, of PostgreSQL.
const BAILS: [(&str, &str); 6] = [
    ("antilia-widgets", ""),
    ("bails", ""),
    ("bails-axum", ""),
    ("bails-crudifier", ""),
    ("bails-sqlx", ", features = [\"chrono\", \"postgres\", \"uuid\"]"),
    ("bails-test", ""),
];

impl WriteOptions {
    /// Names the crate of each table of `plan` that has none yet, unless the project is one crate: one of its schema's
    /// with room for it, else a new one. The others stay where they are, so that an update moves no page.
    pub fn place(&mut self, plan: &Plan) {
        let Some(crates) = &mut self.crates else { return };
        let tables = |schema: &SchemaPlan| -> Vec<String> {
            let names = schema.relations.iter();
            names.map(|r| format!("{}.{}", schema.schema, r.name)).collect()
        };
        let all: Vec<String> = plan.schemas.iter().flat_map(tables).collect();
        crates.retain(|table, _| all.contains(table));
        // No package of the project has the name of one it needs.
        let needed = BAILS.iter().chain(&DEPENDENCIES).filter_map(|(name, _)| {
            let rest = name.strip_prefix(self.name.as_str())?.strip_prefix(['-', '_'])?;
            Some(rest.replace('-', "_"))
        });
        let taken: Vec<String> = needed
            .chain(["shared".to_owned()])
            .chain(crates.values().cloned())
            .collect();
        let mut names = Scope::with(taken);
        for schema in &plan.schemas {
            let tables = tables(schema);
            for table in &tables {
                if crates.contains_key(table) {
                    continue;
                }
                let mut held: BTreeMap<&str, usize> = BTreeMap::new();
                for name in tables.iter().filter_map(|table| crates.get(table)) {
                    *held.entry(name).or_default() += 1;
                }
                let room = held.iter().find(|(_, tables)| **tables < MAX_TABLES);
                let name = match room {
                    Some((name, _)) => (*name).to_owned(),
                    None => names.claim(schema.module.clone()),
                };
                crates.insert(table.clone(), name);
            }
        }
    }
}

/// The crates of a project that is not one crate.
pub(super) struct Crates {
    engine: Engine,
    /// The crate of what the pages share, as Rust names it.
    pub(super) shared: String,
    /// The project's name.
    name: String,
    /// The crate of the pages of each table, by `schema.table`.
    placed: BTreeMap<String, String>,
}

impl Crates {
    /// Those of the project of `plan` written with `options`, or none when it is one crate.
    pub(super) fn of(engine: Engine, plan: &Plan, options: &WriteOptions) -> Option<Self> {
        let mut options = options.clone();
        options.place(plan);
        Some(Self {
            engine,
            shared: rust_name(&package(&options.name, "shared")),
            placed: options.crates?,
            name: options.name,
        })
    }

    /// The name of the crate of `page`.
    fn name(&self, page: &Page<'_>) -> &str {
        &self.placed[&page.rights_name()]
    }

    /// The folder of the crate of `page`.
    pub(super) fn folder(&self, page: &Page<'_>) -> String {
        format!("crates/{}/", self.name(page))
    }

    /// Adds the manifests of the crates and their roots to `files`.
    pub(super) fn write(
        &self,
        options: &WriteOptions,
        plan: &Plan,
        schemas: &[(&SchemaPlan, Vec<Page<'_>>)],
        has_json: bool,
        files: &mut BTreeMap<String, String>,
    ) {
        let mut crates: BTreeMap<&str, (&SchemaPlan, Vec<&Page<'_>>)> = BTreeMap::new();
        for (schema, pages) in schemas {
            for page in pages {
                let of = crates.entry(self.name(page)).or_insert_with(|| (*schema, Vec::new()));
                of.1.push(page);
            }
        }
        let names: Vec<&str> = crates.keys().copied().collect();
        files.insert("Cargo.toml".to_owned(), self.application_toml(options, &names));
        files.insert(
            "src/lib.rs".to_owned(),
            self.application_rs(options, plan, schemas, &names),
        );
        files.insert(format!("{SHARED}Cargo.toml"), self.shared_toml());
        files.insert(
            format!("{SHARED}src/lib.rs"),
            shared_rs(self.engine, options, schemas, has_json),
        );
        files.insert(
            format!("{SHARED}src/pages.rs"),
            include_str!("../fixed/pages.rs").to_owned(),
        );
        for (name, (schema, pages)) in crates {
            files.insert(format!("crates/{name}/Cargo.toml"), self.pages_toml(name));
            files.insert(format!("crates/{name}/src/lib.rs"), pages_rs(schema, &pages));
        }
    }

    /// The manifest of the application's crate and of the workspace of them all.
    fn application_toml(&self, options: &WriteOptions, crates: &[&str]) -> String {
        let mut toml = manifest(&options.name);
        let packages = || {
            ["shared"]
                .iter()
                .chain(crates)
                .map(|name| (package(&self.name, name), *name))
        };
        let mut needs: Vec<String> = [
            "antilia-widgets",
            "bails",
            "bails-axum",
            "bails-crudifier",
            "axum",
            "serde_json",
            "sqlx",
            "tokio",
        ]
        .map(str::to_owned)
        .to_vec();
        if options.mcp && self.engine == Engine::Sqlite {
            needs.push("bails-sqlx".to_owned());
        }
        needs.extend(packages().map(|(package, _)| package));
        for need in needs {
            let _ = writeln!(toml, "{need}.workspace = true");
        }
        toml.push_str(
            "
[dev-dependencies]
bails-test.workspace = true

# The crates of the application: this one, that of what the pages share, and those of the pages, by schema.
[workspace]

[workspace.dependencies]
",
        );
        for (package, name) in packages() {
            let _ = writeln!(toml, "{package} = {{ path = {} }}", lit(&format!("crates/{name}")));
        }
        for (name, features) in BAILS {
            let features = match name {
                "bails-crudifier" => crudifier_features(self.engine),
                "antilia-widgets" => widgets_features(options).to_owned(),
                _ => engine_features(self.engine, features),
            };
            let _ = writeln!(toml, "{name} = {{ {}{features} }}", source(options, name));
        }
        for (name, version) in DEPENDENCIES {
            let _ = writeln!(toml, "{name} = {}", engine_features(self.engine, version));
        }
        toml
    }

    /// The manifest of the crate of what the pages share.
    fn shared_toml(&self) -> String {
        let mut toml = manifest(&package(&self.name, "shared"));
        for need in [
            "antilia-widgets",
            "bails",
            "bails-sqlx",
            "chrono",
            "chrono-tz",
            "rust_decimal",
            "serde",
            "serde_json",
            "sqlx",
            "toml",
            "uuid",
        ] {
            let _ = writeln!(toml, "{need}.workspace = true");
        }
        toml
    }

    /// The manifest of the crate `name` of pages.
    fn pages_toml(&self, name: &str) -> String {
        let mut toml = manifest(&package(&self.name, name));
        for need in [
            &package(&self.name, "shared"),
            "antilia-widgets",
            "bails",
            "bails-sqlx",
            "chrono",
            "rust_decimal",
            "serde",
            "sqlx",
            "uuid",
        ] {
            let _ = writeln!(toml, "{need}.workspace = true");
        }
        toml
    }

    /// The root of the application's crate.
    fn application_rs(
        &self,
        options: &WriteOptions,
        plan: &Plan,
        schemas: &[(&SchemaPlan, Vec<Page<'_>>)],
        crates: &[&str],
    ) -> String {
        let shared = &self.shared;
        let mut rs = format!(
            "//! The admin application of a {} database, generated by bails-crudifier: a page per table, which lists,
//! searches, filters, creates, edits and deletes its rows, to the users whose roles allow it, writing every change
//! into its audit log. The pages are in the crates of their schemas, and what they share in `{shared}`.

use antilia_widgets::{{WidgetTextsExt, WidgetsExt}};
use bails::form::FormTextsExt;
use std::str::FromStr;

{}

pub use {shared}::{{MENU, TABLES, THEME, TITLE, Visit, access, audit, home, layout, pages, shown, sign_in, {}zone}};

",
            self.engine.title(),
            connect_uses(self.engine),
            if options.views { "views, " } else { "" }
        );
        if options.mcp {
            rs.push_str("pub mod mcp;\n\n");
        }
        for (schema, pages) in schemas {
            let _ = writeln!(
                rs,
                "/// The pages of the schema {}, and its enums.\npub mod {} {{",
                lit(&schema.schema),
                schema.module
            );
            let mut of: Vec<&str> = pages.iter().map(|page| self.name(page)).collect();
            of.sort_unstable();
            of.dedup();
            for name in of {
                let _ = writeln!(rs, "    pub use {}::{}::*;", self.rust(name), schema.module);
            }
            let enums: Vec<&str> = schema.enums.iter().map(|e| e.type_name.as_str()).collect();
            if !enums.is_empty() {
                let _ = writeln!(rs, "    pub use {shared}::{}::{{{}}};", schema.module, enums.join(", "));
            }
            rs.push_str("}\n");
        }
        connect_rs(self.engine, plan, &mut rs);
        rs.push_str(&self.engine.code(DRIFT));
        rs.push_str("    let app = bails::App::builder();\n");
        let mut all = Vec::new();
        for name in ["shared"].iter().chain(crates) {
            let _ = writeln!(rs, "    let app = {}::mount(app, pool);", self.rust(name));
        }
        for name in crates {
            all.push(format!("{}::PAGES", self.rust(name)));
        }
        let _ = writeln!(
            rs,
            "    let app = app.extension(pages::Pages::new(&[\n        {},\n    ]));\n    app",
            all.join(",\n        ")
        );
        rs.push_str(BUILT);
        texts_rs(schemas, &mut rs);
        rs
    }

    /// The crate `name` of the project, as Rust names it.
    fn rust(&self, name: &str) -> String {
        rust_name(&package(&self.name, name))
    }
}

/// The package of the crate `name` of the project `project`.
fn package(project: &str, name: &str) -> String {
    format!("{project}-{}", name.replace('_', "-"))
}

/// `package`, as Rust names its crate.
fn rust_name(package: &str) -> String {
    package.replace('-', "_")
}

/// The start of the manifest of `package`, up to its dependencies.
fn manifest(package: &str) -> String {
    format!(
        "[package]\nname = {}\nversion = \"0.1.0\"\nedition = \"2024\"\nrust-version = \"1.94\"\npublish = false\n\n[dependencies]\n",
        lit(package)
    )
}

/// The root of the crate of what the pages share.
fn shared_rs(
    engine: Engine,
    options: &WriteOptions,
    schemas: &[(&SchemaPlan, Vec<Page<'_>>)],
    has_json: bool,
) -> String {
    let mut rs = String::from(
        "//! What the pages of the application share: the records of all tables, how they are read and written, the layout,
//! the access, the audit log, and the pages of no table.

pub mod access;
pub mod audit;
pub mod home;
pub mod layout;
pub mod pages;
pub mod shown;
pub mod sign_in;
",
    );
    if options.views {
        rs.push_str("pub mod views;\n");
    }
    for (schema, _) in schemas {
        let _ = writeln!(rs, "pub mod {};", schema.module);
    }
    rs.push_str(KEYS);
    rs.push_str(&engine.code(
        "
/// `app` with the pages of no table, and what they and the lists keep in the database of `pool`.
pub fn mount(app: bails::AppBuilder, pool: &sqlx::PgPool) -> bails::AppBuilder {
    app.mount::<home::Page>(\"/\")
        .mount::<sign_in::Page>(\"/sign-in\")
        .mount::<audit::Page>(\"/audit\")
        .extension(audit::records(pool.clone()))
",
    ));
    if options.views {
        rs.push_str("        .extension(views::Views::new(pool.clone()))\n");
    }
    rs.push_str("}\n");
    rs.push_str(VISIT);
    menu_rs(options, schemas, &mut rs);
    if has_json {
        rs.push_str(JSON_TEXT);
    }
    rs
}

/// The root of a crate of the pages of `pages`, tables of `schema`.
fn pages_rs(schema: &SchemaPlan, pages: &[&Page<'_>]) -> String {
    let module = &schema.module;
    let mut rs = format!(
        "//! The pages of tables of the schema {}.\n\n/// The page of each table.\npub mod {module} {{\n",
        lit(&schema.schema)
    );
    for page in pages {
        if &page.plan.module == module {
            rs.push_str("    #[allow(clippy::module_inception)]\n");
        }
        let _ = writeln!(rs, "    pub mod {};", page.plan.module);
    }
    rs.push_str(&pages[0].engine.code(
        "}

/// `app` with the pages, and their records in the database of `pool`.
pub fn mount(app: bails::AppBuilder, pool: &sqlx::PgPool) -> bails::AppBuilder {
    app
",
    ));
    mounts(pages.iter().copied(), &mut rs);
    let _ = write!(
        rs,
        "}}

/// The pages that those of other tables open, by their routes, of a row by its key as text.
pub const PAGES: &[(&str, {}::pages::Open)] = &[
",
        pages[0].shared
    );
    for page in pages.iter().filter(|page| !page.read_only) {
        let mut open = |route: String, module: String| {
            let _ = writeln!(
                rs,
                "    ({}, |cx, key| cx.redirect::<{module}::Page>({module}::Opened::of(&key))),",
                lit(&route)
            );
        };
        open(page.path(), page.module());
        for f in page.scoped() {
            open(
                format!("{}/{}", page.path(), f.ident),
                format!("{}::by_{}", page.module(), f.ident),
            );
        }
    }
    rs.push_str("];\n");
    rs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::RelationPlan;

    fn plan(schema: &str, tables: &[String]) -> Plan {
        let relations = tables.iter().map(|name| RelationPlan {
            name: name.clone(),
            module: name.clone(),
            type_name: name.clone(),
            fields: Vec::new(),
            read_only: None,
        });
        Plan {
            schemas: vec![SchemaPlan {
                schema: schema.to_owned(),
                module: schema.to_owned(),
                enums: Vec::new(),
                relations: relations.collect(),
            }],
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_schema_of_many_tables_has_several_crates_and_a_new_table_moves_none() {
        let mut tables: Vec<String> = (0..MAX_TABLES + 3).map(|n| format!("t{n}")).collect();
        let mut options = WriteOptions::default();
        options.place(&plan("sales", &tables));
        let first = options.crates.clone().unwrap();
        assert_eq!(first.values().filter(|name| *name == "sales").count(), MAX_TABLES);
        assert_eq!(first.values().filter(|name| *name == "sales_2").count(), 3);

        tables.remove(1);
        tables.insert(0, "a".to_owned());
        tables.insert(0, "b".to_owned());
        options.place(&plan("sales", &tables));
        let then = options.crates.unwrap();
        assert!(!then.contains_key("sales.t1"));
        assert_eq!(
            (then["sales.b"].as_str(), then["sales.a"].as_str()),
            ("sales", "sales_2")
        );
        for (table, name) in first.iter().filter(|(table, _)| *table != "sales.t1") {
            assert_eq!(&then[table], name);
        }
    }

    #[test]
    fn no_crate_has_the_name_of_another_the_project_needs() {
        let mut options = WriteOptions {
            name: "bails".to_owned(),
            ..WriteOptions::default()
        };
        options.place(&plan("axum", &["t".to_owned()]));
        assert_eq!(options.crates.unwrap()["axum.t"], "axum_2");
        let mut options = WriteOptions::default();
        options.place(&plan("shared", &["t".to_owned()]));
        assert_eq!(options.crates.unwrap()["shared.t"], "shared_2");
    }
}
