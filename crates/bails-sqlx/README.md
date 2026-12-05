# bails-sqlx

Keeps the page states and the sessions of a [Bails](https://crates.io/crates/bails) application in a SQL database,
through [`sqlx`](https://crates.io/crates/sqlx): SQLite, PostgreSQL, and MySQL and MariaDB, a feature each
(`sqlite`, `postgres`, `mysql`). Several servers behind one load balancer share them, without sticky sessions.

On SQLite and PostgreSQL it also reads and writes an application's records in one of its tables (`records`): a page
of them at a time, searched and sorted, and each inserted, updated and deleted at the version it was read at, within
what the user may see, with every value bound as a parameter.

[The repository](https://github.com/reiern70/bails) · Licensed under either of Apache License, Version 2.0 or MIT
license, at your option.
