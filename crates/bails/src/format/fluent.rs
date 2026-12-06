//! Fluent's `NUMBER` and `DATETIME` in every bundle, and the decimals and dates of the texts' arguments (#244).
//!
//! A Fluent function knows nothing of the request, and a bundle is of a language, `es`, not of the request's locale,
//! `es-PA`: the locale is set for the thread while a bundle formats a text ([`writing`]), which never waits. So are the
//! problems a function or a value meets, which Fluent's functions cannot report: the text that meets one fails.

use std::borrow::Cow;
use std::cell::RefCell;

use fluent_bundle::types::{
    FluentNumber, FluentNumberCurrencyDisplayStyle, FluentNumberOptions, FluentNumberStyle, FluentNumberType,
    FluentType,
};
use fluent_bundle::{FluentArgs, FluentValue};
use fluent_syntax::ast;

use super::{CurrencyDisplay, DateOptions, Moment, NumberOptions, OptionValue, Style, Value, engine};
use crate::Language;

thread_local! {
    /// The locale the text being formatted on this thread writes its values in, and the problems they meet.
    static WRITING: RefCell<Option<Writing>> = const { RefCell::new(None) };
}

struct Writing {
    locale: Language,
    problems: Vec<String>,
}

/// Puts back what [`writing`] found on the thread, even when the formatting panics.
struct Restore(Option<Writing>);

impl Drop for Restore {
    fn drop(&mut self) {
        let before = self.0.take();
        WRITING.with(|writing| *writing.borrow_mut() = before);
    }
}

/// Runs `format`, which formats a text, with `locale` as the locale its numbers and dates are written in; what it
/// gives, and the problems its functions and values met.
pub(crate) fn writing<R>(locale: &Language, format: impl FnOnce() -> R) -> (R, Vec<String>) {
    let before = WRITING.with(|writing| {
        writing.replace(Some(Writing {
            locale: locale.clone(),
            problems: Vec::new(),
        }))
    });
    let restore = Restore(before);
    let result = format();
    let problems = WRITING
        .with(|writing| {
            writing
                .borrow_mut()
                .as_mut()
                .map(|writing| std::mem::take(&mut writing.problems))
        })
        .unwrap_or_default();
    drop(restore);
    (result, problems)
}

/// The locale of the text being formatted; the root locale outside [`writing`].
fn locale() -> Language {
    WRITING.with(|writing| {
        writing
            .borrow()
            .as_ref()
            .map(|writing| writing.locale.clone())
            .unwrap_or_default()
    })
}

/// Notes `problem` of the text being formatted.
fn problem(problem: String) {
    WRITING.with(|writing| {
        if let Some(writing) = writing.borrow_mut().as_mut() {
            writing.problems.push(problem);
        }
    });
}

/// Adds `NUMBER` and `DATETIME`, and the writer of the numbers `NUMBER` gives, to a new bundle.
pub(crate) fn add_functions<R, M>(bundle: &mut fluent_bundle::bundle::FluentBundle<R, M>)
where
    M: fluent_bundle::memoizer::MemoizerKind,
{
    bundle.set_formatter(Some(write_number));
    // A new bundle has no functions yet: the names are free.
    let _ = bundle.add_function("NUMBER", number);
    let _ = bundle.add_function("DATETIME", datetime);
}

/// A number `NUMBER` gave, in the locale of the text; `None` for any other value, which Fluent writes as it does: a
/// number an argument or the text gives as it is, `1234`. `NUMBER` marks its numbers with a minimum of integer
/// digits, 1 when it was not given, which plain numbers never have.
fn write_number<M>(value: &FluentValue<'_>, _: &M) -> Option<String> {
    let FluentValue::Number(number) = value else {
        return None;
    };
    number.options.minimum_integer_digits?;
    let options = from_fluent(&number.options);
    Some(
        engine::number(&Value::Float(number.value), &options, &locale()).unwrap_or_else(|error| {
            problem(format!("cannot format the number {}: {error}", number.value));
            String::new()
        }),
    )
}

