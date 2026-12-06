//! The files of assets next to the code or a template (#255): the paths `asset!` and `bails:asset` take, and the content
//! types of their extensions.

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
    ("ico", "image/x-icon"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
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

#[cfg(test)]
mod tests {
    use super::*;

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
