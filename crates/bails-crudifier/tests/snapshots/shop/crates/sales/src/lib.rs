//! The pages of tables of the schema "sales".

/// The page of each table.
pub mod sales {
    pub mod note;
    pub mod badge;
    pub mod coupon;
    pub mod import_log;
    pub mod payment;
    pub mod refund;
    pub mod rental;
    pub mod revenue;
}

/// `app` with the pages, and their records in the database of `pool`.
pub fn mount(app: bails::AppBuilder, pool: &sqlx::PgPool) -> bails::AppBuilder {
    app
        .mount::<sales::note::Page>("/sales/note")
        .extension(sales::note::records(pool.clone()))
        .mount::<sales::badge::Page>("/sales/badge")
        .extension(sales::badge::records(pool.clone()))
        .mount::<sales::coupon::Page>("/sales/coupon")
        .extension(sales::coupon::records(pool.clone()))
        .mount::<sales::import_log::Page>("/sales/import_log")
        .extension(sales::import_log::records(pool.clone()))
        .mount::<sales::payment::Page>("/sales/payment")
        .extension(sales::payment::records(pool.clone()))
        .mount::<sales::refund::Page>("/sales/refund")
        .extension(sales::refund::records(pool.clone()))
        .mount::<sales::rental::Page>("/sales/rental")
        .extension(sales::rental::records(pool.clone()))
        .mount::<sales::rental::by_film_id::Page>("/sales/rental/film_id")
        .extension(sales::rental::by_film_id::records(pool.clone()))
        .mount::<sales::revenue::Page>("/sales/revenue")
        .extension(sales::revenue::records(pool.clone()))
}

/// The pages that those of other tables open, by their routes, of a row by its key as text.
pub const PAGES: &[(&str, shop_admin_shared::pages::Open)] = &[
    ("/sales/note", |cx, key| cx.redirect::<sales::note::Page>(sales::note::Opened::of(&key))),
    ("/sales/badge", |cx, key| cx.redirect::<sales::badge::Page>(sales::badge::Opened::of(&key))),
    ("/sales/coupon", |cx, key| cx.redirect::<sales::coupon::Page>(sales::coupon::Opened::of(&key))),
    ("/sales/payment", |cx, key| cx.redirect::<sales::payment::Page>(sales::payment::Opened::of(&key))),
    ("/sales/refund", |cx, key| cx.redirect::<sales::refund::Page>(sales::refund::Opened::of(&key))),
    ("/sales/rental", |cx, key| cx.redirect::<sales::rental::Page>(sales::rental::Opened::of(&key))),
    ("/sales/rental/film_id", |cx, key| cx.redirect::<sales::rental::by_film_id::Page>(sales::rental::by_film_id::Opened::of(&key))),
];
