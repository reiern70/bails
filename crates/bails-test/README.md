# bails-test

A headless tester for [Bails](https://crates.io/crates/bails) applications, in the spirit of Apache Wicket's
`WicketTester`. It drives the application in memory, through the same `tower` service a server mounts, as a browser
does: it keeps the cookies, follows redirects, sends events by Ajax or, with `set_javascript(false)`, as a browser
without JavaScript, and asserts what a page shows by component path and what an Ajax answer updated.

```rust,ignore
let mut tester = Tester::new(app(Mode::Development));
tester.start::<GuestbookPage>(()).await;

tester
    .form("form")
    .fill("name", "Ana")
    .fill("message", "Hello from Panama!")
    .submit_with("sign")
    .await;

tester
    .assert_updated("book")
    .assert_feedback("feedback", &["Thank you for writing, Ana!"]);
```

It also holds the test suite every `StateStore` passes, which the store crates run.

[The repository](https://github.com/reiern70/bails) · Licensed under either of Apache License, Version 2.0 or MIT
license, at your option.
