//! Writes the code of `#[template]`: the structs with one field per `bails:id`, their `Children` impls, and the
//! template's markup as `static` data, merged with the layouts it extends (#36), with a struct for each of its
//! fragments (#157).

use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, LitStr};

use crate::html;
use crate::template::{self, Fragment, HeadPiece, Kind, Piece, Slot, Template};

/// Expands `#[template("file.html")] struct Name;`. `source_file` is the file the attribute is in, when the compiler
/// tells it.
pub fn template(attribute: TokenStream, item: TokenStream, source_file: Option<PathBuf>) -> syn::Result<TokenStream> {
    let path: LitStr = syn::parse2(attribute)?;
    let input: DeriveInput = syn::parse2(item)?;
    match &input.data {
        Data::Struct(data) if matches!(data.fields, Fields::Unit) => {}
        _ => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "#[template] goes on a unit struct: `struct Counter;`",
            ));
        }
    }
    if !input.generics.params.is_empty() || input.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "#[template] writes the struct's generics itself, one per bails:id: declare it without any",
        ));
    }

    let file = find(&path, source_file)?;
    let chain = chain(&path, file)?;
    generate(&input, chain, &path)
}

/// The template file: next to the source file, else relative to the crate's root.
fn find(path: &LitStr, source_file: Option<PathBuf>) -> syn::Result<PathBuf> {
    let relative = PathBuf::from(path.value());
    let mut tried = Vec::new();
    if let Some(source_file) = source_file {
        let source_file = if source_file.is_absolute() {
            source_file
        } else {
            std::env::current_dir().unwrap_or_default().join(source_file)
        };
        if let Some(dir) = source_file.parent() {
            tried.push(dir.join(&relative));
        }
    }
    if let Ok(root) = std::env::var("CARGO_MANIFEST_DIR") {
        tried.push(Path::new(&root).join(&relative));
    }
    tried
        .iter()
        .find(|candidate| candidate.is_file())
        .map(|found| found.canonicalize().unwrap_or(found.clone()))
        .ok_or_else(|| {
            let places: Vec<String> = tried.iter().map(|p| p.display().to_string()).collect();
            syn::Error::new(
                path.span(),
                format!("cannot find the template; looked for {}", places.join(" and ")),
            )
        })
}

/// A template file, read.
struct Read {
    /// The file.
    file: PathBuf,
    /// The file as errors and locations name it: the path `#[template]` names, and each layout's next to it.
    label: String,
    source: String,
    template: Template,
}

impl Read {
    /// An error at `offset` of the file, as `home.html:3:5: message`.
    fn error(&self, span: &LitStr, offset: usize, message: impl std::fmt::Display) -> syn::Error {
        let (line, column) = html::line_column(&self.source, offset);
        syn::Error::new(span.span(), format!("{}:{line}:{column}: {message}", self.label))
    }
}

/// Reads the template `file`, named `label`.
fn load(path: &LitStr, file: PathBuf, label: String) -> syn::Result<Read> {
    let source = std::fs::read_to_string(&file)
        .map_err(|error| syn::Error::new(path.span(), format!("cannot read {}: {error}", file.display())))?;
    let template = template::read(&source, &label).map_err(|error| {
        let (line, column) = html::line_column(&source, error.offset);
        syn::Error::new(path.span(), format!("{label}:{line}:{column}: {}", error.message))
    })?;
    Ok(Read {
        file,
        label,
        source,
        template,
    })
}

