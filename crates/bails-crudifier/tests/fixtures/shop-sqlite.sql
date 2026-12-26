-- The small film rental shop of `shop.sql` for SQLite, with what the reader of its schema must see: columns of the types
-- it declares and of none, checks, keys that are numbered, given and of several columns, foreign keys that name no column
-- or in another case, unique indexes, some partial or of an expression, computed columns, a strict table and one without
-- row numbers, a virtual table, views, one of a table that is gone, tables without a key, and names that need quotes.

create table language (
    language_id integer primary key,
    name char(20) not null,
    last_update timestamp not null default current_timestamp
);

create table Film (
    FilmId integer primary key autoincrement,
    Title nvarchar(128) not null,
    description text,
    release_year smallint,
    language_id integer not null constraint film_language references LANGUAGE on update cascade on delete restrict,
    rental_rate numeric(4,2) not null default 4.99,
    length int constraint film_length check (length > 0),
    poster blob,
    in_stock boolean not null default 1,
    dubbed tinyint(1),
    score double precision,
    shown_at time,
    title_length int generated always as (length(Title)) stored,
    constraint film_rate check (rental_rate >= 0 and "Title" <> ')') -- not a check (of this)
);
create unique index film_lower on Film (lower(Title));
create index film_language_index on Film (language_id);

create table actor (
    actor_id integer not null,
    first_name varchar(45) not null,
    last_name varchar(45) not null,
    email string,
    primary key (actor_id),
    unique (last_name, first_name)
);
create unique index actor_email on actor (email);
create unique index actor_some on actor (first_name) where last_name = '';

create table film_actor (
    actor_id int not null references actor (Actor_Id) on delete cascade,
    film_id int not null references film (filmid) on delete cascade,
    primary key (actor_id, film_id)
) without rowid;

create table rental (
    rental_id integer primary key,
    film_id integer not null references film,
    rented_at datetime not null default current_timestamp,
    returned_at timestamptz,
    day date
);

create table shelf (
    code text primary key,
    name text not null
) strict;

create table [Note] (
    id integer primary key,
    "Text" varchar(200) not null,
    "order" int,
    "a""b" varchar(10),
    data json,
    shelf_code text references shelf,
    anything
);

create table coupon (
    coupon_id uuid not null primary key,
    percent smallint not null check (percent between 1 and 100),
    access_token varchar(80)
);

create table shift (
    starts datetime not null primary key,
    name varchar(20) not null,
    ends datetime,
    paid timestamptz,
    day date
);

create table shift_note (
    id integer primary key,
    shift_starts datetime references shift,
    text varchar(80),
    kind text check (kind in ('gift', 'sale'))
);

-- A photograph no form writes, which every row must have.
create table badge (
    badge_id integer primary key,
    name text not null,
    photo blob not null
);

-- Its secrets are written, one of which every row must have, and shown nowhere; when its password was changed is.
create table member (
    member_id integer primary key,
    password_hash text not null,
    name varchar(40) not null,
    api_key varchar(80),
    password_changed_at datetime
);

create table import_log (
    line text,
    loose
);

create virtual table film_text using fts5 (title, body);

create view film_list as
    select f.FilmId, f.Title, l.name as language, f.rental_rate * 2 as twice, f.Title || '!' as loud, f.release_year
    from Film f join language l on l.language_id = f.language_id;

create table gone (id integer primary key);
create view stale as select id from gone;
drop table gone;

create trigger film_title before insert on Film when new.Title = 'refused'
begin
    select raise(abort, 'the shop refuses this title');
end;
