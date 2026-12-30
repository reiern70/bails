//! The built-in components (#3) and the per-request tree: visibility, placeholders, attribute behaviors, enabling,
//! lists with stable keys, panels, and walking the tree by path.

mod common;

use bails::format::Number;
use bails::{
    Child, Component, ComponentExt, ComponentPath, Constant, Container, Label, Link, ListView, Markup, Mode,
    RenderContext, TrustedHtml, TrustedLabel, template,
};
use common::{Urls, render, render_at};

#[derive(Default)]
struct Shop {
    title: String,
    show_count: bool,
    count: u32,
    open: bool,
    items: Vec<(String, u32)>,
}

#[template("templates/counter.html")]
struct CounterView;

fn without_newlines(html: String) -> String {
    html.replace('\n', "")
}

#[test]
fn a_label_escapes_its_text() {
    let view = CounterView {
        count: Label::new(|shop: &Shop| shop.title.clone()),
        increment: Link::new(|_: &mut Shop, _| {}),
    };
    let shop = Shop {
        title: "<script>alert('x')</script> & co".into(),
        ..Shop::default()
    };

    let html = render(&view, &shop, Mode::Production);

    assert!(
        html.contains(r#"<span class="count">&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; co</span>"#),
        "{html}"
    );
}

/// A panel without ids.
#[template("templates/hint.html")]
struct HintView;

#[test]
fn a_panel_given_as_the_children_of_an_element_is_an_error_in_development() {
    let view = CounterView {
        count: Container::new(HintView),
        increment: Link::new(|_: &mut Shop, _| {}).with_children(CounterView {
            count: Label::new(|shop: &Shop| shop.count),
            increment: Container::empty(),
        }),
    };
    let mut cx = RenderContext::new(ComponentPath::root(), Mode::Development, &Urls);
    let error = view.render(Markup::empty(), &Shop::default(), &mut cx).unwrap_err();
    assert!(
        error
            .message()
            .starts_with("the component at `count` got the struct of a template as its children, at "),
        "{error}"
    );

    let html = without_newlines(render(&view, &Shop::default(), Mode::Production));
    assert!(html.contains(r#"<span class="count">"#), "{html}");
}

#[test]
fn an_optional_label_shows_nothing_for_none() {
    let view = CounterView {
        count: Label::optional(|shop: &Shop| shop.open.then_some(Number::from(shop.count))),
        increment: Label::optional(|shop: &Shop| shop.items.first().map(|(name, _)| name.clone())).multi_line(),
    };
    let mut shop = Shop {
        count: 7,
        items: vec![("a & b".into(), 1)],
        ..Shop::default()
    };
    let html = render(&view, &shop, Mode::Production);
    assert!(html.contains(r#"<span class="count"></span>"#), "{html}");
    assert!(html.contains("<p>a &amp; b</p>"), "{html}");

    shop.open = true;
    let html = render(&view, &shop, Mode::Production);
    assert!(html.contains(r#"<span class="count">7</span>"#), "{html}");
}

#[test]
fn a_multi_line_label_writes_paragraphs_and_line_breaks_escaped() {
    let view = CounterView {
        count: Label::new(|shop: &Shop| shop.title.clone()).multi_line(),
        increment: Link::new(|_: &mut Shop, _| {}),
    };
    let shop = Shop {
        title: "\r\nCalle <50>\r\nPanamá\r\n  \r\n\n& co\rend\n".into(),
        ..Shop::default()
    };

    let html = render(&view, &shop, Mode::Production);

    assert!(
        html.contains(r#"<span class="count"><p>Calle &lt;50&gt;<br>Panamá</p><p>&amp; co<br>end</p></span>"#),
        "{html}"
    );
    let empty = render(&view, &Shop::default(), Mode::Production);
    assert!(empty.contains(r#"<span class="count"></span>"#), "{empty}");
}

#[test]
fn a_label_writes_the_urls_of_its_text_as_links() {
    let view = CounterView {
        count: Label::new(|shop: &Shop| shop.title.clone()).multi_line().links(),
        increment: Link::new(|_: &mut Shop, _| {}),
    };
    let shop = Shop {
        title: "See <https://a.example>.\nana@a.example".into(),
        ..Shop::default()
    };

    let html = render(&view, &shop, Mode::Production);

    assert!(
        html.contains(
            "<p>See &lt;<a href=\"https://a.example\" rel=\"nofollow noopener noreferrer\">https://a.example</a>&gt;.\
             <br><a href=\"mailto:ana@a.example\">ana@a.example</a></p>"
        ),
        "{html}"
    );
}

#[test]
fn a_trusted_label_writes_its_html_as_it_is() {
    let view = CounterView {
        count: TrustedLabel::new(Constant(TrustedHtml::trust("<b>5</b>"))),
        increment: Link::new(|_: &mut Shop, _| {}),
    };

    let html = render(&view, &Shop::default(), Mode::Production);

    assert!(html.contains(r#"<span class="count"><b>5</b></span>"#), "{html}");
}

#[test]
fn an_invisible_component_renders_nothing_or_a_placeholder() {
    let hidden = CounterView {
        count: Label::new(|shop: &Shop| shop.count).visible_when(|shop: &Shop| shop.show_count),
        increment: Link::new(|_: &mut Shop, _| {})
            .visible_when(Constant(false))
            .with_placeholder(),
    };
    let shop = Shop {
        count: 3,
        ..Shop::default()
    };

    let html = without_newlines(render(&hidden, &shop, Mode::Production));
    assert_eq!(
        html,
        r#"<p>Clicked  times.</p><template id="bails-increment" data-bails-placeholder></template>"#
    );

    let html = without_newlines(render(&hidden, &shop, Mode::Development));
    assert!(
        html.ends_with(r#"<template id="bails-increment" data-bails-placeholder bails:path="increment"></template>"#)
    );

    let shown = render(
        &hidden,
        &Shop {
            show_count: true,
            ..shop
        },
        Mode::Production,
    );
    assert!(shown.contains(r#"<span class="count">3</span>"#), "{shown}");
}

/// Behaviors apply after the component's own changes, so here the link's `href` goes.
#[test]
fn attribute_behaviors_set_append_and_remove() {
    let view = CounterView {
        count: Label::new(|shop: &Shop| shop.count)
            .append_attribute("class", |shop: &Shop| (shop.count > 2).then_some("many"), " ")
            .set_attribute("title", |shop: &Shop| format!("{} \"items\"", shop.count))
            .set_attribute("aria-live", Constant("polite")),
        increment: Link::new(|_: &mut Shop, _| {})
            .remove_attribute("href")
            .set_attribute("class", Constant("button")),
    };

    let html = without_newlines(render(
        &view,
        &Shop {
            count: 3,
            ..Shop::default()
        },
        Mode::Production,
    ));
    assert_eq!(
        html,
        "<p>Clicked <span class=\"count many\" title=\"3 &quot;items&quot;\" aria-live=\"polite\">3</span> \
         times.</p><a data-bails-on-click=\"/e/increment/click\" class=\"button\">More</a>"
    );

    let html = render(
        &view,
        &Shop {
            count: 1,
            ..Shop::default()
        },
        Mode::Production,
    );
    assert!(
        html.contains(r#"<span class="count" title="1 &quot;items&quot;""#),
        "nothing appended: {html}"
    );
}

#[test]
fn an_attribute_set_to_none_is_removed() {
    let view = CounterView {
        count: Label::new(Constant(1)).set_attribute("class", |shop: &Shop| shop.open.then_some("open")),
        increment: Link::new(|_: &mut Shop, _| {}),
    };

    let html = render(&view, &Shop::default(), Mode::Production);

    assert!(html.contains(r#"<span>1</span>"#), "{html}");
}

#[test]
fn a_disabled_link_has_no_url() {
    let view = CounterView {
        count: Label::new(Constant(0)),
        increment: Link::new(|_: &mut Shop, _| {}).enabled_when(|shop: &Shop| shop.open),
    };

    let html = render(&view, &Shop::default(), Mode::Production);

    assert!(html.contains(r#"<a aria-disabled="true">More</a>"#), "{html}");
}

#[template("templates/form.html")]
struct FormView;

#[test]
fn a_disabled_container_disables_what_it_holds() {
    let view = FormView {
        form: Container::new(form_view::Form {
            name: Container::empty(),
            buttons: Container::new(form_view::form::Buttons {
                save: Link::new(|_: &mut Shop, _| {}),
            }),
        })
        .enabled_when(|shop: &Shop| shop.open),
    };

    let closed = render(&view, &Shop::default(), Mode::Production);
    assert!(closed.contains(r#"<button aria-disabled="true">"#), "{closed}");

    let open = render(
        &view,
        &Shop {
            open: true,
            ..Shop::default()
        },
        Mode::Production,
    );
    assert!(
        open.contains(r#"<button data-bails-on-click="/e/form:buttons:save/click""#),
        "{open}"
    );
}

#[template("templates/people.html")]
struct ListPage;

#[template("templates/address.html")]
struct ItemPanel;

fn list_page() -> impl Component<Shop> {
    fn item(shop: &Shop, key: &str) -> u32 {
        shop.items
            .iter()
            .find(|(name, _)| name == key)
            .map_or(0, |(_, price)| *price)
    }
    ListPage {
        title: Label::new(|shop: &Shop| shop.title.clone()),
        people: ListView::new(
            |shop: &Shop| shop.items.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(),
            |key: String| list_page::People {
                name: Label::new(Constant(key.clone())),
                address: ItemPanel {
                    street: Label::new(move |shop: &Shop| item(shop, &key)),
                    city: Label::new(Constant("USD")),
                },
            },
        ),
        footer: Container::empty().visible_when(Constant(false)),
    }
}

fn shop() -> Shop {
    Shop {
        title: "Fruit".into(),
        items: vec![("apple".into(), 2), ("pear".into(), 3), ("fig".into(), 5)],
        ..Shop::default()
    }
}

#[test]
fn list_rows_take_their_keys_as_ids() {
    let html = render(&list_page(), &shop(), Mode::Development);

    for key in ["apple", "pear", "fig"] {
        assert!(
            html.contains(&format!(
                r#"bails:id="people" id="bails-people:{key}" bails:path="people:{key}""#
            )),
            "{html}"
        );
        assert!(
            html.contains(&format!(r#"bails:path="people:{key}:address:street""#)),
            "{html}"
        );
    }
    assert!(
        !html.contains("bails-footer"),
        "an invisible container without a placeholder leaves no trace: {html}"
    );
}

#[test]
fn list_rows_write_their_markup_ids_whose_last_segment_is_the_key() {
    let html = render(&list_page(), &shop(), Mode::Production);

    for key in ["apple", "pear", "fig"] {
        assert_eq!(
            html.matches(&format!(r#"id="bails-people:{key}""#)).count(),
            1,
            "{html}"
        );
    }
}

#[test]
fn a_list_key_that_is_no_path_segment_is_an_error() {
    let page = list_page();
    let shop = Shop {
        items: vec![("two words".into(), 1)],
        ..Shop::default()
    };
    let mut cx = bails::RenderContext::new(bails::ComponentPath::root(), Mode::Production, &common::Urls);

    let error = page.render(bails::Markup::empty(), &shop, &mut cx).unwrap_err();

    assert!(error.to_string().contains("two words"), "{error}");
}

#[test]
fn a_component_is_found_by_its_path_and_renders_alone() {
    let page = list_page();
    let shop = shop();

    assert_eq!(
        render_at(&page, "people:pear:address:street", &shop).as_deref(),
        Some(r#"<span id="bails-people:pear:address:street">3</span>"#)
    );
    assert_eq!(
        render_at(&page, "people:fig", &shop).as_deref(),
        Some(r#"<li id="bails-people:fig"><span>fig</span> <div><span>5</span>, USD</div></li>"#)
    );
    assert_eq!(render_at(&page, "people:plum", &shop), None, "no such row");
    assert_eq!(
        render_at(&page, "title:nothing", &shop),
        None,
        "a label has no children"
    );
    assert_eq!(render_at(&page, "footer", &shop), None, "invisible");
}

#[test]
fn a_row_is_found_only_by_the_text_its_key_shows_as() {
    let page = ListPage {
        title: Label::new(Constant("Numbers")),
        people: ListView::new(Constant(vec![0_i64, -1, 42, i64::MAX, i64::MIN]), |key: i64| {
            list_page::People {
                name: Label::new(Constant(key)),
                address: ItemPanel {
                    street: Label::new(Constant("Calle 50")),
                    city: Label::new(Constant("Panamá")),
                },
            }
        }),
        footer: Container::empty(),
    };
    let found = |segment: &str| render_at(&page, &format!("people:{segment}:name"), &Shop::default());

    for (segment, shown) in [
        ("0", "0"),
        ("-1", "-1"),
        ("42", "42"),
        ("9223372036854775807", "9223372036854775807"),
        ("-9223372036854775808", "-9223372036854775808"),
    ] {
        assert_eq!(
            found(segment).as_deref(),
            Some(format!(r#"<span id="bails-people:{segment}:name">{shown}</span>"#).as_str())
        );
    }
    // Segments a forged path may hold, which Rust's `parse` would read as a key, or as one after wrapping around: no
    // key shows as them.
    for forged in [
        "00",
        "-0",
        "042",
        "-01",
        "4",
        "420",
        "9223372036854775808",
        "-9223372036854775809",
        "18446744073709551658",
        "1",
    ] {
        assert_eq!(found(forged), None, "{forged}");
    }

    let shop = shop();
    for forged in ["pea", "pears", "Pear", "pear-", "_pear"] {
        assert_eq!(
            render_at(&list_page(), &format!("people:{forged}"), &shop),
            None,
            "{forged}"
        );
    }
}

#[test]
fn children_are_visited_in_the_order_of_the_markup() {
    let page = list_page();
    let shop = shop();
    let mut seen = Vec::new();

    page.for_each_child(bails::Markup::empty(), &shop, &mut |id, _| {
        seen.push(id.to_owned());
        Ok(())
    })
    .unwrap();
    let people = page.child(bails::Markup::empty(), &shop, "people").unwrap();
    people
        .component()
        .for_each_child(people.markup(), &shop, &mut |id, child: Child<'_, Shop>| {
            seen.push(format!("{id} in <{}>", child.markup().element().unwrap().name()));
            Ok(())
        })
        .unwrap();

    assert_eq!(
        seen,
        [
            "title",
            "people",
            "footer",
            "apple in <li>",
            "pear in <li>",
            "fig in <li>"
        ]
    );
}

#[test]
fn a_label_needs_an_element_with_a_body() {
    let view = FormView {
        form: Container::new(form_view::Form {
            name: Label::new(Constant("x")),
            buttons: Container::new(form_view::form::Buttons {
                save: Link::new(|_: &mut Shop, _| {}),
            }),
        }),
    };
    let mut cx = bails::RenderContext::new(bails::ComponentPath::root(), Mode::Production, &common::Urls);

    let error = view
        .render(bails::Markup::empty(), &Shop::default(), &mut cx)
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "a Label needs an element with a body, but <input> at templates/form.html:2:3 has none"
    );
}

#[template("templates/card.html")]
struct CardPanel;

#[test]
fn panels_nest_inside_panels() {
    let page = ListPage {
        title: Label::new(Constant("Cards")),
        people: ListView::new(Constant(vec![1]), |key: u32| list_page::People {
            name: Label::new(Constant(key)),
            address: CardPanel {
                heading: Label::new(Constant("Home")),
                r#where: ItemPanel {
                    street: Label::new(Constant("Calle 50")),
                    city: Label::new(Constant("Panamá")),
                },
            },
        }),
        footer: Container::empty(),
    };

    let html = render(&page, &Shop::default(), Mode::Production);

    assert!(
        html.contains(
            "<div><h2>Home</h2>\
             <div class=\"where\">\
             <span>Calle 50</span>, Panamá</div></div>"
        ),
        "{html}"
    );
    assert_eq!(
        render_at(&page, "people:1:address:where:street", &Shop::default()).as_deref(),
        Some(r#"<span id="bails-people:1:address:where:street">Calle 50</span>"#)
    );
}

#[test]
fn a_component_writes_the_url_of_its_resource() {
    struct Rows;

    impl Component<Shop> for Rows {
        fn render(
            &self,
            _markup: &bails::Markup,
            _state: &Shop,
            cx: &mut bails::RenderContext<'_>,
        ) -> bails::Result<()> {
            let url = cx.resource_url("rows");
            cx.out().attribute("data-rows-url", &url);
            Ok(())
        }
    }

    let path = bails::ComponentPath::parse("orders").unwrap();
    let mut cx = bails::RenderContext::new(path, Mode::Production, &common::Urls);
    Rows.render(bails::Markup::empty(), &Shop::default(), &mut cx).unwrap();

    assert_eq!(cx.finish(), " data-rows-url=\"?r=orders.rows\"");
}

/// A second rule does not take the place of the first (#1718).
#[test]
fn the_rules_of_a_component_add_up() {
    type Rules = (bool, bool);
    let first = |rules: &Rules| rules.0;
    let second = |rules: &Rules| rules.1;
    let shown = Container::empty().visible_when(first).visible_when(second);
    let enabled = Container::empty().enabled_when(first).enabled_when(second);
    let required = Container::empty().required_when(first).required_when(second);
    for rules in [(false, false), (false, true), (true, false), (true, true)] {
        assert_eq!(shown.is_visible(&rules), rules.0 && rules.1, "{rules:?}");
        assert_eq!(enabled.is_enabled(&rules), rules.0 && rules.1, "{rules:?}");
        assert_eq!(required.is_required(&rules), rules.0 || rules.1, "{rules:?}");
    }
}
