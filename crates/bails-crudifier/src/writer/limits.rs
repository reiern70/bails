//! The validators of a field from what its column takes: the size of its type and its CHECK constraints, those of its
//! domain too (#1763). A check that none says is left to the database, and noted.

use super::{Field, Page, lit, one_line};
use crate::checks::{Bound, Compared, Constant, DOMAIN_VALUE, Rule, rules};
use crate::model::{Check, DataType, Database, Engine, TypeKind};
use crate::plan::Note;
use crate::types::RustType;

/// The most characters of a check's condition a note gives.
const CONDITION: usize = 200;

/// Gives the fields of `page`'s form their validators, and `notes` the checks left to the database.
pub(super) fn limit(database: &Database, page: &mut Page<'_>, notes: &mut Vec<Note>) {
    if page.read_only {
        return;
    }
    let edited: Vec<String> = page.edited().map(|f| f.ident.to_owned()).collect();
    let mut note = |column: Option<&str>, check: &Check| {
        let mut condition = one_line(&check.definition);
        if let Some((at, _)) = condition.char_indices().nth(CONDITION) {
            condition.truncate(at);
            condition.push('…');
        }
        notes.push(Note {
            schema: page.schema.schema.clone(),
            relation: page.relation.name.clone(),
            column: column.map(str::to_owned),
            message: format!("left to the database: {}, {condition}", one_line(&check.name)),
        });
    };
    for f in &mut page.fields {
        let in_form = edited.iter().any(|ident| ident == f.ident);
        if in_form {
            f.validators = sizes(f);
        }
        let own = page
            .relation
            .checks
            .iter()
            .filter(|c| *c.columns == [f.column.name.clone()]);
        let own = own.map(|check| (check, f.column.name.as_str()));
        let of_domains = domain_checks(database, &f.column.data_type);
        let checks: Vec<(&Check, &str)> = own.chain(of_domains.map(|check| (check, DOMAIN_VALUE))).collect();
        for (check, name) in checks {
            let read = rules(f.engine, &check.definition, name, compared(f)).filter(|_| in_form);
            match read.and_then(|rules| validators(f, &rules)) {
                Some(validators) => {
                    for validator in validators {
                        if !f.validators.contains(&validator) {
                            f.validators.push(validator);
                        }
                    }
                }
                None => note(Some(&f.column.name), check),
            }
        }
    }
    let has_field = |column: &String| page.fields.iter().any(|f| f.column.name == *column);
    for check in &page.relation.checks {
        match check.columns.as_slice() {
            [column] if has_field(column) => {}
            [column] => note(Some(column), check),
            _ => note(None, check),
        }
    }
}

/// The checks of the domains `data_type` is of.
fn domain_checks<'d>(database: &'d Database, data_type: &'d DataType) -> impl Iterator<Item = &'d Check> {
    let mut next = Some(data_type);
    std::iter::from_fn(move || {
        let of = next?;
        let TypeKind::Domain(base) = &of.kind else { return None };
        next = Some(base);
        Some(of)
    })
    .filter_map(|of| {
        let mut domains = database.domains.iter();
        domains.find(|d| d.schema == of.schema && d.name == of.name)
    })
    .flat_map(|domain| &domain.checks)
}

fn compared(f: &Field<'_>) -> Compared {
    match &f.mapping.rust {
        RustType::Text => Compared::Text,
        RustType::F32 | RustType::F64 | RustType::Decimal => Compared::Number,
        whole if whole.is_whole() => Compared::Number,
        _ => Compared::Other,
    }
}

