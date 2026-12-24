//! The command line of `cargo bails-convert`.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use crate::templates::{self, Templates};
use crate::texts::{self, Texts};
use crate::{Note, names};

/// How to call the command, shown by `--help` and after a wrong argument.
pub const USAGE: &str = "\
Converts the HTML templates and the texts of a Wicket application to those of Bails.

Usage: cargo bails-convert templates <FOLDER>... [--out <DIR>]
       cargo bails-convert texts <FOLDER>... [--out <DIR>] [--language <LANGUAGE>]

Commands:
  templates        The templates, .html
  texts            The texts, .properties, .utf8.properties and .properties.xml, to Fluent's .ftl

Arguments:
  <FOLDER>...      The folders of the application's sources, as src/main/java and src/main/resources, both for either
                   command: the Java classes tell the layout of each template and which texts are the application's,
                   and the texts are named after their templates

Options:
      --out <DIR>  The folder to write into, as templates or texts; it may exist, but none of its files. Without it
                   nothing is written: the command only says what it would convert, and what is left to do by hand
      --language <LANGUAGE>
                   The language of the texts whose file names none [default: en]
  -h, --help       Print this help
";

/// What the command was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the usage.
    Help,
    /// Convert the templates in some folders.
    Templates {
        /// The folders.
        folders: Vec<PathBuf>,
        /// Where the templates are written, if they are.
        out: Option<PathBuf>,
    },
    /// Convert the texts in some folders.
    Texts {
        /// The folders.
        folders: Vec<PathBuf>,
        /// Where the texts are written, if they are.
        out: Option<PathBuf>,
        /// The language of the files that name none.
        language: String,
    },
}

/// Reads the arguments after the program's name, `bails-convert` first when Cargo runs `cargo-bails-convert`.
///
/// # Errors
///
/// What is wrong with them, to show above [`USAGE`].
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter().peekable();
    args.next_if(|arg| arg == "bails-convert");
    let texts = match args.next().as_deref() {
        Some("templates") => false,
        Some("texts") => true,
        Some("-h" | "--help") | None => return Ok(Command::Help),
        Some(other) => return Err(format!("unknown command {other:?}")),
    };
    let mut folders = Vec::new();
    let mut out = None;
    let mut language = None;
    while let Some(arg) = args.next() {
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        let (given, needs) = match name {
            "-h" | "--help" => return Ok(Command::Help),
            "--out" => (&mut out, "a folder"),
            "--language" if texts => (&mut language, "a language"),
            _ if arg.starts_with('-') => return Err(format!("unknown argument {arg:?}")),
            _ => {
                folders.push(PathBuf::from(arg));
                continue;
            }
        };
        let value = value.or_else(|| args.next()).filter(|value| !value.is_empty());
        if given.replace(value.ok_or(format!("{name} needs {needs}"))?).is_some() {
            return Err(format!("{name} given twice"));
        }
    }
    if folders.is_empty() {
        return Err("no folder: give those of the application's sources".to_owned());
    }
    let out = out.map(PathBuf::from);
    if !texts {
        return Ok(Command::Templates { folders, out });
    }
    let language = language.unwrap_or_else(|| "en".to_owned());
    let language = names::language(&language).ok_or(format!("{language:?} is no language, as en or pt-BR"))?;
    Ok(Command::Texts { folders, out, language })
}

/// Does what `command` says, and gives what to print.
///
/// # Errors
///
/// When the folders cannot be read, or what is new cannot be written.
pub fn run(command: &Command) -> Result<String, String> {
    match command {
        Command::Help => Ok(USAGE.to_owned()),
        Command::Templates { folders, out } => {
            let templates = templates::convert(folders)?;
            if let Some(out) = out {
                templates.save(out)?;
            }
            Ok(report_templates(&templates, out.as_deref()))
        }
        Command::Texts { folders, out, language } => {
            let texts = texts::convert(folders, language)?;
            if let Some(out) = out {
                texts.save(out)?;
            }
            Ok(report_texts(&texts, out.as_deref()))
        }
    }
}

/// Adds the line of `note`, about `file`.
fn line(lines: &mut String, file: &Path, note: &Note, kind: &str) {
    // The message may quote the file, which says nothing to the terminal.
    let message = note.message.replace(char::is_control, " ");
    let _ = writeln!(
        lines,
        "{}:{}:{}: {kind}{message}",
        file.display(),
        note.line,
        note.column
    );
}

