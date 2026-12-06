//! `asset!("cart.css")`: an asset of a file next to the code (#255), as Wicket's package resources.

use std::path::{Path, PathBuf};

use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{LitStr, Token};

/// What `asset!` is given: the file's path, relative to the file of the code, and a content type, needed when the
/// extension is not one the macro knows.
pub struct AssetInput {
    path: LitStr,
    content_type: Option<LitStr>,
}

impl Parse for AssetInput {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let path: LitStr = input.parse()?;
        let mut content_type = None;
        if input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            content_type = Some(input.parse()?);
            input.parse::<Option<Token![,]>>()?;
        }
        Ok(Self { path, content_type })
    }
}

/// The content types of the extensions `asset!` knows.
const CONTENT_TYPES: &[(&str, &str)] = &[
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("mjs", "text/javascript; charset=utf-8"),
    ("json", "application/json"),
    ("map", "application/json"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("wasm", "application/wasm"),
    ("txt", "text/plain; charset=utf-8"),
];

/// Expands `asset!`, called in `source_file` when the compiler knows it.
pub fn expand(input: &AssetInput, source_file: Option<PathBuf>) -> syn::Result<TokenStream> {
    let relative = input.path.value();
    let error = |message: String| syn::Error::new(input.path.span(), message);
    let segments: Vec<&str> = relative.split('/').collect();
    if relative.contains('\\')
        || segments
            .iter()
            .any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
    {
        return Err(error(format!(
            "`{relative}` is not a path below the folder of this file: write its segments with `/`, without `.`, `..` \
             or a leading `/`"
        )));
    }
    let extension = segments
        .last()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let content_type = match (&input.content_type, &extension) {
        (Some(given), _) => given.value(),
        (None, Some(extension)) => match CONTENT_TYPES.iter().find(|(known, _)| known == extension) {
            Some((_, content_type)) => (*content_type).to_owned(),
            None => {
                return Err(error(format!(
                    "`asset!` knows no content type for `.{extension}`: give it, as \
                     `asset!(\"{relative}\", \"type/subtype\")`"
                )));
            }
        },
        (None, None) => {
            return Err(error(format!(
                "`{relative}` has no extension, so `asset!` knows no content type: give it, as \
                 `asset!(\"{relative}\", \"type/subtype\")`"
            )));
        }
    };
    let module = quote!(::core::module_path!());
    let Some(file) = next_to(source_file, &relative) else {
        // The compiler does not say where the code is: `include_bytes!` finds the file, and nothing is read again.
        return Ok(quote! {
            ::bails::asset::Asset::__in_module(
                #module, #relative, #content_type, ::core::include_bytes!(#relative), ::core::option::Option::None,
            )
        });
    };
    if !file.is_file() {
        return Err(error(format!("cannot find the asset; looked for {}", file.display())));
    }
    let file = file.canonicalize().unwrap_or(file);
    let path = file.to_string_lossy().into_owned();
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR")
        .ok()
        .map(|dir| Path::new(&dir).canonicalize().unwrap_or_else(|_| PathBuf::from(dir)))
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(quote! {
        {
            // The file is recorded only with debug assertions, so a release binary holds no path of the machine it was
            // built on.
            #[cfg(debug_assertions)]
            const __BAILS_SOURCE: ::core::option::Option<&'static ::bails::asset::__private::File> = {
                static FILE: ::bails::asset::__private::File = ::bails::asset::__private::File::new(#path, #crate_dir);
                ::core::option::Option::Some(&FILE)
            };
            #[cfg(not(debug_assertions))]
            const __BAILS_SOURCE: ::core::option::Option<&'static ::bails::asset::__private::File> =
                ::core::option::Option::None;
            ::bails::asset::Asset::__in_module(
                #module, #relative, #content_type, ::core::include_bytes!(#path), __BAILS_SOURCE,
            )
        }
    })
}

/// The file at `relative` next to `source_file`, when the compiler says where that is.
fn next_to(source_file: Option<PathBuf>, relative: &str) -> Option<PathBuf> {
    let source_file = source_file?;
    let source_file = if source_file.is_absolute() {
        source_file
    } else {
        std::env::current_dir().ok()?.join(source_file)
    };
    Some(source_file.parent()?.join(relative))
}
