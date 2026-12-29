use super::*;

fn locale(text: &str) -> Language {
    Language::parse(text).expect("a language")
}

/// `number` written in `language`, or the error's message.
fn written(number: Number, language: &str) -> String {
    number
        .format(&locale(language))
        .unwrap_or_else(|error| format!("error: {}", error.message()))
}

fn decimal(text: &str) -> Number {
    Number::decimal(text).expect("a decimal")
}

#[test]
fn decimals_are_read_exactly_and_never_with_an_exponent() {
    assert!(is_decimal("1234.50"));
    assert!(is_decimal("-7"));
    assert!(is_decimal("+0.001"));
    for not in ["", "-", "1.", ".5", "1e3", "1,5", "1 000", "NaN", "inf", "1.2.3"] {
        assert!(!is_decimal(not), "{not}");
        assert!(Number::decimal(not).is_none(), "{not}");
    }
}

#[test]
fn a_decimal_has_at_most_64_digits() {
    let digits = |count: usize| "9".repeat(count);
    assert!(is_decimal(&digits(64)));
    assert!(is_decimal(&format!("-{}.{}", digits(32), digits(32))));
    assert!(!is_decimal(&digits(65)));
    assert!(!is_decimal(&format!("{}.{}", digits(32), digits(33))));
    let huge = digits(100_000);
    assert!(Number::decimal(&huge).is_none());
    assert!(crate::Arg::decimal(&huge).is_none());
    assert!(crate::Arg::decimal(&format!("0.{huge}")).is_none());
}

#[test]
fn days_and_moments_read_back_as_iso_8601_writes_them() {
    for text in [
        "2026-12-31",
        "2024-02-29",
        "0001-01-01",
        "-0044-03-15",
        "+10000-01-01",
        "2026-12-31T14:30:05",
        "2026-12-31T00:00:00.25",
    ] {
        assert_eq!(Moment::parse(text).map(|moment| moment.iso()).as_deref(), Some(text));
    }
    for not in [
        "2026-02-29",
        "2026-13-01",
        "2026-12-32",
        "26-1-1x",
        "2026-12-31T24:00:00",
        "2026-12-31T14:30",
        "2026-12-31T14:30:05.",
        "2026-12-31T14:30:05.1234567890",
    ] {
        assert_eq!(Moment::parse(not), None, "{not}");
    }
    assert!(Date::new(2026, 2, 29).is_none());
    assert!(DateTime::new(2026, 12, 31, 24, 0, 0).is_none());
}

