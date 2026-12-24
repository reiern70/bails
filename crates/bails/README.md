# bails

A server-side component framework for Rust, built on the ideas of [Apache Wicket](https://wicket.apache.org): plain
HTML templates checked at compile time, pages that keep a small state between requests without holding a socket,
forms that convert and validate, Ajax that re-renders single components over plain HTTP, and no inline JavaScript.

```rust,ignore
#[template("hello.html")] // <h1 bails:id="greeting">Hello!</h1> <a href="#" bails:id="more">Once more</a>
struct HelloView;

fn view() -> Box<dyn Component<Greeting>> {
    let hello = Handle::new();
    Box::new(HelloView {
        greeting: Label::new(|greeting: &Greeting| greet(&greeting.name, greeting.times)).handle(hello),
        more: Link::new(move |greeting: &mut Greeting, cx| {
            greeting.times = (greeting.times + 1).min(10);
            cx.add(&hello); // the Ajax answer re-renders the greeting alone
        }),
    })
}
```

This crate holds the components, pages, state, forms, texts, sessions, resources, push and the data table. An
application is served by [`bails-axum`](https://crates.io/crates/bails-axum) and tested with
[`bails-test`](https://crates.io/crates/bails-test).

- [The repository](https://github.com/reiern70/bails), with the examples and how to run them.
- [Bails for Wicket developers](https://github.com/reiern70/bails/blob/main/docs/for-wicket-developers.md) and
  [Bails and Apache Wicket](https://github.com/reiern70/bails/blob/main/docs/comparison.md).

Bails is young: 0.x versions may change interfaces in a minor version, and say so in the
[changelog](https://github.com/reiern70/bails/blob/main/CHANGELOG.md). Rust 1.88 or later.

Licensed under the Apache License, Version 2.0. Apache Wicket is a trademark of
the Apache Software Foundation; Bails is not an ASF project, nor endorsed by it.