/// The options of a [`FluentNumber`] as Bails keeps them.
fn from_fluent(options: &FluentNumberOptions) -> NumberOptions {
    let digits = |digits: Option<usize>| digits.map(|digits| u8::try_from(digits).unwrap_or(u8::MAX));
    NumberOptions {
        style: match options.style {
            FluentNumberStyle::Decimal => Style::Decimal,
            FluentNumberStyle::Percent => Style::Percent,
            FluentNumberStyle::Currency => Style::Currency,
        },
        currency: options.currency.clone(),
        currency_display: match options.currency_display {
            FluentNumberCurrencyDisplayStyle::Symbol => CurrencyDisplay::Symbol,
            FluentNumberCurrencyDisplayStyle::Code => CurrencyDisplay::Code,
            FluentNumberCurrencyDisplayStyle::Name => CurrencyDisplay::Name,
        },
        grouping: options.use_grouping,
        minimum_integer_digits: digits(options.minimum_integer_digits),
        minimum_fraction_digits: digits(options.minimum_fraction_digits),
        maximum_fraction_digits: digits(options.maximum_fraction_digits),
        minimum_significant_digits: digits(options.minimum_significant_digits),
        maximum_significant_digits: digits(options.maximum_significant_digits),
        ordinal: options.r#type == FluentNumberType::Ordinal,
    }
}

/// `options` as a [`FluentNumber`] keeps them, marked as `NUMBER`'s with a minimum of integer digits.
fn to_fluent(options: &NumberOptions) -> FluentNumberOptions {
    let digits = |digits: Option<u8>| digits.map(usize::from);
    FluentNumberOptions {
        r#type: if options.ordinal {
            FluentNumberType::Ordinal
        } else {
            FluentNumberType::Cardinal
        },
        style: match options.style {
            Style::Decimal => FluentNumberStyle::Decimal,
            Style::Percent => FluentNumberStyle::Percent,
            Style::Currency => FluentNumberStyle::Currency,
        },
        currency: options.currency.clone(),
        currency_display: match options.currency_display {
            CurrencyDisplay::Symbol => FluentNumberCurrencyDisplayStyle::Symbol,
            CurrencyDisplay::Code => FluentNumberCurrencyDisplayStyle::Code,
            CurrencyDisplay::Name => FluentNumberCurrencyDisplayStyle::Name,
        },
        use_grouping: options.grouping,
        minimum_integer_digits: Some(usize::from(options.minimum_integer_digits.unwrap_or(1))),
        minimum_fraction_digits: digits(options.minimum_fraction_digits),
        maximum_fraction_digits: digits(options.maximum_fraction_digits),
        minimum_significant_digits: digits(options.minimum_significant_digits),
        maximum_significant_digits: digits(options.maximum_significant_digits),
    }
}

/// The value of an option, as Fluent gives a function its named arguments, which a text writes as literals.
fn option_value<'v>(value: &'v FluentValue<'_>) -> Option<OptionValue<'v>> {
    match value {
        FluentValue::String(text) => Some(OptionValue::Text(text)),
        FluentValue::Number(number) => Some(OptionValue::Number(number.value)),
        _ => None,
    }
}

