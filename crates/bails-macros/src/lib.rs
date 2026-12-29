//! The compile-time macros of Bails: HTML templates (#2) and lenses (#4). Use them through the `bails` crate, which
//! re-exports them.

mod asset;
mod constrained;
mod expand;
mod lens;

use proc_macro::TokenStream;

/// Reads an HTML template at compile time and turns a unit struct into one with a field per `bails:id`.
///
/// ```ignore
/// #[template("counter.html")]
/// pub struct Counter;
/// ```
///
/// With `counter.html` next to the source file (or, failing that, at the crate's root):
///
/// ```html
/// <p>Clicked <span bails:id="count">0</span> times.</p>
/// <form bails:id="form"><input bails:id="name"><button bails:id="save">Save</button></form>
/// ```
///
/// the macro writes `pub struct Counter<Count, Form> { pub count: Count, pub form: Form }`, which renders the template
/// as a component (a page's root, or a panel inside another template). An element with nested ids gets a struct of
/// its own in a module named after the template's struct, here `counter::Form<Name, Save>`, and the component at
/// that id must hold it as its children: `form: Container::new(counter::Form { name: …, save: … })`.
///
/// So a missing component is a missing field, a component for an id the template lacks has no field to go into, and
/// a component that would not render the nested ids does not compile.
///
/// Each struct has a method `with_<field>` per field, which replaces that component by one of any type (#37).
///
/// The parameters of the template's struct default to `()`, so `Counter` alone names the type, as a visitor does that
/// looks for it, `found.is::<Counter>()` (#1378); not those of a template whose layout has components.
///
/// The template is plain HTML, stricter than browsers ask: every element but the void ones (`<input>`, `<br>`) is
/// closed explicitly and in order. `bails:id`s start with a letter and hold ASCII letters, digits, `_` and `-`; they
/// are unique among the ids of one level. `<bails:container bails:id="…">` renders its body without an element of its
/// own. `<bails:message key="…">` is replaced by a text, in the page's language, of the component whose markup holds it
/// (see `bails::text`), in `<title>` and `<textarea>` too; what it holds only previews the template, so it holds no
/// `bails:` markup. `bails:message-placeholder="…"` on an element writes its `placeholder` with a text, the same way
/// (#242); only attributes people read or hear take one (`title`, `alt`, `placeholder`, `label`, `abbr`, the `aria-`
/// labels and descriptions, and `value` on a submit, button or reset `<input>`), never an event handler nor a URL, and
/// never one the element also writes as it is. When the file holds a `<bails:panel>`, only what is inside it is the template, so the rest can make
/// the file previewable in a browser. Errors name the template's line and column. Editing the template rebuilds the
/// crate.
///
/// # Layouts
///
/// A template can extend a layout, as Wicket's markup inheritance does, merged here at compile time (#36). The layout
/// marks with `<bails:child/>` where the content of the templates that extend it goes:
///
/// ```html
/// <!-- layout.html -->
/// <html><head><bails:head><title><bails:message key="title"/></title></bails:head></head>
/// <body><nav>Signed in as <span bails:id="user"></span></nav><bails:child/></body></html>
///
/// <!-- orders.html -->
/// <bails:extend layout="layout.html"><h1 bails:id="heading">Orders</h1></bails:extend>
/// ```
///
/// Only what `<bails:extend>` holds is the template, and `layout` is the path of the layout's file next to the
/// template's. A layout can extend another. The ids of the layouts and of the template are at the same level, the
/// page's, so they differ; `<bails:child/>` is not inside an element with a `bails:id`, whose component would own the
/// template's. The layouts' components are a field `layout`, which holds the struct the macro writes for the layout:
///
/// ```ignore
/// #[template("layout.html")]
/// pub struct Layout;
///
/// #[template("orders.html")]
/// pub struct Orders;
///
/// let orders = Orders {
///     layout: Layout { user: Label::new(|shop: &Shop| shop.user.clone()) },
///     heading: Label::new(|_: &Shop| "Orders"),
/// };
/// ```
///
/// so one function builds the layout's components for every template that extends it. A layout with no ids, nor
/// any in the layouts it extends, needs no struct and gives no field. The texts of a template that extends a layout
/// are looked up in its own bundle, then in its layouts'.
///
/// A `<bails:head>`, anywhere in a file outside the elements with a `bails:id`, adds what it holds to the `<head>` of
/// the page the template renders in: a layout's, a page's or a panel's, from the outermost layout in, once however
/// many times the template renders. It holds plain HTML and `<bails:message>`s, texts of the template's component. A
/// plain `<link rel="stylesheet" href="…">` and `<script type="module" src="…"></script>` in it are asked for as
/// components ask for theirs (`Component::head`): each URL once on the page, and brought by an Ajax answer too; the
/// rest only the page writes. `bails:href="/cart.css"`, and `bails:src`, `bails:action`, `bails:formaction` and
/// `bails:poster`, and `bails:srcset="/a.png 1x, /a2.png 2x"` and `bails:imagesrcset` with a list of paths (#1815), there
/// and anywhere in a template, write the
/// attribute after `bails:` with the application's base path in front (#331). `<a bails:page="orders?tab=open">`, on
/// an `<a>` without a `bails:id` outside the `<bails:head>`s, links to the page mounted under the name `orders`
/// (`AppBuilder::mount_named`) with those parameters, and marks the link to the page shown with `aria-current="page"`
/// and the class `current`, or that of a `bails:current-class`; with `bails:current-disabled` that one has no `href`
/// (#159). With
/// `bails:asset="cart.css"` in the place of `href` or `src`, the style sheet or module
/// is the file next to the template, compiled in as an asset as by [`asset!`], named below the template's module, read
/// again in development, and served by every application, which the macro registers it with (#255). It registers it
/// with `inventory`, as the texts a template uses, which works on Linux, macOS, iOS, FreeBSD, Android, Windows, and
/// WebAssembly when the module's constructors run (`__wasm_call_ctors`, as `wasm-bindgen` does); on another platform
/// nothing is registered and the asset is not served, so use `asset!` and `AppBuilder::asset` there. An `<img>`, a
/// `<source>`, a `<video>`, an `<audio>`, a `<track>`, an `<a>` or a `<link rel="icon">` anywhere in a template names its
/// file with `bails:asset="logo.png"` too, and a `<video>` its poster with `bails:asset-poster`, in the place of `src`,
/// `srcset`, `href` or `poster` (#1814): that asset is named by the file's path in its package, so all the templates that
/// name it share its URL, and it has its forms in styles and languages, `logo.es.png`.
///
/// `<bails:head-items/>`, in the `<head>` of a page's template or of its layout, is where the page writes its head
/// items and the client's script, which go before `</head>` without it: what the template writes after it comes after
/// them. `<bails:head-items place="scripts"/>`, anywhere in that markup, names a place, where the items sent there go
/// (`HeadItem::at_place`). A page holds at most one of each, its layouts' counted, in no component's markup but that
/// of `<html>`, `<head>` and `<body>` (#1579).
///
/// # Fragments
///
/// A `<bails:fragment name="…">` marks markup that is not rendered where it is written, but by a component the code
/// puts in a slot, as Wicket's `Fragment` (#157):
///
/// ```html
/// <!-- people.html -->
/// <p bails:id="person"></p>
/// <bails:fragment name="show"><b bails:id="name">Ana</b> <a bails:id="edit">Edit</a></bails:fragment>
/// <bails:fragment name="edit"><form bails:id="form"><input bails:id="name"></form></bails:fragment>
/// ```
///
/// The macro writes a struct for each, named after it, in the module of the template's struct, with a field per
/// `bails:id` of the fragment, and the structs of its elements with nested ids in a module named after it:
/// `people::Show<Name, Edit>`, `people::Edit<Form>` and `people::edit::Form<Name>`, checked as a panel's fields are.
/// The struct is a component that renders the fragment inside the element of its slot, as a panel renders its
/// template, so the code chooses one, in a `Box<dyn Component<S>>`:
///
/// ```ignore
/// #[template("people.html")]
/// pub struct People;
///
/// let person: Box<dyn Component<State>> = if editing {
///     Box::new(people::Edit { form: Form::new(people::edit::Form { name: TextField::new(lens!(State => name)) }) })
/// } else {
///     Box::new(people::Show {
///         name: Label::new(|state: &State| state.name.clone()),
///         edit: Link::new(|state: &mut State, _: &mut EventContext<'_>| state.editing = true),
///     })
/// };
/// ```
///
/// A fragment is anywhere in the file but inside an element with a `bails:id` or another fragment, outside the
/// `<bails:panel>` too; its name is unique in the file and makes a struct, as a `bails:id` makes a field; its ids are a
/// level of their own. Its `<bails:message>`s are the template's texts, looked up as for a panel of that template,
/// after the path from the fragment's component, and it brings the template's `<bails:head>`. A layout's fragments are
/// the layout's struct's, not those of the templates that extend it.
///
/// # Enclosures
///
/// An enclosure is markup around a component, rendered only while the component is visible, as Wicket's
/// `<wicket:enclosure>` (#158). `<bails:enclosure child="…">` writes no element of its own; `bails:enclosure="…"` on an
/// element without a `bails:id` shows the element with its contents:
///
/// ```html
/// <dl><bails:enclosure child="phone"><dt>Phone</dt><dd bails:id="phone"></dd></bails:enclosure></dl>
/// <p bails:enclosure="email">The email: <a bails:id="email"></a></p>
/// ```
///
/// Its child is a `bails:id` inside it, or a path through ids, `address:city`; without one, the single id inside it.
/// Its ids belong to the level around it, so its components are fields of the template's struct, and their paths do not
/// name it. A child that is not there, an enclosure with no id or several and no child, and `bails:enclosure` on an
/// element with a `bails:id` do not compile. The element of the attribute form carries an id, so an Ajax update of the
/// child alone shows or hides it; `<bails:enclosure>` has none, so the update renders the closest component around it.
///
/// # Labels
///
/// `bails:for="name"` points a label at the field `name`, at its level, or at a path through ids. A `<bails:label>`
/// inside it marks the text that names the field (#1583), as Wicket's `<wicket:label>`, so the field's messages say
/// «First name is required.»:
///
/// ```html
/// <label bails:for="name"><bails:label>First name</bails:label> *</label> <input bails:id="name">
/// ```
///
/// It holds text and `<bails:message>`s, and names the field in the language of each render, by the template's form in
/// that language, without a variation or a style. Where the field has a label of its own, `ComponentExt::label` or its
/// text `label`, that is written there instead. An empty one writes what names the field, if anything does. One without
/// a `bails:for` around it, or with a `bails:id` on the label or between them, does not compile.
///
/// # White space
///
/// The text between the tags is written with each run of white space made one newline, when it holds one, or one
/// space (#184), in every build and mode, development's reading again included: the page shows the same, in fewer
/// bytes. A run is never removed, since even the space between two inline elements shows. The text inside `<pre>`,
/// `<textarea>`, `<script>`, `<style>`, `<listing>` and `<xmp>`, and inside an element with `bails:keep-whitespace`, is
/// written as it is, as are comments and attributes. `bails:keep-whitespace` takes no value and is never written; it is
/// for an element whose white space shows because of its style, such as `white-space: pre`. A template, with the
/// layouts it extends, keeps all of its white space with `whitespace = "keep"`; `"compress"` is the default, but in a
/// template of XML, which keeps it:
///
/// ```ignore
/// #[template("poem.html", whitespace = "keep")]
/// pub struct Poem;
/// ```
///
/// # Comments
///
/// A template's comments are written as it has them, unless it says `comments = "strip"` (#322), which leaves them out
/// of the page, its layouts' too, in every build and mode, development's reading again included. The `strip-comments`
/// feature of `bails` makes `strip` the default of every template in the build; features add up across a build's
/// crates, so any crate that turns it on strips the comments of all, and a template keeps its own with
/// `comments = "keep"`. A conditional comment stays, `<!--[if IE]>…<![endif]-->`, as do those inside `<script>`,
/// `<style>`, `<textarea>`, `<title>`, `<pre>`, `<listing>`, `<xmp>`, `<plaintext>`, `<iframe>`, `<noembed>`,
/// `<noframes>`, `<noscript>` and an element with `bails:keep-comments`, which takes no value and is never written, and
/// one whose leaving out would join a `<` or a character reference to what follows it. Attributes and CDATA sections are
/// never touched, and the text on both sides of a comment keeps its white space. A comment a browser ends elsewhere than
/// at its `-->`, `<!-->`, `<!--->` or one holding `--!>`, does not compile:
///
/// ```ignore
/// #[template("page.html", comments = "strip", whitespace = "keep")]
/// pub struct Page;
/// ```
///
/// # XML
///
/// A file named `.xml` or `.svg` is read by the rules of XML (#1591), with the same `bails:` markup: a feed, a site map
/// or an image, which a resource answers with by `ResourceContext::xml`. Its names are told by case, every element is
/// closed, `<link>` too, every attribute has a quoted value, `bails:keep-whitespace=""`, and it has one element with all
/// the others in it, after an XML declaration if it has one; a template of several, for a slot in another, goes in a
/// `<bails:panel>`. It has no `<script>`, `<bails:head>`, `<bails:head-items>`, `bails:for` nor
/// `bails:page`, and extends layouts of XML alone:
///
/// ```xml
/// <?xml version="1.0" encoding="UTF-8"?>
/// <rss version="2.0"><channel><title><bails:message key="title"/></title><link bails:id="link"/>
/// <item bails:id="items"><title bails:id="title"/><link bails:id="link"/></item></channel></rss>
/// ```
#[proc_macro_attribute]
pub fn template(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let source_file = proc_macro::Span::call_site().local_file();
    expand::template(attribute.into(), item.into(), source_file)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An asset of a file next to the code (#255), as Wicket's package resources: a `bails::asset::Asset`, for a `static`.
///
/// ```ignore
/// // In src/shop/cart.rs, of the crate `shop`: src/shop/cart.css, served as /_bails/shop/cart/cart-<hash>.css.
/// static STYLE: Asset = asset!("cart.css");
/// static DATA: Asset = asset!("rates.csv", "text/csv; charset=utf-8");
/// ```
///
/// The path is relative to the folder of the file the macro is in, as `include_bytes!`'s, which compiles the file into
/// the binary; its segments are written with `/`, without `.` or `..`. The asset is named below the path of the module
/// the macro is in, its crate's name first, `shop/cart/cart.css`, and its content type is that of its extension: `css`,
/// `js`, `mjs`, `json`, `map`, `svg`, `png`, `jpg`, `jpeg`, `gif`, `webp`, `avif`, `apng`, `ico`, `cur`, `woff`,
/// `woff2`, `ttf`, `otf`, `ttc`, `eot`, `wasm` and `txt`; for another, the second argument gives it.
///
/// The files a style sheet names with relative URLs, `url(icon.svg)` or `@import "base.css"`, are compiled in with it
/// and served, each at the URL with its hash, which the sheet is written with (#1813); one that is not there does not
/// compile. See `bails::asset`'s "The files of a style sheet".
///
/// With debug assertions, the asset knows its file, which an application in development reads again when it changes;
/// a release build records no path.
///
/// A file next to it named as minified, `cart.min.css` for `cart.css`, is compiled in as its minified form (#323),
/// which an application in production serves in its place; one that is not a file, or is outside the crate's
/// directory, as through a symbolic link, does not compile. See `bails::asset`'s "Minified".
#[proc_macro]
pub fn asset(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as asset::AssetInput);
    let source_file = proc_macro::Span::call_site().local_file();
    asset::expand(&input, source_file)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Builds a lens from a path into the state, checked by the compiler (#4).
///
/// ```ignore
/// lens!(Order => customer.name)                  // a field of a field; `.0` for a tuple's
/// lens!(Order => customer.address?.street)       // through an `Option`: not there while it is `None`
/// lens!(Order => lines[key].quantity)            // the item of a list whose `Keyed::key` is `key`
/// ```
///
/// It gives a `bails::model::FnLens`. The keys between brackets are evaluated once, where the macro is, and kept by
/// the lens, so a row of a `ListView` can build its lenses from its key.
#[proc_macro]
pub fn lens(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as lens::LensInput);
    lens::expand(&input).into()
}

/// Lets a form's fields read the constraints the `validator` crate's `#[validate(…)]` puts on the fields of a struct
/// (#1587): implements `bails::form::Constrained`.
///
/// ```ignore
/// #[derive(Validate, Constrained)]
/// struct Signup {
///     #[validate(length(min = 1, max = 40))]
///     name: String,
///     #[validate(required, range(min = 18))]
///     age: Option<u8>,
///     #[validate(nested)]
///     address: Address,
/// }
/// ```
///
/// It reads `required`, the `max` and `equal` of the `length` of a `String` or a `str`, the bounds of the `range` of a
/// number of Rust's own, and `nested`, whose type derives it too; the others are checked by the server alone.
#[proc_macro_derive(Constrained, attributes(validate))]
pub fn constrained(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    constrained::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
