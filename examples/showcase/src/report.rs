//! The countries' report of the downloads, in seven formats.

use std::collections::BTreeMap;
use std::io::Write;

use bails::Args;
use flate2::Compression;
use flate2::write::{DeflateEncoder, ZlibEncoder};
use serde::{Deserialize, Serialize};

use crate::frame::{text, text_with};
use crate::names::{COUNTRIES, by_name, country, fold};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    #[default]
    Csv,
    Json,
    Svg,
    Png,
    Pdf,
    Zip,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Text,
        Kind::Csv,
        Kind::Json,
        Kind::Svg,
        Kind::Png,
        Kind::Pdf,
        Kind::Zip,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Csv => "csv",
            Kind::Json => "json",
            Kind::Svg => "svg",
            Kind::Png => "png",
            Kind::Pdf => "pdf",
            Kind::Zip => "zip",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Kind::Text => "txt",
            other => other.name(),
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Kind::Text => "text/plain; charset=utf-8",
            Kind::Csv => "text/csv; charset=utf-8",
            Kind::Json => "application/json; charset=utf-8",
            Kind::Svg => "image/svg+xml; charset=utf-8",
            Kind::Png => "image/png",
            Kind::Pdf => "application/pdf",
            Kind::Zip => "application/zip",
        }
    }

    pub fn of_file_name(file: &str) -> Option<Kind> {
        let (_, extension) = file.rsplit_once('.')?;
        Kind::ALL
            .into_iter()
            .find(|kind| kind.extension().eq_ignore_ascii_case(extension))
    }
}

pub struct Report {
    title: String,
    countries: Vec<(&'static str, String)>,
}

impl Report {
    /// The first `rows` countries by name, under `title`.
    pub fn new(title: String, rows: usize) -> Self {
        let countries = by_name(COUNTRIES, country)
            .into_iter()
            .take(rows)
            .map(|code| (code, country(code)))
            .collect();
        Self { title, countries }
    }

    pub fn all() -> Self {
        Self::new(text("file-title"), COUNTRIES.len())
    }

    /// The report's file, `<name>.<extension>` in the ZIP.
    pub fn write(&self, kind: Kind, name: &str) -> Vec<u8> {
        match kind {
            Kind::Text => self.text().into_bytes(),
            Kind::Csv => self.csv().into_bytes(),
            Kind::Json => self.json().into_bytes(),
            Kind::Svg => self.svg().into_bytes(),
            Kind::Png => self.png(),
            Kind::Pdf => self.pdf(),
            Kind::Zip => self.zip(name),
        }
    }

    fn text(&self) -> String {
        let (code, name) = (text("file-code"), text("file-name"));
        let width = code.chars().count().max(2) + 2;
        let mut out = format!("{}\n{}\n\n", self.title, "=".repeat(self.title.chars().count()));
        for (code, name) in std::iter::once((code.as_str(), name.as_str()))
            .chain(self.countries.iter().map(|(code, name)| (*code, name.as_str())))
        {
            out.push_str(&format!("{code:<width$}{name}\n"));
        }
        out
    }

    fn csv(&self) -> String {
        let quoted = |field: &str| format!("\"{}\"", field.replace('"', "\"\""));
        let mut out = format!("{},{}\r\n", quoted(&text("file-code")), quoted(&text("file-name")));
        for (code, name) in &self.countries {
            out.push_str(&format!("{},{}\r\n", quoted(code), quoted(name)));
        }
        out
    }

    fn json(&self) -> String {
        #[derive(Serialize)]
        struct Country<'a> {
            code: &'a str,
            name: &'a str,
        }
        #[derive(Serialize)]
        struct File<'a> {
            title: &'a str,
            countries: Vec<Country<'a>>,
        }
        let file = File {
            title: &self.title,
            countries: self
                .countries
                .iter()
                .map(|(code, name)| Country { code, name })
                .collect(),
        };
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// The countries by the initial of their name.
    fn initials(&self) -> Vec<(char, usize)> {
        let mut counts: BTreeMap<char, usize> = BTreeMap::new();
        for (_, name) in &self.countries {
            if let Some(initial) = fold(name).chars().next() {
                *counts.entry(initial.to_ascii_uppercase()).or_default() += 1;
            }
        }
        counts.into_iter().collect()
    }

