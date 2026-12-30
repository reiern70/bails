//! Writes the code of `#[template]`: the structs with one field per `bails:id`, their `Children` impls, and the
//! template's markup as `static` data, merged with the layouts it extends (#36), with a struct for each of its
//! fragments (#157).

use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::{Data, DeriveInput, Fields, Ident, LitStr, Token};

use bails_template::forms;
use bails_template::html::Syntax;
use bails_template::layouts::{self, Read};
use bails_template::shape::{self, Shape};
use bails_template::template::{
    self, AssetKind, Comments, Fragment, HeadPiece, Kind, Piece, Settings, Slot, Whitespace,
};

/// What `#[template(…)]` is given: the file, then, optionally and in either order, `whitespace = "keep"` or
/// `whitespace = "compress"` (#184), and `comments = "keep"` or `comments = "strip"` (#322).
struct Arguments {
    path: LitStr,
    /// When the template does not say, compressed in HTML and kept in XML (#1591).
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
        let whitespace = whitespace.unwrap_or(match Syntax::of(&path.value()) {
            Syntax::Html => Whitespace::Compress,
            Syntax::Xml => Whitespace::Keep,
        });
        Ok(Self {
            path,
            whitespace,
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
    let forms = form_chains(&path, &chain, settings)?;
    generate(&input, chain, forms, &path)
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

/// A form's key: its variation, style and language.
type Key = (Option<String>, Option<String>, Option<String>);

/// The forms of a template in variations, styles and languages (#245): the chain of each distinct form, named by the
/// first key it serves, and the keys of the table, each with its chain.
struct FormChains {
    chains: Vec<(String, Vec<Read>)>,
    keys: Vec<(Key, usize)>,
}

/// The [`FormChains`] of the template `main` starts with: for every key of the variations, styles and languages its
/// files' forms have, each file's closest form, or itself; a key whose files are all the template's own is left out.
fn form_chains(path: &LitStr, main: &[Read], settings: Settings) -> syn::Result<FormChains> {
    let at = |message: String| syn::Error::new(path.span(), message);
    let mut found = Vec::with_capacity(main.len());
    for read in main {
        found.push(forms::forms_of(&read.file).map_err(|error| at(format!("{}: {error}", read.label)))?);
    }
    let values = |of: fn(&forms::Form) -> &Option<String>| {
        let mut values: Vec<Option<&str>> = found
            .iter()
            .flatten()
            .filter_map(|form| of(form).as_deref())
            .map(Some)
            .collect();
        values.sort_unstable();
        values.dedup();
        values.insert(0, None);
        values
    };
    let (variations, styles, tags) = (
        values(|form| &form.variation),
        values(|form| &form.style),
        values(|form| &form.tag),
    );
    let mut picked: Vec<Vec<Option<usize>>> = Vec::new();
    let mut result = FormChains {
        chains: Vec::new(),
        keys: Vec::new(),
    };
    for &variation in &variations {
        for &style in &styles {
            for &tag in &tags {
                if (variation, style, tag) == (None, None, None) {
                    continue;
                }
                // The form each file of the chain takes for the key, or itself.
                let picks: Vec<Option<usize>> = found
                    .iter()
                    .map(|forms| {
                        forms::best(variation, style, tag, forms).map(|form| {
                            forms
                                .iter()
                                .position(|other| std::ptr::eq(other, form))
                                .unwrap_or_default()
                        })
                    })
                    .collect();
                if picks.iter().all(Option::is_none) {
                    continue;
                }
                let n = match picked.iter().position(|other| *other == picks) {
                    Some(n) => n,
                    None => {
                        let key = forms::key(variation, style, tag);
                        let chain = form_chain(path, main, &found, &picks, settings)?;
                        result.chains.push((key, chain));
                        picked.push(picks);
                        picked.len() - 1
                    }
                };
                let owned = |value: Option<&str>| value.map(str::to_owned);
                result.keys.push(((owned(variation), owned(style), owned(tag)), n));
            }
        }
    }
    Ok(result)
}

/// The chain of the form whose `k`-th file is `found[k][picks[k]]`, or `main[k]`'s own.
fn form_chain(
    path: &LitStr,
    main: &[Read],
    found: &[Vec<forms::Form>],
    picks: &[Option<usize>],
    settings: Settings,
) -> syn::Result<Vec<Read>> {
    let at = |message: String| syn::Error::new(path.span(), message);
    // The file of the `k`-th place of the chain, and its label.
    let pick = |k: usize| match picks[k].map(|n| &found[k][n]) {
        Some(form) => {
            let label = match main[k].label.rsplit_once('/') {
                Some((folder, _)) => format!("{folder}/{}", form.name),
                None => form.name.clone(),
            };
            (form.file.clone(), label)
        }
        None => (main[k].file.clone(), main[k].label.clone()),
    };
    let (file, label) = pick(0);
    let source = read_file(&file).map_err(at)?;
    let first = Read::new(file, label, source, settings).map_err(at)?;
    let chain = layouts::chain_with(
        first,
        |file, layout, next| {
            let extended = &main[next - 1].label;
            let Some(expected) = main.get(next) else {
                return Err(format!(
                    "extends the layout `{layout}`, where `{extended}` extends none: a form extends the layouts its \
                     template's file does"
                ));
            };
            let found = file
                .parent()
                .map(|folder| folder.join(layout))
                .and_then(|candidate| candidate.canonicalize().ok());
            if found.as_deref() != Some(expected.file.as_path()) {
                return Err(format!(
                    "extends the layout `{layout}`, where `{extended}` extends `{}`: a form extends the layouts its \
                     template's file does",
                    expected.label
                ));
            }
            let (file, label) = pick(next);
            Ok(layouts::Located {
                file,
                label: Some(label),
            })
        },
        |file, _| read_file(file),
    )
    .map_err(at)?;
    if chain.len() < main.len() {
        let last = chain.last().expect("the chain starts with the template");
        return Err(at(format!(
            "`{}` extends no layout, where `{}` extends `{}`: a form extends the layouts its template's file does",
            last.label,
            main[chain.len() - 1].label,
            main[chain.len()].label
        )));
    }
    Ok(chain)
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

fn generate(input: &DeriveInput, chain: Vec<Read>, forms: FormChains, path: &LitStr) -> syn::Result<TokenStream> {
    let has_forms = !forms.keys.is_empty();
    let ident = &input.ident;
    let vis = &input.vis;
    let attrs = &input.attrs;
    let module = Ident::new(&snake(&ident.to_string()), ident.span());
    let statics_module = format_ident!("__bails_template_{}", module);

    let own_ids: Vec<String> = chain[0].template.root.children().map(|slot| slot.id.clone()).collect();
    let is_layout = chain[0].template.child.is_some();
    let is_border = chain[0].template.border;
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
        assets: Vec::new(),
        problem: None,
        module: quote!(::core::module_path!()),
        forms: has_forms,
    };
    // The components the forms in other languages must hold (#245).
    let own = Own {
        label: &label,
        layouts: &layout_labels,
        files: &files,
        is_layout,
        is_border,
        root: shape::of(&root),
        fragments: fragments
            .iter()
            .map(|fragment| (fragment.name.clone(), shape::of(&fragment.root)))
            .collect(),
        keep_whitespace,
        strip_comments,
    };
    let root_markup = statics.markup(&root);
    let head_items = statics
        .head(&head)
        .map_err(|message| syn::Error::new(path.span(), message))?;
    let head_count = head_items.len();
    let has_messages = root.has_messages()
        || head.iter().any(|piece| match piece {
            HeadPiece::Markup { body, .. } => template::has_messages(body),
            HeadPiece::Style(_)
            | HeadPiece::Script(_)
            | HeadPiece::StylePath(_)
            | HeadPiece::ScriptPath(_)
            | HeadPiece::Asset { .. } => false,
        });
    // A template with texts is registered, so `Texts::check` finds the keys it uses.
    let registration = has_messages.then(|| {
        quote! {
            ::bails::text::__private::inventory::submit! {
                ::bails::text::__private::TemplateTexts::new(&#root_markup)
            }
        }
    });
    statics.register_labels(&root, &root_markup);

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
    let own_slots: Vec<&Slot> = root.children().filter(|slot| own_ids.contains(&slot.id)).collect();
    let mut impls = Vec::new();
    let level = level(
        &own_slots,
        &quote!(#ident),
        ident,
        std::slice::from_ref(&module),
        &mut impls,
        Owner::Template(layout_field.as_ref()),
    )?;
    let fragment_items = fragment_structs(
        path,
        &fragments,
        &own_slots,
        &module,
        &layout_labels,
        &mut statics,
        &mut impls,
    )?;
    if let Some(problem) = statics.problem.take() {
        return Err(syn::Error::new(path.span(), problem));
    }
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
    let markup_body = markup_body(&statics_module, &root_markup, has_forms);
    // The forms in other languages (#245): a module of statics for each, and their table.
    let form_items = if has_forms {
        let mut modules = Vec::with_capacity(forms.chains.len());
        let mut roots = Vec::with_capacity(forms.chains.len());
        for (n, (key, chain)) in forms.chains.into_iter().enumerate() {
            let (module, its_roots) = form_module(path, n + 1, &key, chain, &own)?;
            modules.push(module);
            roots.push(its_roots);
        }
        let entries = forms.keys.iter().map(|((variation, style, tag), n)| {
            let [variation, style, tag] = [variation, style, tag].map(|value| value.as_deref().unwrap_or_default());
            let roots = &roots[*n];
            quote!(::bails::markup::Form::new(#variation, #style, #tag, #roots))
        });
        let fragment_roots = statics.fragment_roots.iter().map(|(markup, _)| markup);
        Some(quote! {
            pub(super) const MODULE: &str = ::core::module_path!();
            pub(super) static FORMS: ::bails::markup::Forms =
                ::bails::markup::Forms::new(&[&#root_markup #(, &#fragment_roots)*], &[#(#entries),*]);
            #(#modules)*
        })
    } else {
        None
    };
    let with_forms = has_forms.then(|| quote!(.with_forms(&FORMS, 0)));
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
        // Each defaults to `()`, so that the struct can be named as a type without them, as a visitor does (#1378); not
        // beside a layout's, whose bound `()` does not meet.
        let default = layout_field.is_none().then(|| quote!(= ()));
        quote!(#(#attrs)* #vis struct #ident<#(#params #default),*> { #(pub #fields: #generics),* })
    };
    let with_methods = level.with_methods(ident, layout_field.as_ref());
    let nested: Vec<&TokenStream> = level.module_items.iter().chain(&fragment_items).collect();
    let nested_module = (!nested.is_empty()).then(|| {
        quote! {
            /// The structs for the elements of the template that hold nested `bails:id`s, and for its fragments.
            #[allow(dead_code)]
            #vis mod #module { #(#nested)* }
        }
    });
    let markup_fn_name = format_ident!("{}_markup", module);
    let markup_fn = quote! {
        /// The template's root markup, without naming the struct's parameters (#261).
        #[allow(dead_code)]
        #vis fn #markup_fn_name() -> &'static ::bails::Markup {
            #markup_body
        }
    };
    // A border's struct is no component alone: `Border` renders it around a body (#943).
    let template_trait = if is_border {
        format_ident!("BorderTemplate")
    } else {
        format_ident!("Template")
    };
    // A layout's struct is the one the templates that extend it hold.
    let layout_impl = is_layout.then(|| {
        quote! {
            impl<#(#params),*> ::bails::markup::LayoutOf<#own_key> for #ident<#(#generics),*> {}
        }
    });

    Ok(quote! {
        #definition

        #with_methods

        #nested_module

        #markup_fn

        #[doc(hidden)]
        mod #statics_module {
            #(const _: &[u8] = include_bytes!(#files);)*
            #source
            #[cfg(debug_assertions)]
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD)#with_forms.read_from(&SOURCE, 0);
            #[cfg(not(debug_assertions))]
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD)#with_forms;
            pub(super) static HEAD: [::bails::markup::HeadPart; #head_count] = [#(#head_items),*];
            #(#statics_items)*
            #registration
            #form_items
        }

        impl<#(#params),*> ::bails::#template_trait for #ident<#(#generics),*> {
            fn markup() -> &'static ::bails::Markup {
                #markup_body
            }
        }

        #layout_impl

        #(#impls)*
    })
}

/// The body of a `Template::markup` that gives the root `markup` of `statics_module`: in a build with debug
/// assertions, as development mode read it again, when it did (#255), or its form in another language (#245).
fn markup_body(statics_module: &Ident, markup: &Ident, forms: bool) -> TokenStream {
    let root = if forms {
        quote!(::bails::markup::__private::chosen(&#statics_module::#markup))
    } else {
        quote!(&#statics_module::#markup)
    };
    quote! {
        if ::core::cfg!(debug_assertions) {
            ::bails::markup::__private::current(#root)
        } else {
            #root
        }
    }
}

/// What the forms of a template in other languages are checked against (#245).
struct Own<'a> {
    label: &'a str,
    layouts: &'a [&'a str],
    files: &'a [String],
    is_layout: bool,
    is_border: bool,
    root: Vec<Shape>,
    fragments: Vec<(String, Vec<Shape>)>,
    keep_whitespace: bool,
    strip_comments: bool,
}

/// The module of the statics of the `n`-th form, named by its first key `key`, and its roots (#245).
fn form_module(
    path: &LitStr,
    n: usize,
    key: &str,
    chain: Vec<Read>,
    own: &Own<'_>,
) -> syn::Result<(TokenStream, TokenStream)> {
    let at = |message: String| syn::Error::new(path.span(), message);
    let label = own.label;
    let forms: Vec<String> = chain
        .iter()
        .zip(own.files)
        .filter(|(read, file)| read.file.to_string_lossy() != file.as_str())
        .map(|(read, _)| format!("`{}`", read.label))
        .collect();
    let named = format!("{}, the form of `{label}` in `{key}`,", forms.join(" and "));
    if chain[0].template.child.is_some() != own.is_layout {
        let (holds, own_holds) = if own.is_layout { ("no", "one") } else { ("a", "none") };
        return Err(at(format!(
            "{named} holds {holds} <bails:child/>, where `{label}` holds {own_holds}: a form is a layout \
             when its template's file is"
        )));
    }
    if chain[0].template.border != own.is_border {
        let (is, own_is) = if own.is_border {
            ("is no <bails:border>", "is one")
        } else {
            ("is a <bails:border>", "is none")
        };
        return Err(at(format!(
            "{named} {is}, where `{label}` {own_is}: a form is a border when its template's file is"
        )));
    }
    let labels: Vec<String> = chain.iter().map(|read| read.label.clone()).collect();
    let hashes: Vec<u64> = chain
        .iter()
        .map(|read| bails_template::content_hash(read.source.as_bytes()))
        .collect();
    let merged = layouts::merge(chain).map_err(at)?;
    let files: Vec<String> = merged
        .files
        .iter()
        .map(|file| file.to_string_lossy().into_owned())
        .collect();
    let names: Vec<&str> = merged.fragments.iter().map(|fragment| fragment.name.as_str()).collect();
    let own_names: Vec<&str> = own.fragments.iter().map(|(name, _)| name.as_str()).collect();
    if names != own_names {
        let fragments = |names: &[&str]| match names {
            [] => "no fragments".to_owned(),
            [name] => format!("the fragment `{name}`"),
            names => format!("the fragments {}", shape::listed(names)),
        };
        return Err(at(format!(
            "{named} holds {}, where `{label}` holds {}: a form holds its template's fragments, in the \
             same order",
            fragments(&names),
            fragments(&own_names)
        )));
    }
    let other = |place: String, change: String| {
        at(format!(
            "{named} has other components than `{label}`: {place}{change}. A form holds the same bails:ids as its \
             template's file, in the same order, of the same kinds, in the same enclosures, so the same struct renders \
             both"
        ))
    };
    shape::compare(&own.root, &shape::of(&merged.root), "").map_err(|change| other(String::new(), change))?;
    for ((name, shapes), fragment) in own.fragments.iter().zip(&merged.fragments) {
        shape::compare(shapes, &shape::of(&fragment.root), "")
            .map_err(|change| other(format!("in the fragment `{name}`, "), change))?;
    }

    let mut statics = Statics {
        items: Vec::new(),
        next: 0,
        template: format_ident!("TEMPLATE"),
        fragment: false,
        enclosure: None,
        fragment_roots: Vec::new(),
        assets: Vec::new(),
        problem: None,
        module: quote!(super::MODULE),
        forms: false,
    };
    let root_markup = statics.markup(&merged.root);
    let head_items = statics.head(&merged.head).map_err(at)?;
    let head_count = head_items.len();
    let layout_labels = own.layouts;
    for (k, fragment) in merged.fragments.iter().enumerate() {
        let info = format_ident!("FRAGMENT_{k}");
        let place = k + 1;
        statics.items.push(quote! {
            #[cfg(debug_assertions)]
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD)
                    .with_forms(&super::FORMS, #place)
                    .read_from(&SOURCE, #place);
            #[cfg(not(debug_assertions))]
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD).with_forms(&super::FORMS, #place);
        });
        let template = std::mem::replace(&mut statics.template, info);
        statics.fragment = true;
        let markup = statics.markup(&fragment.root);
        statics.fragment = false;
        statics.template = template;
        statics.fragment_roots.push((markup.clone(), fragment.name.clone()));
        statics.register_labels(&fragment.root, &markup);
        if fragment.root.has_messages() {
            statics.items.push(quote! {
                ::bails::text::__private::inventory::submit! {
                    ::bails::text::__private::TemplateTexts::new(&#markup)
                }
            });
        }
    }
    let has_messages = merged.root.has_messages()
        || merged.head.iter().any(|piece| match piece {
            HeadPiece::Markup { body, .. } => template::has_messages(body),
            HeadPiece::Style(_)
            | HeadPiece::Script(_)
            | HeadPiece::StylePath(_)
            | HeadPiece::ScriptPath(_)
            | HeadPiece::Asset { .. } => false,
        });
    // Its texts are checked as the template's (`Texts::check`).
    let registration = has_messages.then(|| {
        quote! {
            ::bails::text::__private::inventory::submit! {
                ::bails::text::__private::TemplateTexts::new(&#root_markup)
            }
        }
    });
    statics.register_labels(&merged.root, &root_markup);
    let crate_dir = crate::asset::crate_dir();
    let (keep_whitespace, strip_comments) = (own.keep_whitespace, own.strip_comments);
    let fragment_roots: Vec<&Ident> = statics.fragment_roots.iter().map(|(markup, _)| markup).collect();
    let fragment_names = statics.fragment_roots.iter().map(|(_, name)| name);
    let own_files = own.files;
    if let Some(problem) = statics.problem.take() {
        return Err(at(problem));
    }
    let items = &statics.items;
    let module = format_ident!("form_{n}");
    let doc = format!("The statics of the form of `{label}` in `{key}` (#245).");
    let tokens = quote! {
        #[doc = #doc]
        pub(super) mod #module {
            #(const _: &[u8] = include_bytes!(#files);)*
            #[cfg(debug_assertions)]
            pub(super) static SOURCE: ::bails::markup::__private::Source = ::bails::markup::__private::Source::new(
                &[#(#files),*],
                &[#(#hashes),*],
                #crate_dir,
                &[&#root_markup #(, &#fragment_roots)*],
                &[#(#fragment_names),*],
                #keep_whitespace,
                #strip_comments,
            )
            .of_form(&[#(#labels),*], &[#(#own_files),*]);
            #[cfg(debug_assertions)]
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD)
                    .with_forms(&super::FORMS, 0)
                    .read_from(&SOURCE, 0);
            #[cfg(not(debug_assertions))]
            pub(super) static TEMPLATE: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD).with_forms(&super::FORMS, 0);
            pub(super) static HEAD: [::bails::markup::HeadPart; #head_count] = [#(#head_items),*];
            #(#items)*
            #registration
        }
    };
    let roots = quote!(&[&#module::#root_markup #(, &#module::#fragment_roots)*]);
    Ok((tokens, roots))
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

/// The `PageAttribute` of a `bails:page` (#159).
fn page_attribute(attribute: &template::PageAttribute) -> TokenStream {
    let template::PageAttribute {
        page,
        query,
        fragment,
        class,
        current_class,
        current_disabled,
        label,
        line,
        column,
    } = attribute;
    let class = match class {
        Some(class) => quote!(::core::option::Option::Some(#class)),
        None => quote!(::core::option::Option::None),
    };
    let location = format!("{label}:{line}:{column}");
    quote! {
        ::bails::markup::PageAttribute::new(#page, #query, #class, #current_class, #current_disabled, #location)
            .with_fragment(#fragment)
    }
}

/// The `LabelFor` of a `bails:for` (#316).
fn label_for(label: &template::LabelFor) -> TokenStream {
    let target = &label.target;
    let location = format!("{}:{}:{}", label.label, label.line, label.column);
    let class = label.class.as_ref().map(|class| quote!(.with_class(#class)));
    quote!(::bails::markup::LabelFor::new(&[#(#target),*], #location) #class)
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
    /// The path below which the `bails:asset`s are named (#245).
    module: TokenStream,
    /// The `static`s of the files the markup names with `bails:asset` (#1814), each once.
    assets: Vec<(PathBuf, Ident)>,
    /// What is wrong with the first of them that cannot be an asset.
    problem: Option<String>,
    /// Whether the template has forms in other languages, among whose roots its structs choose (#245).
    forms: bool,
}

impl Statics {
    /// Registers `markup`, the root `root` was written as, when it has labels, so messages find the names of its fields
    /// (#1583).
    fn register_labels(&mut self, root: &Slot, markup: &Ident) {
        if template::has_labels(&root.body) {
            let name = format!("::{markup}");
            self.items.push(quote! {
                ::bails::text::__private::inventory::submit! {
                    ::bails::text::__private::TemplateLabels::new(
                        &#markup,
                        ::core::concat!(::core::module_path!(), #name),
                    )
                }
            });
        }
    }

    /// The nodes of `body`; adds the names of the `static`s of its ids, those inside its enclosures too, to `ids`.
    fn nodes(&mut self, body: &[Piece], ids: &mut Vec<Ident>) -> Vec<TokenStream> {
        let mut nodes = Vec::new();
        for piece in body {
            if let Piece::Message {
                key,
                label,
                line,
                column,
                parts,
            } = piece
            {
                // A message with children (#263): its node, then the nodes of each child, which it places.
                let location = format!("{label}:{line}:{column}");
                let mut message = quote!(::bails::markup::Message::new(#key, #location));
                let mut after = Vec::new();
                if !parts.is_empty() {
                    let mut made = Vec::new();
                    for part in parts {
                        let part_nodes = self.nodes(&part.body, ids);
                        let (name, count) = (&part.name, part_nodes.len());
                        made.push(quote!(::bails::markup::MessagePart::new(#name, #count)));
                        after.extend(part_nodes);
                    }
                    let n = self.next;
                    self.next += 1;
                    let statics = format_ident!("PARTS_{n}");
                    let count = made.len();
                    self.items.push(quote! {
                        pub(super) static #statics: [::bails::markup::MessagePart; #count] = [#(#made),*];
                    });
                    message = quote!(#message.with_parts(&#statics));
                }
                nodes.push(quote!(::bails::markup::Node::Message(#message)));
                nodes.extend(after);
                continue;
            }
            nodes.extend(self.node(piece, ids));
        }
        nodes
    }

    /// The node of `piece`, but a message; adds the name of the `static` of its id to `ids`.
    fn node(&mut self, piece: &Piece, ids: &mut Vec<Ident>) -> Option<TokenStream> {
        match piece {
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
            Piece::Message { .. } => None,
            Piece::MessageAttribute(attribute) => {
                let attribute = message_attribute(attribute);
                Some(quote!(::bails::markup::Node::MessageAttribute(#attribute)))
            }
            Piece::PathAttribute(attribute) => {
                let attribute = self.path_attribute(attribute);
                Some(quote!(::bails::markup::Node::PathAttribute(#attribute)))
            }
            Piece::PageAttribute(attribute) => {
                let attribute = page_attribute(attribute);
                // Registered, so the application checks the name when it is built.
                self.items.push(quote! {
                    ::bails::markup::__private::inventory::submit! {
                        ::bails::markup::__private::TemplatePageLink::new(#attribute)
                    }
                });
                Some(quote!(::bails::markup::Node::PageAttribute(#attribute)))
            }
            Piece::LabelFor(label) => {
                let label = label_for(label);
                Some(quote!(::bails::markup::Node::LabelFor(#label)))
            }
            Piece::LabelText(label) => {
                let label = label_for(label);
                Some(quote!(::bails::markup::Node::LabelText(#label)))
            }
            Piece::LabelName(name) => {
                let field = label_for(&name.field);
                let nodes = self.nodes(&name.body, ids);
                let body = format_ident!("BODY_{}", self.next);
                self.next += 1;
                let count = nodes.len();
                self.items
                    .push(quote!(pub(super) static #body: [::bails::markup::Node; #count] = [#(#nodes),*];));
                Some(quote! {
                    ::bails::markup::Node::LabelName(::bails::markup::LabelName::new(#field, &#body))
                })
            }
            // Where the content of a template that extends this one goes: nothing, rendered alone.
            Piece::Child => None,
            Piece::Nonce => Some(quote!(::bails::markup::Node::Nonce)),
            Piece::Body => Some(quote!(::bails::markup::Node::Body)),
            Piece::HeadItems(place) => {
                let location = format!("{}:{}:{}", place.label, place.line, place.column);
                let name = match &place.name {
                    Some(name) => quote!(::core::option::Option::Some(#name)),
                    None => quote!(::core::option::Option::None),
                };
                Some(quote! {
                    ::bails::markup::Node::HeadItems(::bails::markup::HeadPlace::new(#name, #location))
                })
            }
        }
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
                let labelled = slot.labelled.then(|| quote!(.labelled()));
                self.items.push(quote! {
                    pub(super) static #markup: ::bails::Markup = ::bails::Markup::new(
                        #id,
                        #element,
                        &#body,
                        #location,
                    ).of(&#template)#children #in_enclosure #labelled;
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
        let paths = (!element.paths.is_empty()).then(|| {
            let statics = format_ident!("PATHS_{n}");
            let count = element.paths.len();
            let paths: Vec<TokenStream> = element.paths.iter().map(|path| self.path_attribute(path)).collect();
            self.items.push(quote! {
                pub(super) static #statics: [::bails::markup::PathAttribute; #count] = [#(#paths),*];
            });
            quote!(.with_paths(&#statics))
        });
        let label = element.label_for.as_ref().map(|label| {
            let label = label_for(label);
            quote!(.with_label_for(#label))
        });
        quote!(::bails::markup::Element::new(#name, &#attributes, ::bails::markup::ElementKind::#kind)#paths #messages #label)
    }

    /// The `PathAttribute` of a `bails:href` (#331), or of a `bails:asset` (#1814), writing the `static` of its file.
    fn path_attribute(&mut self, attribute: &template::PathAttribute) -> TokenStream {
        let template::PathAttribute { name, path, asset } = attribute;
        let Some(asset) = asset else {
            return quote!(::bails::markup::PathAttribute::new(#name, #path));
        };
        if let Some((_, known)) = self.assets.iter().find(|(file, _)| *file == asset.file) {
            return quote!(::bails::markup::PathAttribute::asset(#name, &#known));
        }
        // Named by its place in its package, not by the template's module, so the pages that share a layout share the
        // URL of its pictures.
        let named = package_path(&asset.file).unwrap_or_else(|| format!("templates/{path}"));
        let expression = match bails_template::assets::path_problem(&named) {
            Some(problem) => Err(problem),
            None => crate::asset::with_forms(
                &quote!(::bails::asset::Asset::__in_package),
                &self.module,
                &named,
                &asset.file,
                asset.content_type,
                &crate::asset::crate_dir(),
            ),
        };
        let expression = expression.unwrap_or_else(|problem| {
            self.problem.get_or_insert(problem);
            quote!()
        });
        let ident = format_ident!("ASSET_{}", self.next);
        self.next += 1;
        self.items.push(quote! {
            pub(super) static #ident: ::bails::asset::Asset = #expression;
            ::bails::asset::__private::inventory::submit! {
                ::bails::asset::__private::TemplateAsset(&#ident)
            }
        });
        self.assets.push((asset.file.clone(), ident.clone()));
        quote!(::bails::markup::PathAttribute::asset(#name, &#ident))
    }

    /// The parts of the template's `<bails:head>`s, writing the `static`s of their markup.
    ///
    /// # Errors
    ///
    /// When an asset's minified form (#323) or form in another language (#245) is not one it may take.
    fn head(&mut self, head: &[HeadPiece]) -> Result<Vec<TokenStream>, String> {
        head.iter()
            .map(|piece| match piece {
                HeadPiece::Style(url) => Ok(quote!(::bails::markup::HeadPart::Style(#url))),
                HeadPiece::Script(url) => Ok(quote!(::bails::markup::HeadPart::Script(#url))),
                HeadPiece::StylePath(path) => Ok(quote!(::bails::markup::HeadPart::StylePath(#path))),
                HeadPiece::ScriptPath(path) => Ok(quote!(::bails::markup::HeadPart::ScriptPath(#path))),
                HeadPiece::Asset {
                    kind, path, template, ..
                } => {
                    let n = self.next;
                    self.next += 1;
                    let name = format_ident!("ASSET_{n}");
                    let template = template.as_ref().expect("the merge sets the template's file");
                    let file = template.parent().unwrap_or(Path::new("")).join(path);
                    let (content_type, part) = match kind {
                        AssetKind::Style => ("text/css; charset=utf-8", quote!(StyleAsset)),
                        AssetKind::Script => ("text/javascript; charset=utf-8", quote!(ScriptAsset)),
                    };
                    // With its minified form, `cart.min.css` (#323), and its forms in other languages, `cart.es.css`
                    // (#245); the file is recorded only with debug assertions, as by `asset!`. The asset is
                    // registered, so every application serves it.
                    let asset = crate::asset::with_forms(
                        &quote!(::bails::asset::Asset::__in_template),
                        &self.module,
                        path,
                        &file,
                        content_type,
                        &crate::asset::crate_dir(),
                    )?;
                    self.items.push(quote! {
                        pub(super) static #name: ::bails::asset::Asset = #asset;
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
    let has_forms = statics.forms;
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
        let with_forms = has_forms.then(|| quote!(.with_forms(&FORMS, #place)));
        // A `static`, never a `const`: its address tells the fragment's markup from the template's (`Scope::down`). In a
        // build with debug assertions it knows its files, which development mode reads again (#255).
        statics.items.push(quote! {
            #[cfg(debug_assertions)]
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD)#with_forms
                    .read_from(&SOURCE, #place);
            #[cfg(not(debug_assertions))]
            pub(super) static #info: ::bails::markup::TemplateInfo =
                ::bails::markup::TemplateInfo::new(#label, &[#(#layout_labels),*], &HEAD)#with_forms;
        });
        let template = std::mem::replace(&mut statics.template, info);
        statics.fragment = true;
        let markup = statics.markup(root);
        statics.fragment = false;
        statics.template = template;
        statics.fragment_roots.push((markup.clone(), fragment.name.clone()));
        statics.register_labels(root, &markup);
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
        let markup_body = markup_body(&statics_module, &markup, has_forms);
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
            items.push(quote!(#[doc = #doc] pub struct #ident<#(#generics = ()),*> { #(pub #fields: #generics),* }));
            items.push(level.with_methods(&ident, None));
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

    /// The `with_<field>` methods of the level's struct `ident`, each of which replaces one field by another of any
    /// type, the layout's by another of the layout's struct (#37).
    fn with_methods(&self, ident: &Ident, layout: Option<&LayoutField>) -> TokenStream {
        if self.fields.is_empty() {
            return TokenStream::new();
        }
        let generics = self.generics();
        let bound = |generic: &Ident| {
            layout.filter(|layout| layout.generic == *generic).map(|layout| {
                let key = layout.key;
                quote!(: ::bails::markup::LayoutOf<#key>)
            })
        };
        let bounds = generics.iter().map(|generic| bound(generic));
        let methods = self.fields.iter().map(|(field, generic)| {
            let name = format_ident!("with_{}", field);
            let doc = format!("The same components, with `{}` replaced.", field.unraw());
            let part_bound = bound(generic);
            let arguments = generics.iter().map(|other| {
                if *other == generic {
                    quote!(__Part)
                } else {
                    quote!(#other)
                }
            });
            let values = self.fields.iter().map(|(other, _)| {
                if other == field {
                    quote!(#other: __part)
                } else {
                    quote!(#other: self.#other)
                }
            });
            quote! {
                #[doc = #doc]
                #[must_use]
                pub fn #name<__Part #part_bound>(self, __part: __Part) -> #ident<#(#arguments),*> {
                    #ident { #(#values),* }
                }
            }
        });
        quote! {
            #[allow(dead_code)]
            impl<#(#generics #bounds),*> #ident<#(#generics),*> {
                #(#methods)*
            }
        }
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
    // Whether each of the level's components is of a deaf type (#842).
    let mut deaf = Vec::new();
    let mut are_deaf = Vec::new();
    // And of a loadless one (#1655).
    let mut loadless = Vec::new();
    // And of a handleless one (#1747).
    let mut handleless = Vec::new();
    let mut module_items = Vec::new();
    if let Some(layout) = layout {
        let generic = &layout.generic;
        let key = layout.key;
        fields.push((format_ident!("layout"), generic.clone()));
        bounds.push(quote!(#generic: ::bails::Children<__S> + ::bails::markup::LayoutOf<#key>));
        deaf.push(quote!(<#generic as ::bails::Children<__S>>::all_deaf()));
        are_deaf.push(quote!(<#generic as ::bails::Children<__S>>::are_deaf(&self.layout)));
        loadless.push(quote!(<#generic as ::bails::Children<__S>>::all_loadless()));
        handleless.push(quote!(<#generic as ::bails::Children<__S>>::all_handleless()));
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
                pub struct #nested_ident<#(#nested_generics = ()),*> { #(pub #nested_fields: #nested_generics),* }
            });
            module_items.push(nested.with_methods(&nested_ident, None));
            if !nested.module_items.is_empty() {
                let name = nested_module.last().expect("a module was pushed");
                let items = &nested.module_items;
                module_items.push(quote!(pub mod #name { #(#items)* }));
            }
            bounds.push(quote! {
                #generic: ::bails::Component<__S> + ::bails::WithChildren<Children: ::bails::ChildrenOf<#nested_path>>
            });
        } else {
            bounds.push(quote!(#generic: ::bails::Component<__S>));
        }
        deaf.push(quote!(<#generic as ::bails::Component<__S>>::deaf()));
        are_deaf.push(quote!(<#generic as ::bails::Component<__S>>::is_deaf(&self.#field)));
        loadless.push(quote!(<#generic as ::bails::Component<__S>>::loadless()));
        handleless.push(quote!(<#generic as ::bails::Component<__S>>::handleless()));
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
    let is_template = matches!(owner, Owner::Template(_)).then(|| {
        quote! {
            fn is_template(&self) -> bool {
                true
            }
        }
    });
    impls.push(quote! {
        #[allow(non_camel_case_types)]
        impl<__S, #(#generics),*> ::bails::Children<__S> for #self_type
        where
            #(#bounds,)*
        {
            fn get(&self, id: &str) -> ::core::option::Option<&dyn ::bails::Component<__S>> {
                #body
            }

            #is_template

            fn all_deaf() -> bool {
                true #(&& #deaf)*
            }

            fn are_deaf(&self) -> bool {
                true #(&& #are_deaf)*
            }

            fn all_loadless() -> bool {
                true #(&& #loadless)*
            }

            fn all_handleless() -> bool {
                true #(&& #handleless)*
            }
        }
    });
    if let Owner::Element = owner {
        // Told by the name of its struct alone, whatever its components are (#1852).
        impls.push(quote! {
            impl<#(#generics),*> ::bails::ChildrenOf<#path> for #self_type {}
        });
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
        assert_eq!(arguments(quote!("a.xml")).unwrap(), (Whitespace::Keep, None));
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
