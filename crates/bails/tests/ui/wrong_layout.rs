use bails::{Label, template};

#[template("menu_layout.html")]
struct MenuLayout;

#[template("orders_with_menu.html")]
struct Orders;

#[template("no_child_layout.html")]
struct Other;

fn main() {
    let _ = Orders {
        layout: MenuLayout {
            menu: Label::new(|_: &()| "Menu"),
        },
        title: Label::new(|_: &()| "Orders"),
    };
    let _ = Orders {
        layout: Other {
            menu: Label::new(|_: &()| "Menu"),
        },
        title: Label::new(|_: &()| "Orders"),
    };
}
