//! Writes the code of `#[template]`: the structs with one field per `bails:id`, their `Children` impls, and the
//! template's markup as `static` data.

use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, LitStr};

use crate::html;
use crate::template::{self, Kind, Piece, Slot};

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
    let source = std::fs::read_to_string(&file)
        .map_err(|error| syn::Error::new(path.span(), format!("cannot read {}: {error}", file.display())))?;
    let root = template::read(&source).map_err(|error| {
        let (line, column) = html::line_column(&source, error.offset);
        syn::Error::new(
            path.span(),
            format!("{}:{line}:{column}: {}", path.value(), error.message),
        )
    })?;
    generate(&input, &root, &file, &path.value())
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

fn generate(input: &DeriveInput, root: &Slot, file: &Path, label: &str) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let vis = &input.vis;
    let attrs = &input.attrs;
    let module = Ident::new(&snake(&ident.to_string()), ident.span());
    let statics_module = format_ident!("__bails_template_{}", module);

    let mut statics = Statics {
        items: Vec::new(),
        next: 0,
        label,
    };
    let root_markup = statics.markup(root);
    let statics_items = &statics.items;
    let file = file.to_string_lossy().into_owned();
    // A template with texts is registered, so `Texts::check` finds the keys it uses.
    let registration = root.has_messages().then(|| {
        quote! {
            ::bails::text::__private::inventory::submit! {
                ::bails::text::__private::TemplateTexts::new(&#root_markup)
            }
        }
    });

    let mut impls = Vec::new();
    let level = level(root, &quote!(#ident), ident, std::slice::from_ref(&module), &mut impls)?;
    let generics = level.generics();
    let fields = level.field_idents();
    let definition = if level.fields.is_empty() {
        quote!(#(#attrs)* #vis struct #ident;)
    } else {
        quote!(#(#attrs)* #vis struct #ident<#(#generics),*> { #(pub #fields: #generics),* })
    };
    let nested = &level.module_items;
    let nested_module = (!nested.is_empty()).then(|| {
        quote! {
            /// The structs for the elements of the template that hold nested `bails:id`s.
            #[allow(dead_code)]
            #vis mod #module { #(#nested)* }
        }
    });

    Ok(quote! {
        #definition

        #nested_module

        #[doc(hidden)]
        mod #statics_module {
            const _: &[u8] = include_bytes!(#file);
            #(#statics_items)*
            #registration
        }

        impl<#(#generics),*> ::bails::Template for #ident<#(#generics),*> {
            fn markup() -> &'static ::bails::Markup {
                &#statics_module::#root_markup
            }
        }

        #(#impls)*
    })
}

/// The `static` items of the markup.
struct Statics<'l> {
    items: Vec<TokenStream>,
    next: usize,
    label: &'l str,
}

impl Statics<'_> {
    /// Writes the markup of `slot` and of what it holds; gives the name of its `static`.
    fn markup(&mut self, slot: &Slot) -> Ident {
        let nodes: Vec<TokenStream> = slot
            .body
            .iter()
            .map(|piece| match piece {
                Piece::Text(text) => quote!(::bails::markup::Node::Text(#text)),
                Piece::Slot(child) => {
                    let child = self.markup(child);
                    quote!(::bails::markup::Node::Child(&#child))
                }
                Piece::Message { key, line, column } => {
                    let location = format!("{}:{line}:{column}", self.label);
                    quote!(::bails::markup::Node::Message(::bails::markup::Message::new(#key, #location)))
                }
            })
            .collect();
        let n = self.next;
        self.next += 1;
        let body = format_ident!("BODY_{n}");
        let markup = format_ident!("MARKUP_{n}");
        let count = nodes.len();
        self.items
            .push(quote!(pub(super) static #body: [::bails::markup::Node; #count] = [#(#nodes),*];));
        match &slot.element {
            None => {
                let location = self.label;
                self.items.push(quote! {
                    pub(super) static #markup: ::bails::Markup = ::bails::Markup::root(&#body, #location);
                });
            }
            Some(element) => {
                let location = format!("{}:{}:{}", self.label, slot.line, slot.column);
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
                let (id, name) = (&slot.id, &element.name);
                self.items.push(quote! {
                    pub(super) static #attributes: [::bails::markup::Attribute; #count] = [#(#values),*];
                    pub(super) static #markup: ::bails::Markup = ::bails::Markup::new(
                        #id,
                        ::bails::markup::Element::new(#name, &#attributes, ::bails::markup::ElementKind::#kind),
                        &#body,
                        #location,
                    );
                });
            }
        }
        markup
    }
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

/// Writes the fields of `slot`'s level, the nested structs of its children into `module`, and the `Children` impls
/// into `impls`. `path` names the level's struct from the module of the template's struct.
fn level(
    slot: &Slot,
    path: &TokenStream,
    ident: &Ident,
    module: &[Ident],
    impls: &mut Vec<TokenStream>,
) -> syn::Result<Level> {
    let mut fields: Vec<(Ident, Ident)> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    let mut bounds = Vec::new();
    let mut extra_generics = Vec::new();
    let mut module_items = Vec::new();

    for child in slot.children() {
        let field = field_ident(&child.id)?;
        if let Some(at) = fields.iter().position(|(other, _)| *other == field) {
            return Err(syn::Error::new(
                Span::call_site(),
                format!(
                    "bails:ids `{}` and `{}` both make the field `{field}`",
                    ids[at], child.id
                ),
            ));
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
            let nested = level(child, &nested_path, &nested_ident, &nested_module, impls)?;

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
    let field_idents: Vec<&Ident> = fields.iter().map(|(field, _)| field).collect();
    let body = if fields.is_empty() {
        quote!(let _ = id; ::core::option::Option::None)
    } else {
        quote! {
            match id {
                #(#ids => ::core::option::Option::Some(&self.#field_idents),)*
                _ => ::core::option::Option::None,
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
