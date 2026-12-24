//! Templates read again in development (#255): the reader `bails` reads a changed template with builds the markup the
//! `#[template]` macro writes, the same ids, elements, attributes, texts, messages, enclosures and heads at the same
//! places, for templates with layouts, fragments, enclosures and heads. The rest, reading the files again when they
//! change, in development only, is tested in the crate (`src/reread/tests.rs`).

use bails::markup::__private::{read_again, same};
use bails::markup::TemplateInfo;
use bails::{Template, template};

/// Reads each template again and checks every root of it, its fragments' too, is the macro's.
fn agree(templates: &[(&str, &'static TemplateInfo, usize)]) {
    for (name, info, roots) in templates {
        let pairs = read_again(info).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            pairs.len(),
            *roots,
            "{name}: its roots, the template's and its fragments'"
        );
        for (written, read) in pairs {
            same(written, read).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(!std::ptr::eq(written, read), "{name}: built anew");
        }
    }
}

macro_rules! templates {
    ($($file:literal $(, $setting:ident = $value:literal)* => $ident:ident, $statics:ident, $roots:literal;)*) => {
        $(
            #[template($file $(, $setting = $value)*)]
            #[allow(dead_code)]
            struct $ident;
        )*

        #[test]
        fn the_reader_builds_the_markup_the_macro_writes() {
            agree(&[$(($file, &$statics::TEMPLATE, $roots)),*]);
        }
    };
}

templates! {
    "templates/counter.html" => Counter, __bails_template_counter, 1;
    "templates/form.html" => Form, __bails_template_form, 1;
    "templates/label_names/survey.html" => Survey, __bails_template_survey, 1;
    "templates/choices.html" => Choices, __bails_template_choices, 1;
    "templates/head.html" => Head, __bails_template_head, 1;
    "templates/headless.html" => Headless, __bails_template_headless, 1;
    "templates/html_lang.html" => HtmlLang, __bails_template_html_lang, 1;
    "templates/orders_table.html" => OrdersTable, __bails_template_orders_table, 1;
    "templates/nested_forms.html" => NestedForms, __bails_template_nested_forms, 1;
    "templates/fragments/people.html" => People, __bails_template_people, 4;
    "templates/fragments/keywords.html" => Keywords, __bails_template_keywords, 2;
    "templates/enclosures/contact.html" => Contact, __bails_template_contact, 2;
    "templates/enclosures/once.html" => Once, __bails_template_once, 1;
    "templates/enclosures/slot.html" => Slot, __bails_template_slot, 1;
    "templates/inheritance/base.html" => Base, __bails_template_base, 1;
    "templates/inheritance/admin.html" => Admin, __bails_template_admin, 1;
    "templates/inheritance/orders.html" => Orders, __bails_template_orders, 1;
    "templates/inheritance/badge.html" => Badge, __bails_template_badge, 1;
    "templates/inheritance/about.html" => About, __bails_template_about, 1;
    "templates/inheritance/card.html" => Card, __bails_template_card, 1;
    "templates/inheritance/note_card.html" => NoteCard, __bails_template_note_card, 1;
    "templates/inheritance/notes.html" => Notes, __bails_template_notes, 1;
    "templates/borders/frame.html" => Frame, __bails_template_frame, 1;
    "templates/borders/order.html" => BorderOrder, __bails_template_border_order, 1;
    "templates/head_assets/page.html" => HeadAssets, __bails_template_head_assets, 1;
    // Its comments stripped (#322), with its white space compressed and kept.
    "templates/comments/page.html" => Commented, __bails_template_commented, 1;
    "templates/comments/page.html", comments = "strip" => Stripped, __bails_template_stripped, 1;
    "templates/comments/page.html", comments = "strip", whitespace = "keep" => StrippedKept,
        __bails_template_stripped_kept, 1;
}

#[test]
fn the_files_are_recorded_with_debug_assertions() {
    // The tests build with debug assertions, so each template knows its files: the template's, then its layouts'.
    let pairs = read_again(&__bails_template_orders::TEMPLATE).unwrap();
    assert_eq!(pairs[0].0.template_file(), "templates/inheritance/orders.html");
    assert!(!pairs[0].0.template().unwrap().layouts().is_empty());
}

#[template("templates/languages/layout.html")]
#[allow(dead_code)]
struct LanguageLayout;

#[template("templates/languages/shop.html")]
#[allow(dead_code)]
struct Shop;

#[template("templates/languages/card.html")]
#[allow(dead_code)]
struct LanguageCard;

#[test]
fn the_reader_builds_the_forms_in_other_languages_the_macro_writes() {
    // The root of each form, as a request in its language renders it: `es`, `es-PA` and `fr` for the shop, whose
    // layout has a form in `fr` only.
    let form = |markup: &'static bails::markup::Markup, tag: &str| {
        markup
            .in_language(&bails::Language::parse(tag).expect("a language"))
            .template()
            .expect("a template's root")
    };
    let shop = <Shop<LanguageLayout<()>, (), (), (), (), ()> as Template>::markup();
    let card = <LanguageCard<()> as Template>::markup();
    agree(&[
        ("shop.es.html", form(shop, "es"), 2),
        ("shop.es-PA.html", form(shop, "es-PA"), 2),
        ("shop.html and layout.fr.html", form(shop, "fr"), 2),
        ("card.es.html", form(card, "es"), 1),
    ]);
    // Each is read from its own files, and keeps the place of the template's own file.
    let pairs = read_again(form(shop, "fr")).unwrap();
    assert_eq!(pairs[0].0.template_file(), "templates/languages/shop.html");
    assert!(!std::ptr::eq(form(shop, "es"), form(shop, "fr")));
}
