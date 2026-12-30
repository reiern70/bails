use bails::{Component, Constant, Container, Label, template};

#[template("../templates/form.html")]
struct FormView;

fn is_a_component<C: Component<()>>(_: C) {}

// The function hides that its component fills the ids inside the form.
fn form() -> impl Component<()> {
    Container::new(form_view::Form {
        name: Label::new(Constant("Ana")),
        buttons: Container::new(form_view::form::Buttons {
            save: Label::new(Constant("Save")),
        }),
    })
}

fn main() {
    is_a_component(FormView { form: form() });
}
