# bails-sqlx

Keeps the page states and the sessions of a [Bails](https://crates.io/crates/bails) application in a SQL database,
through [`sqlx`](https://crates.io/crates/sqlx): SQLite, PostgreSQL, and MySQL and MariaDB, a feature each
(`sqlite`, `postgres`, `mysql`). Several servers behind one load balancer share them, without sticky sessions.

[The repository](https://github.com/reiern70/bails) · Licensed under either of Apache License, Version 2.0 or MIT
license, at your option.
