# bails-sqlx

Keeps the page states and the sessions of a [Bails](https://crates.io/crates/bails) application in a SQL database,
through [`sqlx`](https://crates.io/crates/sqlx): SQLite, PostgreSQL, and MySQL and MariaDB, a feature each
(`sqlite`, `postgres`, `mysql`). Several servers behind one load balancer share them, without sticky sessions.

On SQLite and PostgreSQL it also reads and writes an application's records in one of its tables (`records`): a page
of them at a time, searched and sorted, and each inserted, updated and deleted at the version it was read at, within
what the user may see, with every value bound as a parameter.

With the feature `tls`, it connects to PostgreSQL, MySQL and MariaDB with TLS: across a network, have the URL ask for it,
with `?sslmode=verify-full` or `?ssl-mode=VERIFY_IDENTITY`.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
