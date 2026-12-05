// The themes of Advanced Widgets, as `widgets/scripts/assets.mjs` wrote them from `looks.json` in `dist/bails`
// of `widgets/vendor/antilia-core-v11.0.0-RC14.tgz`.
// Do not edit: run `node widgets/scripts/assets.mjs`.

/// The themes of `themes.css`: each one's name, whose class is `antilia-theme-<name>`, and whether it is dark.
pub(crate) const THEMES: [(&str, bool); 12] = [
    ("default", false),
    ("blue", false),
    ("red", false),
    ("grey", false),
    ("green", false),
    ("navy", false),
    ("light-blue", false),
    ("magenta", false),
    ("rose", false),
    ("dark", true),
    ("bootstrap", false),
    ("bootstrap-dark", true),
];
