use bails::{Component, RepeatingView, template};

#[template("../templates/form.html")]
struct FormView;

fn is_a_component<C: Component<()>>(_: C) {}

fn main() {
    // A RepeatingView at <form bails:id="form"> would repeat the form, but render none of the ids inside it: a child
    // that needs inner components is a panel.
    is_a_component(FormView { form: RepeatingView::new() });
}
