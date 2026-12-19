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

pub const QUESTION: &str = svg!(
    "<circle cx=\"12\" cy=\"12\" r=\"9\"/>",
    "<path d=\"M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7\"/>",
    "<path d=\"M12 17h.01\"/>"
);
pub const INFO: &str = svg!(
    "<circle cx=\"12\" cy=\"12\" r=\"9\"/>",
    "<path d=\"M12 16v-5M12 8h.01\"/>"
);
pub const HOME: &str = svg!("<path d=\"M3 10.5 12 3l9 7.5\"/>", "<path d=\"M5 9.5V21h14V9.5\"/>");
pub const LAPTOP: &str = svg!(
    "<rect x=\"4\" y=\"5\" width=\"16\" height=\"11\" rx=\"1\"/>",
    "<path d=\"M2 19h20\"/>"
);
pub const PHONE: &str = svg!(
    "<rect x=\"7\" y=\"2\" width=\"10\" height=\"20\" rx=\"2\"/>",
    "<path d=\"M11 18h2\"/>"
);
pub const GEAR: &str = svg!(
    "<circle cx=\"12\" cy=\"12\" r=\"3\"/>",
    "<path d=\"M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9 7 7M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1\"/>"
);