/// `options` with the named arguments of a call of `function` set; the problem of the first that is not one.
fn with_options<O>(
    function: &str,
    mut options: O,
    named: &FluentArgs<'_>,
    set: impl Fn(&mut O, &str, OptionValue<'_>) -> Result<(), String>,
) -> Result<O, String> {
    for (name, value) in named.iter() {
        let value = option_value(value).ok_or_else(|| format!("`{function}`'s option `{name}` is not a literal"))?;
        set(&mut options, name, value)?;
    }
    Ok(options)
}

/// Fluent's `NUMBER`: its number, or decimal, with its options.
fn number<'a>(positional: &[FluentValue<'a>], named: &FluentArgs<'_>) -> FluentValue<'a> {
    let fail = |text: String| {
        problem(format!("`NUMBER`: {text}"));
        FluentValue::Error
    };
    let value = match positional {
        [value] => value,
        _ => return fail(format!("it takes one value, and was given {}", positional.len())),
    };
    let options = match value {
        // A missing argument: Fluent reported it.
        FluentValue::Error => return FluentValue::Error,
        FluentValue::Number(number) => from_fluent(&number.options),
        FluentValue::Custom(custom) => match custom.as_any().downcast_ref::<FluentDecimal>() {
            Some(decimal) => decimal.options.clone().unwrap_or_default(),
            None => return fail("its value is not a number".to_owned()),
        },
        _ => return fail("its value is not a number".to_owned()),
    };
    let options = match with_options("NUMBER", options, named, NumberOptions::set).and_then(|options| options.checked())
    {
        Ok(options) => options,
        Err(error) => return fail(error),
    };
    match value {
        FluentValue::Number(number) => FluentValue::Number(FluentNumber::new(number.value, to_fluent(&options))),
        FluentValue::Custom(custom) => match custom.as_any().downcast_ref::<FluentDecimal>() {
            Some(decimal) => FluentValue::Custom(Box::new(FluentDecimal {
                text: decimal.text.clone(),
                options: Some(options),
            })),
            None => FluentValue::Error,
        },
        _ => FluentValue::Error,
    }
}

/// Fluent's `DATETIME`: its date, or date and time, with its options.
fn datetime<'a>(positional: &[FluentValue<'a>], named: &FluentArgs<'_>) -> FluentValue<'a> {
    let fail = |text: String| {
        problem(format!("`DATETIME`: {text}"));
        FluentValue::Error
    };
    let moment = match positional {
        [FluentValue::Error] => return FluentValue::Error,
        [FluentValue::Custom(custom)] => match custom.as_any().downcast_ref::<FluentMoment>() {
            Some(moment) => moment,
            None => return fail("its value is not a date".to_owned()),
        },
        [_] => return fail("its value is not a date".to_owned()),
        _ => return fail(format!("it takes one value, and was given {}", positional.len())),
    };
    match with_options("DATETIME", moment.options, named, DateOptions::set) {
        Ok(options) => FluentValue::Custom(Box::new(FluentMoment {
            moment: moment.moment,
            options,
        })),
        Err(error) => fail(error),
    }
}

/// A decimal argument, exact: written in the text's locale with its scale, or as `NUMBER` says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FluentDecimal {
    pub(crate) text: String,
    pub(crate) options: Option<NumberOptions>,
}

impl FluentDecimal {
    fn write(&self) -> String {
        let options = self.options.clone().unwrap_or_default();
        engine::number(&Value::Exact(self.text.clone()), &options, &locale()).unwrap_or_else(|error| {
            problem(format!("cannot format the decimal {}: {error}", self.text));
            self.text.clone()
        })
    }
}

impl FluentType for FluentDecimal {
    fn duplicate(&self) -> Box<dyn FluentType + Send> {
        Box::new(self.clone())
    }

    fn as_string(&self, _: &intl_memoizer::IntlLangMemoizer) -> Cow<'static, str> {
        Cow::Owned(self.write())
    }

    fn as_string_threadsafe(&self, _: &intl_memoizer::concurrent::IntlLangMemoizer) -> Cow<'static, str> {
        Cow::Owned(self.write())
    }
}

/// A date, or a date and a time, argument: written in the text's locale, in numbers, or as `DATETIME` says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FluentMoment {
    pub(crate) moment: Moment,
    pub(crate) options: DateOptions,
}

impl FluentMoment {
    fn write(&self) -> String {
        engine::moment(&self.moment, &self.options, &locale()).unwrap_or_else(|error| {
            problem(format!("cannot format the date {}: {error}", self.moment.iso()));
            self.moment.iso()
        })
    }
}

impl FluentType for FluentMoment {
    fn duplicate(&self) -> Box<dyn FluentType + Send> {
        Box::new(self.clone())
    }

    fn as_string(&self, _: &intl_memoizer::IntlLangMemoizer) -> Cow<'static, str> {
        Cow::Owned(self.write())
    }

    fn as_string_threadsafe(&self, _: &intl_memoizer::concurrent::IntlLangMemoizer) -> Cow<'static, str> {
        Cow::Owned(self.write())
    }
}