    fn svg(&self) -> String {
        let initials = self.initials();
        let width = 360.max(48 + initials.len() * 30);
        let (top, most) = (84, initials.iter().map(|(_, count)| *count).max().unwrap_or(1));
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{}\" viewBox=\"0 0 {width} {}\" \
             font-family=\"system-ui, sans-serif\"><title>{}</title>\
             <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\
             <text x=\"24\" y=\"36\" font-size=\"20\" font-weight=\"600\" fill=\"#2b1d12\">{}</text>\
             <text x=\"24\" y=\"58\" font-size=\"13\" fill=\"#6b5e55\">{}</text>",
            top + 260,
            top + 260,
            escaped(&self.title),
            escaped(&self.title),
            escaped(&text("file-chart")),
        );
        for (index, (initial, count)) in initials.iter().enumerate() {
            let height = 2.max(count * 220 / most);
            let (x, y) = (24 + index * 30, top + 220 - height);
            out.push_str(&format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"22\" height=\"{height}\" rx=\"3\" fill=\"#c2410c\"/>\
                 <text x=\"{}\" y=\"{}\" font-size=\"11\" fill=\"#6b5e55\" text-anchor=\"middle\">{count}</text>\
                 <text x=\"{}\" y=\"{}\" font-size=\"13\" font-weight=\"bold\" fill=\"#2b1d12\" \
                 text-anchor=\"middle\">{initial}</text>",
                x + 11,
                y - 6,
                x + 11,
                top + 240,
            ));
        }
        out.push_str("</svg>");
        out
    }

    fn png(&self) -> Vec<u8> {
        let initials = self.initials();
        let (width, height) = (360.max(48 + initials.len() * 30), 268);
        let most = initials.iter().map(|(_, count)| *count).max().unwrap_or(1);
        let mut pixels = vec![[255u8; 3]; width * height];
        let mut fill = |x0: usize, y0: usize, w: usize, h: usize, color: [u8; 3], radius: usize| {
            for y in y0..(y0 + h).min(height) {
                for x in x0..(x0 + w).min(width) {
                    let corner = |cx: usize| {
                        let (dx, dy) = (x.abs_diff(cx), (y0 + radius).saturating_sub(y));
                        dy > 0 && dx * dx + dy * dy > radius * radius
                    };
                    let rounded = radius > 0
                        && y < y0 + radius
                        && ((x < x0 + radius && corner(x0 + radius))
                            || (x >= x0 + w - radius && corner(x0 + w - radius - 1)));
                    if !rounded {
                        pixels[y * width + x] = color;
                    }
                }
            }
        };
        fill(20, 244, width - 40, 2, [0x2b, 0x1d, 0x12], 0);
        for (index, (_, count)) in initials.iter().enumerate() {
            let bar = 2.max(count * 220 / most);
            fill(24 + index * 30, 244 - bar, 22, bar, [0xc2, 0x41, 0x0c], 6.min(bar / 2));
        }
        let mut raw = Vec::with_capacity(height * (width * 3 + 1));
        for row in pixels.chunks(width) {
            raw.push(0);
            raw.extend(row.iter().flatten());
        }
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
        let _ = zlib.write_all(&raw);
        let data = zlib.finish().unwrap_or_default();
        let mut header = Vec::new();
        for value in [width, height] {
            header.extend(u32::try_from(value).unwrap_or_default().to_be_bytes());
        }
        header.extend([8, 2, 0, 0, 0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, body) in [(b"IHDR", header), (b"IDAT", data), (b"IEND", Vec::new())] {
            out.extend(u32::try_from(body.len()).unwrap_or_default().to_be_bytes());
            let mut crc = flate2::Crc::new();
            crc.update(kind);
            crc.update(&body);
            out.extend(kind);
            out.extend(&body);
            out.extend(crc.sum().to_be_bytes());
        }
        out
    }

    fn pdf(&self) -> Vec<u8> {
        const LINES: usize = 48;
        let pages: Vec<&[(&str, String)]> = if self.countries.is_empty() {
            vec![&[]]
        } else {
            self.countries.chunks(LINES).collect()
        };
        let mut objects: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                (0..pages.len())
                    .map(|page| format!("{} 0 R", 5 + 2 * page))
                    .collect::<Vec<_>>()
                    .join(" "),
                pages.len()
            )
            .into_bytes(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
        ];
        let line = |font: &str, size: u32, x: u32, y: u32, words: &str| {
            let mut out = format!("BT /{font} {size} Tf {x} {y} Td (").into_bytes();
            out.extend(pdf_text(words));
            out.extend(b") Tj ET\n");
            out
        };
        for (number, rows) in pages.iter().enumerate() {
            let mut content = line("F2", 16, 56, 780, &self.title);
            content.extend(line("F2", 10, 56, 750, &text("file-code")));
            content.extend(line("F2", 10, 100, 750, &text("file-name")));
            for (index, (code, name)) in rows.iter().enumerate() {
                let y = 732 - 14 * u32::try_from(index).unwrap_or_default();
                content.extend(line("F1", 10, 56, y, code));
                content.extend(line("F1", 10, 100, y, name));
            }
            let footer = text_with(
                "file-page",
                &Args::new().with("page", number + 1).with("pages", pages.len()),
            );
            content.extend(line("F1", 9, 56, 40, &footer));
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
                     /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                    6 + 2 * number
                )
                .into_bytes(),
            );
            let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
            stream.extend(content);
            stream.extend(b"endstream");
            objects.push(stream);
        }
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (index, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n", index + 1).into_bytes());
            out.extend(object);
            out.extend(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
        for offset in offsets {
            out.extend(format!("{offset:010} 00000 n \n").into_bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .into_bytes(),
        );
        out
    }

    fn zip(&self, name: &str) -> Vec<u8> {
        let (mut out, mut central, mut count) = (Vec::new(), Vec::new(), 0u16);
        for kind in Kind::ALL.into_iter().filter(|kind| *kind != Kind::Zip) {
            let file = format!("{name}.{}", kind.extension());
            let bytes = self.write(kind, name);
            let mut crc = flate2::Crc::new();
            crc.update(&bytes);
            let mut deflate = DeflateEncoder::new(Vec::new(), Compression::default());
            let _ = deflate.write_all(&bytes);
            let packed = deflate.finish().unwrap_or_default();
            let sizes = [crc.sum(), length(packed.len()), length(bytes.len())];
            let offset = length(out.len());
            let common = |out: &mut Vec<u8>| {
                for half in [20u16, 0x0800, 8, 0, 0x0021] {
                    out.extend(half.to_le_bytes());
                }
                for word in sizes {
                    out.extend(word.to_le_bytes());
                }
                out.extend(u16::try_from(file.len()).unwrap_or_default().to_le_bytes());
                out.extend(0u16.to_le_bytes());
            };
            out.extend(0x0403_4b50u32.to_le_bytes());
            common(&mut out);
            out.extend(file.as_bytes());
            out.extend(&packed);
            central.extend(0x0201_4b50u32.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            common(&mut central);
            central.extend([0; 10]);
            central.extend(offset.to_le_bytes());
            central.extend(file.as_bytes());
            count += 1;
        }
        let start = length(out.len());
        out.extend(&central);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0; 4]);
        out.extend(count.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(length(central.len()).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0; 2]);
        out
    }
}

