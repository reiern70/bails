# bails-convert

Converts the HTML templates of an [Apache Wicket](https://wicket.apache.org) application to templates of
[Bails](https://github.com/reiern70/bails).

```sh
cargo install --git https://github.com/reiern70/bails bails-convert
cargo bails-convert templates src/main/java src/main/resources --out templates
```

The templates are for the Bails of the same repository: some of their markup, as `<bails:label>`, is newer than the
version 0.1.0 of crates.io.

Give it every folder with templates or Java classes. It changes none of their files. Without `--out` it writes nothing
and only reports; with it, it writes nothing if one of the files is already there.

## What it does

- **Tags and attributes**: `wicket:id`, `<wicket:panel>`, `<wicket:message>`, `wicket:message="title:key"`,
  `<wicket:enclosure>`, `<wicket:fragment>` and the others become those of Bails. The rest of the file stays as written.
- **Layouts**: `<wicket:extend>` gets the `layout` of the closest class it extends that has a template, as the Java
  classes say.
- **Files**: `com/shop/orders/CustomerPage.html` becomes `orders/customer.html`, without the folders all the templates
  share. A page keeps its `_page` when another template has the shorter name.
- **Keys and ids**: the key `form.title` becomes `form-title`, as a Fluent key has no dots, and so does an id.

## What it leaves to you

It says each with its file, line and column, as a compiler does:

```text
src/main/java/com/shop/HomePage.html:12:8: <wicket:link> linked `OrdersPage.html` to its page: write …
templates/home.html:20:1: #[template] refuses it: </td> closes <span> of line 19, column 5: close it first
```

- Links in a `<wicket:link>`, which are to pages by their file or to files beside the class.
- Code in attributes, as `onclick`, and `style` attributes, which Bails' Content-Security-Policy refuses.
- Texts with markup, `escape="false"`.
- Templates of one language, style or variation, as `HomePage_es.html`: Bails has one template for each component.
- Whatever `#[template]` refuses in the new file, such as an element left open. It tells the first mistake of each file;
  the compiler tells the next.

The texts and the Java classes are converted by hand.
[Converting a Wicket application, step by step](https://github.com/reiern70/bails/blob/main/docs/converting-an-application.md)
shows the whole work on a small application, and how to do it with a large one is in
[Moving a Wicket application to Bails](https://github.com/reiern70/bails/blob/main/docs/migrating-from-wicket.md).

Apache Wicket is a trademark of the Apache Software Foundation, which has no part in this command.

Licensed under the Apache License, Version 2.0.
