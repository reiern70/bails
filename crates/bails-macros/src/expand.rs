//! Writes the code of `#[template]`: the structs with one field per `bails:id`, their `Children` impls, and the
//! template's markup as `static` data, merged with the layouts it extends (#36), with a struct for each of its
//! fragments (#157).

use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Data, DeriveInput, Fields, Ident, LitStr, Token};

use bails_template::layouts::{self, Read};
use bails_template::template::{
    self, AssetKind, Comments, Fragment, HeadPiece, Kind, Piece, Settings, Slot, Whitespace,
};

/// What `#[template(…)]` is given: the file, then, optionally and in either order, `whitespace = "keep"` or
/// `whitespace = "compress"` (#184), and `comments = "keep"` or `comments = "strip"` (#322).
struct Arguments {
    path: LitStr,
    whitespace: Whitespace,
    /// `None` when the template does not say: the application's default then, [`comments`].
    comments: Option<Comments>,
}

/// What `#[template]` takes, for its errors.
const SETTINGS: &str = "#[template] takes the file, then `whitespace = \"keep\"` or `whitespace = \"compress\"`, and \
                        `comments = \"keep\"` or `comments = \"strip\"`";

impl Parse for Arguments {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let path: LitStr = input.parse()?;
        let mut whitespace = None;
        let mut comments = None;
        while input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            let key: Ident = input.parse()?;
            let twice = key == "whitespace" && whitespace.is_some() || key == "comments" && comments.is_some();
            if key != "whitespace" && key != "comments" || twice {
                let message = if twice {
                    format!("`{key}` is given twice")
                } else {
                    format!("unknown setting `{key}`: {SETTINGS}")
                };
                return Err(syn::Error::new(key.span(), message));
            }
            input.parse::<Token![=]>()?;
            let value: LitStr = input.parse()?;
            let unknown =
                |what: &str| syn::Error::new(value.span(), format!("unknown {key} `{}`: {what}", value.value()));
            if key == "whitespace" {
                whitespace =
                    Some(Whitespace::parse(&value.value()).ok_or_else(|| unknown("it is \"keep\" or \"compress\""))?);
            } else {
                comments =
                    Some(Comments::parse(&value.value()).ok_or_else(|| unknown("they are \"keep\" or \"strip\""))?);
            }
        }
        if !input.is_empty() {
            return Err(input.error(SETTINGS));
        }
        Ok(Self {
            path,
            whitespace: whitespace.unwrap_or_default(),
            comments,
        })
    }
}

/// What a template does with its comments (#322): what it says, else strip them when the application turns on the
/// `strip-comments` feature of `bails`, `strip_by_default`, else keep them.
fn comments(said: Option<Comments>, strip_by_default: bool) -> Comments {
    said.unwrap_or(if strip_by_default {
        Comments::Strip
    } else {
        Comments::Keep
    })
}

