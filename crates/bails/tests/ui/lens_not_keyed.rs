use bails::lens;

struct Line {
    quantity: u32,
}

struct Order {
    lines: Vec<Line>,
}

fn main() {
    let _ = Order { lines: vec![Line { quantity: 1 }] }.lines[0].quantity;
    let _ = lens!(Order => lines[1].quantity);
}
