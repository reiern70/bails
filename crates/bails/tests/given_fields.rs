//! What a field reads of the values the components around it give (#347): `PageContext::given` in `Field::update` and
//! in `Validator::validate_in` reads the nearest one of a type, as the event came, on a submit, on a check as the user
//! types and in an Ajax update of the field alone. A form's own validators read them too, and a field's `Converter`,
//! which shows the value as it reads it (#1085).

use bails::form::{Converter, Field, FieldPanel, FormPart, Range, ValidationError, Validator};
use bails::{
    App, BoxFuture, Child, Component, ComponentExt, Container, DataPage, FeedbackPanel, Form, Given, Handle, InState,
    Label, Loaded, Markup, Mode, Page, PageContext, RenderContext, Result, TextArea, TextField, WithChildren, lens,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const AROUND_FORM: Handle = Handle::new();
const LOG: Handle = Handle::new();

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
                        .on_update("change", |_: &mut Sheet, cx| cx.add(&LOG)),
                    count: TextField::new(lens!(Sheet => count))
                        .validator(WithinLimit)
                        .on_update("change", |_: &mut Sheet, cx| cx.add(&LOG)),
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
                .validating(|_: &mut Sheet, cx| cx.add(&AROUND_FORM))
                .handle(AROUND_FORM),
            }),
        },
        outside: Length(|sheet: &mut Sheet| &mut sheet.outside).on_update("change", |_: &mut Sheet, cx| cx.add(&LOG)),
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
        .handle(LOG),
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

#[template("templates/given_board.html")]
struct BoardView;

/// Lengths in millimetres.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Board {
    width: u32,
    note: u32,
    height: u32,
}

/// Reads and shows a length in the [`Unit`] given around its field.
struct InUnit;

impl Converter<u32> for InUnit {
    fn read(&self, input: &str, cx: &PageContext<'_>) -> std::result::Result<u32, ValidationError> {
        let typed: u32 = input
            .parse()
            .map_err(|_| ValidationError::new("not-an-integer").with("example", "12"))?;
        Ok(typed * cx.given::<Unit>().map_or(1, |unit| unit.0))
    }

    fn write(&self, value: &u32, cx: &RenderContext<'_>) -> String {
        (value / cx.given::<Unit>().map_or(1, |unit| unit.0)).to_string()
    }

    fn empty(&self) -> Option<u32> {
        Some(0)
    }
}

/// The length at `.0`, of the field `.1`, is at most the [`Limit`] given around the form.
struct FormWithinLimit(fn(&Board) -> u32, &'static str);

impl Validator<Board> for FormWithinLimit {
    fn validate(&self, _board: &Board) -> std::result::Result<(), ValidationError> {
        Err(ValidationError::new("too-large").with("max", "nothing given"))
    }

    fn validate_in(&self, board: &Board, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError> {
        let max = cx.given::<Limit>().map_or(0, |limit| limit.0);
        Range::max(max)
            .validate(&(self.0)(board))
            .map_err(|error| error.at(self.1))
    }
}

fn board_view() -> impl Component<Board> {
    use board_view::around;
    use board_view::around::form;

    BoardView {
        around: Giving {
            give: |_: &Board, given| {
                given.give(Unit(10));
                given.give(Limit(50));
            },
            inner: Container::new(board_view::Around {
                form: Form::new(around::Form {
                    width: TextField::new(lens!(Board => width)).converter(InUnit),
                    note: TextArea::new(lens!(Board => note)).converter(InUnit),
                    near: Giving {
                        give: |_: &Board, given| {
                            given.give(Unit(1000));
                            given.give(Limit(2000));
                        },
                        inner: Container::new(form::Near {
                            inner: Form::new(form::near::Inner {
                                height: TextField::new(lens!(Board => height)).converter(InUnit),
                            })
                            .validator(FormWithinLimit(|board| board.height, "height")),
                        }),
                    },
                    feedback: FeedbackPanel::new(),
                })
                .validator(FormWithinLimit(|board| board.width, "width"))
                .validating(|_: &mut Board, cx| cx.add(&AROUND_FORM))
                .on_submit(|_: &mut Board, cx| {
                    cx.add(&AROUND_FORM);
                    cx.add(&LOG);
                })
                .handle(AROUND_FORM),
            }),
        },
        log: Label::new(|board: &Board| format!("{} {} {}", board.width, board.note, board.height)).handle(LOG),
    }
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board {
            width: 20,
            note: 30,
            height: 1000,
        })
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(board_view())
    }
}

/// The same forms, written for the state, in the tree of a page with data.
struct LoadedBoardPage;

impl DataPage for LoadedBoardPage {
    type Params = ();
    type State = Board;
    type Data = ();

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Board> {
        <BoardPage as Page>::init((), cx).await
    }

    async fn load(_board: &Board, _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_page: &Loaded<Board, ()>) -> Box<dyn Component<Loaded<Board, ()>>> {
        Box::new(InState(board_view()))
    }
}

async fn boards() -> [Tester; 2] {
    let app = || App::builder().mode(Mode::Development);
    let mut plain = Tester::new(app().mount::<BoardPage>("/board").build());
    plain.start::<BoardPage>(()).await;
    let mut loaded = Tester::new(app().mount::<LoadedBoardPage>("/board").build());
    loaded.start::<LoadedBoardPage>(()).await;
    [plain, loaded]
}

#[tokio::test]
async fn a_converter_shows_a_value_in_the_unit_given_around_its_field_and_reads_it_back() {
    for mut tester in boards().await {
        for _ in 0..2 {
            tester
                .assert_value("around:form:width", "2")
                .assert_value("around:form:note", "3")
                .assert_value("around:form:near:inner:height", "1")
                .assert_text("log", "20 30 1000");
            // The fields as they show, sent back.
            tester.form("around:form").submit().await;
        }

        // Rendered alone by Ajax, the form shows what it took in the same unit.
        let form = tester.form("around:form").fill("width", "5").fill("note", "");
        form.fill("near:inner:height", "2").submit().await;
        tester
            .assert_updated("around:form")
            .assert_value("around:form:width", "5")
            .assert_value("around:form:note", "0")
            .assert_value("around:form:near:inner:height", "2")
            .assert_text("log", "50 0 2000");
    }
}

#[tokio::test]
async fn a_form_s_validator_reads_what_is_given_around_its_form_on_a_submit_and_as_the_user_types() {
    for mut tester in boards().await {
        for typing in [true, false] {
            let form = tester.form("around:form").fill("width", "6");
            let form = form.fill("near:inner:height", "3");
            if typing {
                form.validate().await;
            } else {
                form.submit().await;
            }
            // Each form against the limit nearest to it.
            tester.assert_feedback(
                "around:form:feedback",
                &["height must be at most 2000.", "width must be at most 50."],
            );
            tester.assert_text("log", "20 30 1000");
        }
    }
}
