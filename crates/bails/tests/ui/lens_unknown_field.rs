use bails::lens;

struct Customer {
    name: String,
}

fn main() {
    let _ = Customer { name: String::new() }.name;
    let _ = lens!(Customer => nmae);
}