/// Expands `#[template("file.html")] struct Name;`, or `#[template("file.html", whitespace = "keep", comments =
/// "strip")]`. `source_file` is the file the attribute is in, when the compiler tells it.
pub fn template(attribute: TokenStream, item: TokenStream, source_file: Option<PathBuf>) -> syn::Result<TokenStream> {
    let Arguments {
        path,
        whitespace,
        comments: said,
    } = syn::parse2(attribute)?;
    let settings = Settings {
        whitespace,
        comments: comments(said, cfg!(feature = "strip-comments")),
    };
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
    let chain = chain(&path, file, settings)?;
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

/// The template `file` and the layouts it extends, read from their files with their white space and their comments as
/// `settings` say; an error is at `path`, the attribute.
fn chain(path: &LitStr, file: PathBuf, settings: Settings) -> syn::Result<Vec<Read>> {
    let at = |message: String| syn::Error::new(path.span(), message);
    let source = read_file(&file).map_err(at)?;
    let first = Read::new(file, path.value(), source, settings).map_err(at)?;
    layouts::chain(
        first,
        |file, layout| {
            let candidate = file.parent().unwrap_or(Path::new("")).join(layout);
            if !candidate.is_file() {
                return Err(format!(
                    "cannot find the layout `{layout}`; looked for {}",
                    candidate.display()
                ));
            }
            Ok(candidate.canonicalize().unwrap_or(candidate))
        },
        |file, _| read_file(file),
    )
    .map_err(at)
}

/// What `file` holds.
fn read_file(file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|error| format!("cannot read {}: {error}", file.display()))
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

fn generate(input: &DeriveInput, chain: Vec<Read>, path: &LitStr) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let vis = &input.vis;
    let attrs = &input.attrs;
    let module = Ident::new(&snake(&ident.to_string()), ident.span());
    let statics_module = format_ident!("__bails_template_{}", module);

    let own_ids: Vec<String> = chain[0].template.root.children().map(|slot| slot.id.clone()).collect();
    let is_layout = chain[0].template.child.is_some();
    let own_key = layout_key(&chain[0].file);
    let layout = (chain.len() > 1).then(|| layout_key(&chain[1].file));
    let label = chain[0].label.clone();
    let keep_whitespace = chain[0].settings.whitespace == Whitespace::Keep;
    let strip_comments = chain[0].settings.comments == Comments::Strip;
    // What each file held, which development mode compares with what it holds when it renders the template (#255).
    let hashes: Vec<u64> = chain
        .iter()
        .map(|read| bails_template::content_hash(read.source.as_bytes()))
        .collect();
    let merged = layouts::merge(chain).map_err(|message| syn::Error::new(path.span(), message))?;
    let layouts::Merged {
        root,
        head,
        layouts: layout_labels,
        files,
        // The fragments of the template's own file: a layout's are the layout's struct's.
        fragments,
        layouts_have_ids,
    } = merged;
    let layout_labels: Vec<&str> = layout_labels.iter().map(String::as_str).collect();
    let files: Vec<String> = files.iter().map(|file| file.to_string_lossy().into_owned()).collect();

    let mut statics = Statics {
        items: Vec::new(),
        next: 0,
        template: format_ident!("TEMPLATE"),
        fragment: false,
        enclosure: None,
        fragment_roots: Vec::new(),
    };
    let root_markup = statics.markup(&root);
    let head_items = statics
        .head(&head)
        .map_err(|message| syn::Error::new(path.span(), message))?;
    let head_count = head_items.len();
    let has_messages = root.has_messages()
        || head.iter().any(|piece| match piece {
            HeadPiece::Markup { body, .. } => template::has_messages(body),
            HeadPiece::Style(_) | HeadPiece::Script(_) | HeadPiece::Asset { .. } => false,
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
    // The files the template was read from, which development mode reads again when they change (#255), in a build
    // with debug assertions alone.
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR")
        .ok()
        .and_then(|dir| Path::new(&dir).canonicalize().ok())
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fragment_roots = statics.fragment_roots.iter().map(|(markup, _)| markup);
    let fragment_names = statics.fragment_roots.iter().map(|(_, name)| name);
    let source = quote! {
        #[cfg(debug_assertions)]
        pub(super) static SOURCE: ::bails::markup::__private::Source = ::bails::markup::__private::Source::new(
            &[#(#files),*],
            &[#(#hashes),*],
            #crate_dir,
            &[&#root_markup #(, &#fragment_roots)*],
            &[#(#fragment_names),*],
            #keep_whitespace,
            #strip_comments,
        );
    };
    let markup_body = markup_body(&statics_module, &root_markup);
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
            #source
            #[cfg(debug_assertions)]
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD).read_from(&SOURCE, 0);
            #[cfg(not(debug_assertions))]
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD);
            pub(super) static HEAD: [::bails::markup::HeadPart; #head_count] = [#(#head_items),*];
            #(#statics_items)*
            #registration
        }

        impl<#(#params),*> ::bails::Template for #ident<#(#generics),*> {
            fn markup() -> &'static ::bails::Markup {
                #markup_body
            }
        }

        #layout_impl

        #(#impls)*
    })
}

