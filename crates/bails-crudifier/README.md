# Crudifier

Crudifier reads a PostgreSQL, MySQL, MariaDB or SQLite database and writes an admin application for it: a web application in
which the people you let in list, search, filter, create, edit and delete the rows of every table.

It is a generator, not a service. You run it once on your database and get a Cargo project in plain Rust and HTML, on
[Bails](../../README.md) and its widgets. The project is yours to read, change and deploy; nothing of it runs anywhere
else, and your database is never changed by the generator.

![The films of the Pagila database, narrowed down to those rated PG](../../docs/images/crudifier/list.png)

## Try it on two sample databases

The demo runs two applications as Crudifier wrote them, with their databases:

- **Pagila**, a film rental: films, actors, customers, rentals and payments, some 20 tables.
- **AdventureWorks**, a bicycle maker: people, production, purchasing and sales, some 70 tables in five schemas.

The demo's container images, `ghcr.io/reiern70/crudifier-demo-*`, are **not public yet**: downloading them is refused.
Until they are, build them on your machine from this repository. You need [Git](https://git-scm.com/) and
[Docker](https://docs.docker.com/get-docker/) with Compose 2.17 or later; no Rust and no PostgreSQL. Get the repository,
then build and start Pagila:

```sh
git clone --depth 1 https://github.com/reiern70/bails
cd bails
deploy/admin/demo.sh build pagila
```

The script generates and compiles the application, loads the database and starts both:

| Command | Builds and starts | Memory Docker needs | The first time |
|---|---|---|---|
| `deploy/admin/demo.sh build pagila` | Pagila | 6 GB | some 10 minutes |
| `deploy/admin/demo.sh build` | Pagila and AdventureWorks | 16 GB | some 20 minutes |

It takes some 15 GB of disk. Docker Desktop's memory is under *Settings, Resources*. If the build ends with `signal: 9`
or `Killed`, it had too little: give it more, or build Pagila alone. On Windows, run the commands in WSL.

The applications are then at:

| Application | Address |
|---|---|
| Pagila | <http://localhost:3101> |
| AdventureWorks, if you built it | <http://localhost:3102> |

Sign in as `demo`, with the password `demo`. Change what you like: only your own machine reaches the applications, and
the data can be put back. In the folder `bails`:

```sh
deploy/admin/demo.sh reset                             # puts the data back as it was loaded
deploy/admin/demo.sh stop                              # stops the demo, keeping the data
docker compose -f deploy/admin/compose.yaml start      # starts it again
deploy/admin/demo.sh remove                            # removes it, with its data and its images
```

If a port is taken, choose others in a file `deploy/admin/.env`: `PAGILA_PORT=8101` and `ADVENTUREWORKS_PORT=8102`, a
line each.

The demo is only that: its passwords are public, so do not put it on a server.

## What the applications do

![The products of AdventureWorks](../../docs/images/crudifier/adventureworks.png)

**Lists.** Every table and view has a page with its rows, a page at a time, searched and sorted. On the left, the values
of a column with the number of rows each has, to tick, and filters by the column's type: a text, a range of numbers or
of dates.

**Forms.** A row is created and edited in a dialog, whose fields follow the columns: a list for an enum, a search for a
foreign key, a date picker for a date. The constraints of the database are checked, and what it refuses is said at the
field.

![Editing a film in a dialog](../../docs/images/crudifier/edit.png)

**Relations.** A foreign key is a link to the row it points to, and from a row you reach the rows that point to it, as
the rentals of one customer.

![The rentals of one customer](../../docs/images/crudifier/related-rows.png)

**Roles.** People sign in, and a role says what they may read, create, edit and delete, table by table.
Where a table refers to one they may not read, they see the key, not the name.

**The audit log.** Every change is kept: who made it, when, and the values before and after. A role that may read
`audit` sees those of every table, whatever else it may read.

**Secrets.** A column that looks like a secret by its name, such as `password_hash` or `api_key`, is shown nowhere: not
in the lists, their search, filters, charts and exports, nor in the audit log, which says only that it changed. A form
takes a new value for it, and left empty keeps the one the row has.

![The audit log, with the values before and after a change](../../docs/images/crudifier/audit-log.png)

The pages come in English, German, Spanish and French, and in several styles, light and dark. Views, and tables without
a primary key, are read-only.

## Use it on your own database

You need Rust 1.94 or later and a PostgreSQL, MySQL, MariaDB or SQLite database. Install Crudifier
from [crates.io](https://crates.io/crates/bails-crudifier):

```sh
cargo install --locked bails-crudifier
```

Write the application of a database:

```sh
cargo bails admin --from postgres://user:password@localhost:5432/shop --out shop-admin
```

It lists what it left out or made read-only, such as a column of a type that has no field yet.

Run it, with a user `ana`, whose role is `admin`:

```sh
cd shop-admin
export DATABASE_URL=postgres://user:password@localhost:5432/shop
export BAILS_ADMIN_USERS=ana:admin:a-password
cargo run
```

Then open <http://localhost:3000>. The application creates two tables of its own in the database: `bails_audit`,
the audit log, and `bails_view`, the saved views (not with `--no-views`).

It creates them only when they are not there. So start it once with a user who may create tables, and from then on
`DATABASE_URL` can name one who may only read and write rows: in `bails_audit` it needs `SELECT` and `INSERT`, in
`bails_view` `SELECT`, `INSERT`, `UPDATE` and `DELETE`. On PostgreSQL, your own tables with a `serial` key need `USAGE`
on its sequence too.

It reads PostgreSQL, MySQL and MariaDB by a `mysql://` URL, and SQLite by a `sqlite://path/to/file.db` one.

To a database on another machine, require TLS in the URL, for `cargo bails admin` and for `DATABASE_URL`:
`?sslmode=verify-full` on PostgreSQL, `?ssl-mode=VERIFY_IDENTITY` on MySQL and MariaDB. Without it the connection goes
on unencrypted, and without an error, when the server offers no TLS. An application written before this was so needs
the feature `tls-rustls-ring-native-roots` of `sqlx` in its `Cargo.toml`.

| Setting | What it is |
|---|---|
| `DATABASE_URL` | The database |
| `BAILS_ADMIN_USERS` | Who may sign in: `name:role:password`, several separated by commas |
| `BAILS_ADDR` | The address it listens on, `127.0.0.1:3000` unless set |
| `BAILS_MODE` | `production` on a server, behind a proxy that serves HTTPS |
| `BAILS_HOST` | Behind a proxy: the host the browsers use, `admin.example.com` |
| `BAILS_PROXIES` | The proxy's IP address, several separated by commas; needs `BAILS_HOST` |
| `admin.toml` | The roles, `admin` and `reader` at first, and their rights on each table |

After five wrong passwords in fifteen minutes for a name from one address, or fifty from an address whatever the
names, no more are tried until the fifteen minutes end. Behind a proxy, set `BAILS_HOST` and `BAILS_PROXIES`: without
them every request seems to come from the proxy, and one person's wrong passwords keep the others out too. The proxy
must overwrite `X-Forwarded-For` and remove `Forwarded`, or the reverse, never pass on what a browser sent in them;
where they do not agree on who a request came from, it counts as the proxy's. Each server counts on its own, and starts
anew when it is restarted.

Which columns look like secrets is a guess by their names. `cargo bails admin` lists those it hides, and shows one that
is no secret, such as the hash of a file, with `--show public.film.file_hash`. A table whose key looks like a secret
has no pages, for its key would be in every address and list. A date, a yes or no, or the id of a row is shown by any
name, as `password_changed_at` is. Look over the columns shown too: a secret by another name may be among them.

The MCP server gives no column that looks like a secret, not even one of `--show`. The columns it gives are listed in
`src/mcp/tables.rs`. Look them over, and take out those an agent must not read; `--update` keeps what you took out.

Some options of `cargo bails admin`; `cargo bails admin --help` lists them all:

| Option | What it does |
|---|---|
| `--schema sales` | Reads this schema alone; give it once per schema |
| `--theme dark` | The style of the pages until a user chooses one |
| `--show public.film.file_hash` | Shows this column, though it looks like a secret; give it once per column |
| `--mcp` | Adds an MCP server, through which AI agents read the tables with the rights of a role |
| `--check` | Fails when the database is no longer as the application knows it |
| `--update` | Writes the application anew after the database changed, keeping your own changes to the code |

## Tables with millions of rows

The lists page, sort and filter in the database, so its indexes decide how fast they are. A sort or a range by a column
is quick with an index on it, and so is a view whose rows an index gives in the order of its first columns.

A search looks for a text anywhere in the columns, which no ordinary index finds: the database reads the whole table.
On PostgreSQL a trigram index does find it, one for each column the search looks in. The expression has to be the one of
the search, `CAST(column AS TEXT)`, also for a column that is a text already:

```sql
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE INDEX CONCURRENTLY ON orders USING gin (CAST(reference AS TEXT) gin_trgm_ops);
```

The search uses them only when every column it looks in has one. They take space, and time at each write.

The rows of a view, or of a table without a key, are keyed by their number, and to sort or search them the database
numbers them all first. If the view shows a column of whole numbers that no two rows share and that is never `NULL`, as
the id of the orders it lists, name it in the module of the view: put `.keyed_by("order_id")` in place of the
`.placed_by([…])` of its `SqlList`. The generator cannot tell, as a database says nothing of the keys of a view;
`--update` keeps your line.

## The sample databases

[Pagila](https://github.com/devrimgunduz/pagila) is under the MIT License. AdventureWorks is
[Microsoft's](https://github.com/microsoft/sql-server-samples), with the schema of
[AdventureWorks for Postgres](https://github.com/lorint/AdventureWorks-for-Postgres), both under the MIT License. They
are in the demo's images, with their licenses, and not in this repository.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
