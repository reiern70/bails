# bails-convert

Converts the HTML templates and the `.properties` texts of an [Apache Wicket](https://wicket.apache.org) application to
the templates and the [Fluent](https://projectfluent.org) texts of [Bails](https://github.com/reiern70/bails), and
writes a skeleton of its pages in Rust.

```sh
cargo install --locked bails-convert
cargo bails-convert templates src/main/java src/main/resources --out src
cargo bails-convert texts src/main/java src/main/resources --out texts
cargo bails-convert pages src/main/java src/main/resources --out src
```

The templates are for Bails 0.2.0 or later: some of their markup, as `<bails:label>`, is not in 0.1.0.

Give each command every folder with templates, texts or Java classes: the classes tell the layout of a template and
which texts are the application's, and the texts are named after their templates. It changes none of their files. Without
`--out` it writes nothing and only reports; with it, it writes nothing if one of the files is already there.

## What it does

With templates:

- **Tags and attributes**: `wicket:id`, `<wicket:panel>`, `<wicket:message>`, `wicket:message="title:key"`,
  `<wicket:enclosure>`, `<wicket:fragment>` and the others become those of Bails. The rest of the file stays as written.
- **Layouts**: `<wicket:extend>` gets the `layout` of the closest class it extends that has a template, as the Java
  classes say. A `<wicket:panel>` around it goes, as `<wicket:extend>` alone is shown.
- **Files**: `com/shop/orders/CustomerPage.html` becomes `orders/customer.html`, without the folders all the templates
  share. A page keeps its `_page` when another template has the shorter name.
- **Keys and ids**: the key `form.title` becomes `form-title`, as a Fluent key has no dots, and so does an id.

With texts:

- **Files**: `CustomerPage.properties` becomes `en/customer.ftl`, after the template `customer.html`, and
  `CustomerPage_pt_BR.properties` `pt-BR/customer.ftl`. The texts of the application class, of a library's initializer
  and of a package become `en.ftl`. Files that name no language are English, or what `--language` says.
- **Reading**: `.properties` as Java reads them, with their escapes and continued lines, in UTF-8 or ISO-8859-1;
  `.utf8.properties`, and `.properties.xml`. Comments stay.
- **Keys**: `form.title` becomes `form-title`, and what Wicket looks up by itself has its name in Bails:
  `form.name.Required` becomes `form-name-required`, and `StringValidator.maximum` `too-long`.
- **Arguments**: `${name}` becomes `{ $name }`, and `{0}` `{ $arg0 }`; `''` is `'` in a text with `{0}`. A brace that is a
  character is written `{"{"}`, and a text of several lines is indented.

With pages:

- **Files**: a file of Rust beside each template, `orders/customer.rs`, and a `mod.rs` in each folder. Write the
  templates first, with the same `--out`: they are read there, as you may have changed them.
  The page `books/BooksPage` is `books/books_page.rs`, as Clippy refuses the module `books::books`.
- **Pages**: the struct of `#[template]`, `Params` from what the class reads of its `PageParameters`, a state with a
  field for each field of a form, and a `Page`, or a `DataPage` when the class loads its models, or it or a panel of its
  shows what a service, the application or the session gives.
- **Layouts and panels**: a function that makes their components, for the state of any page.
- **Components**: labels, links, buttons, containers, forms, text fields, text areas, check boxes, choices of one value,
  lists and feedback, by the class Java creates for each id, or the one the application's own class extends.
  One with `setOutputMarkupId(true)` has a `Handle`.
- **Logic**: a `todo!()` that names the file, the line and the method of the Java it stands for. What is left compiles.

## What it leaves to you

It says each with its file, line and column, as a compiler does:

```text
src/main/java/com/shop/HomePage.html:12:8: <wicket:link> linked `OrdersPage.html` to its page: write …
templates/home.html:20:1: #[template] refuses it: </td> closes <span> of line 19, column 5: close it first
```

- Links in a `<wicket:link>`, which are to pages by their file. A picture or another file beside the class becomes a
  `bails:asset`: copy the file next to the template.
- Code in attributes, as `onclick`, and `style` attributes, which Bails' Content-Security-Policy refuses.
- Texts with markup, `escape="false"`.
- Templates of one language, style or variation, as `HomePage_es.html`: Bails has one template for each component.
- In texts: `{0}`, which needs a name; `${address.city}`, which becomes `$address-city`; a `ChoiceFormat`, which stays as
  it was; the format of `{0,number,#.#}` and `{0,date,short}`; markup, which Bails shows as it is written; white space at
  the end, which Fluent leaves out.
- Texts that Bails would not find: two keys that become one, of which the first is written; those of a style or a
  variation, of a class without a template, or of two templates with one file name.
- Whatever `#[template]` refuses in the new file, such as an element left open. It tells the first mistake of each file;
  the compiler tells the next.

- In pages: who may see what. A right the command sees keeps its page or component closed behind a `todo!()`; those given
  outside the classes of the pages it does not see, and
  [the document](https://github.com/reiern70/bails/blob/main/docs/converting-an-application.md) says which.
- In pages: the logic; components that are not listed above, as a `DataTable` or a `Fragment`, which are a container that
  panics when it is shown; ids that Java does not write as a string; validators, behaviors and other calls, as a
  `// TODO` with the call; the arguments of a panel's constructor, named there and where the panel is used.

Each file of texts is read again with the parser Bails uses. No logic of the Java classes is converted.
[Converting a Wicket application, step by step](https://github.com/reiern70/bails/blob/main/docs/converting-an-application.md)
shows the whole work on a small application, and how to do it with a large one is in
[Moving a Wicket application to Bails](https://github.com/reiern70/bails/blob/main/docs/migrating-from-wicket.md).

Apache Wicket is a trademark of the Apache Software Foundation, which has no part in this command.

Licensed under the Apache License, Version 2.0.
