//! A component that writes an element of its own around its content's element, both at its path, as the desktop's
//! window does (#545): the tester fills the content's form and clicks the content's link, not the element around it.

use bails::form::FormPart;
use bails::markup::{Element, ElementKind};
use bails::{
    App, BoxFuture, Button, Child, Component, Event, EventContext, Form, Label, Link, Markup, Mode, Page, PageContext,
    RenderContext, Result, TextField, WithChildren, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

#[template("templates/wrapped.html")]
struct WrappedView;

#[derive(Default, Serialize, Deserialize)]
struct Note {
    name: String,
    got: String,
}

static AROUND: Markup = Markup::new("", Element::new("section", &[], ElementKind::Normal), &[], "around");

/// Writes a `<section>` around the element of the component it holds, at the same path.
struct Around<C>(C);

impl<C: WithChildren> WithChildren for Around<C> {
    type Children = C::Children;
}

impl<C: Component<Note>> Component<Note> for Around<C> {
    fn render(&self, markup: &Markup, state: &Note, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(&AROUND);
        self.0.render(markup, state, cx)?;
        cx.close_tag(&AROUND);
        Ok(())
    }

    fn is_enabled(&self, state: &Note) -> bool {
        self.0.is_enabled(state)
    }

    fn is_required(&self, state: &Note) -> bool {
        self.0.is_required(state)
    }

    fn field_label(&self, state: &Note) -> Option<bails::form::MessageText> {
        self.0.field_label(state)
    }

    fn form_submitter(&self, event: &str) -> Option<bails::form::FormSubmitter<'_, Note>> {
        self.0.form_submitter(event)
    }

    fn configure(&self, state: &Note, configure: &mut bails::configure::Configure) {
        self.0.configure(state, configure);
    }

    fn hears_presence(&self) -> bool {
        self.0.hears_presence()
    }

    fn row_presence(&self) -> Option<&dyn bails::hooks::RowPresence<Note>> {
        self.0.row_presence()
    }

    fn presence(&self, state: &Note, presence: bails::hooks::Presence, cx: &mut bails::hooks::HookContext<'_>) {
        self.0.presence(state, presence, cx);
    }

    fn rendering(&self, state: &Note, stage: bails::hooks::Stage, cx: &mut bails::RenderContext<'_>) {
        self.0.rendering(state, stage, cx);
    }

    fn child<'a>(&'a self, markup: &'a Markup, state: &Note, id: &str) -> Option<Child<'a, Note>> {
        self.0.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &Note,
        visit: &mut dyn FnMut(&str, Child<'_, Note>) -> Result<()>,
    ) -> Result<()> {
        self.0.for_each_child(markup, state, visit)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut Note,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        self.0.on_event(event, state, cx)
    }

    fn form_part(&self) -> Option<FormPart<'_, Note>> {
        self.0.form_part()
    }
}

struct WrappedPage;

impl Page for WrappedPage {
    type Params = ();
    type State = Note;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Note> {
        Ok(Note::default())
    }

    fn build(_state: &Note) -> Box<dyn Component<Note>> {
        Box::new(WrappedView {
            got: Label::new(|note: &Note| note.got.clone()),
            form: Around(Form::new(wrapped_view::Form {
                name: TextField::new(lens!(Note => name)),
                save: Button::new(|note: &mut Note, _cx| note.got = format!("Saved {}", note.name)),
            })),
            clear: Around(Link::new(|note: &mut Note, _cx| note.got = "Cleared".into())),
        })
    }
}

async fn wrapped() -> Tester {
    let mut tester = Tester::new(App::builder().mount::<WrappedPage>("/").mode(Mode::Development).build());
    tester.start::<WrappedPage>(()).await;
    tester
}

#[tokio::test]
async fn the_form_inside_an_element_at_its_own_path_is_filled() {
    let mut tester = wrapped().await;
    tester.assert_contains(r#"<section id="bails-form" bails:path="form"><form bails:id="form""#);
    tester.form("form").fill("name", "Ada").submit_with("save").await;
    tester.assert_text("got", "Saved Ada");
}

#[tokio::test]
async fn the_link_inside_an_element_at_its_own_path_is_clicked() {
    let mut tester = wrapped().await;
    tester.click("clear").await;
    tester.assert_text("got", "Cleared");
}

#[tokio::test]
async fn without_javascript_the_link_inside_an_element_at_its_own_path_is_followed() {
    let mut tester = wrapped().await;
    tester.set_javascript(false);
    tester.click("clear").await;
    tester.assert_text("got", "Cleared");
}