/// The body of a `Template::markup` that gives the root `markup` of `statics_module`: in a build with debug
/// assertions, as development mode read it again, when it did (#255).
fn markup_body(statics_module: &Ident, markup: &Ident) -> TokenStream {
    quote! {
        if ::core::cfg!(debug_assertions) {
            ::bails::markup::__private::current(&#statics_module::#markup)
        } else {
            &#statics_module::#markup
        }
    }
}

/// The `MessageAttribute` of a `bails:message-…` attribute (#242).
fn message_attribute(attribute: &template::MessageAttribute) -> TokenStream {
    let template::MessageAttribute {
        name,
        key,
        label,
        line,
        column,
    } = attribute;
    let location = format!("{label}:{line}:{column}");
    quote!(::bails::markup::MessageAttribute::new(#name, #key, #location))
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
    /// The `static`s of the roots of the fragments, in the order of the file, and their names (#157).
    fragment_roots: Vec<(Ident, String)>,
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
                Piece::MessageAttribute(attribute) => {
                    let attribute = message_attribute(attribute);
                    Some(quote!(::bails::markup::Node::MessageAttribute(#attribute)))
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
        // Its `bails:message-…`s (#242), when it has some.
        let messages = (!element.messages.is_empty()).then(|| {
            let statics = format_ident!("MESSAGES_{n}");
            let count = element.messages.len();
            let messages = element.messages.iter().map(message_attribute);
            self.items.push(quote! {
                pub(super) static #statics: [::bails::markup::MessageAttribute; #count] = [#(#messages),*];
            });
            quote!(.with_messages(&#statics))
        });
        quote!(::bails::markup::Element::new(#name, &#attributes, ::bails::markup::ElementKind::#kind)#messages)
    }

    /// The parts of the template's `<bails:head>`s, writing the `static`s of their markup.
    ///
    /// # Errors
    ///
    /// When an asset's minified form is not one it may take (#323): see [`crate::asset::minified_sibling`].
    fn head(&mut self, head: &[HeadPiece]) -> Result<Vec<TokenStream>, String> {
        head.iter()
            .map(|piece| match piece {
                HeadPiece::Style(url) => Ok(quote!(::bails::markup::HeadPart::Style(#url))),
                HeadPiece::Script(url) => Ok(quote!(::bails::markup::HeadPart::Script(#url))),
                HeadPiece::Asset {
                    kind, path, template, ..
                } => {
                    let n = self.next;
                    self.next += 1;
                    let name = format_ident!("ASSET_{n}");
                    let source = format_ident!("ASSET_SOURCE_{n}");
                    let template = template.as_ref().expect("the merge sets the template's file");
                    let file = template.parent().unwrap_or(Path::new("")).join(path);
                    let crate_dir = crate::asset::crate_dir();
                    // Its minified form, next to it, `cart.min.css` (#323).
                    let minified = match crate::asset::minified_sibling(&file, &crate_dir)? {
                        Some(minified) => {
                            let minified = minified.to_string_lossy().into_owned();
                            quote!(.minified(::core::include_bytes!(#minified)))
                        }
                        None => quote!(),
                    };
                    let file = file.canonicalize().unwrap_or(file).to_string_lossy().into_owned();
                    let (content_type, part) = match kind {
                        AssetKind::Style => ("text/css; charset=utf-8", quote!(StyleAsset)),
                        AssetKind::Script => ("text/javascript; charset=utf-8", quote!(ScriptAsset)),
                    };
                    // The file is recorded only with debug assertions, as by `asset!`; the asset is registered, so
                    // every application serves it.
                    self.items.push(quote! {
                        #[cfg(debug_assertions)]
                        pub(super) const #source: ::core::option::Option<&'static ::bails::asset::__private::File> = {
                            static FILE: ::bails::asset::__private::File =
                                ::bails::asset::__private::File::new(#file, #crate_dir);
                            ::core::option::Option::Some(&FILE)
                        };
                        #[cfg(not(debug_assertions))]
                        pub(super) const #source: ::core::option::Option<&'static ::bails::asset::__private::File> =
                            ::core::option::Option::None;
                        pub(super) static #name: ::bails::asset::Asset = ::bails::asset::Asset::__in_template(
                            ::core::module_path!(), #path, #content_type, ::core::include_bytes!(#file), #source,
                        )#minified;
                        ::bails::asset::__private::inventory::submit! {
                            ::bails::asset::__private::TemplateAsset(&#name)
                        }
                    });
                    Ok(quote!(::bails::markup::HeadPart::#part(&#name)))
                }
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
                    Ok(quote!(::bails::markup::HeadPart::Markup { body: &#name, location: #location }))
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
        let place = k + 1;
        // A `static`, never a `const`: its address tells the fragment's markup from the template's (`Scope::down`). In a
        // build with debug assertions it knows its files, which development mode reads again (#255).
        statics.items.push(quote! {
            #[cfg(debug_assertions)]
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD).read_from(&SOURCE, #place);
            #[cfg(not(debug_assertions))]
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD);
        });
        let template = std::mem::replace(&mut statics.template, info);
        statics.fragment = true;
        let markup = statics.markup(root);
        statics.fragment = false;
        statics.template = template;
        statics.fragment_roots.push((markup.clone(), fragment.name.clone()));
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
        let markup_body = markup_body(&statics_module, &markup);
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
                        #markup_body
                    }
                }
            });
        } else {
            items.push(quote!(#[doc = #doc] pub struct #ident<#(#generics),*> { #(pub #fields: #generics),* }));
            impls.push(quote! {
                impl<#(#generics),*> ::bails::Template for #module::#ident<#(#generics),*> {
                    fn markup() -> &'static ::bails::Markup {
                        #markup_body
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

    fn arguments(tokens: TokenStream) -> syn::Result<(Whitespace, Option<Comments>)> {
        syn::parse2::<Arguments>(tokens).map(|arguments| (arguments.whitespace, arguments.comments))
    }

    #[test]
    fn a_template_says_what_it_does_with_its_white_space_and_its_comments() {
        assert_eq!(arguments(quote!("a.html")).unwrap(), (Whitespace::Compress, None));
        assert_eq!(arguments(quote!("a.html",)).unwrap(), (Whitespace::Compress, None));
        assert_eq!(
            arguments(quote!("a.html", comments = "strip")).unwrap(),
            (Whitespace::Compress, Some(Comments::Strip))
        );
        assert_eq!(
            arguments(quote!("a.html", comments = "keep", whitespace = "keep",)).unwrap(),
            (Whitespace::Keep, Some(Comments::Keep))
        );
        assert_eq!(
            arguments(quote!("a.html", whitespace = "keep", comments = "strip")).unwrap(),
            (Whitespace::Keep, Some(Comments::Strip))
        );
        let error = |tokens| arguments(tokens).unwrap_err().to_string();
        assert_eq!(
            error(quote!("a.html", comments = "drop")),
            "unknown comments `drop`: they are \"keep\" or \"strip\""
        );
        assert_eq!(
            error(quote!("a.html", comments = "strip", comments = "keep")),
            "`comments` is given twice"
        );
        assert_eq!(
            error(quote!("a.html", whitespace = "keep", whitespace = "keep")),
            "`whitespace` is given twice"
        );
        assert_eq!(
            error(quote!("a.html", notes = "strip")),
            format!("unknown setting `notes`: {SETTINGS}")
        );
        assert_eq!(error(quote!("a.html" comments)), SETTINGS);
    }

    #[test]
    fn the_applications_feature_strips_the_comments_of_a_template_that_does_not_say() {
        assert_eq!(comments(None, false), Comments::Keep);
        assert_eq!(comments(None, true), Comments::Strip);
        // A template that keeps its comments keeps them, whatever the application's feature says.
        assert_eq!(comments(Some(Comments::Keep), true), Comments::Keep);
        assert_eq!(comments(Some(Comments::Strip), false), Comments::Strip);
    }
}
