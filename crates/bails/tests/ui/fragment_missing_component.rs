use bails::Label;

#[bails::template("fragment_rows.html")]
struct Rows;

fn main() {
    let _ = rows::Show {
        name: Label::new(|_: &()| "Ana"),
    };
}