/// The template at `file` and the layouts it extends: the one it names, then the one that one extends, and so on.
fn chain(path: &LitStr, file: PathBuf) -> syn::Result<Vec<Read>> {
    let mut chain = vec![load(path, file, path.value())?];
    loop {
        let current = chain.last().expect("the chain starts with the template");
        let Some((layout, offset)) = &current.template.layout else {
            break;
        };
        let candidate = current.file.parent().unwrap_or(Path::new("")).join(layout);
        if !candidate.is_file() {
            return Err(current.error(
                path,
                *offset,
                format_args!("cannot find the layout `{layout}`; looked for {}", candidate.display()),
            ));
        }
        let file = candidate.canonicalize().unwrap_or(candidate);
        let label = next_to(&current.label, layout);
        if let Some(first) = chain.iter().position(|read| read.file == file) {
            let message = if first + 1 == chain.len() {
                format!("`{}` extends itself", current.label)
            } else {
                let circle: Vec<&str> = chain[first..].iter().map(|read| read.label.as_str()).collect();
                format!(
                    "the layouts extend each other in a circle: {} extends {}",
                    circle.join(" extends "),
                    chain[first].label
                )
            };
            return Err(current.error(path, *offset, message));
        }
        let read = load(path, file, label)?;
        if read.template.child.is_none() {
            return Err(current.error(
                path,
                *offset,
                format_args!(
                    "the layout `{}` holds no <bails:child/>, where the content of the templates that extend it goes",
                    read.label
                ),
            ));
        }
        chain.push(read);
    }
    Ok(chain)
}

/// The label of the file at `relative` next to the file labelled `label`: `templates/layout.html` next to
/// `templates/home.html`.
fn next_to(label: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = label.split(['/', '\\']).collect();
    parts.pop();
    for part in relative.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| !last.is_empty() && *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// The markup of the template `chain` starts with: the body of its outermost layout, with each template's body where
/// the layout it extends holds `<bails:child/>`. Gives the body, and whether the layouts have ids.
fn merge(path: &LitStr, chain: &mut [Read]) -> syn::Result<(Vec<Piece>, bool)> {
    let (outermost, extending) = chain.split_last_mut().expect("the chain starts with the template");
    let mut body = std::mem::take(&mut outermost.template.root.body);
    let mut layouts_have_ids = false;
    for read in extending.iter_mut().rev() {
        let layout_ids = template::slots(&body);
        layouts_have_ids = !layout_ids.is_empty();
        let own = std::mem::take(&mut read.template.root.body);
        for slot in template::slots(&own) {
            if let Some(other) = layout_ids.iter().find(|other| other.id == slot.id) {
                return Err(syn::Error::new(
                    path.span(),
                    format!(
                        "{}:{}:{}: bails:id `{}` is the layout's too, at {}:{}:{}: a template and the layouts it \
                         extends have ids of their own",
                        slot.label, slot.line, slot.column, slot.id, other.label, other.line, other.column
                    ),
                ));
            }
        }
        let at = body
            .iter()
            .position(|piece| matches!(piece, Piece::Child))
            .expect("a layout holds <bails:child/>");
        body.splice(at..=at, own);
        body = join_texts(body);
    }
    Ok((body, layouts_have_ids))
}

/// `pieces` with the texts next to each other joined.
fn join_texts(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match (joined.last_mut(), piece) {
            (Some(Piece::Text(last)), Piece::Text(text)) => last.push_str(&text),
            (_, piece) => joined.push(piece),
        }
    }
    joined
}

/// The key of a layout's file, which the struct of the layout and those of the templates that extend it agree on
/// (#36): a hash of the name of the package the file is in and of its path in the package, the same on every machine.
fn layout_key(file: &Path) -> u64 {
    let name = package_path(file).unwrap_or_else(|| file.to_string_lossy().into_owned());
    // FNV-1a.
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `package/src/layout.html` for the file `src/layout.html` of the package named `package`, found from the nearest
/// `Cargo.toml` with a `[package]` around the file.
fn package_path(file: &Path) -> Option<String> {
    for dir in file.ancestors().skip(1) {
        let Ok(manifest) = std::fs::read_to_string(dir.join("Cargo.toml")) else {
            continue;
        };
        let Some(name) = package_name(&manifest) else {
            continue;
        };
        let relative = file.strip_prefix(dir).ok()?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        return Some(format!("{name}/{}", parts.join("/")));
    }
    None
}

/// The `name` of a manifest's `[package]`.
fn package_name(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some(value) = line
                .strip_prefix("name")
                .map(str::trim_start)
                .and_then(|rest| rest.strip_prefix('='))
        {
            return Some(value.trim().trim_matches(['"', '\'']).to_owned());
        }
    }
    None
}

