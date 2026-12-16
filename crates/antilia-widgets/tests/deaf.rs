//! What Antilia Widgets say of their presence hooks (#851): a widget that hears nothing says so, and a look or a theme
//! around a component hears what the component hears, so a page of them is not walked for the hooks (#842).

use antilia_widgets::{Look, LookExt, Theme, ThemeExt};
use bails::hooks::HookContext;
use bails::{Component, ComponentExt, Constant, Label};

struct State;

/// Whether `C` says by its type, and `component` says, that they hear nothing.
fn deaf<C: Component<State>>(component: &C) -> (bool, bool) {
    (C::deaf(), component.is_deaf())
}

fn label() -> Label<Constant<i32>> {
    Label::new(Constant(1))
}

#[test]
fn a_look_or_a_theme_around_a_component_hears_what_it_hears() {
    assert_eq!(
        deaf(&LookExt::<State>::look(label(), Constant(Look::BOOTSTRAP))),
        (true, true)
    );

    let heard = ComponentExt::<State>::on_initialize(label(), |_: &State, _: &mut HookContext<'_>| {});
    assert_eq!(deaf(&heard.look(Constant(Look::BOOTSTRAP))), (false, false));

    let boxed: Box<dyn Component<State>> = Box::new(label());
    assert_eq!(
        deaf(&boxed.theme(Constant(Theme::default()))),
        (false, true),
        "a box does not say by its type, and asks what it holds"
    );
}
