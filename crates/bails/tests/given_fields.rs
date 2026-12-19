//! What a field reads of the values the components around it give (#347): `PageContext::given` in `Field::update` and
//! in `Validator::validate_in` reads the nearest one of a type, as the event came, on a submit, on a check as the user
//! types and in an Ajax update of the field alone.

use bails::form::{Field, FieldPanel, FormPart, Range, ValidationError, Validator};
use bails::{
    App, BoxFuture, Child, Component, ComponentExt, Container, FeedbackPanel, Form, Given, Label, Markup, Mode, Page,
    PageContext, RenderContext, Result, TextField, WithChildren, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/given_fields.html")]
struct SheetView;

#[template("templates/given_size.html")]
struct SizeView;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Sheet {
    unit: String,
    length: u32,
    count: u32,
    near: u32,
    size: u32,
    own: u32,
    outside: u32,
}

#[derive(Clone, Default)]
struct Size {
    width: u32,
}

/// The millimetres of the unit lengths are typed in.
struct Unit(u32);

/// The most a number may be.
struct Limit(u32);

/// A component that gives what `give` gives.
struct Giving<S, C> {
    give: fn(&S, &mut Given<'_>),
    inner: C,
}

impl<S, C: WithChildren> WithChildren for Giving<S, C> {
    type Children = C::Children;
}

impl<S, C: Component<S>> Component<S> for Giving<S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        self.inner.render(markup, state, cx)
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &S, id: &str) -> Option<Child<'a, S>> {
        self.inner.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.inner.for_each_child(markup, state, visit)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        self.inner.form_part()
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        (self.give)(state, given);
    }
}

/// A length, typed in the [`Unit`] given around it and kept in millimetres; in millimetres without one.
struct Length<S>(fn(&mut S) -> &mut u32);

impl<S: Send + Sync> Component<S> for Length<S> {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = cx.field_name();
        cx.set_attribute("name", &name);
        cx.open_tag(markup);
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S: Send + Sync> Field<S> for Length<S> {
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        let typed: u32 = input.first().and_then(|typed| typed.parse().ok()).unwrap_or_default();
        *(self.0)(state) = typed * cx.given::<Unit>().map_or(1, |unit| unit.0);
        Box::pin(std::future::ready(Ok(())))
    }
}

/// At most the [`Limit`] given around the field.
struct WithinLimit;

impl Validator<u32> for WithinLimit {
    fn validate(&self, _number: &u32) -> std::result::Result<(), ValidationError> {
        Ok(())
    }

    fn validate_in(&self, number: &u32, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError> {
        cx.given::<Limit>()
            .map_or(Ok(()), |limit| Range::max(limit.0).validate(number))
    }
}

fn size() -> impl Component<Sheet> {
    FieldPanel::new(
        lens!(Sheet => size),
        SizeView {
            width: Length(|size: &mut Size| &mut size.width),
        },
        |size: &u32| Size { width: *size },
        |size: Size| Ok(size.width),
    )
}

fn view() -> impl Component<Sheet> {
    use sheet_view::around;
    use sheet_view::around::form;

    SheetView {
        around: Giving {
            give: |sheet: &Sheet, given| {
                given.give(Unit(if sheet.unit == "m" { 1000 } else { 10 }));
                given.give(Limit(5));
            },
            inner: Container::new(sheet_view::Around {
                form: Form::new(around::Form {
                    unit: TextField::new(lens!(Sheet => unit)),
                    length: Length(|sheet: &mut Sheet| &mut sheet.length)
                        .on_update("change", |_: &mut Sheet, cx| cx.add("log")),
                    count: TextField::new(lens!(Sheet => count))
                        .validator(WithinLimit)
                        .on_update("change", |_: &mut Sheet, cx| cx.add("log")),
                    near: Giving {
                        give: |_: &Sheet, given| given.give(Unit(7)),
                        inner: Container::new(form::Near {
                            length: Length(|sheet: &mut Sheet| &mut sheet.near),
                        }),
                    },
                    size: size(),
                    own: Giving {
                        give: |_: &Sheet, given| given.give(Unit(3)),
                        inner: Length(|sheet: &mut Sheet| &mut sheet.own),
                    },
                    feedback: FeedbackPanel::new(),
                })
                .validating(|_: &mut Sheet, cx| cx.add("around:form")),
            }),
        },
        outside: Length(|sheet: &mut Sheet| &mut sheet.outside).on_update("change", |_: &mut Sheet, cx| cx.add("log")),
        log: Label::new(|sheet: &Sheet| {
            let Sheet {
                unit,
                length,
                count,
                near,
                size,
                own,
                outside,
            } = sheet;
            format!("{unit} {length} {count} {near} {size} {own} {outside}")
        })
        .with_markup_id(),
    }
}

struct SheetPage;

impl Page for SheetPage {
    type Params = ();
    type State = Sheet;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sheet> {
        Ok(Sheet {
            unit: "cm".to_owned(),
            ..Sheet::default()
        })
    }

    fn build(_sheet: &Sheet) -> Box<dyn Component<Sheet>> {
        Box::new(view())
    }
}

async fn sheet() -> Tester {
    let mut tester = Tester::new(
        App::builder()
            .mount::<SheetPage>("/sheet")
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<SheetPage>(()).await;
    tester
}

#[tokio::test]
async fn a_submitted_field_converts_with_the_nearest_value_given_as_the_submit_came() {
    for javascript in [true, false] {
        let mut tester = sheet().await;
        tester.set_javascript(javascript);

        // The unit the form takes first changes what is given around the fields after it, which read what it was.
        let form = tester.form("around:form").fill("unit", "m").fill("count", "5");
        form.fill("length", "3")
            .fill("near:length", "3")
            .fill("size:width", "3")
            .fill("own", "3")
            .submit()
            .await;
        tester.assert_text("log", "m 30 5 21 30 9 0");

        tester.form("around:form").fill("length", "3").submit().await;
        assert!(tester.element("log").unwrap().text().starts_with("m 3000 5 "));
    }
}

#[tokio::test]
async fn a_validator_refuses_a_value_against_a_limit_given_around_the_form() {
    let mut tester = sheet().await;

    tester.form("around:form").fill("count", "6").submit().await;

    tester.assert_feedback("around:form:feedback", &["count must be at most 5."]);
    tester.assert_text("log", "cm 0 0 0 0 0 0");
}

#[tokio::test]
async fn a_validator_reads_what_is_given_on_a_check_as_the_user_types() {
    let mut tester = sheet().await;

    tester.form("around:form").fill("count", "6").validate().await;

    tester.assert_feedback("around:form:feedback", &["count must be at most 5."]);
}

#[tokio::test]
async fn an_ajax_update_of_a_field_alone_reads_what_is_given_around_it_and_nothing_outside() {
    let mut tester = sheet().await;

    tester
        .fire_with("around:form:length", "change", &[("length", "3")])
        .await;
    tester.assert_text("log", "cm 30 0 0 0 0 0");

    tester.fire_with("around:form:count", "change", &[("count", "6")]).await;
    tester.assert_text("log", "cm 30 0 0 0 0 0");
    tester.fire_with("around:form:count", "change", &[("count", "5")]).await;
    tester.assert_text("log", "cm 30 5 0 0 0 0");

    tester.fire_with("outside", "change", &[("outside", "3")]).await;
    tester.assert_text("log", "cm 30 5 0 0 0 3");
}