/// The field of a template that extends a layout whose struct has fields: its generic, and the key of the layout.
struct LayoutField {
    generic: Ident,
    key: u64,
}

fn generate(input: &DeriveInput, mut chain: Vec<Read>, path: &LitStr) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let vis = &input.vis;
    let attrs = &input.attrs;
    let module = Ident::new(&snake(&ident.to_string()), ident.span());
    let statics_module = format_ident!("__bails_template_{}", module);

    let own_ids: Vec<String> = chain[0].template.root.children().map(|slot| slot.id.clone()).collect();
    // The fragments of the template's own file: a layout's are the layout's struct's.
    let fragments = std::mem::take(&mut chain[0].template.fragments);
    let is_layout = chain[0].template.child.is_some();
    let own_key = layout_key(&chain[0].file);
    let layout = (chain.len() > 1).then(|| layout_key(&chain[1].file));
    let (body, layouts_have_ids) = merge(path, &mut chain)?;
    let label = chain[0].label.clone();
    let root = Slot {
        id: String::new(),
        element: None,
        body,
        label: label.as_str().into(),
        line: 1,
        column: 1,
    };
    let head: Vec<HeadPiece> = chain
        .iter_mut()
        .rev()
        .flat_map(|read| std::mem::take(&mut read.template.head))
        .collect();
    let layout_labels: Vec<&str> = chain[1..].iter().map(|read| read.label.as_str()).collect();
    let files: Vec<String> = chain
        .iter()
        .map(|read| read.file.to_string_lossy().into_owned())
        .collect();

    let mut statics = Statics {
        items: Vec::new(),
        next: 0,
        template: format_ident!("TEMPLATE"),
        fragment: false,
        enclosure: None,
    };
    let root_markup = statics.markup(&root);
    let head_items = statics.head(&head);
    let head_count = head_items.len();
    let has_messages = root.has_messages()
        || head.iter().any(|piece| match piece {
            HeadPiece::Markup { body, .. } => template::has_messages(body),
            HeadPiece::Style(_) | HeadPiece::Script(_) => false,
        });
    // A template with texts is registered, so `Texts::check` finds the keys it uses.
    let registration = has_messages.then(|| {
        quote! {
            ::bails::text::__private::inventory::submit! {
                ::bails::text::__private::TemplateTexts::new(&#root_markup)
            }
        }
    });

    let layout_field = match layout {
        Some(key) if layouts_have_ids => {
            let mut generic = format_ident!("Layout");
            if generic == *ident {
                generic = format_ident!("LayoutComponent");
            }
            Some(LayoutField { generic, key })
        }
        _ => None,
    };
    let own: Vec<&Slot> = root.children().filter(|slot| own_ids.contains(&slot.id)).collect();
    let mut impls = Vec::new();
    let level = level(
        &own,
        &quote!(#ident),
        ident,
        std::slice::from_ref(&module),
        &mut impls,
        Owner::Template(layout_field.as_ref()),
    )?;
    let fragment_items = fragment_structs(
        path,
        &fragments,
        &own,
        &module,
        &layout_labels,
        &mut statics,
        &mut impls,
    )?;
    let statics_items = &statics.items;
    let generics = level.generics();
    let fields = level.field_idents();
    // The generics as the struct and its impls declare them: the layout's bound to the layout's struct.
    let params: Vec<TokenStream> = level
        .fields
        .iter()
        .map(|(_, generic)| match &layout_field {
            Some(layout) if layout.generic == *generic => {
                let key = layout.key;
                quote!(#generic: ::bails::markup::LayoutOf<#key>)
            }
            _ => quote!(#generic),
        })
        .collect();
    let definition = if level.fields.is_empty() {
        quote!(#(#attrs)* #vis struct #ident;)
    } else {
        quote!(#(#attrs)* #vis struct #ident<#(#params),*> { #(pub #fields: #generics),* })
    };
    let nested: Vec<&TokenStream> = level.module_items.iter().chain(&fragment_items).collect();
    let nested_module = (!nested.is_empty()).then(|| {
        quote! {
            /// The structs for the elements of the template that hold nested `bails:id`s, and for its fragments.
            #[allow(dead_code)]
            #vis mod #module { #(#nested)* }
        }
    });
    // A layout's struct is the one the templates that extend it hold.
    let layout_impl = is_layout.then(|| {
        quote! {
            impl<#(#params),*> ::bails::markup::LayoutOf<#own_key> for #ident<#(#generics),*> {}
        }
    });

    Ok(quote! {
        #definition

        #nested_module

        #[doc(hidden)]
        mod #statics_module {
            #(const _: &[u8] = include_bytes!(#files);)*
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD);
            pub(super) static HEAD: [::bails::markup::HeadPart; #head_count] = [#(#head_items),*];
            #(#statics_items)*
            #registration
        }

        impl<#(#params),*> ::bails::Template for #ident<#(#generics),*> {
            fn markup() -> &'static ::bails::Markup {
                &#statics_module::#root_markup
            }
        }

        #layout_impl

        #(#impls)*
    })
}

/// The `static` items of the markup.
struct Statics {
    items: Vec<TokenStream>,
    next: usize,
    /// The `static` of the `TemplateInfo` the markup written belongs to: the template's, or a fragment's (#157).
    template: Ident,
    /// Whether the markup written is a fragment's, whose root is located at its `<bails:fragment>`.
    fragment: bool,
    /// The `static` of the enclosure whose body is being written, which its ids sit in (#158).
    enclosure: Option<Ident>,
}

impl Statics {
    /// The nodes of `body`; adds the names of the `static`s of its ids, those inside its enclosures too, to `ids`.
    fn nodes(&mut self, body: &[Piece], ids: &mut Vec<Ident>) -> Vec<TokenStream> {
        body.iter()
            .filter_map(|piece| match piece {
                Piece::Text(text) => Some(quote!(::bails::markup::Node::Text(#text))),
                Piece::Slot(child) => {
                    let child = self.markup(child);
                    let node = quote!(::bails::markup::Node::Child(&#child));
                    ids.push(child);
                    Some(node)
                }
                Piece::Enclosure(enclosure) => {
                    let enclosure = self.enclosure(enclosure, ids);
                    Some(quote!(::bails::markup::Node::Enclosure(&#enclosure)))
                }
                Piece::Message {
                    key,
                    label,
                    line,
                    column,
                } => {
                    let location = format!("{label}:{line}:{column}");
                    Some(quote!(::bails::markup::Node::Message(::bails::markup::Message::new(#key, #location))))
                }
                // Where the content of a template that extends this one goes: nothing, rendered alone.
                Piece::Child => None,
                Piece::Nonce => Some(quote!(::bails::markup::Node::Nonce)),
            })
            .collect()
    }

    /// Writes the markup of `slot` and of what it holds; gives the name of its `static`.
    fn markup(&mut self, slot: &Slot) -> Ident {
        // The enclosure the slot sits in: its own ids are a level below, in none.
        let enclosure = self.enclosure.take();
        let mut ids = Vec::new();
        let nodes = self.nodes(&slot.body, &mut ids);
        self.enclosure = enclosure;
        let n = self.next;
        self.next += 1;
        let body = format_ident!("BODY_{n}");
        let markup = format_ident!("MARKUP_{n}");
        let count = nodes.len();
        self.items
            .push(quote!(pub(super) static #body: [::bails::markup::Node; #count] = [#(#nodes),*];));
        let template = self.template.clone();
        // A markup whose body holds enclosures lists its ids, which they hold too, so finding one stays a lookup.
        let children = slot
            .body
            .iter()
            .any(|piece| matches!(piece, Piece::Enclosure(_)))
            .then(|| quote!(.with_children(&[#(&#ids),*])));
        let in_enclosure = self
            .enclosure
            .as_ref()
            .map(|enclosure| quote!(.in_enclosure(&#enclosure)));
        match &slot.element {
            None => {
                let location = if self.fragment {
                    format!("{}:{}:{}", slot.label, slot.line, slot.column)
                } else {
                    slot.label.to_string()
                };
                self.items.push(quote! {
                    pub(super) static #markup: ::bails::Markup =
                        ::bails::Markup::root(&#body, #location).of(&#template)#children;
                });
            }
            Some(element) => {
                let location = format!("{}:{}:{}", slot.label, slot.line, slot.column);
                let element = self.element(element, n);
                let id = &slot.id;
                self.items.push(quote! {
                    pub(super) static #markup: ::bails::Markup = ::bails::Markup::new(
                        #id,
                        #element,
                        &#body,
                        #location,
                    ).of(&#template)#children #in_enclosure;
                });
            }
        }
        markup
    }

    /// Writes the enclosure `enclosure` and what it holds (#158), adding the names of the `static`s of its ids to `ids`;
    /// gives the name of its `static`.
    fn enclosure(&mut self, enclosure: &template::Enclosure, ids: &mut Vec<Ident>) -> Ident {
        let n = self.next;
        self.next += 1;
        let name = format_ident!("ENCLOSURE_{n}");
        let outer = self.enclosure.replace(name.clone());
        let nodes = self.nodes(&enclosure.body, ids);
        self.enclosure = outer;
        let body = format_ident!("BODY_{n}");
        let count = nodes.len();
        let location = format!("{}:{}:{}", enclosure.label, enclosure.line, enclosure.column);
        let child = &enclosure.child;
        let element = enclosure.element.as_ref().map(|element| {
            let element = self.element(element, n);
            quote!(.with_element(#element))
        });
        let within = self.enclosure.as_ref().map(|outer| quote!(.within(&#outer)));
        self.items.push(quote! {
            pub(super) static #body: [::bails::markup::Node; #count] = [#(#nodes),*];
            pub(super) static #name: ::bails::markup::Enclosure =
                ::bails::markup::Enclosure::new(&[#(#child),*], &#body, #location)#element #within;
        });
        name
    }

    /// The `Element` of `element`, writing the `static` of its attributes, numbered `n`.
    fn element(&mut self, element: &template::SlotElement, n: usize) -> TokenStream {
        let attributes = format_ident!("ATTRIBUTES_{n}");
        let values: Vec<TokenStream> = element
            .attributes
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    Some(value) => quote!(::core::option::Option::Some(#value)),
                    None => quote!(::core::option::Option::None),
                };
                quote!(::bails::markup::Attribute::new(#name, #value))
            })
            .collect();
        let count = values.len();
        let kind = match element.kind {
            Kind::Normal => quote!(Normal),
            Kind::Void => quote!(Void),
            Kind::SelfClosing => quote!(SelfClosing),
            Kind::Container => quote!(Container),
        };
        let name = &element.name;
        self.items
            .push(quote!(pub(super) static #attributes: [::bails::markup::Attribute; #count] = [#(#values),*];));
        quote!(::bails::markup::Element::new(#name, &#attributes, ::bails::markup::ElementKind::#kind))
    }

    /// The parts of the template's `<bails:head>`s, writing the `static`s of their markup.
    fn head(&mut self, head: &[HeadPiece]) -> Vec<TokenStream> {
        head.iter()
            .map(|piece| match piece {
                HeadPiece::Style(url) => quote!(::bails::markup::HeadPart::Style(#url)),
                HeadPiece::Script(url) => quote!(::bails::markup::HeadPart::Script(#url)),
                HeadPiece::Markup {
                    body,
                    label,
                    line,
                    column,
                } => {
                    // A head holds no ids.
                    let nodes = self.nodes(body, &mut Vec::new());
                    let n = self.next;
                    self.next += 1;
                    let name = format_ident!("HEAD_{n}");
                    let count = nodes.len();
                    self.items
                        .push(quote!(pub(super) static #name: [::bails::markup::Node; #count] = [#(#nodes),*];));
                    let location = format!("{label}:{line}:{column}");
                    quote!(::bails::markup::HeadPart::Markup { body: &#name, location: #location })
                }
            })
            .collect()
    }
}

/// Writes a struct for each of the template's `fragments` (#157), into the template's `module`: the struct is named
/// after the fragment, as a template's own, with a field per `bails:id` of the fragment, and its nested structs go into
/// a module named after it. Each fragment's markup is `static` data, its root belonging to a `TemplateInfo` of its own,
/// and the struct renders it as a template's renders the template, so it is a component. Gives the items of `module`;
/// the `Children` and `Template` impls go into `impls`.
///
/// `own` are the slots of the template's own level, whose nested structs are in `module` too.
fn fragment_structs(
    path: &LitStr,
    fragments: &[Fragment],
    own: &[&Slot],
    module: &Ident,
    layout_labels: &[&str],
    statics: &mut Statics,
    impls: &mut Vec<TokenStream>,
) -> syn::Result<Vec<TokenStream>> {
    let statics_module = format_ident!("__bails_template_{}", module);
    let mut items = Vec::new();
    for (k, fragment) in fragments.iter().enumerate() {
        let root = &fragment.root;
        let at = |message: String| {
            syn::Error::new(
                path.span(),
                format!("{}:{}:{}: {message}", root.label, root.line, root.column),
            )
        };
        let (struct_name, module_name) = (camel(&fragment.name), snake(&fragment.name));
        // The struct, or the module of its nested structs, that another name makes too.
        let clash = |name: &str| {
            if camel(name) == struct_name {
                Some(format!("the struct `{module}::{struct_name}`"))
            } else if snake(name) == module_name {
                Some(format!("the module `{module}::{module_name}`"))
            } else {
                None
            }
        };
        if let Some((other, what)) = fragments[..k]
            .iter()
            .find_map(|other| clash(&other.name).map(|what| (other, what)))
        {
            return Err(at(format!(
                "the fragments `{}` and `{}` both make {what}: name one of them otherwise",
                other.name, fragment.name
            )));
        }
        if let Some((slot, what)) = own
            .iter()
            .filter(|slot| slot.has_children())
            .find_map(|slot| clash(&slot.id).map(|what| (slot, what)))
        {
            return Err(at(format!(
                "the fragment `{}` makes {what}, as bails:id `{}` at {}:{}:{} does for its nested ids: name one of \
                 them otherwise",
                fragment.name, slot.id, slot.label, slot.line, slot.column
            )));
        }

        let info = format_ident!("FRAGMENT_{k}");
        let label = root.label.as_ref();
        // A `static`, never a `const`: its address tells the fragment's markup from the template's (`Scope::down`).
        statics.items.push(quote! {
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD);
        });
        let template = std::mem::replace(&mut statics.template, info);
        statics.fragment = true;
        let markup = statics.markup(root);
        statics.fragment = false;
        statics.template = template;
        if root.has_messages() {
            statics.items.push(quote! {
                ::bails::text::__private::inventory::submit! {
                    ::bails::text::__private::TemplateTexts::new(&#markup)
                }
            });
        }

        if matches!(module_name.as_str(), "self" | "super" | "crate") {
            return Err(at(format!(
                "the fragment's name `{}` cannot name a struct: `{struct_name}` is reserved",
                fragment.name
            )));
        }
        let ident = Ident::new(&struct_name, Span::call_site());
        let fragment_module =
            syn::parse_str::<Ident>(&module_name).unwrap_or_else(|_| Ident::new_raw(&module_name, Span::call_site()));
        let children: Vec<&Slot> = root.children().collect();
        let level = level(
            &children,
            &quote!(#module::#ident),
            &ident,
            &[module.clone(), fragment_module.clone()],
            impls,
            Owner::Template(None),
        )?;
        let generics = level.generics();
        let fields = level.field_idents();
        let doc = format!(
            "The fragment `{}` of `{label}`, at line {}, column {} (#157): a component that renders it in the slot \
             it is put in.",
            fragment.name, root.line, root.column
        );
        if level.fields.is_empty() {
            items.push(quote!(#[doc = #doc] pub struct #ident;));
            impls.push(quote! {
                impl ::bails::Template for #module::#ident {
                    fn markup() -> &'static ::bails::Markup {
                        &#statics_module::#markup
                    }
                }
            });
        } else {
            items.push(quote!(#[doc = #doc] pub struct #ident<#(#generics),*> { #(pub #fields: #generics),* }));
            impls.push(quote! {
                impl<#(#generics),*> ::bails::Template for #module::#ident<#(#generics),*> {
                    fn markup() -> &'static ::bails::Markup {
                        &#statics_module::#markup
                    }
                }
            });
        }
        if !level.module_items.is_empty() {
            let nested = &level.module_items;
            items.push(quote!(pub mod #fragment_module { #(#nested)* }));
        }
    }
    Ok(items)
}

/// The fields of one level: the struct for the template, or for an element with nested ids.
struct Level {
    /// Field, generic parameter, and the generic arguments of the field's nested struct, if it has one.
    fields: Vec<(Ident, Ident)>,
    /// The items for the module of the nested structs of this level's fields.
    module_items: Vec<TokenStream>,
}

impl Level {
    fn generics(&self) -> Vec<&Ident> {
        self.fields.iter().map(|(_, generic)| generic).collect()
    }

    fn field_idents(&self) -> Vec<&Ident> {
        self.fields.iter().map(|(field, _)| field).collect()
    }
}

/// Whose level a [`level`] writes.
#[derive(Clone, Copy)]
enum Owner<'a> {
    /// The template's own struct's, with the field of its layout's ids, if it extends a layout with ids.
    Template(Option<&'a LayoutField>),
    /// The struct of an element with nested ids.
    Element,
}

/// Writes the fields of a level whose slots are `children`, the nested structs of its children into `module`, and the
/// `Children` impls into `impls`, with the `EachChild` impls of the elements' structs. `path` names the level's struct
/// from the module of the template's struct. The level of a template that extends a layout with ids has a first field
/// `layout`, which finds the ids that are not its own.
fn level(
    children: &[&Slot],
    path: &TokenStream,
    ident: &Ident,
    module: &[Ident],
    impls: &mut Vec<TokenStream>,
    owner: Owner<'_>,
) -> syn::Result<Level> {
    let layout = match owner {
        Owner::Template(layout) => layout,
        Owner::Element => None,
    };
    let mut fields: Vec<(Ident, Ident)> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    let mut bounds = Vec::new();
    let mut extra_generics = Vec::new();
    let mut module_items = Vec::new();
    if let Some(layout) = layout {
        let generic = &layout.generic;
        let key = layout.key;
        fields.push((format_ident!("layout"), generic.clone()));
        bounds.push(quote!(#generic: ::bails::Children<__S> + ::bails::markup::LayoutOf<#key>));
    }
    let own = usize::from(layout.is_some());

    for child in children {
        let field = field_ident(&child.id)?;
        if let Some(at) = fields.iter().position(|(other, _)| *other == field) {
            let message = if at < own {
                format!(
                    "{}:{}:{}: bails:id `{}` makes the field `{field}`, which holds the layout's components",
                    child.label, child.line, child.column, child.id
                )
            } else {
                format!(
                    "bails:ids `{}` and `{}` both make the field `{field}`",
                    ids[at - own],
                    child.id
                )
            };
            return Err(syn::Error::new(Span::call_site(), message));
        }
        let mut generic = Ident::new(&camel(&child.id), Span::call_site());
        if generic == *ident {
            generic = format_ident!("{}Component", generic);
        }

        if child.has_children() {
            let nested_ident = Ident::new(&camel(&child.id), Span::call_site());
            let nested_path = quote!(#(#module)::*::#nested_ident);
            let mut nested_module = module.to_vec();
            nested_module.push(Ident::new(&snake(&child.id), Span::call_site()));
            let grandchildren: Vec<&Slot> = child.children().collect();
            let nested = level(
                &grandchildren,
                &nested_path,
                &nested_ident,
                &nested_module,
                impls,
                Owner::Element,
            )?;

            let nested_generics = nested.generics();
            let nested_fields = nested.field_idents();
            module_items.push(quote! {
                pub struct #nested_ident<#(#nested_generics),*> { #(pub #nested_fields: #nested_generics),* }
            });
            if !nested.module_items.is_empty() {
                let name = nested_module.last().expect("a module was pushed");
                let items = &nested.module_items;
                module_items.push(quote!(pub mod #name { #(#items)* }));
            }
            let arguments: Vec<Ident> = (0..nested.fields.len())
                .map(|i| format_ident!("__{}{}", generic, i))
                .collect();
            bounds.push(quote! {
                #generic: ::bails::Component<__S> + ::bails::WithChildren<Children = #nested_path<#(#arguments),*>>
            });
            extra_generics.extend(arguments);
        } else {
            bounds.push(quote!(#generic: ::bails::Component<__S>));
        }
        ids.push(&child.id);
        fields.push((field, generic));
    }

    let generics: Vec<&Ident> = fields.iter().map(|(_, generic)| generic).collect();
    let id_fields: Vec<&Ident> = fields[own..].iter().map(|(field, _)| field).collect();
    let otherwise = if layout.is_some() {
        quote!(self.layout.get(id))
    } else {
        quote!(::core::option::Option::None)
    };
    let body = if fields.is_empty() {
        quote!(let _ = id; ::core::option::Option::None)
    } else {
        quote! {
            match id {
                #(#ids => ::core::option::Option::Some(&self.#id_fields),)*
                _ => #otherwise,
            }
        }
    };
    let self_type = if fields.is_empty() {
        quote!(#path)
    } else {
        quote!(#path<#(#generics),*>)
    };
    impls.push(quote! {
        #[allow(non_camel_case_types)]
        impl<__S, #(#generics,)* #(#extra_generics),*> ::bails::Children<__S> for #self_type
        where
            #(#bounds,)*
        {
            fn get(&self, id: &str) -> ::core::option::Option<&dyn ::bails::Component<__S>> {
                #body
            }
        }
    });
    if let Owner::Element = owner {
        // The children as one type that each borrows as: the columns of a data table as columns (#151).
        impls.push(quote! {
            #[allow(non_camel_case_types)]
            impl<__T: ?::core::marker::Sized, #(#generics),*> ::bails::EachChild<__T> for #self_type
            where
                #(#generics: ::core::borrow::Borrow<__T>,)*
            {
                fn each_child<'a>(&'a self, visit: &mut dyn ::core::ops::FnMut(&'static str, &'a __T)) {
                    #(visit(#ids, ::core::borrow::Borrow::<__T>::borrow(&self.#id_fields));)*
                }
            }
        });
    }
    Ok(Level { fields, module_items })
}

/// The words of an id: split at `_`, `-` and where a lower-case letter or digit meets an upper-case one.
fn words(id: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous: Option<char> = None;
    for c in id.chars() {
        if c == '_' || c == '-' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            if c.is_ascii_uppercase() && previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit()) {
                words.push(std::mem::take(&mut word));
            }
            word.push(c);
        }
        previous = Some(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// `first-name`, `firstName` → `first_name`.
fn snake(id: &str) -> String {
    words(id)
        .iter()
        .map(|word| word.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_")
}

/// `first-name`, `firstName` → `FirstName`.
fn camel(id: &str) -> String {
    words(id)
        .iter()
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect()
}

fn field_ident(id: &str) -> syn::Result<Ident> {
    let name = snake(id);
    if matches!(name.as_str(), "self" | "super" | "crate") {
        return Err(syn::Error::new(
            Span::call_site(),
            format!("bails:id `{id}` cannot name a field: `{name}` is reserved"),
        ));
    }
    Ok(match syn::parse_str::<Ident>(&name) {
        Ok(ident) => ident,
        Err(_) => Ident::new_raw(&name, Span::call_site()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_make_rust_names() {
        assert_eq!(snake("first-name"), "first_name");
        assert_eq!(snake("firstName"), "first_name");
        assert_eq!(snake("rows2Go"), "rows2_go");
        assert_eq!(camel("first-name"), "FirstName");
        assert_eq!(camel("first_name"), "FirstName");
        assert_eq!(camel("save"), "Save");
        assert_eq!(field_ident("type").unwrap().to_string(), "r#type");
        assert!(field_ident("self").is_err());
    }
}
