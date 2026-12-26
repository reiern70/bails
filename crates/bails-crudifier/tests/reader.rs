//! The schema reader (#864) on a small rental shop's database (`fixtures/shop.sql`), in PostgreSQL as
//! `BAILS_CRUDIFIER_PG_URL` names it, or in Docker with the feature `containers`.

use bails_crudifier::model::{Action, RelationKind, TypeKind};
use bails_crudifier::reader::ReadError;
use bails_crudifier::{Database, ReadOptions, read_schema};

mod common;

use common::{read, shop};

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_reads_the_tables_and_views_of_every_schema_but_partitions() {
    let (database, _pool, _container) = read("crudifier_relations").await;

    assert_eq!(database.schemas, ["public", "sales"]);
    let names: Vec<(&str, &str, RelationKind)> = database
        .relations
        .iter()
        .map(|r| (r.schema.as_str(), r.name.as_str(), r.kind))
        .collect();
    assert_eq!(
        names,
        [
            ("public", "actor", RelationKind::Table),
            ("public", "film", RelationKind::Table),
            ("public", "film_actor", RelationKind::Table),
            ("public", "film_list", RelationKind::View),
            ("public", "language", RelationKind::Table),
            ("public", "rating_fee", RelationKind::Table),
            ("sales", "Note", RelationKind::Table),
            ("sales", "badge", RelationKind::Table),
            ("sales", "coupon", RelationKind::Table),
            ("sales", "import_log", RelationKind::Table),
            ("sales", "payment", RelationKind::PartitionedTable),
            ("sales", "refund", RelationKind::Table),
            ("sales", "rental", RelationKind::Table),
            ("sales", "revenue", RelationKind::MaterializedView),
        ]
    );
    let film = database.relation("public", "film").unwrap();
    assert_eq!(film.comment.as_deref(), Some("A film the shop rents"));
    assert!(!film.read_only());
    assert!(
        database.relation("sales", "import_log").unwrap().read_only(),
        "no primary key"
    );
    assert!(database.relation("public", "film_list").unwrap().read_only(), "a view");
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_reads_columns_with_their_types_defaults_and_comments() {
    let (database, _pool, _container) = read("crudifier_columns").await;
    let film = database.relation("public", "film").unwrap();
    let names: Vec<&str> = film.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "film_id",
            "title",
            "description",
            "release_year",
            "language_id",
            "rental_rate",
            "length",
            "rating",
            "special_features",
            "fulltext",
            "title_length"
        ]
    );

    let id = film.column("film_id").unwrap();
    assert!(id.generated_key && id.not_null && !id.computed);
    assert_eq!(
        (id.data_type.name.as_str(), id.data_type.kind.clone()),
        ("int4", TypeKind::Base)
    );

    let rate = film.column("rental_rate").unwrap();
    assert_eq!(rate.data_type.sql, "numeric(4,2)");
    assert_eq!(rate.default.as_deref(), Some("4.99"));
    assert_eq!(rate.comment.as_deref(), Some("What a rental costs"));
    assert!(!rate.generated_key);

    let year = film.column("release_year").unwrap();
    assert_eq!(
        (year.data_type.schema.as_str(), year.data_type.name.as_str()),
        ("public", "year")
    );
    assert!(matches!(year.data_type.kind, TypeKind::Domain(_)));
    assert_eq!(year.data_type.base().name, "int4");
    assert!(!year.not_null);

    let rating = film.column("rating").unwrap();
    assert_eq!(rating.data_type.kind, TypeKind::Enum);
    assert_eq!(rating.default.as_deref(), Some("'G'::mpaa_rating"));

    let features = film.column("special_features").unwrap();
    assert_eq!(features.data_type.sql, "text[]");
    match &features.data_type.kind {
        TypeKind::Array(element) => assert_eq!((element.name.as_str(), element.sql.as_str()), ("text", "text")),
        other => panic!("an array, not {other:?}"),
    }
    assert_eq!(film.column("fulltext").unwrap().data_type.name, "tsvector");
    assert!(film.column("title_length").unwrap().computed);

    let language = database.relation("public", "language").unwrap();
    let serial = language.column("language_id").unwrap();
    assert!(serial.generated_key);
    assert_eq!(language.column("name").unwrap().data_type.sql, "character(20)");

    let email = database.relation("public", "actor").unwrap().column("email").unwrap();
    assert_eq!(
        (email.data_type.name.as_str(), email.data_type.kind.clone()),
        ("citext", TypeKind::Base)
    );

    let view = database.relation("public", "film_list").unwrap();
    assert_eq!(view.columns.len(), 3);
    assert!(view.columns.iter().all(|c| !c.not_null));
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_reads_keys_and_constraints() {
    let (database, _pool, _container) = read("crudifier_keys").await;

    let film_actor = database.relation("public", "film_actor").unwrap();
    assert_eq!(
        film_actor.primary_key.as_ref().unwrap().columns,
        ["actor_id", "film_id"]
    );
    assert_eq!(film_actor.foreign_keys.len(), 2);
    assert!(film_actor.foreign_keys.iter().all(|k| k.on_delete == Action::Cascade));

    let film = database.relation("public", "film").unwrap();
    let language = &film.foreign_keys[0];
    assert_eq!(language.columns, ["language_id"]);
    assert_eq!(
        (language.target_schema.as_str(), language.target_table.as_str()),
        ("public", "language")
    );
    assert_eq!(language.target_columns, ["language_id"]);
    assert_eq!(
        (language.on_delete, language.on_update),
        (Action::Restrict, Action::Cascade)
    );
    let checks: Vec<(&str, &[String])> = film
        .checks
        .iter()
        .map(|c| (c.name.as_str(), c.columns.as_slice()))
        .collect();
    assert_eq!(
        checks,
        [
            ("film_free", &["title".to_owned(), "rental_rate".to_owned()][..]),
            ("film_length_check", &["length".to_owned()][..]),
            ("film_rental_rate_check", &["rental_rate".to_owned()][..])
        ]
    );
    assert_eq!(film.checks[2].definition, "CHECK ((rental_rate >= (0)::numeric))");

    let [year] = database.domains.as_slice() else {
        panic!("{:?}", database.domains)
    };
    assert_eq!(
        (year.name.as_str(), year.checks[0].name.as_str()),
        ("year", "year_check")
    );

    let actor = database.relation("public", "actor").unwrap();
    let uniques: Vec<(&str, &[String])> = actor
        .uniques
        .iter()
        .map(|k| (k.name.as_str(), k.columns.as_slice()))
        .collect();
    assert_eq!(
        uniques,
        [
            ("actor_email_idx", &["email".to_owned()][..]),
            ("actor_name_key", &["last_name".to_owned(), "first_name".to_owned()][..])
        ],
        "an index on expressions is no unique key of columns"
    );

    let payment = database.relation("sales", "payment").unwrap();
    assert_eq!(payment.primary_key.as_ref().unwrap().columns, ["paid_at", "payment_id"]);
    assert_eq!(payment.foreign_keys[0].on_delete, Action::SetNull);

    let refund = database.relation("sales", "refund").unwrap();
    assert_eq!(
        refund.foreign_keys.len(),
        1,
        "one key to the partitioned table, none to its partitions"
    );
    let key = &refund.foreign_keys[0];
    assert_eq!(key.columns, ["payment_paid_at", "payment_id"]);
    assert_eq!(
        (key.target_schema.as_str(), key.target_table.as_str()),
        ("sales", "payment")
    );
    assert_eq!(key.target_columns, ["paid_at", "payment_id"]);

    let rental = database.relation("sales", "rental").unwrap();
    assert_eq!(rental.checks[0].columns, ["rented_at", "returned_at"]);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_reads_enums_and_keeps_them_in_json() {
    let (database, _pool, _container) = read("crudifier_enums").await;
    assert_eq!(database.enums.len(), 1, "the extension's types are its own");
    let rating = database.enum_type("public", "mpaa_rating").unwrap();
    assert_eq!(rating.labels, ["G", "PG", "PG-13", "R", "NC-17"]);
    assert_eq!(rating.comment.as_deref(), Some("The film's rating"));

    let json = serde_json::to_string_pretty(&database).unwrap();
    assert_eq!(serde_json::from_str::<Database>(&json).unwrap(), database);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_reads_only_the_schemas_asked_for() {
    let (pool, _container) = shop("crudifier_options").await;
    let options = ReadOptions {
        schemas: vec!["sales".to_owned()],
    };
    let database = read_schema(&pool, &options).await.unwrap();
    assert_eq!(database.schemas, ["sales"]);
    assert!(database.relations.iter().all(|r| r.schema == "sales"));
    assert!(database.enums.is_empty());
    let rental = database.relation("sales", "rental").unwrap();
    assert_eq!(
        rental.foreign_keys[0].target_table, "film",
        "a key may point out of the schemas read"
    );

    let options = ReadOptions {
        schemas: vec!["sales".to_owned(), "nowhere".to_owned()],
    };
    match read_schema(&pool, &options).await {
        Err(ReadError::NoSuchSchema(name)) => assert_eq!(name, "nowhere"),
        other => panic!("no schema nowhere, not {other:?}"),
    }
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_plans_the_shop() {
    let (database, _pool, _container) = read("crudifier_plan").await;
    let plan = bails_crudifier::plan(&database);
    let notes: Vec<String> = plan
        .notes
        .iter()
        .map(|n| {
            format!(
                "{}.{}{}: {}",
                n.schema,
                n.relation,
                n.column.as_ref().map(|c| format!(".{c}")).unwrap_or_default(),
                n.message
            )
        })
        .collect();
    assert_eq!(
        notes,
        [
            "public.film.special_features: shown, not written: arrays (text[]) have no field yet",
            "public.film.fulltext: left out: tsvector has no field yet",
            "sales.badge.photo: shown, not written: bytea has no field yet",
            "sales.badge.valid: shown, not written: ranges (daterange) have no field yet",
            "sales.import_log: listed read-only: it has no primary key",
        ]
    );
    let film = &plan.schemas[0].relations[1];
    assert_eq!((film.module.as_str(), film.type_name.as_str()), ("film", "Film"));
    let year = film.fields.iter().find(|f| f.column == "release_year").unwrap();
    assert_eq!(
        year.mapping.as_ref().unwrap().rust,
        bails_crudifier::types::RustType::I32,
        "a domain maps as its base"
    );
    let email = plan.schemas[0].relations[0]
        .fields
        .iter()
        .find(|f| f.column == "email")
        .unwrap();
    assert_eq!(email.mapping.as_ref().unwrap().cast.as_deref(), Some("text"));
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_tells_large_tables_and_columns_of_few_values_by_the_statistics() {
    let (pool, _container) = common::shop("crudifier_statistics").await;
    sqlx::raw_sql(
        "insert into language (name) values ('English');
         insert into film (title, description, language_id)
             select 'Film ' || n, (array['Drama', 'Comedy'])[1 + n % 2], 1 from generate_series(1, 2000) n;
         analyze;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let database = bails_crudifier::read_schema(&pool, &bails_crudifier::ReadOptions::default())
        .await
        .unwrap();
    let film = database.relation("public", "film").unwrap();
    assert!(film.large);
    assert!(film.column("description").unwrap().few_values);
    assert!(!film.column("title").unwrap().few_values);
    assert!(!database.relation("public", "language").unwrap().large);
}

#[tokio::test]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL, or the feature containers"]
async fn it_reads_the_same_types_whatever_the_search_path_of_the_connection() {
    let (url, pool, _container) = common::shop_at("crudifier_search_path").await;
    sqlx::raw_sql(
        "create domain sales.percentage as integer; alter table sales.coupon alter percent type sales.percentage",
    )
    .execute(&pool)
    .await
    .unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let other = sqlx::PgPool::connect_with(options.options([("search_path", "sales,public")]))
        .await
        .unwrap();
    let database = read_schema(&pool, &ReadOptions::default()).await.unwrap();
    assert_eq!(database, read_schema(&other, &ReadOptions::default()).await.unwrap());
    let coupon = database.relation("sales", "coupon").unwrap();
    assert_eq!(coupon.column("percent").unwrap().data_type.sql, "percentage");
}
