-- The small film rental shop of `shop.sql` for MySQL and MariaDB, with what the reader of their schemas must see: enums
-- and checks of columns, numbers without a sign, keys that are numbered, given and of several columns, foreign keys,
-- unique indexes of whole columns and of parts of them, a partitioned table, a view, tables without a key, columns of
-- types without a field, computed columns, reserved words, and texts of a binary collation.

create table language (
    language_id tinyint unsigned not null auto_increment primary key,
    name char(20) not null,
    last_update timestamp not null default current_timestamp on update current_timestamp
);

create table film (
    film_id smallint unsigned not null auto_increment primary key,
    title varchar(128) not null comment 'As the poster has it',
    description text,
    release_year year,
    language_id tinyint unsigned not null,
    rental_rate decimal(4,2) not null default 4.99,
    length smallint unsigned,
    rating enum('G', 'PG', 'PG-13', 'R', 'NC-17') default 'G',
    special_features set('Trailers', 'Commentaries'),
    poster blob,
    in_stock tinyint(1) not null default 1,
    dubbed bit(1),
    score double,
    weight float,
    copies bigint unsigned,
    stars tinyint,
    shown_at time,
    title_length int generated always as (char_length(title)) stored,
    constraint film_language foreign key (language_id) references language (language_id)
        on update cascade on delete restrict,
    constraint film_rate check (rental_rate >= 0),
    constraint film_length check (length > 0),
    constraint film_free check (rental_rate > 0 or title <> 'Free'),
    key film_title_part (title(10))
) comment 'A film the shop rents';

create table actor (
    actor_id int not null auto_increment primary key,
    first_name varchar(45) not null,
    last_name varchar(45) not null,
    email varchar(80),
    unique key actor_name_key (last_name, first_name),
    unique key actor_email_part (email(20))
);

create table film_actor (
    actor_id int not null,
    film_id smallint unsigned not null,
    primary key (actor_id, film_id),
    constraint film_actor_actor foreign key (actor_id) references actor (actor_id) on delete cascade,
    constraint film_actor_film foreign key (film_id) references film (film_id) on delete cascade
);

create table rental (
    rental_id bigint not null auto_increment primary key,
    film_id smallint unsigned not null,
    rented_at timestamp not null default current_timestamp,
    returned_at timestamp null,
    due datetime,
    day date,
    kind varchar(10),
    constraint rental_kind check (kind in ('gift', 'sale')),
    constraint rental_film foreign key (film_id) references film (film_id)
);

create table payment (
    payment_id int not null,
    paid_on date not null,
    amount decimal(5,2) not null,
    primary key (paid_on, payment_id),
    constraint payment_paid check (paid_on >= '2000-01-01')
) partition by range (year(paid_on)) (
    partition p2026 values less than (2027),
    partition p2027 values less than (2028)
);

-- Names that need quotes, a JSON document, and texts of a binary collation, which refer to texts of one.
create table shelf (
    code varchar(12) character set utf8mb4 collate utf8mb4_bin not null primary key,
    name varchar(40) character set utf8mb4 collate utf8mb4_bin not null
);
create table `Note` (
    id int not null auto_increment primary key,
    `Text` varchar(200) not null,
    `order` int,
    `rank` int,
    `a``b` varchar(10),
    data json,
    shelf_code varchar(12) character set utf8mb4 collate utf8mb4_bin,
    constraint note_shelf foreign key (shelf_code) references shelf (code)
);

create table coupon (
    coupon_id char(36) not null primary key default (uuid()),
    percent smallint not null check (percent between 1 and 100),
    access_token varchar(80)
);

create table rating_fee (
    rating enum('G', 'PG', 'it''s') not null primary key,
    fee decimal(4,2) not null
);

-- A photograph no form writes, which every row must have.
create table badge (
    badge_id int not null auto_increment primary key,
    name varchar(40) not null,
    photo blob not null,
    flags bit(8),
    place point
);

create table import_log (
    line text,
    read_at datetime default current_timestamp
);

create view film_list as
    select f.film_id, f.title, l.name as language from film f join language l on l.language_id = f.language_id;

create trigger film_title before insert on film for each row
begin
    if new.title = 'refused' then
        signal sqlstate '45000' set message_text = 'the shop refuses this title';
    end if;
end;