/// What is left to do by hand, a line each, and how many files of texts there are.
fn report_texts(texts: &Texts, out: Option<&Path>) -> String {
    let mut lines = String::new();
    for (file, note) in &texts.failed {
        line(&mut lines, file, note, "not converted: ");
    }
    for file in &texts.files {
        for (from, note) in &file.notes {
            line(&mut lines, from, note, "");
        }
        if let Some(refused) = &file.refused {
            let to = out.map_or(PathBuf::from(&file.to), |out| out.join(&file.to));
            line(&mut lines, &to, refused, "Fluent refuses it: ");
        }
    }
    let clean = texts.files.iter();
    let clean = clean
        .filter(|file| file.notes.is_empty() && file.refused.is_none())
        .count();
    let written = texts.files.len();
    let count: usize = texts.files.iter().map(|file| file.count).sum();
    let _ = match out {
        Some(out) => write!(lines, "Wrote {written} files of texts into {}", out.display()),
        None => write!(lines, "{written} files of texts can be written"),
    };
    let _ = write!(lines, ", {clean} of them with nothing left to do; {count} texts in all");
    if !texts.failed.is_empty() {
        let _ = write!(lines, "; {} files cannot be converted", texts.failed.len());
    }
    if texts.others > 0 {
        let _ = write!(lines, "; {} other .properties files are of no class", texts.others);
    }
    lines.push_str(".\n");
    lines
}

/// What is left to do by hand, a line each, and how many templates there are.
fn report_templates(templates: &Templates, out: Option<&Path>) -> String {
    let mut lines = String::new();
    for (file, note) in &templates.failed {
        line(&mut lines, file, note, "not converted: ");
    }
    for template in &templates.templates {
        for note in &template.notes {
            line(&mut lines, &template.from, note, "");
        }
        if let Some(refused) = &template.refused {
            let file = out.map_or(PathBuf::from(&template.to), |out| out.join(&template.to));
            line(&mut lines, &file, refused, "#[template] refuses it: ");
        }
    }
    let clean = templates.templates.iter();
    let clean = clean.filter(|t| t.notes.is_empty() && t.refused.is_none()).count();
    let converted = templates.templates.len();
    let _ = match out {
        Some(out) => write!(lines, "Wrote {converted} templates into {}", out.display()),
        None => write!(lines, "{converted} templates can be converted"),
    };
    let _ = write!(lines, ", {clean} of them with nothing left to do");
    if !templates.failed.is_empty() {
        let _ = write!(lines, "; {} cannot", templates.failed.len());
    }
    if templates.others > 0 {
        let _ = write!(lines, "; {} other .html files are no templates", templates.others);
    }
    lines.push_str(".\n");
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<Command, String> {
        parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn the_folders_and_the_one_to_write_into() {
        let expected = Command::Templates {
            folders: vec!["src/java".into(), "src/res".into()],
            out: Some("templates".into()),
        };
        assert_eq!(
            parsed("bails-convert templates src/java --out templates src/res"),
            Ok(expected.clone())
        );
        assert_eq!(parsed("templates src/java src/res --out=templates"), Ok(expected));
        for (language, line) in [
            ("en", "texts src"),
            ("es", "texts src --language es"),
            ("pt-BR", "texts --language=pt_BR src"),
        ] {
            let expected = Command::Texts {
                folders: vec!["src".into()],
                out: None,
                language: language.to_owned(),
            };
            assert_eq!(parsed(line), Ok(expected), "{line}");
        }
        assert_eq!(parsed(""), Ok(Command::Help));
        assert_eq!(parsed("templates --help"), Ok(Command::Help));
    }

    #[test]
    fn wrong_arguments_are_refused() {
        for (line, message) in [
            ("pages a", "unknown command"),
            ("templates", "no folder"),
            ("templates a --out", "needs a folder"),
            ("templates a --out=", "needs a folder"),
            ("templates a --out b --out c", "twice"),
            ("templates a --force", "unknown argument"),
            ("templates a --language es", "unknown argument"),
            ("texts a --language", "needs a language"),
            ("texts a --language ../b", "is no language"),
            ("texts", "no folder"),
        ] {
            assert!(parsed(line).unwrap_err().contains(message), "{line}");
        }
    }
}
