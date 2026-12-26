# The Bails guide

Bails is a server-side component framework for Rust: pages made of typed components, over plain HTML templates that are
checked as the crate compiles, updated by Ajax without JavaScript of your own. Where do you come from?

- **You are new to Bails.** Start with the [tutorial](tutorial.md), from a first page to a small address book on SQLite,
  with its tests. Then [Forms and validation](forms.md) and [Sessions and signing in](signing-in.md).
- **You know Apache Wicket.** [Bails for Wicket developers](for-wicket-developers.md) maps each idea of Wicket to Bails.
  [Converting an application, step by step](converting-an-application.md) converts a small one whole, and
  [Moving a Wicket application to Bails](migrating-from-wicket.md) runs the two side by side while the pages of a large
  one move.
- **You have a database, and want an application to manage it.**
  [Crudifier](../crates/bails-crudifier/README.md) reads a PostgreSQL, MySQL, MariaDB or SQLite database and writes the
  application: its lists, its forms, sign-in, roles and an audit log, as code you own.
- **You look for a widget**: a data table, a dialog, a date picker, an upload.
  [Antilia Widgets](../crates/antilia-widgets/README.md) has them, to [see online](https://bails.antiliacode.com). Its
  [CRUD panel](crud.md) lists and edits the records of a table.
- **You put an application in production.** [Deploying a first application](deploying.md) is for one server, and
  [Hosting on several servers](hosting.md) for more, and for rolling deploys.
- **Your server is not Axum.** Bails also runs on [actix-web](../README.md#actix-web), [Poem](../README.md#poem),
  [Rocket](../README.md#rocket) and [Salvo](../README.md#salvo), on [Hyper](../README.md#hyper-without-an-adapter) alone,
  on [AWS Lambda](../README.md#aws-lambda) and on [Cloudflare Workers](../README.md#cloudflare-workers).

## Beside the guide

- The documentation of each type and function is on docs.rs: [`bails`](https://docs.rs/bails),
  [`bails-test`](https://docs.rs/bails-test), [`bails-sqlx`](https://docs.rs/bails-sqlx),
  [`antilia-widgets`](https://docs.rs/antilia-widgets).
- The [examples](../examples/README.md) are small applications to run and read, each with its tests.
- The crates are on [crates.io](https://crates.io/crates/bails), at 0.2.0. The guide follows the branch `main`, which may
  be ahead of it: the [changelog](../CHANGELOG.md) says what is not released yet.
- A question, or a mistake in these pages: open an [issue](https://github.com/reiern70/bails/issues).
