//! The command line of `cargo bails-convert`.

use std::fmt::Write;
use std::path::PathBuf;

use crate::Note;
use crate::templates::{self, Templates};

/// How to call the command, shown by `--help` and after a wrong argument.
pub const USAGE: &str = "\
Converts the HTML templates of a Wicket application to templates of Bails.

Usage: cargo bails-convert templates <FOLDER>... [--out <DIR>]

Arguments:
  <FOLDER>...      The folders of the application's sources, as src/main/java and src/main/resources: the templates, and
                   the Java classes, which tell the layout of each

Options:
      --out <DIR>  The folder to write the templates into; it may exist, but none of its files. Without it nothing is
                   written: the command only says what it would convert, and what is left to do by hand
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
}

/// Reads the arguments after the program's name, `bails-convert` first when Cargo runs `cargo-bails-convert`.
///
/// # Errors
///
/// What is wrong with them, to show above [`USAGE`].
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter().peekable();
    args.next_if(|arg| arg == "bails-convert");
    match args.next().as_deref() {
        Some("templates") => {}
        Some("-h" | "--help") | None => return Ok(Command::Help),
        Some(other) => return Err(format!("unknown command {other:?}")),
    }
    let mut folders = Vec::new();
    let mut out = None;
    while let Some(arg) = args.next() {
        let value = match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--out" => args.next(),
            _ => match arg.strip_prefix("--out=") {
                Some(value) => Some(value.to_owned()),
                None if arg.starts_with('-') => return Err(format!("unknown argument {arg:?}")),
                None => {
                    folders.push(PathBuf::from(arg));
                    continue;
                }
            },
        };
        let value = value.filter(|value| !value.is_empty()).ok_or("--out needs a folder")?;
        if out.replace(PathBuf::from(value)).is_some() {
            return Err("--out given twice".to_owned());
        }
    }
    if folders.is_empty() {
        return Err("no folder: give those of the application's sources".to_owned());
    }
    Ok(Command::Templates { folders, out })
}

/// Converts the templates in `folders`, writes them into `out` if it is given, and gives the report.
///
/// # Errors
///
/// When the folders cannot be read, or the templates cannot be written.
pub fn run(folders: &[PathBuf], out: Option<&PathBuf>) -> Result<String, String> {
    let templates = templates::convert(folders)?;
    if let Some(out) = out {
        templates.save(out)?;
    }
    Ok(report(&templates, out))
}

/// What is left to do by hand, a line each, and how many templates there are.
fn report(templates: &Templates, out: Option<&PathBuf>) -> String {
    let mut lines = String::new();
    let mut line = |file: String, note: &Note, kind: &str| {
        // The message may quote the template, which says nothing to the terminal.
        let message = note.message.replace(char::is_control, " ");
        let _ = writeln!(lines, "{file}:{}:{}: {kind}{message}", note.line, note.column);
    };
    for (file, note) in &templates.failed {
        line(file.display().to_string(), note, "not converted: ");
    }
    for template in &templates.templates {
        for note in &template.notes {
            line(template.from.display().to_string(), note, "");
        }
        if let Some(refused) = &template.refused {
            let file = out.map_or(PathBuf::from(&template.to), |out| out.join(&template.to));
            line(file.display().to_string(), refused, "#[template] refuses it: ");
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
        ] {
            assert!(parsed(line).unwrap_err().contains(message), "{line}");
        }
    }
}
