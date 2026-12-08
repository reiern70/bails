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

pub const FOLDER_OPEN: &str = svg!("<path d=\"M3 18V5h6l2 2h7v3\"/>", "<path d=\"M3 18l3-8h16l-3 8z\"/>");
pub const FILE: &str = svg!("<path d=\"M14 3H6v18h12V7z\"/>", "<path d=\"M14 3v4h4\"/>");
pub const FILE_LINES: &str = svg!(
    "<path d=\"M14 3H6v18h12V7z\"/>",
    "<path d=\"M14 3v4h4\"/>",
    "<path d=\"M9 12h6M9 16h6\"/>"
);
pub const SAVE: &str = svg!(
    "<path d=\"M5 3h11l3 3v15H5z\"/>",
    "<path d=\"M8 3v5h7V3\"/>",
    "<path d=\"M8 21v-7h8v7\"/>"
);
pub const EXPORT: &str = svg!(
    "<path d=\"M14 3H6v18h12v-4\"/>",
    "<path d=\"M14 3v4h4v3\"/>",
    "<path d=\"M11 13h10m-3-3 3 3-3 3\"/>"
);
pub const PDF: &str = svg!(
    "<path d=\"M14 3H6v18h12V7z\"/>",
    "<path d=\"M14 3v4h4\"/>",
    "<path d=\"M9 18v-6h2a2 2 0 0 1 0 4H9\"/>"
);
pub const CSV: &str = svg!(
    "<path d=\"M14 3H6v18h12V7z\"/>",
    "<path d=\"M14 3v4h4\"/>",
    "<path d=\"M9 11h6v7H9zM9 14.5h6M12 11v7\"/>"
);
pub const RELOAD: &str = svg!("<path d=\"M20 12a8 8 0 1 1-2.3-5.7\"/>", "<path d=\"M20 4v5h-5\"/>");
pub const UNDO: &str = svg!("<path d=\"M9 14 4 9l5-5\"/>", "<path d=\"M4 9h11a5 5 0 0 1 0 10h-3\"/>");
pub const REDO: &str = svg!("<path d=\"m15 14 5-5-5-5\"/>", "<path d=\"M20 9H9a5 5 0 0 0 0 10h3\"/>");
pub const SCISSORS: &str = svg!(
    "<circle cx=\"6\" cy=\"6\" r=\"3\"/>",
    "<circle cx=\"6\" cy=\"18\" r=\"3\"/>",
    "<path d=\"M20 4 8.1 15.9M14.5 14.5 20 20M8.1 8.1 12 12\"/>"
);
pub const COPY: &str = svg!(
    "<rect x=\"9\" y=\"9\" width=\"12\" height=\"12\" rx=\"2\"/>",
    "<path d=\"M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1\"/>"
);
pub const PASTE: &str = svg!(
    "<rect x=\"8\" y=\"2\" width=\"8\" height=\"4\" rx=\"1\"/>",
    "<path d=\"M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2\"/>"
);
pub const ZOOM_IN: &str = svg!(
    "<circle cx=\"11\" cy=\"11\" r=\"7\"/>",
    "<path d=\"m21 21-5-5M11 8v6M8 11h6\"/>"
);
pub const ZOOM_OUT: &str = svg!(
    "<circle cx=\"11\" cy=\"11\" r=\"7\"/>",
    "<path d=\"m21 21-5-5M8 11h6\"/>"
);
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
pub const STORE: &str = svg!(
    "<path d=\"M4 4h16l1 5H3z\"/>",
    "<path d=\"M5 9v11h14V9\"/>",
    "<path d=\"M10 20v-6h4v6\"/>"
);
pub const LAPTOP: &str = svg!(
    "<rect x=\"4\" y=\"5\" width=\"16\" height=\"11\" rx=\"1\"/>",
    "<path d=\"M2 19h20\"/>"
);
pub const PHONE: &str = svg!(
    "<rect x=\"7\" y=\"2\" width=\"10\" height=\"20\" rx=\"2\"/>",
    "<path d=\"M11 18h2\"/>"
);
pub const PLUG: &str = svg!(
    "<path d=\"M9 2v6M15 2v6\"/>",
    "<path d=\"M6 8h12v4a6 6 0 0 1-12 0z\"/>",
    "<path d=\"M12 18v4\"/>"
);
pub const HEADSET: &str = svg!(
    "<path d=\"M4 15v-3a8 8 0 0 1 16 0v3\"/>",
    "<rect x=\"2\" y=\"14\" width=\"5\" height=\"6\" rx=\"1\"/>",
    "<rect x=\"17\" y=\"14\" width=\"5\" height=\"6\" rx=\"1\"/>"
);
pub const CAP: &str = svg!(
    "<path d=\"M2 9 12 4l10 5-10 5z\"/>",
    "<path d=\"M6 11v5c3 2 9 2 12 0v-5\"/>",
    "<path d=\"M22 9v6\"/>"
);
pub const GAUGE: &str = svg!("<path d=\"M3 17a9 9 0 1 1 18 0\"/>", "<path d=\"m12 17 4-6\"/>");
pub const PIE: &str = svg!(
    "<path d=\"M12 3a9 9 0 1 0 9 9h-9z\"/>",
    "<path d=\"M15 3.5A9 9 0 0 1 20.5 9H15z\"/>"
);
pub const LINE: &str = svg!("<path d=\"M3 3v18h18\"/>", "<path d=\"m7 14 4-4 3 3 5-6\"/>");
pub const ARCHIVE: &str = svg!(
    "<rect x=\"3\" y=\"4\" width=\"18\" height=\"5\" rx=\"1\"/>",
    "<path d=\"M5 9v11h14V9\"/>",
    "<path d=\"M10 13h4\"/>"
);
pub const CALENDAR: &str = svg!(
    "<rect x=\"3\" y=\"5\" width=\"18\" height=\"16\" rx=\"2\"/>",
    "<path d=\"M3 10h18M8 3v4M16 3v4\"/>"
);
pub const USERS: &str = svg!(
    "<circle cx=\"9\" cy=\"8\" r=\"3.5\"/>",
    "<path d=\"M2 20c0-3.5 3-6 7-6s7 2.5 7 6\"/>",
    "<path d=\"M16 4.5a3.5 3.5 0 0 1 0 7M18 14c2.5.7 4 3 4 6\"/>"
);
pub const USER: &str = svg!(
    "<circle cx=\"12\" cy=\"8\" r=\"4\"/>",
    "<path d=\"M4 21c0-4 4-6 8-6s8 2 8 6\"/>"
);
pub const USER_SHIELD: &str = svg!(
    "<circle cx=\"9\" cy=\"8\" r=\"4\"/>",
    "<path d=\"M2 21c0-4 3-6 7-6 1.5 0 2.8.3 4 .9\"/>",
    "<path d=\"m18 13-4 1.5V17c0 2.5 1.8 3.7 4 4.5 2.2-.8 4-2 4-4.5v-2.5z\"/>"
);
pub const GEAR: &str = svg!(
    "<circle cx=\"12\" cy=\"12\" r=\"3\"/>",
    "<path d=\"M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9 7 7M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1\"/>"
);
