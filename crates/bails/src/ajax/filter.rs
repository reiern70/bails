//! A filter field (#784), as Advanced Widgets' `FilterBehavior`: a field whose input asks for rows again once the user
//! pauses, that leaves the page's veil down and veils the components it fills, the field itself left usable.

use std::borrow::Cow;
use std::time::Duration;

use super::AjaxAttributes;
use crate::ComponentPath;
use crate::handle::{Address, NamedRef};

/// How a filter field sends its input: on which event, after which pause, and which elements its calls veil. A
/// field takes it with [`ComponentExt::on_filter`](crate::ComponentExt::on_filter).
///
/// Its calls never veil the page: they veil the elements of the components [`veil`](Self::veil) names, each with a
/// spinner after the page's delay, or none when it names none, so the user types on while the rows come. None of them may hold
/// the field, which its veil would cover: a filter in a table's toolbar veils the table's rows, not the table.
///
/// ```
/// use std::time::Duration;
///
/// use bails::ajax::Filter;
///
/// // Asks once the user paused for 200 ms, and veils the rows and the button that deletes the selected ones.
/// let filter = Filter::new().delay(Duration::from_millis(200)).veil("rows").veil("delete");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    event: Cow<'static, str>,
    delay: Duration,
    attributes: AjaxAttributes,
}

impl Filter {
    /// How long a filter waits for the user to pause, unless [`delay`](Self::delay) says otherwise.
    pub const DEFAULT_DELAY: Duration = Duration::from_millis(150);

    /// A filter on the field's `input`, for a text.
    pub fn new() -> Self {
        Self::on("input")
    }

    /// A filter on the field's `event`, as `change` for a choice.
    pub fn on(event: impl Into<Cow<'static, str>>) -> Self {
        Self {
            event: event.into(),
            delay: Self::DEFAULT_DELAY,
            attributes: AjaxAttributes::new(),
        }
    }

    /// Waits for the user to pause for `delay` before it asks; zero for at once.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Veils the element of `component`, named by its path, as `rows` or `table:rows`, while its calls wait or are on
    /// their way: see [`AjaxAttributes::veil`]. The component writes its markup id
    /// ([`ComponentExt::with_markup_id`](crate::ComponentExt::with_markup_id)). A [`Handle`](crate::Handle) in place of
    /// the path, `.veil(&rows)`, names the component that carries it (#1377).
    ///
    /// # Panics
    ///
    /// When `component` is a path that is no component's, or as [`AjaxAttributes::veil`].
    pub fn veil(mut self, component: &(impl NamedRef + ?Sized)) -> Self {
        self.attributes = match component.to_address() {
            Address::Path(path) => {
                let path =
                    ComponentPath::parse(&path).unwrap_or_else(|why| panic!("`{path}` is no component's path: {why}"));
                self.attributes.veil(path.markup_id())
            }
            Address::Handle(handle) => self.attributes.veil(&handle),
        };
        self
    }

    /// The event it sends.
    pub fn event(&self) -> &str {
        &self.event
    }

    /// The attributes of its calls: debounced by its delay, veiling its elements or nothing.
    pub fn attributes(&self) -> AjaxAttributes {
        let mut attributes = self.attributes.clone();
        if !self.delay.is_zero() {
            attributes = attributes.debounce(self.delay);
        }
        if !attributes.veils_some() {
            attributes = attributes.no_veil();
        }
        attributes
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounces_and_veils_its_elements_not_the_page() {
        let attributes = Filter::new().veil("rows").veil("delete").attributes();
        assert_eq!(
            serde_json::to_string(&attributes).unwrap(),
            r#"{"tr":{"d":150,"p":true},"v":["bails-rows","bails-delete"]}"#
        );
    }

    #[test]
    #[should_panic(expected = "no component's path")]
    fn veils_components_by_their_path() {
        let _ = Filter::new().veil("two words");
    }

    #[test]
    fn without_elements_veils_nothing() {
        let attributes = Filter::on("change").delay(Duration::ZERO).attributes();
        assert_eq!(serde_json::to_string(&attributes).unwrap(), r#"{"nv":true}"#);
    }
}