/// The problems of the calls of functions in `resource`, from `origin`: a function other than `NUMBER` and
/// `DATETIME`, a call with other than one value or with a literal one where it needs an argument, and an option that
/// is not one or a value it cannot have. Fluent writes an option only as a literal, so they are all known here.
pub(crate) fn check(resource: &fluent_bundle::FluentResource, origin: &str, problems: &mut Vec<String>) {
    for entry in resource.entries() {
        let (name, value, attributes) = match entry {
            ast::Entry::Message(message) => (message.id.name.to_owned(), message.value.as_ref(), &message.attributes),
            ast::Entry::Term(term) => (format!("-{}", term.id.name), Some(&term.value), &term.attributes),
            _ => continue,
        };
        let mut found = Vec::new();
        for pattern in value
            .into_iter()
            .chain(attributes.iter().map(|attribute| &attribute.value))
        {
            check_pattern(pattern, &mut found);
        }
        for problem in found {
            let line = format!("{origin}: `{name}`: {problem}");
            if !problems.contains(&line) {
                problems.push(line);
            }
        }
    }
}

fn check_pattern(pattern: &ast::Pattern<&str>, found: &mut Vec<String>) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            check_expression(expression, found);
        }
    }
}

fn check_expression(expression: &ast::Expression<&str>, found: &mut Vec<String>) {
    match expression {
        ast::Expression::Inline(inline) => check_inline(inline, found),
        ast::Expression::Select { selector, variants } => {
            check_inline(selector, found);
            for variant in variants {
                check_pattern(&variant.value, found);
            }
        }
    }
}

fn check_inline(inline: &ast::InlineExpression<&str>, found: &mut Vec<String>) {
    match inline {
        ast::InlineExpression::FunctionReference { id, arguments } => {
            check_call(id.name, arguments, found);
            for argument in &arguments.positional {
                check_inline(argument, found);
            }
        }
        ast::InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => {
            for argument in &arguments.positional {
                check_inline(argument, found);
            }
        }
        ast::InlineExpression::Placeable { expression } => check_expression(expression, found),
        _ => {}
    }
}

/// The problems of a call of the function `name` with `arguments`.
fn check_call(name: &str, arguments: &ast::CallArguments<&str>, found: &mut Vec<String>) {
    if name != "NUMBER" && name != "DATETIME" {
        found.push(format!(
            "`{name}` is not a function of Bails' texts: they have NUMBER and DATETIME"
        ));
        return;
    }
    match arguments.positional.as_slice() {
        [ast::InlineExpression::StringLiteral { .. }] => {
            found.push(format!("`{name}` is given a text, not a value to write"));
        }
        [ast::InlineExpression::NumberLiteral { .. }] if name == "DATETIME" => {
            found.push("`DATETIME` is given a number, not a date".to_owned());
        }
        [_] => {}
        positional => found.push(format!("`{name}` takes one value, and is given {}", positional.len())),
    }
    let mut values = arguments.named.iter().map(|argument| {
        let value = match &argument.value {
            ast::InlineExpression::StringLiteral { value } => Some(OptionValue::Text(value)),
            ast::InlineExpression::NumberLiteral { value } => value.parse().ok().map(OptionValue::Number),
            _ => None,
        };
        (argument.name.name, value)
    });
    let checked = if name == "NUMBER" {
        let mut options = NumberOptions::default();
        values
            .try_for_each(|(option, value)| match value {
                Some(value) => options.set(option, value),
                None => Err(format!("`{option}` is not a literal")),
            })
            .and_then(|()| options.checked().map(drop))
    } else {
        let mut options = DateOptions::default();
        values.try_for_each(|(option, value)| match value {
            Some(value) => options.set(option, value),
            None => Err(format!("`{option}` is not a literal")),
        })
    };
    if let Err(problem) = checked {
        found.push(format!("`{name}`: {problem}"));
    }
}
