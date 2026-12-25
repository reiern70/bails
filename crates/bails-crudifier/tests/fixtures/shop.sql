-- A small film rental shop with what the schema reader must see: enums, domains, serial and identity keys,
-- composite keys, foreign keys between schemas, CHECK and UNIQUE constraints, a partitioned table, views, a table
-- without a primary key, arrays, full text, a computed column, comments and an extension's type.

create extension if not exists citext;

create type mpaa_rating as enum ('G', 'PG', 'PG-13', 'R', 'NC-17');
comment on type mpaa_rating is 'The film''s rating';

create domain year as integer constraint year_check check (value >= 1901 and value <= 2155);

create table language (
    language_id serial primary key,
    name character(20) not null,
    last_update timestamp with time zone not null default now()
);

create table film (
    film_id integer generated always as identity primary key,
    title text not null,
    description text,
    release_year year,
    language_id integer not null references language on update cascade on delete restrict,
    rental_rate numeric(4,2) not null default 4.99 check (rental_rate >= 0),
    length smallint constraint film_length_check check (length > 0),
    rating mpaa_rating default 'G',
    special_features text[],
    fulltext tsvector,
    title_length integer generated always as (char_length(title)) stored,
    constraint film_free check (rental_rate > 0 or title <> 'Free')
);
comment on table film is 'A film the shop rents';
comment on column film.rental_rate is 'What a rental costs';
create index film_fulltext_idx on film using gist (fulltext);

create table actor (
    actor_id serial primary key,
    first_name text not null,
    last_name text not null,
    email citext,
    constraint actor_name_key unique (last_name, first_name)
);
create unique index actor_email_idx on actor (email);
create unique index actor_lower_idx on actor (lower(first_name), lower(last_name));

create table film_actor (
    actor_id integer not null references actor on delete cascade,
    film_id integer not null references film on delete cascade,
    primary key (actor_id, film_id)
);

create schema sales;
comment on schema sales is 'Rentals and payments';

create table sales.rental (
    rental_id bigserial primary key,
    film_id integer not null references public.film,
    rented_at timestamp with time zone not null,
    returned_at timestamp with time zone,
    constraint rental_dates check (returned_at is null or returned_at >= rented_at)
);

create table sales.payment (
    payment_id integer not null,
    rental_id bigint references sales.rental on delete set null,
    amount numeric(5,2) not null,
    paid_at timestamp with time zone not null,
    primary key (paid_at, payment_id)
) partition by range (paid_at);
create table sales.payment_2026 partition of sales.payment
    for values from ('2026-01-01') to ('2027-01-01');
create table sales.payment_2027 partition of sales.payment
    for values from ('2027-01-01') to ('2028-01-01');

create table sales.refund (
    refund_id serial primary key,
    payment_paid_at timestamp with time zone not null,
    payment_id integer not null,
    foreign key (payment_paid_at, payment_id) references sales.payment (paid_at, payment_id)
);

-- Names that need quotes (#910).
create table sales."Note" (
    id integer generated always as identity primary key,
    "Text" text not null,
    "order" integer,
    reference uuid,
    data jsonb
);

-- Keys of one column of a UUID and of an enum (#911).
create table sales.coupon (
    coupon_id uuid primary key default gen_random_uuid(),
    percent smallint not null check (percent between 1 and 100),
    access_token text,
    kind character varying(10) check (kind in ('gift', 'sale'))
);

create table rating_fee (
    rating mpaa_rating primary key,
    fee numeric(4,2) not null
);

-- A photograph no form writes, which every row must have.
create table sales.badge (
    badge_id serial primary key,
    name text not null,
    photo bytea not null,
    valid daterange
);

create table sales.import_log (
    line text,
    read_at timestamp without time zone default now()
);

create view film_list as
    select f.film_id, f.title, l.name as language from film f join language l using (language_id);

create materialized view sales.revenue as
    select date_trunc('month', paid_at) as month, sum(amount) as total from sales.payment group by 1;