/// The validators of the size of the type of `f`, which SQLite does not enforce.
fn sizes(f: &Field<'_>) -> Vec<String> {
    if f.engine == Engine::Sqlite || f.refers.is_some() {
        return Vec::new();
    }
    let data_type = f.column.data_type.base();
    let size: Option<Vec<u32>> = data_type.sql.split_once('(').and_then(|(_, rest)| {
        let (size, _) = rest.split_once(')')?;
        size.split(',').map(|n| n.trim().parse().ok()).collect()
    });
    match (&f.mapping.rust, data_type.name.as_str(), size.as_deref()) {
        (RustType::Text, "varchar" | "bpchar" | "char", Some([size])) => {
            vec![format!("bails::form::Length::max({size})")]
        }
        (RustType::Decimal, _, size) => {
            let mut validators = Vec::new();
            match size {
                Some([precision]) => validators.push(format!("bails::form::Digits::new({precision}, 0)")),
                Some([precision, scale]) if scale <= precision => {
                    validators.push(format!("bails::form::Digits::new({precision}, {scale})"));
                }
                _ => {}
            }
            if data_type.sql.to_ascii_lowercase().contains(" unsigned") {
                validators.push(format!("bails::form::Range::min({})", decimal("0").expect("a number")));
            }
            validators
        }
        _ => Vec::new(),
    }
}

/// The validators that say `rules` of `f`, or none when one of them has none.
fn validators(f: &Field<'_>, rules: &[Rule]) -> Option<Vec<String>> {
    if rules.is_empty() {
        return Some(Vec::new());
    }
    // A reference is chosen, not written, and SQLite compares a date held as a number as one.
    if f.refers.is_some() || f.counted().is_some() {
        return None;
    }
    let bounds = |literal: &dyn Fn(&Constant) -> Option<String>| {
        let mut bounds = Vec::new();
        for rule in rules {
            bounds.push(match rule {
                Rule::Min(constant, bound) => (true, *bound, literal(constant)?),
                Rule::Max(constant, bound) => (false, *bound, literal(constant)?),
                Rule::OneOf(_) => return None,
            });
        }
        Some(ranges(&bounds))
    };
    match &f.mapping.rust {
        RustType::Bool => [0, 1].iter().all(|value| holds(rules, *value)).then(Vec::new),
        whole if whole.is_whole() => whole_validators(whole, rules),
        RustType::Decimal => bounds(&|constant| match constant {
            Constant::Number(number) => decimal(number),
            Constant::Text(_) => None,
        }),
        RustType::F32 | RustType::F64 => bounds(&|constant| match constant {
            // A fraction has another value in 32 bits than in the database's comparison.
            Constant::Number(number) if f.mapping.rust == RustType::F32 => {
                let small = number.trim_start_matches('-').len() <= 7 && !number.contains('.');
                small.then(|| format!("{number}.0_f32"))
            }
            Constant::Number(number) if number.contains('.') => Some(format!("{number}_f64")),
            Constant::Number(number) => Some(format!("{number}.0_f64")),
            Constant::Text(_) => None,
        }),
        RustType::Date => bounds(&|constant| match constant {
            Constant::Text(text) => date(text),
            Constant::Number(_) => None,
        }),
        RustType::Text => {
            // The collations of MySQL and MariaDB, `citext`, and `NOCASE` of SQLite, which its schema's reader does not
            // see, tell no case. The database still refuses what only the form takes (#1807).
            let ignores_case = f.engine != Engine::Postgres || f.mapping.cast.is_some();
            let mut validators = Vec::new();
            for rule in rules {
                let Rule::OneOf(values) = rule else { return None };
                let mut texts = Vec::new();
                for value in values {
                    match value {
                        // The field trims what it is given, so it would never match, as `char(n)` does.
                        Constant::Text(text) if text.trim() != text => return None,
                        Constant::Text(text) if text.is_ascii() || f.engine != Engine::MySql => texts.push(lit(text)),
                        _ => return None,
                    }
                }
                let ignoring = if ignores_case { ".ignoring_case()" } else { "" };
                validators.push(format!("bails::form::OneOf::new([{}]){ignoring}", texts.join(", ")));
            }
            Some(validators)
        }
        _ => None,
    }
}

