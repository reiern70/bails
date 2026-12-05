# bails-axum

Mounts a [Bails](https://crates.io/crates/bails) application in an [Axum](https://crates.io/crates/axum) router,
behind any tower middleware, and upgrades its pages' WebSockets when the application takes them.

```rust,ignore
let app = App::builder()
    .mount::<Home>("/")
    .mount::<Hello>("/hello/{name}")
    .build();
let router = Router::new().bails(app);
let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
axum::serve(listener, router).await
```

`cargo run -p bails-axum --example hello` in [the repository](https://github.com/reiern70/bails) serves a first page.

Licensed under either of Apache License, Version 2.0 or MIT license, at your option.
