//! The icons of the menus' items.

macro_rules! svg {
    ($($path:literal),*) => {
        concat!(
            "<svg viewBox=\"0 0 24 24\" width=\"1em\" height=\"1em\" fill=\"none\" stroke=\"currentColor\" ",
            "stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" focusable=\"false\">",
            $($path,)*
            "</svg>"
        )
    };
}

pub const HOME: &str = svg!("<path d=\"M3 10.5 12 3l9 7.5\"/>", "<path d=\"M5 9.5V21h14V9.5\"/>");
pub const LAPTOP: &str = svg!(
    "<rect x=\"4\" y=\"5\" width=\"16\" height=\"11\" rx=\"1\"/>",
    "<path d=\"M2 19h20\"/>"
);
pub const PHONE: &str = svg!(
    "<rect x=\"7\" y=\"2\" width=\"10\" height=\"20\" rx=\"2\"/>",
    "<path d=\"M11 18h2\"/>"
);