/// The ranges of `bounds`, each whether it is the least, whether its value is in the range, and its value as Rust.
fn ranges(bounds: &[(bool, Bound, String)]) -> Vec<String> {
    if let [(true, Bound::Included, min), (false, Bound::Included, max)]
    | [(false, Bound::Included, max), (true, Bound::Included, min)] = bounds
    {
        return vec![format!("bails::form::Range::between({min}, {max})")];
    }
    let mut ranges = Vec::new();
    for (least, bound, value) in bounds {
        let name = match (least, bound) {
            (true, Bound::Included) => "min",
            (true, Bound::Excluded) => "more_than",
            (false, Bound::Included) => "max",
            (false, Bound::Excluded) => "less_than",
        };
        ranges.push(format!("bails::form::Range::{name}({value})"));
    }
    ranges
}

/// The whole number `constant` is.
fn whole(constant: &Constant) -> Option<i128> {
    match constant {
        Constant::Number(number) => number.parse().ok(),
        Constant::Text(_) => None,
    }
}

/// Whether `value` holds `rules`, of whole numbers.
fn holds(rules: &[Rule], value: i128) -> bool {
    rules.iter().all(|rule| match rule {
        Rule::Min(min, bound) => {
            whole(min).is_some_and(|min| value > min || (value == min && *bound == Bound::Included))
        }
        Rule::Max(max, bound) => {
            whole(max).is_some_and(|max| value < max || (value == max && *bound == Bound::Included))
        }
        Rule::OneOf(values) => values.iter().any(|one| whole(one) == Some(value)),
    })
}

/// The validators that say `rules` of numbers of the type `rust`: those its own bounds do not say.
fn whole_validators(rust: &RustType, rules: &[Rule]) -> Option<Vec<String>> {
    let (least, most): (i128, i128) = match rust {
        RustType::I8 => (i8::MIN.into(), i8::MAX.into()),
        RustType::U8 => (0, u8::MAX.into()),
        RustType::I16 => (i16::MIN.into(), i16::MAX.into()),
        RustType::U16 => (0, u16::MAX.into()),
        RustType::I32 => (i32::MIN.into(), i32::MAX.into()),
        RustType::U32 => (0, u32::MAX.into()),
        RustType::I64 => (i64::MIN.into(), i64::MAX.into()),
        RustType::U64 => (0, u64::MAX.into()),
        _ => return None,
    };
    let name = rust.path("");
    let (mut min, mut max) = (least, most);
    let mut validators = Vec::new();
    for rule in rules {
        match rule {
            Rule::Min(constant, bound) => min = min.max(whole(constant)? + i128::from(*bound == Bound::Excluded)),
            Rule::Max(constant, bound) => max = max.min(whole(constant)? - i128::from(*bound == Bound::Excluded)),
            Rule::OneOf(values) => {
                let values: Option<Vec<i128>> = values.iter().map(whole).collect();
                let values: Vec<String> = values?
                    .into_iter()
                    .filter(|value| (least..=most).contains(value))
                    .map(|value| format!("{value}_{name}"))
                    .collect();
                if values.is_empty() {
                    return None;
                }
                validators.push(format!("bails::form::OneOf::new([{}])", values.join(", ")));
            }
        }
    }
    if min > max {
        return None;
    }
    let mut bounds = Vec::new();
    if min > least {
        bounds.push((true, Bound::Included, format!("{min}_{name}")));
    }
    if max < most {
        bounds.push((false, Bound::Included, format!("{max}_{name}")));
    }
    validators.extend(ranges(&bounds));
    Some(validators)
}

/// The number `number` as a `Decimal`, if its digits are in an `i64`.
fn decimal(number: &str) -> Option<String> {
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits: i64 = format!("{whole}{fraction}").parse().ok()?;
    (fraction.len() <= 18).then(|| format!("rust_decimal::Decimal::new({digits}, {})", fraction.len()))
}

/// The date `text`, written as `2026-12-31`, as a `NaiveDate`.
fn date(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return None;
    };
    let number = |part: &str, length: usize| -> Option<u32> {
        let digits = part.len() == length && part.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| part.parse().ok())?
    };
    let (year, month, day) = (number(year, 4)?, number(month, 2)?, number(day, 2)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=days)
        .contains(&day)
        .then(|| format!("chrono::NaiveDate::from_ymd_opt({year}, {month}, {day}).expect(\"a day\")"))
}
