//! `asset!("cart.css")`: an asset of a file next to the code (#255), as Wicket's package resources, with its minified
//! form when one is next to it, `cart.min.css` (#323).

use std::path::{Path, PathBuf};

use bails_template::{assets, css};
use proc_macro2::{Literal, TokenStream};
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

/// Expands `asset!`, called in `source_file` when the compiler knows it.
pub fn expand(input: &AssetInput, source_file: Option<PathBuf>) -> syn::Result<TokenStream> {
    let relative = input.path.value();
    let error = |message: String| syn::Error::new(input.path.span(), message);
    if let Some(problem) = assets::path_problem(&relative) {
        return Err(error(problem));
    }
    let extension = relative
        .rsplit('/')
        .next()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, extension)| extension);
    let content_type = match (&input.content_type, extension) {
        (Some(given), _) => given.value(),
        (None, Some(extension)) => match assets::content_type(extension) {
            Some(content_type) => content_type.to_owned(),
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
    let constructor = quote!(::bails::asset::Asset::__in_module);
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
    with_forms(&constructor, &module, &relative, &file, &content_type, &crate_dir()).map_err(error)
}

/// The expression of the asset of `file`, with its minified form (#323) and its forms in styles and languages (#245).
///
/// # Errors
///
/// When a minified form or a form in another language is not one it may take.
pub fn with_forms(
    constructor: &TokenStream,
    module: &TokenStream,
    relative: &str,
    file: &Path,
    content_type: &str,
    crate_dir: &str,
) -> Result<TokenStream, String> {
    let own = one(constructor, module, relative, file, content_type, crate_dir)?;
    let forms = bails_template::forms::forms_of(file)?;
    if forms.is_empty() {
        return Ok(own);
    }
    let mut statics = Vec::new();
    let mut entries = Vec::new();
    for (k, form) in forms.iter().enumerate() {
        let relative = match relative.rsplit_once('/') {
            Some((folder, _)) => format!("{folder}/{}", form.name),
            None => form.name.clone(),
        };
        let expression = one(constructor, module, &relative, &form.file, content_type, crate_dir)?;
        let ident = quote::format_ident!("__BAILS_FORM_{k}");
        statics.push(quote!(static #ident: ::bails::asset::Asset = #expression;));
        if form.variation.is_some() {
            return Err(format!(
                "`{}` is a form of an asset in a variation, which only a component's template has: an asset's form is \
                 in a style, a language or both",
                form.name
            ));
        }
        let [style, tag] = [&form.style, &form.tag].map(|value| value.as_deref().unwrap_or_default());
        entries.push(quote!((#style, #tag, &#ident)));
    }
    Ok(quote! {
        {
            #(#statics)*
            (#own).with_forms(&[#(#entries),*])
        }
    })
}

/// The expression of the asset of `file` alone, with its minified form.
fn one(
    constructor: &TokenStream,
    module: &TokenStream,
    relative: &str,
    file: &Path,
    content_type: &str,
    crate_dir: &str,
) -> Result<TokenStream, String> {
    let is_sheet = content_type.to_ascii_lowercase().starts_with("text/css");
    let mut files = Vec::new();
    let mut bytes_of = |file: &Path| -> Result<TokenStream, String> {
        let path = file.to_string_lossy();
        let sheet = match is_sheet {
            true => Sheet::read(relative, file, crate_dir, &mut Vec::new())?,
            false => None,
        };
        let Some(sheet) = sheet else {
            return Ok(quote!(::core::include_bytes!(#path)));
        };
        for named in sheet.files {
            if !files.iter().any(|known: &Named| known.written == named.written) {
                files.push(named);
            }
        }
        let bytes = Literal::byte_string(sheet.text.as_bytes());
        // Cargo compiles the crate again when the sheet changes.
        Ok(quote!({
            const _: &[u8] = ::core::include_bytes!(#path);
            #bytes
        }))
    };
    let canonical = file.canonicalize().unwrap_or_else(|_| file.to_owned());
    let bytes = bytes_of(&canonical)?;
    let minified = match minified_sibling(file, crate_dir)? {
        Some(minified) => {
            let minified = bytes_of(&minified)?;
            quote!(.minified(#minified))
        }
        None => quote!(),
    };
    let path = canonical.to_string_lossy().into_owned();
    let mut statics = Vec::new();
    let mut entries = Vec::new();
    for (k, named) in files.iter().enumerate() {
        let ident = quote::format_ident!("__BAILS_FILE_{k}");
        let expression = one(
            constructor,
            module,
            &named.relative,
            &named.file,
            named.content_type,
            crate_dir,
        )?;
        statics.push(quote!(static #ident: ::bails::asset::Asset = #expression;));
        let written = &named.written;
        entries.push(quote!((#written, &#ident)));
    }
    let with_files = match entries.is_empty() {
        true => quote!(),
        false => quote!(.__with_files(&[#(#entries),*])),
    };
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
            #(#statics)*
            #constructor(#module, #relative, #content_type, #bytes, __BAILS_SOURCE)#with_files #minified
        }
    })
}

/// A file a style sheet names with a relative URL (#1813).
struct Named {
    /// The path, as the sheet writes it.
    written: String,
    /// The path relative to the folder of the code or the template, which may start with `../`.
    relative: String,
    /// The file.
    file: PathBuf,
    content_type: &'static str,
}

/// A style sheet that names files with relative URLs, as it is served (#1813).
struct Sheet {
    /// Its text, with the hash of each file in its URL.
    text: String,
    /// The files, each once.
    files: Vec<Named>,
}

impl Sheet {
    /// The sheet of `file`, at `relative` from the folder of the code or the template; `None` when it names no file.
    /// `above` are the sheets that import it.
    ///
    /// # Errors
    ///
    /// When it cannot be read, or names a file that is not there, is outside the crate's directory `crate_dir` or
    /// cannot be an asset.
    fn read(relative: &str, file: &Path, crate_dir: &str, above: &mut Vec<PathBuf>) -> Result<Option<Self>, String> {
        let problem = |problem: String| format!("the style sheet `{relative}` {problem}");
        let bytes = std::fs::read(file).map_err(|error| problem(format!("cannot be read: {error}")))?;
        let text = String::from_utf8(bytes).map_err(|_| problem("is not UTF-8".into()))?;
        above.push(file.to_owned());
        let mut files: Vec<Named> = Vec::new();
        let written = css::rewrite(&text, &mut |path| {
            let named = Named::find(path, relative, file, crate_dir)?;
            let hash = named.hash(crate_dir, above)?;
            if !files.iter().any(|known| known.written == named.written) {
                files.push(named);
            }
            Ok(Some(assets::with_hash(path, &hash)))
        })
        .map_err(problem)?;
        above.pop();
        Ok((!files.is_empty()).then_some(Self { text: written, files }))
    }
}

impl Named {
    /// The file at the path `path` of the sheet `sheet`, whose file is `sheet_file`.
    fn find(path: &str, sheet: &str, sheet_file: &Path, crate_dir: &str) -> Result<Self, String> {
        let relative = css::beside(sheet, path);
        let below = relative.trim_start_matches("../");
        if assets::path_problem(below).is_some() {
            return Err(format!(
                "names `{path}`, which is not the path of a file as an asset has it: write its segments of ASCII \
                 letters, digits, `.`, `-` and `_`"
            ));
        }
        let looked = sheet_file.with_file_name("").join(path);
        let file = looked
            .canonicalize()
            .ok()
            .filter(|file| file.is_file())
            .ok_or_else(|| format!("names `{path}`: cannot find the file; looked for {}", looked.display()))?;
        if !crate_dir.is_empty() && !file.starts_with(crate_dir) {
            return Err(format!("names `{path}`, a file outside the crate's directory"));
        }
        let content_type = Path::new(below)
            .extension()
            .and_then(|extension| assets::content_type(extension.to_str()?))
            .ok_or_else(|| format!("names `{path}`, a file whose extension has no content type that Bails knows"))?;
        Ok(Self {
            written: path.to_owned(),
            relative,
            file,
            content_type,
        })
    }

    /// The hash in the file's URL: of what is served, so of an imported sheet with its own files' hashes.
    fn hash(&self, crate_dir: &str, above: &mut Vec<PathBuf>) -> Result<String, String> {
        if self.content_type.starts_with("text/css") {
            if above.contains(&self.file) {
                return Err(format!("imports `{}`, which imports it back", self.written));
            }
            if let Some(sheet) = Sheet::read(&self.relative, &self.file, crate_dir, above)? {
                return Ok(assets::hash(sheet.text.as_bytes()));
            }
        }
        let bytes = std::fs::read(&self.file)
            .map_err(|error| format!("names `{}`, which cannot be read: {error}", self.written))?;
        Ok(assets::hash(&bytes))
    }
}

/// The minified form of the asset whose file is `file`, as written next to the code or the template (#323): the
/// canonical path of the file next to it named as [`assets::minified_name`] says, `cart.min.js` for `cart.js`, when
/// there is one. Only that name, next to the file, is looked for.
///
/// # Errors
///
/// When it is there but cannot be read, is not a file, or is outside the crate's directory `crate_dir`, as through a
/// symbolic link: what a request serves must not come from elsewhere, so the build stops rather than leave it out.
pub fn minified_sibling(file: &Path, crate_dir: &str) -> Result<Option<PathBuf>, String> {
    let Some(name) = file
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(assets::minified_name)
    else {
        return Ok(None);
    };
    let minified = file.with_file_name(name);
    if minified.symlink_metadata().is_err() {
        return Ok(None);
    }
    let canonical = minified.canonicalize().map_err(|error| {
        format!(
            "cannot read the minified form of the asset, {}: {error}",
            minified.display()
        )
    })?;
    if !canonical.is_file() {
        return Err(format!(
            "the minified form of the asset, {}, is not a file",
            minified.display()
        ));
    }
    if !crate_dir.is_empty() && !canonical.starts_with(crate_dir) {
        return Err(format!(
            "the minified form of the asset, {}, is outside the crate's directory, as through a symbolic link: move \
             it next to the asset, or remove it",
            minified.display()
        ));
    }
    Ok(Some(canonical))
}

/// The canonical directory of the crate being compiled, out of which development mode reads no file.
pub fn crate_dir() -> String {
    std::env::var("CARGO_MANIFEST_DIR")
        .ok()
        .map(|dir| Path::new(&dir).canonicalize().unwrap_or_else(|_| PathBuf::from(dir)))
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A new empty folder, the crate's directory of a test, and inside it the folder of its code.
    fn folders(test: &str) -> (PathBuf, PathBuf) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let root = std::env::temp_dir().join(format!("bails-minified-{test}-{}-{nanos}", std::process::id()));
        let code = root.join("crate").join("src");
        std::fs::create_dir_all(&code).unwrap();
        (root.canonicalize().unwrap(), code.canonicalize().unwrap())
    }

    fn crate_dir(root: &Path) -> String {
        root.join("crate").to_string_lossy().into_owned()
    }

    #[test]
    fn the_minified_form_is_the_file_next_to_the_asset() {
        let (root, code) = folders("next");
        std::fs::write(code.join("cart.js"), "export const cart = 1;").unwrap();
        assert_eq!(minified_sibling(&code.join("cart.js"), &crate_dir(&root)), Ok(None));

        std::fs::write(code.join("cart.min.js"), "export const cart=1;").unwrap();
        assert_eq!(
            minified_sibling(&code.join("cart.js"), &crate_dir(&root)),
            Ok(Some(code.join("cart.min.js")))
        );

        // A file named as minified has no minified form of its own.
        std::fs::write(code.join("cart.min.min.js"), "").unwrap();
        assert_eq!(minified_sibling(&code.join("cart.min.js"), &crate_dir(&root)), Ok(None));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_minified_form_that_is_not_a_file_stops_the_build() {
        let (root, code) = folders("folder");
        std::fs::create_dir(code.join("cart.min.js")).unwrap();
        let problem = minified_sibling(&code.join("cart.js"), &crate_dir(&root)).unwrap_err();
        assert!(problem.contains("is not a file"), "{problem}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_minified_form_outside_the_crate_stops_the_build() {
        let (root, code) = folders("outside");
        std::fs::write(root.join("secret.js"), "secret").unwrap();
        std::os::unix::fs::symlink(root.join("secret.js"), code.join("cart.min.js")).unwrap();
        let problem = minified_sibling(&code.join("cart.js"), &crate_dir(&root)).unwrap_err();
        assert!(problem.contains("outside the crate's directory"), "{problem}");

        std::fs::remove_file(code.join("cart.min.js")).unwrap();
        std::os::unix::fs::symlink(root.join("missing.js"), code.join("cart.min.js")).unwrap();
        let problem = minified_sibling(&code.join("cart.js"), &crate_dir(&root)).unwrap_err();
        assert!(problem.contains("cannot read the minified form"), "{problem}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_style_sheet_has_the_hashes_of_the_files_it_names() {
        let (root, code) = folders("sheet");
        let read = |relative: &str| Sheet::read(relative, &code.join(relative), &crate_dir(&root), &mut Vec::new());
        std::fs::create_dir(code.join("css")).unwrap();
        std::fs::write(code.join("a.svg"), "<svg/>").unwrap();
        std::fs::write(code.join("css/none.css"), "a { b: url(/a.svg) }").unwrap();
        assert!(read("css/none.css").unwrap().is_none());

        std::fs::write(code.join("css/a.css"), "a { b: url(../a.svg), url(../a.svg#c) }").unwrap();
        std::fs::write(code.join("css/b.css"), "@import 'a.css';").unwrap();
        let hash = assets::hash(b"<svg/>");
        let a = read("css/a.css").unwrap().unwrap();
        assert_eq!(
            a.text,
            format!("a {{ b: url(../a-{hash}.svg), url(../a-{hash}.svg#c) }}")
        );
        assert_eq!(a.files.len(), 1);
        assert_eq!(
            (a.files[0].relative.as_str(), a.files[0].content_type),
            ("a.svg", "image/svg+xml")
        );
        let b = read("css/b.css").unwrap().unwrap();
        assert_eq!(b.text, format!("@import 'a-{}.css';", assets::hash(a.text.as_bytes())));

        std::fs::write(root.join("far.svg"), "").unwrap();
        std::fs::write(code.join("b.what"), "").unwrap();
        for (text, problem) in [
            ("@import 'c.css';", "imports `c.css`, which imports it back"),
            ("a { b: url(d.svg) }", "names `d.svg`: cannot find the file"),
            ("a { b: url(../../../far.svg) }", "outside the crate's directory"),
            ("a { b: url(../b.what) }", "no content type"),
            ("a { b: url(a%20b.svg) }", "not the path of a file"),
            ("a { b: url(../a.svg", "does not end"),
        ] {
            std::fs::write(code.join("css/c.css"), text).unwrap();
            let refused = read("css/c.css").err().unwrap();
            assert!(refused.starts_with("the style sheet `css/c.css` "), "{refused}");
            assert!(refused.contains(problem), "{refused}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_inside_the_crate_is_followed() {
        let (root, code) = folders("inside");
        std::fs::write(code.join("built.js"), "export const cart=1;").unwrap();
        std::os::unix::fs::symlink(code.join("built.js"), code.join("cart.min.js")).unwrap();
        assert_eq!(
            minified_sibling(&code.join("cart.js"), &crate_dir(&root)),
            Ok(Some(code.join("built.js")))
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
