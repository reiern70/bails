//! Components an event adds by where the one whose event runs is (#1748): its child, one beside it, and the one around
//! it, in a widget that has another of its kind around it.

use bails::{
    App, Component, ComponentExt, Constant, Container, EventContext, Label, Link, Mode, Page, PageContext, Result,
    template,
};
use bails_test::Tester;

#[template("templates/relative.html")]
struct RelativeView;

struct RelativePage;

fn summary() -> impl Component<()> {
    Label::new(Constant("Summary")).with_markup_id()
}

impl Page for RelativePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_: &()) -> Box<dyn Component<()>> {
        use relative_view::widget::{Form as OuterForm, form::Widget, form::widget::Form, form::widget::form::Child};

        let link = |run: fn(&mut EventContext<'_>)| Link::new(move |_: &mut (), cx: &mut EventContext<'_>| run(cx));
        Box::new(RelativeView {
            widget: Container::new(relative_view::Widget {
                summary: summary(),
                form: Container::new(OuterForm {
                    summary: summary(),
                    widget: Container::new(Widget {
                        summary: summary(),
                        form: Container::new(Form {
                            summary: summary(),
                            child: link(|cx| cx.add_child("summary")).with_children(Child { summary: summary() }),
                            beside: link(|cx| cx.add_beside("summary")),
                            whole: link(|cx| {
                                let widget = cx.around("form");
                                cx.add_path(&widget);
                            }),
                            part: link(|cx| {
                                let widget = cx.around("form");
                                cx.add_path_inside(&widget, "summary");
                            }),
                            lost: link(|cx| {
                                let widget = cx.around("dialog");
                                cx.add_path(&widget);
                            }),
                        }),
                    })
                    .with_markup_id(),
                }),
            })
            .with_markup_id(),
        })
    }
}

/// The tester after a click on the link `id` of the inner widget.
async fn clicked(id: &str) -> Tester {
    let app = App::builder()
        .mount::<RelativePage>("/")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.get("/").await;
    assert_eq!(tester.status(), 200, "{}", tester.html());
    tester.click(&format!("widget:form:widget:form:{id}")).await;
    tester
}

#[tokio::test]
async fn an_event_adds_its_child_what_is_beside_it_and_the_widget_around_it_and_no_other() {
    let all = [
        "widget",
        "widget:summary",
        "widget:form:summary",
        "widget:form:widget",
        "widget:form:widget:summary",
        "widget:form:widget:form:summary",
        "widget:form:widget:form:child:summary",
    ];
    for (link, updated) in [
        ("child", "widget:form:widget:form:child:summary"),
        ("beside", "widget:form:widget:form:summary"),
        ("whole", "widget:form:widget"),
        ("part", "widget:form:widget:summary"),
    ] {
        let tester = clicked(link).await;
        tester.assert_updated(updated);
        let answer = tester.ajax_answer().expect("an Ajax answer");
        assert_eq!(answer.updates.len(), 1, "{link}");
        // One inside the updated one renders with it.
        for other in all.iter().filter(|other| !other.starts_with(updated)) {
            tester.assert_not_updated(other);
        }
    }
}

#[tokio::test]
async fn an_event_in_no_such_child_fails() {
    assert_eq!(clicked("lost").await.status(), 500);
}
