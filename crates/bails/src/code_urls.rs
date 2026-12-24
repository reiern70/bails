//! The URLs that run code, which no component writes into an attribute (#1673): see
//! [`RenderContext::set_attribute`](crate::RenderContext::set_attribute).
//!
//! Only those are refused. What a page may link to, load or send its forms to is otherwise the application's to say: a
//! path, any site, `mailto:`, a scheme of its own, `data:` for an image or a download.

/// Whether the browser runs code of the URL `value`, not escaped, in the attribute `name` of an `element`: a
/// `javascript:` or `vbscript:` one wherever it follows or loads a URL, and a `data:` one where what it holds is run,
/// as a script or a page in a frame.
pub(crate) fn runs_code(element: &str, name: &str, value: &str) -> bool {
    let element_is = |names: &[&str]| names.iter().any(|other| element.eq_ignore_ascii_case(other));
    let is = |names: &[&str]| names.iter().any(|other| name.eq_ignore_ascii_case(other));
    if element_is(&["animate", "set"]) && is(&["to", "from", "by", "values"]) {
        // An SVG animation writes them into another attribute, as a link's `href`.
        return value.split(';').any(is_script);
    }
    if !is(&["href", "xlink:href", "src", "action", "formaction", "data"]) {
        return false;
    }
    is_script(value)
        || after_scheme(value, "data:").is_some_and(|data| {
            element_is(&["script"]) || (element_is(&["iframe", "frame", "embed", "object"]) && is_page(&data))
        })
}

fn is_script(url: &str) -> bool {
    ["javascript:", "vbscript:"]
        .iter()
        .any(|scheme| after_scheme(url, scheme).is_some())
}

/// Whether a `data:` URL, without its scheme, holds HTML or XML, as SVG, which may have scripts.
fn is_page(data: &str) -> bool {
    let kind = data.split([',', ';']).next().unwrap_or_default().to_ascii_lowercase();
    kind.contains("html") || kind.contains("xml")
}

/// What follows `scheme`, lowercase with its `:`, in `url`, as the browser reads it: white space and controls before
/// it do not count, nor tabs and new lines anywhere. `None` for a URL of another scheme.
fn after_scheme(url: &str, scheme: &str) -> Option<String> {
    let mut rest = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'));
    scheme
        .chars()
        .all(|wanted| rest.next().is_some_and(|c| c.eq_ignore_ascii_case(&wanted)))
        .then(|| rest.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_code_wherever_the_browser_follows_or_loads_a_url() {
        for (element, name) in [
            ("a", "href"),
            ("A", "HREF"),
            ("a", "xlink:href"),
            ("iframe", "src"),
            ("form", "action"),
            ("button", "formaction"),
            ("object", "data"),
            ("animate", "to"),
        ] {
            for url in [
                "javascript:x",
                "JAVASCRIPT:x",
                " \u{0}\u{1f}javascript:x",
                "java\t\r\nscript\n:x",
                "vbscript:x",
            ] {
                assert!(runs_code(element, name, url), "{element} {name} {url:?}");
            }
            for url in [
                "",
                "/",
                "javascript",
                "javascript/x:",
                "./javascript:x",
                "java script:x",
                "\u{a0}javascript:x",
                "https://example.com/javascript:x",
                "mailto:a@example.com",
                "javascripts:x",
            ] {
                assert!(!runs_code(element, name, url), "{element} {name} {url:?}");
            }
        }
        assert!(runs_code("set", "values", "/x; javascript:x"));
        assert!(!runs_code("a", "title", "javascript:x"));
        assert!(!runs_code("a", "to", "javascript:x"));
    }

    #[test]
    fn data_is_code_only_where_it_is_run() {
        assert!(runs_code("script", "src", "data:,alert(1)"));
        for url in [
            "data:text/html,x",
            "DATA:Text/HTML;base64,eA==",
            "da\nta:image/svg+xml,x",
            "data:application/xhtml+xml,x",
        ] {
            for (element, name) in [("iframe", "src"), ("embed", "src"), ("object", "data")] {
                assert!(runs_code(element, name, url), "{element} {url:?}");
            }
            // A browser opens no page of a `data:` link, and an image runs no script.
            assert!(!runs_code("a", "href", url), "{url:?}");
            assert!(!runs_code("img", "src", url), "{url:?}");
        }
        assert!(!runs_code("iframe", "src", "data:application/pdf;base64,eA=="));
        assert!(!runs_code("iframe", "src", "data:,text/html"));
    }
}
