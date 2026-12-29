//! Choices shown by their texts (#264), as Wicket's `EnumChoiceRenderer`: [`TextChoices`].

use std::borrow::Cow;

use super::ChoiceRenderer;
use crate::RenderContext;

/// What names a choice: the value its option sends, and the end of its text's key in [`TextChoices`].
///
/// A string is its own key, and `None` has the empty one. [`choice_texts!`](crate::choice_texts) gives an enum's
/// variants theirs.
pub trait ChoiceKey {
    /// The choice's key, unique among the choices: `some`.
    fn key(&self) -> Cow<'_, str>;
}

impl ChoiceKey for String {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(self)
    }
}

impl ChoiceKey for &str {
    fn key(&self) -> Cow<'_, str> {
        Cow::Borrowed(self)
    }
}

impl<K: ChoiceKey> ChoiceKey for Option<K> {
    fn key(&self) -> Cow<'_, str> {
        self.as_ref().map_or(Cow::Borrowed(""), ChoiceKey::key)
    }
}

/// Shows each choice with its text `<prefix>-<key>`, `level-some`, in the language of the component, its value being
/// its [key](ChoiceKey) (#264).
///
/// The empty choice, such as `None`, shows the text `<prefix>-none`, or nothing when there is none. Any other whose
/// text is missing shows the text's key: [`choice_texts!`](crate::choice_texts) makes that an error of
/// [`Texts::check`](crate::Texts::check).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextChoices {
    prefix: &'static str,
    keys: &'static [&'static str],
}

impl TextChoices {
    /// Shows the choices with the texts `<prefix>-<key>`, for keys the code does not know, which no check finds.
    pub const fn new(prefix: &'static str) -> Self {
        Self { prefix, keys: &[] }
    }

    /// Shows the choices of the keys `keys`: what [`choice_texts!`](crate::choice_texts) declares.
    #[doc(hidden)]
    pub const fn declared(prefix: &'static str, keys: &'static [&'static str]) -> Self {
        Self { prefix, keys }
    }

    /// The keys declared, in their order.
    pub const fn keys(&self) -> &'static [&'static str] {
        self.keys
    }

    /// The keys declared, as the choices of a field of strings.
    pub fn values(&self) -> Vec<String> {
        self.keys.iter().map(|key| (*key).to_owned()).collect()
    }

    /// The text of the choice of key `key`, for the component being rendered.
    pub fn text(&self, key: &str, cx: &RenderContext<'_>) -> String {
        let text = self.text_key(key);
        cx.text(&text)
            .unwrap_or_else(|_| if key.is_empty() { String::new() } else { text })
    }

    /// The key of the text of the choice of key `key`, `level-some`, or `level-none` of the empty one: for a label, a
    /// column or a message that shows the choice outside its field (#1846), in the language of the component.
    ///
    /// ```standalone_crate
    /// use bails::form::ChoiceKey;
    /// use bails::{Text, choice_texts};
    ///
    /// enum Size {
    ///     Small,
    ///     Large,
    /// }
    ///
    /// choice_texts! {
    ///     static SIZES: "size" = Size { Small => "small", Large => "large" };
    /// }
    ///
    /// let chosen = Size::Large;
    /// assert_eq!(SIZES.text_key(&chosen.key()), "size-large");
    /// // In a handler: cx.info(message(&chosen));
    /// fn message(size: &Size) -> Text {
    ///     Text::new(SIZES.text_key(&size.key()))
    /// }
    /// # message(&Size::Small);
    /// ```
    pub fn text_key(&self, key: &str) -> String {
        let key = if key.is_empty() { "none" } else { key };
        format!("{}-{key}", self.prefix)
    }
}

impl<T: ChoiceKey> ChoiceRenderer<T> for TextChoices {
    fn value(&self, choice: &T) -> String {
        choice.key().into_owned()
    }

    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String {
        self.text(&choice.key(), cx)
    }
}

/// Declares choices shown by their texts (#264), a [`TextChoices`](crate::form::TextChoices) whose every text
/// [`Texts::check`](crate::Texts::check) looks for: in the application's bundle, or under that key in a template's.
///
/// Strings, or the variants of an enum, each with its key, which makes the enum a
/// [`ChoiceKey`](crate::form::ChoiceKey); a variant left out does not compile:
///
/// ```standalone_crate
/// use bails::{DropDownChoice, RadioChoice, choice_texts, lens};
///
/// #[derive(Clone)]
/// enum Size {
///     Small,
///     Large,
/// }
///
/// choice_texts! {
///     /// The texts `level-new` and `level-some`.
///     pub static LEVELS: "level" = ["new", "some"];
///     /// The texts `size-small` and `size-large`.
///     static SIZES: "size" = Size { Small => "small", Large => "large" };
/// }
///
/// struct Signup {
///     level: String,
///     size: Option<Size>,
/// }
///
/// let level = RadioChoice::new(lens!(Signup => level), |_: &Signup| LEVELS.values()).renderer(LEVELS);
/// let size = DropDownChoice::new(lens!(Signup => size), |_: &Signup| vec![None, Some(Size::Small), Some(Size::Large)])
///     .renderer(SIZES);
/// # fn of<C: bails::Component<Signup>>(_: C) {}
/// # of(level);
/// # of(size);
/// ```
#[macro_export]
macro_rules! choice_texts {
    () => {};
    (
        $(#[$meta:meta])* $vis:vis static $name:ident: $prefix:literal = [$($key:literal),+ $(,)?];
        $($rest:tt)*
    ) => {
        $crate::choice_texts!(@declare $(#[$meta])* $vis $name $prefix $($key)+);
        $crate::choice_texts!($($rest)*);
    };
    (
        $(#[$meta:meta])* $vis:vis static $name:ident: $prefix:literal =
            $choice:ident { $($variant:ident => $key:literal),+ $(,)? };
        $($rest:tt)*
    ) => {
        $crate::choice_texts!(@declare $(#[$meta])* $vis $name $prefix $($key)+);
        impl $crate::form::ChoiceKey for $choice {
            fn key(&self) -> ::std::borrow::Cow<'_, str> {
                ::std::borrow::Cow::Borrowed(match self {
                    $(Self::$variant => $key,)+
                })
            }
        }
        $crate::choice_texts!($($rest)*);
    };
    (@declare $(#[$meta:meta])* $vis:vis $name:ident $prefix:literal $($key:literal)+) => {
        $(#[$meta])*
        $vis static $name: $crate::form::TextChoices = $crate::form::TextChoices::declared($prefix, &[$($key),+]);
        $crate::text::__private::inventory::submit! {
            $crate::text::__private::ChoiceTexts::new(
                &$name,
                ::std::concat!(::std::file!(), ":", ::std::line!()),
            )
        }
    };
}