/// The name of a report's file: its title, lowercase, without accents, words joined by `-`.
pub fn file_name(title: &str) -> String {
    let words: Vec<String> = fold(title)
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        "report".to_owned()
    } else {
        words.join("-")
    }
}

fn length(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `text` in Windows-1252, as the PDF's fonts read it, `?` for what it lacks.
fn pdf_text(text: &str) -> Vec<u8> {
    const HIGH: [(char, u8); 15] = [
        ('€', 0x80),
        ('‚', 0x82),
        ('„', 0x84),
        ('…', 0x85),
        ('Š', 0x8a),
        ('Œ', 0x8c),
        ('Ž', 0x8e),
        ('‘', 0x91),
        ('’', 0x92),
        ('“', 0x93),
        ('”', 0x94),
        ('–', 0x96),
        ('—', 0x97),
        ('š', 0x9a),
        ('œ', 0x9c),
    ];
    let mut out = Vec::with_capacity(text.len());
    for letter in text.chars() {
        let byte = match letter {
            '\\' | '(' | ')' => {
                out.push(b'\\');
                letter as u8
            }
            ' '..='~' => letter as u8,
            '\u{a0}'..='\u{ff}' => u8::try_from(u32::from(letter)).unwrap_or(b'?'),
            'ž' => 0x9e,
            'Ÿ' => 0x9f,
            other => HIGH
                .iter()
                .find(|(known, _)| *known == other)
                .map_or(b'?', |(_, byte)| *byte),
        };
        out.push(byte);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_names_its_file() {
        assert_eq!(file_name("Países del mundo"), "paises-del-mundo");
        assert_eq!(file_name("  --  "), "report");
    }

    #[test]
    fn the_pdf_writes_its_letters_in_windows_1252() {
        assert_eq!(pdf_text("Åland (Ω) €"), b"\xc5land \\(?\\) \x80".to_vec());
    }
}
