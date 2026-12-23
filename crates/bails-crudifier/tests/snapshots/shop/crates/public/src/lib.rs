//! The pages of tables of the schema "public".

/// The page of each table.
pub mod public {
    pub mod actor;
    pub mod film;
    pub mod film_actor;
    pub mod film_list;
    pub mod language;
    pub mod rating_fee;
}

/// `app` with the pages, and their records in the database of `pool`.
pub fn mount(app: bails::AppBuilder, pool: &sqlx::PgPool) -> bails::AppBuilder {
    app
        .mount::<public::actor::Page>("/public/actor")
        .extension(public::actor::records(pool.clone()))
        .mount::<public::film::Page>("/public/film")
        .extension(public::film::records(pool.clone()))
        .mount::<public::film::by_language_id::Page>("/public/film/language_id")
        .extension(public::film::by_language_id::records(pool.clone()))
        .mount::<public::film_actor::Page>("/public/film_actor")
        .extension(public::film_actor::records(pool.clone()))
        .mount::<public::film_list::Page>("/public/film_list")
        .extension(public::film_list::records(pool.clone()))
        .mount::<public::language::Page>("/public/language")
        .extension(public::language::records(pool.clone()))
        .mount::<public::rating_fee::Page>("/public/rating_fee")
        .extension(public::rating_fee::records(pool.clone()))
}

/// The pages that those of other tables open, by their routes, of a row by its key as text.
pub const PAGES: &[(&str, shop_admin_shared::pages::Open)] = &[
    ("/public/actor", |cx, key| cx.redirect::<public::actor::Page>(public::actor::Opened::of(&key))),
    ("/public/film", |cx, key| cx.redirect::<public::film::Page>(public::film::Opened::of(&key))),
    ("/public/film/language_id", |cx, key| cx.redirect::<public::film::by_language_id::Page>(public::film::by_language_id::Opened::of(&key))),
    ("/public/film_actor", |cx, key| cx.redirect::<public::film_actor::Page>(public::film_actor::Opened::of(&key))),
    ("/public/language", |cx, key| cx.redirect::<public::language::Page>(public::language::Opened::of(&key))),
    ("/public/rating_fee", |cx, key| cx.redirect::<public::rating_fee::Page>(public::rating_fee::Opened::of(&key))),
];
