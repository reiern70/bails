use bails::{Label, Link, template};

#[template("../templates/counter.html")]
struct CounterView;

fn main() {
    let _ = CounterView { count: Label::new(|state: &u32| *state) };
    let _ = Link::new(|_: &mut u32, _| {});
}
