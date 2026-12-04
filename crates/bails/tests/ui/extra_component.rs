use bails::{Label, Link, template};

#[template("../templates/counter.html")]
struct CounterView;

fn main() {
    let _ = CounterView {
        count: Label::new(|state: &u32| *state),
        increment: Link::new(|_: &mut u32, _| {}),
        total: Label::new(|state: &u32| *state),
    };
}
