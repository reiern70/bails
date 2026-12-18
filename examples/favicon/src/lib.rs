//! Bails' favicon, from [`docs/logo/`](../../../docs/logo/) (#101), which the examples serve on Axum next to their
//! application: the icon as an SVG; as PNGs of 16 px, drawn pixel by pixel, and of 32 px for the browsers' tabs; of
//! 180 px for Apple's home screens; and of 512 px for the rest.
//!
//! An example's router starts from these routes, and Bails answers the rest, as its fallback:
//!
//! ```ignore
//! let router = favicon::routes().bails(counter::app(Mode::Development));
//! ```
//!
//! The examples' layout, `examples/layout.html`, which their pages extend, links the files in its `<head>`:
//!
//! ```html
//! <link rel="icon" bails:href="/favicon.svg" type="image/svg+xml">
//! <link rel="icon" bails:href="/favicon-32.png" sizes="32x32" type="image/png">
//! <link rel="icon" bails:href="/favicon-16.png" sizes="16x16" type="image/png">
//! <link rel="icon" bails:href="/icon-512.png" sizes="512x512" type="image/png">
//! <link rel="apple-touch-icon" bails:href="/apple-touch-icon.png">
//! ```

use axum::Router;
use axum::http::header::CONTENT_TYPE;
use axum::routing::get;

/// A file the routes serve: its path, its content type and its content.
type File = (&'static str, &'static str, &'static [u8]);

/// Each file of Bails' favicon.
const FILES: [File; 5] = [
    (
        "/favicon.svg",
        "image/svg+xml",
        include_bytes!("../../../docs/logo/bails-icon.svg"),
    ),
    (
        "/favicon-16.png",
        "image/png",
        include_bytes!("../../../docs/logo/favicon-16.png"),
    ),
    (
        "/favicon-32.png",
        "image/png",
        include_bytes!("../../../docs/logo/favicon-32.png"),
    ),
    (
        "/apple-touch-icon.png",
        "image/png",
        include_bytes!("../../../docs/logo/apple-touch-icon.png"),
    ),
    (
        "/icon-512.png",
        "image/png",
        include_bytes!("../../../docs/logo/icon-512.png"),
    ),
];

/// Each file of the favicon of Bails' widgets, which the showcase serves (#788), at the same paths.
const WIDGETS_FILES: [File; 5] = [
    (
        "/favicon.svg",
        "image/svg+xml",
        include_bytes!("../../../docs/logo/widgets-icon.svg"),
    ),
    (
        "/favicon-16.png",
        "image/png",
        include_bytes!("../../../docs/logo/widgets-favicon-16.png"),
    ),
    (
        "/favicon-32.png",
        "image/png",
        include_bytes!("../../../docs/logo/widgets-favicon-32.png"),
    ),
    (
        "/apple-touch-icon.png",
        "image/png",
        include_bytes!("../../../docs/logo/widgets-apple-touch-icon.png"),
    ),
    (
        "/icon-512.png",
        "image/png",
        include_bytes!("../../../docs/logo/widgets-icon-512.png"),
    ),
];

/// The routes that serve the favicon's files, each at its path.
pub fn routes() -> Router {
    served(FILES)
}

/// The routes that serve the favicon of Bails' widgets, each file at the path of Bails' own.
pub fn widgets_routes() -> Router {
    served(WIDGETS_FILES)
}

/// The routes that serve `files`, each at its path.
fn served(files: [File; 5]) -> Router {
    files
        .into_iter()
        .fold(Router::new(), |router, (path, content_type, content)| {
            router.route(
                path,
                get(move || async move { ([(CONTENT_TYPE, content_type)], content) }),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    /// The width and the height a PNG's header gives.
    fn size(png: &[u8]) -> (u32, u32) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "a PNG");
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (number(16), number(20))
    }

    #[tokio::test]
    async fn each_file_is_served_at_its_path_with_its_type() {
        for (router, files) in [(routes(), FILES), (widgets_routes(), WIDGETS_FILES)] {
            for (path, content_type, content) in files {
                let response = router
                    .clone()
                    .oneshot(Request::get(path).body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::OK, "{path}");
                assert_eq!(response.headers()[CONTENT_TYPE], content_type, "{path}");
                let body = response.into_body().collect().await.unwrap().to_bytes();
                assert_eq!(body, content, "{path}");
            }
        }
    }

    #[test]
    fn the_pngs_have_the_sizes_their_names_give() {
        for files in [FILES, WIDGETS_FILES] {
            let sizes: Vec<_> = files[1..]
                .iter()
                .map(|(path, _, content)| (*path, size(content)))
                .collect();
            assert_eq!(
                sizes,
                [
                    ("/favicon-16.png", (16, 16)),
                    ("/favicon-32.png", (32, 32)),
                    ("/apple-touch-icon.png", (180, 180)),
                    ("/icon-512.png", (512, 512)),
                ]
            );
        }
    }

    #[test]
    fn the_svg_is_the_icon() {
        let svg = std::str::from_utf8(FILES[0].2).unwrap();
        assert!(
            svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\""),
            "{svg}"
        );
        assert!(svg.contains("<title>Bails</title>"), "{svg}");
    }

    #[test]
    fn the_widgets_svg_is_their_icon_without_scripts_or_references() {
        for svg in [
            WIDGETS_FILES[0].2,
            include_bytes!("../../../docs/logo/widgets-icon-dark.svg"),
        ] {
            let svg = std::str::from_utf8(svg).unwrap();
            assert!(
                svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\""),
                "{svg}"
            );
            assert!(svg.contains("<title>Bails Widgets</title>"), "{svg}");
            for banned in ["<script", "href", "url(", "<style", " on"] {
                assert!(!svg.contains(banned), "{banned}: {svg}");
            }
        }
    }
}
