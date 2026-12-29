//! A QR code (#1890) the server draws as SVG, black on white whatever the theme, for a camera to read: a link, or the
//! `otpauth:` URI that an application of codes takes as a second factor.
//!
//! ```
//! use antilia_widgets::QrCode;
//!
//! struct Enrolment {
//!     uri: String,
//! }
//!
//! let code = QrCode::new(|enrolment: &Enrolment| enrolment.uri.clone()).label("scan-me");
//! # let _ = code;
//! ```
//!
//! The picture holds all of its text: one of a secret, as that URI, is as secret as it, and its page shows it once.
//! What it says is not told to assistive technologies, so the page writes it beside for who cannot scan it.

use std::borrow::Cow;
use std::fmt::{self, Write as _};

use bails::{Component, Error, ErrorKind, HtmlWriter, Markup, Model, RenderContext, Result};
use qrcodegen::{QrCode as Modules, QrCodeEcc};

/// The text that names the picture.
const NAME: &str = "antilia-qr-code";

/// The white modules around the code, which the standard asks for.
const QUIET: i32 = 4;

/// How wide it is, in pixels, unless the application says.
const WIDTH: u16 = 200;

/// How much of a QR code may be lost, as under a stain or a logo, and still be read; the more, the denser it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Correction {
    /// About 7%.
    Low,
    /// About 15%, as most codes.
    #[default]
    Medium,
    /// About 25%.
    Quartile,
    /// About 30%.
    High,
}

/// A QR code of the text of the state: see the [module](self).
pub struct QrCode<M> {
    text: M,
    label: Cow<'static, str>,
    width: u16,
    correction: Correction,
}

impl<M> QrCode<M> {
    /// The code of the text `text` reads from the page's state, of at most 2331 bytes, fewer or more by its
    /// [`correction`](Self::correction). A longer one fails the page.
    pub fn new(text: M) -> Self {
        Self {
            text,
            label: Cow::Borrowed(NAME),
            width: WIDTH,
            correction: Correction::default(),
        }
    }

    /// The same code, named by its text `key` for assistive technologies, as «Scan it with your phone».
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = key.into();
        self
    }

    /// The same code, `pixels` wide and high; 200 without it. A style sheet may say otherwise.
    pub fn width(mut self, pixels: u16) -> Self {
        self.width = pixels;
        self
    }

    /// The same code, read with as much of it lost as `correction` says, or more where it takes no more room.
    pub fn correction(mut self, correction: Correction) -> Self {
        self.correction = correction;
        self
    }
}

impl<S, M: Model<S, Value = String>> Component<S> for QrCode<M> {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let modules = modules(&self.text.get(state), self.correction)?;
        let label = cx.text(&self.label)?;
        cx.append_attribute("class", "antilia-qr-code", " ");
        cx.open_tag(markup);
        draw(cx.out(), &modules, self.width, &label);
        cx.close_tag(markup);
        Ok(())
    }
}

impl<M> fmt::Debug for QrCode<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QrCode")
            .field("label", &self.label)
            .field("width", &self.width)
            .field("correction", &self.correction)
            .finish_non_exhaustive()
    }
}

/// The modules of the code of `text`. Its error never tells the text, which may be a secret.
fn modules(text: &str, correction: Correction) -> Result<Modules> {
    let level = match correction {
        Correction::Low => QrCodeEcc::Low,
        Correction::Medium => QrCodeEcc::Medium,
        Correction::Quartile => QrCodeEcc::Quartile,
        Correction::High => QrCodeEcc::High,
    };
    Modules::encode_text(text, level).map_err(|_| {
        Error::new(
            ErrorKind::Internal,
            format!("a text of {} bytes is too long for a QR code", text.len()),
        )
    })
}

/// Writes the SVG of `modules`, `width` pixels wide, named `label`.
fn draw(out: &mut HtmlWriter, modules: &Modules, width: u16, label: &str) {
    let size = modules.size();
    let mut path = String::new();
    for y in 0..size {
        let mut x = 0;
        while x < size {
            let from = x;
            while modules.get_module(x, y) {
                x += 1;
            }
            if x > from {
                let run = x - from;
                let _ = write!(path, "M{} {}h{run}v1h-{run}z", from + QUIET, y + QUIET);
            }
            x += 1;
        }
    }
    let whole = size + 2 * QUIET;
    out.markup("<svg class=\"antilia-qr-code-svg\" role=\"img\"");
    out.attribute("aria-label", label);
    out.attribute("viewBox", &format!("0 0 {whole} {whole}"));
    out.attribute("width", &width.to_string());
    out.attribute("height", &width.to_string());
    out.markup(
        " shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path fill=\"#000\"",
    );
    out.attribute("d", &path);
    out.markup("/></svg>");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(text: &str) -> String {
        let mut out = HtmlWriter::new();
        draw(&mut out, &modules(text, Correction::Medium).unwrap(), 200, "Scan <it>");
        out.into_string()
    }

    /// The dark modules that `svg` draws, by their runs.
    fn dark(svg: &str) -> Vec<(i32, i32)> {
        let path = svg.split(" d=\"").nth(1).unwrap().split('"').next().unwrap();
        path.split('M')
            .skip(1)
            .flat_map(|run| {
                let (x, rest) = run.split_once(' ').unwrap();
                let (y, rest) = rest.split_once('h').unwrap();
                let run: i32 = rest.split_once('v').unwrap().0.parse().unwrap();
                let (x, y): (i32, i32) = (x.parse().unwrap(), y.parse().unwrap());
                (x..x + run).map(move |x| (x, y))
            })
            .collect()
    }

    #[test]
    fn the_drawing_has_each_dark_module_and_no_other() {
        let text = "otpauth://totp/Bails:ada?secret=JBSWY3DPEHPK3PXP&issuer=Bails";
        let svg = drawn(text);
        let code = modules(text, Correction::Medium).unwrap();
        let expected: Vec<(i32, i32)> = (0..code.size())
            .flat_map(|y| (0..code.size()).map(move |x| (x, y)))
            .filter(|(x, y)| code.get_module(*x, *y))
            .map(|(x, y)| (x + QUIET, y + QUIET))
            .collect();
        assert_eq!(dark(&svg), expected);
        // The corner of its first finder pattern, past the quiet zone.
        assert!(expected.starts_with(&[(4, 4), (5, 4), (6, 4), (7, 4), (8, 4), (9, 4), (10, 4)]));
    }

    #[test]
    fn it_tells_its_name_and_never_its_text() {
        let svg = drawn("the-secret");
        assert!(svg.contains("aria-label=\"Scan &lt;it&gt;\""), "{svg}");
        assert!(!svg.contains("the-secret"), "{svg}");
        assert!(!svg.contains("style="), "{svg}");
    }

    #[test]
    fn a_text_too_long_is_refused_without_telling_it() {
        let error = modules(&"s3cret".repeat(500), Correction::Medium).err().unwrap();
        assert!(error.to_string().contains("3000 bytes"), "{error}");
        assert!(!error.to_string().contains("s3cret"), "{error}");
        assert!(modules(&"a".repeat(2331), Correction::Medium).is_ok());
    }
}
