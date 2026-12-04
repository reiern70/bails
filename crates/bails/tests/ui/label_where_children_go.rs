use bails::{Component, Constant, Label, template};

#[template("../templates/form.html")]
struct FormView;

fn is_a_component<C: Component<()>>(_: C) {}

fn main() {
    // A label at <form bails:id="form"> would not render the ids inside the form.
    is_a_component(FormView { form: Label::new(Constant("no form")) });
}
