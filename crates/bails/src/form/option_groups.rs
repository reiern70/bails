//! The groups of the options of a `<select>` (#1156): [`ChoiceGroups`].

use super::{DisabledWhen, MessageText};

/// The group of some choices of a `<select>`, its `<optgroup>`: a label, and whether its choices are disabled.
#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceGroup {
    pub(super) label: MessageText,
    pub(super) disabled: bool,
}

impl ChoiceGroup {
    /// A group shown by `label`: a string, or a [`Text`](crate::Text) in the language of the render, looked up as the
    /// field's.
    pub fn new(label: impl Into<MessageText>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
        }
    }

    /// The same group, whose choices the user cannot choose: the server refuses them as those a
    /// [`DisabledWhen`] disables.
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

/// How a drop-down choice or a list box groups its choices, as Wicket's `Select` with `SelectOptions` (#1156): the group
/// of each, or `None` for one in no group. The choices keep their order: those next to each other in the same group go
/// into one `<optgroup>`.
///
/// A function is one: `|country: &Country| Some(ChoiceGroup::new(country.continent))`.
pub trait ChoiceGroups<T>: Send + Sync {
    /// The group of `choice`.
    fn group(&self, choice: &T) -> Option<ChoiceGroup>;
}

/// No groups: every choice stands alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ungrouped;

impl<T> ChoiceGroups<T> for Ungrouped {
    fn group(&self, _choice: &T) -> Option<ChoiceGroup> {
        None
    }
}

impl<T, F> ChoiceGroups<T> for F
where
    F: Fn(&T) -> Option<ChoiceGroup> + Send + Sync,
{
    fn group(&self, choice: &T) -> Option<ChoiceGroup> {
        self(choice)
    }
}

/// The choices disabled on their own, and those of a disabled group.
pub(super) struct DisabledOrGrouped<'a, D, G>(pub(super) &'a D, pub(super) &'a G);

impl<S, T, D: DisabledWhen<S, T>, G: ChoiceGroups<T>> DisabledWhen<S, T> for DisabledOrGrouped<'_, D, G> {
    fn is_disabled(&self, state: &S, choice: &T) -> bool {
        self.0.is_disabled(state, choice) || self.1.group(choice).is_some_and(|group| group.disabled)
    }
}
