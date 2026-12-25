# bails-sqlx

Keeps the page states and the sessions of a [Bails](https://crates.io/crates/bails) application in a SQL database,
through [`sqlx`](https://crates.io/crates/sqlx): SQLite, PostgreSQL, and MySQL and MariaDB, a feature each
(`sqlite`, `postgres`, `mysql`). Several servers behind one load balancer share them, without sticky sessions.
It needs Rust 1.94 or later, as `sqlx` does.

The connection to PostgreSQL, MySQL or MariaDB is **not encrypted by default**. Over a network, turn on the feature
`tls` and require TLS in the URL, with `?sslmode=verify-full` on PostgreSQL or `?ssl-mode=VERIFY_IDENTITY` on MySQL and
MariaDB: the modes used when the URL names none, `prefer` and `PREFERRED`, go on in the clear, without an error, when
the server offers no TLS.

On SQLite and PostgreSQL it also reads and writes an application's records in one of its tables (`records`): a page
of them at a time, searched and sorted, and each inserted, updated and deleted at the version it was read at, within
what the user may see, with every value bound as a parameter.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