#[test]
fn the_options_of_number_are_those_of_fluent_and_go_together() {
    let set = |pairs: &[(&str, OptionValue<'_>)]| {
        let mut options = NumberOptions::default();
        pairs
            .iter()
            .try_for_each(|(name, value)| options.set(name, *value))
            .and_then(|()| options.checked())
    };
    let text = OptionValue::Text;
    let number = OptionValue::Number;

    let options = set(&[
        ("style", text("currency")),
        ("currency", text("usd")),
        ("currencyDisplay", text("code")),
    ])
    .unwrap();
    assert_eq!(
        (options.style, options.currency.as_deref(), options.currency_display),
        (Style::Currency, Some("USD"), CurrencyDisplay::Code)
    );
    assert!(set(&[("minimumFractionDigits", number(2.0)), ("useGrouping", text("false"))]).is_ok());

    let problem = |pairs: &[(&str, OptionValue<'_>)]| set(pairs).unwrap_err();
    assert!(problem(&[("minimumFractionDigit", number(2.0))]).contains("no option `minimumFractionDigit`"));
    assert!(problem(&[("style", text("money"))]).contains("none of \"decimal\", \"percent\", \"currency\""));
    assert!(problem(&[("minimumFractionDigits", number(1.5))]).contains("not a whole number from 0 to 100"));
    assert!(problem(&[("minimumFractionDigits", text("2"))]).contains("not a whole number"));
    assert!(problem(&[("maximumSignificantDigits", number(22.0))]).contains("from 1 to 21"));
    assert!(problem(&[("currency", text("dollar"))]).contains("not an ISO 4217 code"));
    assert!(problem(&[("style", text("currency"))]).contains("needs a `currency`"));
    assert!(problem(&[("currency", text("EUR"))]).contains("only with `style: \"currency\"`"));
    assert!(
        problem(&[
            ("style", text("currency")),
            ("currency", text("EUR")),
            ("maximumFractionDigits", number(0.0)),
        ])
        .contains("the currency's digits")
    );
    assert!(
        problem(&[
            ("minimumFractionDigits", number(3.0)),
            ("maximumFractionDigits", number(1.0)),
        ])
        .contains("is more than their maximum")
    );
}

#[test]
fn the_options_of_datetime_are_those_of_fluent_but_the_time_zones() {
    let mut options = DateOptions::default();
    options.set("dateStyle", OptionValue::Text("long")).unwrap();
    options.set("timeStyle", OptionValue::Text("short")).unwrap();
    options.set("hour12", OptionValue::Text("false")).unwrap();
    assert_eq!(
        options,
        DateOptions {
            date_style: Some(DateStyle::Long),
            time_style: Some(TimeStyle::Short),
            hour12: Some(false),
        }
    );

    let problem = |name: &str, value: &str| DateOptions::default().set(name, OptionValue::Text(value)).unwrap_err();
    assert!(problem("timeStyle", "long").contains("names a time zone"));
    assert!(problem("timeStyle", "full").contains("names a time zone"));
    assert!(problem("dateStyle", "tiny").contains("none of"));
    assert!(problem("timeZone", "UTC").contains("no option `timeZone`"));
}

#[cfg(feature = "formats")]
mod in_every_locale {
    use super::*;

    #[test]
    fn a_decimal_keeps_its_scale_with_the_region_s_separators() {
        let amount = || decimal("1234.50");

        assert_eq!(written(amount(), "en"), "1,234.50");
        assert_eq!(written(amount(), "es"), "1234,50", "Spanish groups from five digits");
        assert_eq!(written(decimal("12345.50"), "es"), "12.345,50");
        assert_eq!(
            written(amount(), "es-PA"),
            "1,234.50",
            "Panama writes as the United States"
        );
        assert_eq!(written(amount(), "fr"), "1\u{202f}234,50");
        assert_eq!(written(amount(), "de"), "1.234,50");
        assert_eq!(written(amount(), "de-CH"), "1'234.50");
        assert_eq!(written(Number::from(12_345_678), "en-IN"), "1,23,45,678");
        assert_eq!(written(decimal("-0.5"), "de"), "-0,5");
        assert_eq!(written(decimal("007"), "en"), "7");
    }

    #[test]
    fn a_language_or_a_region_it_does_not_know_writes_as_the_root_or_its_language() {
        assert_eq!(written(decimal("1234.5"), "zz"), "1,234.5");
        assert_eq!(written(decimal("1234.5"), "es-ZZ"), "1234,5");
        assert_eq!(written(decimal("1234.5"), "und"), "1,234.5");
    }

    #[test]
    fn a_float_shows_at_most_three_digits_after_the_separator_by_default() {
        assert_eq!(written(Number::from(1234.5678), "en"), "1,234.568");
        assert_eq!(written(Number::from(0.5_f32), "fr"), "0,5");
        assert_eq!(written(Number::from(2.0), "en"), "2");
        assert!(written(Number::from(f64::NAN), "en").contains("not a finite number"));
        assert!(written(Number::from(f64::INFINITY), "en").contains("not a finite number"));
    }

    #[test]
    fn the_digits_are_as_the_options_say_rounded_half_away_from_zero() {
        assert_eq!(written(Number::from(1234.5).fraction_digits(2, 2), "es-PA"), "1,234.50");
        assert_eq!(written(decimal("2.345").fraction_digits(0, 2), "en"), "2.35");
        assert_eq!(written(decimal("-2.345").fraction_digits(0, 2), "en"), "-2.35");
        assert_eq!(written(decimal("2.5").fraction_digits(0, 0), "en"), "3");
        assert_eq!(written(decimal("1.10").fraction_digits(0, 3), "en"), "1.1");
        assert_eq!(written(decimal("1").fraction_digits(2, 4), "de"), "1,00");
        assert_eq!(
            written(Number::from(0.000_123_456).significant_digits(1, 3), "en"),
            "0.000123"
        );
        assert_eq!(written(Number::from(98_765).significant_digits(1, 2), "en"), "99,000");
        assert_eq!(written(Number::from(0).significant_digits(3, 3), "en"), "0.00");
        assert_eq!(written(Number::from(7).integer_digits(3), "en"), "007");
        assert_eq!(written(Number::from(1_234_567).grouping(false), "de"), "1234567");
    }

    #[test]
    fn a_percentage_is_a_hundredth_with_the_region_s_sign() {
        assert_eq!(written(decimal("0.256").percent(), "en"), "26%");
        assert_eq!(written(decimal("0.256").percent(), "es"), "26\u{a0}%");
        assert_eq!(written(decimal("0.256").percent(), "fr"), "26\u{a0}%");
        assert_eq!(written(decimal("0.256").percent(), "de"), "26\u{a0}%");
        assert_eq!(
            written(decimal("0.2567").percent().fraction_digits(1, 1), "en"),
            "25.7%"
        );
        assert_eq!(written(decimal("12.5").percent(), "en"), "1,250%");
    }

    #[test]
    fn an_amount_has_its_currency_s_digits_and_symbol_as_the_region_writes_them() {
        assert_eq!(written(decimal("1234.5").currency("USD"), "es-PA"), "US$1,234.50");
        assert_eq!(written(decimal("1234.5").currency("PAB"), "es-PA"), "B/.1,234.50");
        assert_eq!(written(decimal("-1234.5").currency("USD"), "en"), "-$1,234.50");
        assert_eq!(
            written(decimal("1234.5").currency("EUR"), "fr"),
            "1\u{202f}234,50\u{a0}€"
        );
        assert_eq!(written(decimal("1234.5").currency("EUR"), "de"), "1.234,50\u{a0}€");
        assert_eq!(written(decimal("1234.5").currency("EUR"), "es"), "1234,50\u{a0}€");
        assert_eq!(
            written(decimal("1234.5").currency("JPY"), "ja"),
            "￥1,235",
            "the yen has no cents"
        );
        assert_eq!(written(decimal("1234.567").currency("usd"), "en"), "$1,234.57");
        assert_eq!(
            written(
                decimal("2").currency("USD").currency_display(CurrencyDisplay::Code),
                "en"
            ),
            "USD\u{a0}2.00"
        );
        assert_eq!(
            written(
                decimal("2").currency("USD").currency_display(CurrencyDisplay::Name),
                "en"
            ),
            "2.00 US dollars"
        );
        assert_eq!(
            written(
                decimal("2").currency("USD").currency_display(CurrencyDisplay::Name),
                "es"
            ),
            "2,00 dólares estadounidenses"
        );
        assert_eq!(written(decimal("1234.5").currency("PAB"), "en"), "PAB\u{a0}1,234.50");
        assert!(written(decimal("1").currency("US$"), "en").contains("not an ISO 4217 code"));
        assert!(written(decimal("1").currency("USD").fraction_digits(0, 0), "en").contains("the currency's digits"));
    }

    #[test]
    fn a_date_is_in_numbers_with_the_year_in_full_or_in_its_style() {
        let day = || Date::new(2026, 12, 31).unwrap();
        let styles = |language: &str| -> Vec<String> {
            [
                None,
                Some(DateStyle::Short),
                Some(DateStyle::Medium),
                Some(DateStyle::Long),
                Some(DateStyle::Full),
            ]
            .into_iter()
            .map(|style| {
                let day = match style {
                    Some(style) => day().style(style),
                    None => day(),
                };
                day.format(&locale(language)).unwrap()
            })
            .collect()
        };

        assert_eq!(
            styles("en"),
            [
                "12/31/2026",
                "12/31/26",
                "Dec 31, 2026",
                "December 31, 2026",
                "Thursday, December 31, 2026"
            ]
        );
        assert_eq!(
            styles("es"),
            [
                "31/12/2026",
                "31/12/26",
                "31 dic 2026",
                "31 de diciembre de 2026",
                "jueves, 31 de diciembre de 2026"
            ]
        );
        assert_eq!(
            styles("fr"),
            [
                "31/12/2026",
                "31/12/2026",
                "31 déc. 2026",
                "31 décembre 2026",
                "jeudi 31 décembre 2026"
            ]
        );
        assert_eq!(
            styles("de"),
            [
                "31.12.2026",
                "31.12.26",
                "31.12.2026",
                "31. Dezember 2026",
                "Donnerstag, 31. Dezember 2026"
            ]
        );
        assert_eq!(styles("es-PA")[0], "12/31/2026");
        assert_eq!(styles("und")[0], "2026-12-31");
    }

    #[test]
    fn a_date_and_time_shows_both_or_one_as_its_styles_say_with_the_region_s_clock() {
        let when = || DateTime::new(2026, 12, 31, 14, 30, 5).unwrap();
        let en = locale("en");
        let es = locale("es");

        assert_eq!(when().format(&en).unwrap(), "12/31/2026, 2:30\u{202f}PM");
        assert_eq!(when().format(&es).unwrap(), "31/12/2026, 14:30");
        assert_eq!(when().format(&locale("fr")).unwrap(), "31/12/2026 14:30");
        assert_eq!(when().format(&locale("de")).unwrap(), "31.12.2026, 14:30");
        assert_eq!(
            when().format(&locale("es-PA")).unwrap(),
            "12/31/2026, 2:30\u{202f}p.\u{202f}m."
        );
        assert_eq!(
            when().time_style(TimeStyle::Short).format(&en).unwrap(),
            "2:30\u{202f}PM"
        );
        assert_eq!(when().time_style(TimeStyle::Medium).format(&es).unwrap(), "14:30:05");
        assert_eq!(
            when().time_style(TimeStyle::Short).hour12(false).format(&en).unwrap(),
            "14:30"
        );
        assert_eq!(
            when()
                .time_style(TimeStyle::Short)
                .hour12(true)
                .format(&locale("de"))
                .unwrap(),
            "2:30\u{202f}PM"
        );
        assert_eq!(
            when().date_style(DateStyle::Long).format(&es).unwrap(),
            "31 de diciembre de 2026"
        );
        assert_eq!(
            when()
                .date_style(DateStyle::Long)
                .time_style(TimeStyle::Short)
                .format(&locale("de"))
                .unwrap(),
            "31. Dezember 2026 um 14:30"
        );
        assert_eq!(
            when()
                .date_style(DateStyle::Full)
                .time_style(TimeStyle::Medium)
                .format(&locale("fr"))
                .unwrap(),
            "jeudi 31 décembre 2026 à 14:30:05"
        );
    }

    #[test]
    fn the_week_and_the_clock_are_the_region_s() {
        let week = |language: &str| locale(language).first_day_of_week();
        let twelve = |language: &str| locale(language).uses_12_hours();

        assert_eq!(
            [
                week("en"),
                week("en-GB"),
                week("es"),
                week("es-PA"),
                week("fr"),
                week("de"),
                week("ar-EG")
            ],
            [0, 1, 1, 0, 1, 1, 6]
        );
        assert_eq!(week("und"), 1, "ISO 8601's Monday");
        assert_eq!(
            [
                twelve("en"),
                twelve("en-GB"),
                twelve("es"),
                twelve("es-PA"),
                twelve("fr"),
                twelve("de")
            ],
            [true, false, false, true, false, false]
        );
    }
}

#[cfg(not(feature = "formats"))]
#[test]
fn without_the_feature_numbers_and_dates_are_written_plain() {
    assert_eq!(written(decimal("1234.50").currency("EUR"), "de"), "1234.50");
    assert_eq!(written(Number::from(0.5), "fr"), "0.5");
    let when = DateTime::new(2026, 12, 31, 14, 30, 5).unwrap();
    assert_eq!(when.format(&locale("en")).unwrap(), "2026-12-31 14:30:05");
    let month = |year| Month::new(year, 3).unwrap().format(&locale("en")).unwrap();
    assert_eq!((month(2026).as_str(), month(-1).as_str()), ("2026-03", "-0001-03"));
    assert_eq!(locale("en").first_day_of_week(), 1);
    assert!(!locale("en").uses_12_hours());
}

#[cfg(feature = "formats")]
#[test]
fn a_calendar_is_written_as_its_locale_writes_it() {
    let of = |tag: &str, hour12: bool| CalendarTexts::of(&locale(tag), hour12).unwrap();
    let german = of("de-DE", false);
    assert_eq!(german.months[2], "März");
    assert_eq!(
        (german.weekdays[0].as_str(), german.weekdays[6].as_str()),
        ("Sonntag", "Samstag")
    );
    assert_eq!(german.date, "dd.MM.y");
    assert_eq!(german.date_time, "dd.MM.y, HH:mm");
    assert_eq!(german.full_date, "EEEE, d. MMMM y");

    let japanese = of("ja-JP", true);
    assert_eq!(
        (japanese.months[0].as_str(), japanese.weekdays_short[1].as_str()),
        ("1月", "月")
    );
    assert_eq!((japanese.am.as_str(), japanese.pm.as_str()), ("午前", "午後"));
    assert_eq!(japanese.month, "y年M月");

    // A month that stands alone is in the nominative.
    assert_eq!(of("ru", false).months[0], "январь");
    assert_eq!(of("en-US", true).date, "M/d/y");
    assert_eq!(of("en-GB", false).date, "dd/MM/y");
    // The digits of the time are not taken as a part of its words.
    assert_eq!(of("ar-EG", true).am, "ص");
}

#[cfg(feature = "formats")]
#[test]
fn a_month_is_written_with_its_year() {
    let month = |tag: &str| Month::new(2026, 12).unwrap().format(&locale(tag)).unwrap();
    assert_eq!(
        ["en", "es-PA", "de", "fr", "ja", "ru"].map(month),
        [
            "December 2026",
            "diciembre de 2026",
            "Dezember 2026",
            "décembre 2026",
            "2026年12月",
            "декабрь 2026\u{202f}г."
        ]
    );
    assert_eq!(Month::new(2026, 13), None);
    assert_eq!(Month::new(2026, 0), None);
}

#[cfg(feature = "chrono")]
#[test]
fn a_moment_has_the_date_and_the_time_of_its_zone() {
    use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
    let hours = |hours: i32| FixedOffset::east_opt(hours * 3600).unwrap();
    let new_year = Utc.with_ymd_and_hms(2027, 1, 1, 2, 30, 0).unwrap();
    let panama = DateTime::in_zone(new_year, &hours(-5));
    assert_eq!(panama, DateTime::new(2026, 12, 31, 21, 30, 0).unwrap());
    // The zone a moment is in says nothing of the one it is shown in.
    let tokyo = new_year.with_timezone(&hours(9));
    assert_eq!(DateTime::in_zone(tokyo, &hours(-5)), panama);
    let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    assert_eq!(Month::from(day), Month::new(2026, 12).unwrap());

    // At the end of chrono's years there is no later day: no panic.
    let last = chrono::DateTime::<Utc>::MAX_UTC;
    assert_eq!(DateTime::in_zone(last, &hours(5)), DateTime::from(last.naive_utc()));
}
