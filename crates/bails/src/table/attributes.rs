//! The classes and attributes an application gives the rows, the cells and the columns of a data table (#1389, #1597).

use std::borrow::Cow;

use crate::{Error, ErrorKind, HtmlWriter, RenderContext, Result};

/// The classes and attributes of a row's `<tr>` ([`DataTable::row_attributes`](super::DataTable::row_attributes)) or
/// of a cell's `<td>` ([`Column::cell_attributes`](super::Column::cell_attributes)), from the row's data, or of a
/// column's `<col>` ([`Column::col_attributes`](super::Column::col_attributes)), besides those the table writes. Values
/// are escaped.
///
/// ```
/// use bails::table::TagAttributes;
///
/// struct Invoice {
///     number: u32,
///     overdue: bool,
/// }
///
/// fn row(invoice: &Invoice) -> TagAttributes {
///     TagAttributes::new()
///         .class_when("overdue", invoice.overdue)
///         .attribute("data-invoice", invoice.number.to_string())
/// }
/// # row(&Invoice { number: 1, overdue: true });
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagAttributes {
    classes: Vec<Cow<'static, str>>,
    attributes: Vec<(Cow<'static, str>, String)>,
}

impl TagAttributes {
    /// None.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same attributes, with the CSS class `class`, or several between spaces.
    pub fn class(mut self, class: impl Into<Cow<'static, str>>) -> Self {
        self.classes.push(class.into());
        self
    }

    /// The same attributes, with the CSS class `class` when `on`.
    pub fn class_when(self, class: impl Into<Cow<'static, str>>, on: bool) -> Self {
        if on { self.class(class) } else { self }
    }

    /// The same attributes, with `name` set to `value`, in place of the value it had. The name comes from code, never
    /// from input: lowercase ASCII letters, digits and hyphens, a letter first. An event handler (`on…`), a `style`, an
    /// `id`, a `data-bails-…` and a `class`, which [`class`](Self::class) adds, fail the render.
    pub fn attribute(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<String>) -> Self {
        let (name, value) = (name.into(), value.into());
        match self.attributes.iter_mut().find(|(given, _)| *given == name) {
            Some((_, old)) => *old = value,
            None => self.attributes.push((name, value)),
        }
        self
    }

    pub(super) fn is_empty(&self) -> bool {
        self.classes.is_empty() && self.attributes.is_empty()
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.attributes.iter().any(|(given, _)| given == name)
    }

    /// Gives them to the next element opened.
    pub(super) fn apply(&self, cx: &mut RenderContext<'_>) -> Result<()> {
        self.check()?;
        for class in &self.classes {
            cx.append_attribute("class", class, " ");
        }
        for (name, value) in &self.attributes {
            cx.set_attribute(name.clone(), value);
        }
        Ok(())
    }

    /// Writes them into a start tag, their classes after `class`.
    pub(super) fn write(&self, class: Option<&str>, out: &mut HtmlWriter) -> Result<()> {
        self.check()?;
        let classes: Vec<&str> = class
            .into_iter()
            .chain(self.classes.iter().map(AsRef::as_ref))
            .collect();
        if !classes.is_empty() {
            out.attribute("class", &classes.join(" "));
        }
        for (name, value) in &self.attributes {
            out.attribute(name, value);
        }
        Ok(())
    }

    /// Refuses the names an application may not write.
    fn check(&self) -> Result<()> {
        for (name, _) in &self.attributes {
            if let Some(why) = refusal(name) {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!("a row, a cell or a column of a DataTable takes no attribute {name:?}: {why}"),
                ));
            }
        }
        Ok(())
    }
}

/// Why a row, a cell or a column takes no attribute `name`, if it does not.
fn refusal(name: &str) -> Option<&'static str> {
    let plain = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !plain {
        Some("a name is lowercase ASCII letters, digits and hyphens, a letter first")
    } else if name.starts_with("on") {
        Some("an event handler is inline code, which a page never runs")
    } else if name == "style" {
        Some("a page has no inline styles: give it a class")
    } else if name == "id" || name.starts_with("data-bails-") {
        Some("Bails writes it")
    } else if name == "class" {
        Some("`TagAttributes::class` adds the classes")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_plain_attribute_that_is_no_code() {
        for name in ["title", "data-row", "aria-selected", "colspan"] {
            assert_eq!(refusal(name), None, "{name}");
        }
        for name in [
            "",
            "onclick",
            "data-bails-on-click",
            "style",
            "id",
            "class",
            "Title",
            "a b",
            "x=\"y",
            "bails:id",
            "-a",
            "1",
        ] {
            assert!(refusal(name).is_some(), "{name}");
        }
    }
}
