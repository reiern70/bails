//! The files of assets next to the code or a template (#255): the paths `asset!` and `bails:asset` take, the content
//! types of their extensions, and the names of their minified forms (#323).

use sha2::{Digest, Sha256};

/// The hash of an asset's content that its URL has.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `path` with `hash` before its extension, as the URL of an asset: `img/a-<hash>.svg` for `img/a.svg`.
pub fn with_hash(path: &str, hash: &str) -> String {
    let (stem, extension) = path.rsplit_once('.').unwrap_or((path, ""));
    format!("{stem}-{hash}.{extension}")
}

/// The content types of the extensions an asset's file may have without naming its content type.
pub const CONTENT_TYPES: &[(&str, &str)] = &[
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
    ("apng", "image/apng"),
    ("ico", "image/x-icon"),
    ("cur", "image/x-icon"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("ttc", "font/collection"),
    ("eot", "application/vnd.ms-fontobject"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("ogv", "video/ogg"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("wav", "audio/wav"),
    ("flac", "audio/flac"),
    ("vtt", "text/vtt; charset=utf-8"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("webmanifest", "application/manifest+json"),
    ("wasm", "application/wasm"),
    ("txt", "text/plain; charset=utf-8"),
];

/// The content type of a file with the extension `extension`, in any case, when it is one of [`CONTENT_TYPES`].
pub fn content_type(extension: &str) -> Option<&'static str> {
    CONTENT_TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map(|(_, content_type)| *content_type)
}

/// What is wrong with `path` as the path of an asset's file, relative to the folder of the file that names it: it must
/// be below that folder, its segments of ASCII letters, digits, `.`, `-` and `_`, written with `/`, without `.`, `..`
/// or a leading `/`, as the name of an asset. `None` when it is right.
pub fn path_problem(path: &str) -> Option<String> {
    let below = path.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    });
    (!below).then(|| {
        format!(
            "`{path}` is not a path below the folder of this file: write its segments of ASCII letters, digits, `.`, \
             `-` and `_` with `/`, without `.`, `..` or a leading `/`"
        )
    })
}

/// The name of the minified form of the file named `file`, next to it (#323): `cart.min.js` for `cart.js`, with the
/// same folder and extension. `None` for a file without a stem or an extension, and for a file whose name says it is
/// minified already, `cart.min.js`.
pub fn minified_name(file: &str) -> Option<String> {
    let (stem, extension) = file.rsplit_once('.')?;
    let base = stem.rsplit('/').next().unwrap_or(stem);
    if base.is_empty() || extension.is_empty() || extension.contains('/') || base.ends_with(".min") {
        return None;
    }
    Some(format!("{stem}.min.{extension}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minified_form_is_named_next_to_its_file() {
        assert_eq!(minified_name("cart.js").as_deref(), Some("cart.min.js"));
        assert_eq!(minified_name("styles/cart.css").as_deref(), Some("styles/cart.min.css"));
        assert_eq!(minified_name("a.b/c.d.css").as_deref(), Some("a.b/c.d.min.css"));
        for file in ["cart.min.js", "cart", ".js", "cart.", "a/.js", "a.b/c"] {
            assert_eq!(minified_name(file), None, "{file}");
        }
    }

    #[test]
    fn paths_stay_below_the_folder() {
        for path in ["cart.css", "icons/a.svg", "a.b/c-d_e.js"] {
            assert_eq!(path_problem(path), None, "{path}");
        }
        for path in [
            "",
            "a b.css",
            "é.css",
            "/a.css",
            "../a.css",
            "a/../b.css",
            "./a.css",
            "a//b.css",
            "a\\b.css",
            "a/",
        ] {
            assert!(path_problem(path).is_some(), "{path}");
        }
    }

    #[test]
    fn content_types_follow_the_extension() {
        assert_eq!(content_type("css"), Some("text/css; charset=utf-8"));
        assert_eq!(content_type("SVG"), Some("image/svg+xml"));
        assert_eq!(content_type("csv"), None);
    }
}
