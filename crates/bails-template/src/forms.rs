//! The forms of a template's or an asset's file in a variation, a style or a language, `page.es.html` next to
//! `page.html` (#245).

use std::path::{Path, PathBuf};

/// The prefix of a style's segment in a form's name: `page.style-dark.html`.
pub const STYLE: &str = "style-";

/// The prefix of a variation's segment in a form's name: `card.variation-compact.html`.
pub const VARIATION: &str = "variation-";

/// The longest name of a style or a variation.
pub const NAME_LIMIT: usize = 32;

/// A form of a file in a variation, a style or a language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// The variation: `compact`.
    pub variation: Option<String>,
    /// The style: `dark`.
    pub style: Option<String>,
    /// The language: `es`, `es-PA`, `zh-Hant`.
    pub tag: Option<String>,
    /// The file's name, as listed: `page.es.html`.
    pub name: String,
    /// The file's canonical path.
    pub file: PathBuf,
}

impl Form {
    /// Its key, as its name writes it: `variation-compact.style-dark.es`.
    pub fn key(&self) -> String {
        key(self.variation.as_deref(), self.style.as_deref(), self.tag.as_deref())
    }

    /// Whether it is the form of `variation`, `style` and `tag`.
    pub fn is(&self, variation: Option<&str>, style: Option<&str>, tag: Option<&str>) -> bool {
        self.variation.as_deref() == variation && self.style.as_deref() == style && self.tag.as_deref() == tag
    }
}

/// The key of the form in `variation`, `style` and `tag`, as its name writes it: `variation-compact.style-dark.es`.
pub fn key(variation: Option<&str>, style: Option<&str>, tag: Option<&str>) -> String {
    let segments = [
        variation.map(|name| format!("{VARIATION}{name}")),
        style.map(|name| format!("{STYLE}{name}")),
        tag.map(str::to_owned),
    ];
    segments.into_iter().flatten().collect::<Vec<_>>().join(".")
}

/// Whether `name` names a style or a variation: a lower case letter, then lower case letters, digits and `-`, 32 at
/// most.
pub fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=NAME_LIMIT).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

/// What the part of a file's name between its stem and its extension is.
#[derive(Debug, PartialEq, Eq)]
pub enum Middle {
    /// A form: its variation, style and language.
    Form {
        /// The variation.
        variation: Option<String>,
        /// The style.
        style: Option<String>,
        /// The language.
        tag: Option<String>,
    },
    /// A form named otherwise than its key: the key.
    OtherwiseNamed(String),
    /// A form whose style or variation is not a name: the segment.
    NotAName(String),
    /// A form naming two styles, two variations or two languages: the segment.
    Twice(String),
    /// Not a form.
    Other,
}

/// What `middle`, the part of a file's name between its stem and its extension, is.
pub fn read_middle(middle: &str) -> Middle {
    let (mut variation, mut style, mut tag) = (None, None, None);
    for segment in middle.split('.') {
        let named = segment.strip_prefix(VARIATION).or_else(|| segment.strip_prefix(STYLE));
        if named.is_some_and(|name| !is_name(name)) {
            return Middle::NotAName(segment.to_owned());
        }
        let (slot, value) = if let Some(name) = segment.strip_prefix(VARIATION) {
            (&mut variation, name.to_owned())
        } else if let Some(name) = segment.strip_prefix(STYLE) {
            (&mut style, name.to_owned())
        } else {
            match read_segment(segment) {
                Segment::Language => (&mut tag, segment.to_owned()),
                Segment::OtherCase(canonical) => (&mut tag, canonical),
                Segment::Other => return Middle::Other,
            }
        };
        if slot.is_some() {
            return Middle::Twice(segment.to_owned());
        }
        *slot = Some(value);
    }
    let key = key(variation.as_deref(), style.as_deref(), tag.as_deref());
    if key == middle {
        Middle::Form { variation, style, tag }
    } else {
        Middle::OtherwiseNamed(key)
    }
}

/// What a segment of a file's name is, read as a language.
#[derive(Debug, PartialEq, Eq)]
pub enum Segment {
    /// A language, as BCP 47 writes it.
    Language,
    /// A language in other upper or lower case: the tag as BCP 47 writes it.
    OtherCase(String),
    /// Not a language.
    Other,
}

/// What `segment`, a part of a file's name between dots, is as a language.
pub fn read_segment(segment: &str) -> Segment {
    let mut parts = segment.split('-');
    let language = parts.next().unwrap_or_default();
    if !(2..=3).contains(&language.len()) || !language.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Segment::Other;
    }
    let mut canonical = language.to_ascii_lowercase();
    if !is_language(&canonical) {
        return Segment::Other;
    }
    let mut script = false;
    let mut region = false;
    for part in parts {
        let letters = part.bytes().all(|byte| byte.is_ascii_alphabetic());
        let digits = part.bytes().all(|byte| byte.is_ascii_digit());
        if !script && !region && part.len() == 4 && letters {
            script = true;
            canonical.push('-');
            canonical.push_str(&part[..1].to_ascii_uppercase());
            canonical.push_str(&part[1..].to_ascii_lowercase());
        } else if !region && (part.len() == 2 && letters || part.len() == 3 && digits) {
            region = true;
            canonical.push('-');
            canonical.push_str(&part.to_ascii_uppercase());
        } else {
            return Segment::Other;
        }
    }
    if canonical == segment {
        Segment::Language
    } else {
        Segment::OtherCase(canonical)
    }
}

/// The tags a request in `tag` takes a form of, closest first: `zh-Hant-TW`, `zh-Hant`, `zh`.
pub fn truncations(tag: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(tag), |tag| tag.rsplit_once('-').map(|(shorter, _)| shorter))
}

/// The forms a request in `variation`, `style` and `tag` takes, closest first: the variation and the style, the style,
/// the variation, then neither, each in `tag`'s [`truncations`] then in no language.
pub fn candidates<'a>(
    variation: Option<&'a str>,
    style: Option<&'a str>,
    tag: Option<&'a str>,
) -> impl Iterator<Item = (Option<&'a str>, Option<&'a str>, Option<&'a str>)> + 'a {
    let pairs = [(variation, style), (None, style), (variation, None), (None, None)];
    (0..pairs.len())
        .filter(move |&k| !pairs[..k].contains(&pairs[k]))
        .flat_map(move |k| {
            let (variation, style) = pairs[k];
            tag.into_iter()
                .flat_map(truncations)
                .map(Some)
                .chain([None])
                .map(move |tag| (variation, style, tag))
        })
        .filter(|&key| key != (None, None, None))
}

/// The form of `forms` a request in `variation`, `style` and `tag` takes.
pub fn best<'f>(
    variation: Option<&str>,
    style: Option<&str>,
    tag: Option<&str>,
    forms: &'f [Form],
) -> Option<&'f Form> {
    candidates(variation, style, tag)
        .find_map(|(variation, style, tag)| forms.iter().find(|form| form.is(variation, style, tag)))
}

/// The forms of `file` in variations, styles and languages, next to it, sorted by key.
///
/// # Errors
///
/// When the folder cannot be listed, or a form is named otherwise than its key, is not a file or leads out of the
/// folder.
pub fn forms_of(file: &Path) -> Result<Vec<Form>, String> {
    let Some(name) = file.file_name().and_then(|name| name.to_str()) else {
        return Ok(Vec::new());
    };
    let Some((stem, extension)) = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) else {
        return Ok(Vec::new());
    };
    let folder = file.parent().unwrap_or(Path::new(""));
    let listed = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let cannot = |error: std::io::Error| format!("cannot list {}: {error}", listed.display());
    let mut forms = Vec::new();
    for entry in std::fs::read_dir(listed).map_err(cannot)? {
        let other = entry.map_err(cannot)?.file_name();
        let Some(middle) = other
            .to_str()
            .and_then(|other| other.strip_prefix(stem))
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|rest| rest.strip_suffix(extension))
            .and_then(|rest| rest.strip_suffix('.'))
            .filter(|middle| !middle.is_empty())
        else {
            continue;
        };
        let other = other.to_string_lossy();
        let form = folder.join(other.as_ref());
        match read_middle(middle) {
            Middle::Form { variation, style, tag } if form.is_file() => {
                let canonical = |path: &Path| {
                    path.canonicalize()
                        .map_err(|error| format!("cannot read {}: {error}", path.display()))
                };
                let (file, place) = (canonical(&form)?, canonical(listed)?);
                if file.parent() != Some(place.as_path()) {
                    return Err(format!(
                        "the form of `{name}` in `{middle}`, {}, leads out of its folder through a symbolic link: a \
                         form is a file next to the one it is a form of; move it there, or remove it",
                        form.display()
                    ));
                }
                forms.push(Form {
                    variation,
                    style,
                    tag,
                    name: other.into_owned(),
                    file,
                });
            }
            Middle::Form { .. } => {
                return Err(format!(
                    "the form of `{name}` in `{middle}`, {}, is not a file",
                    form.display()
                ));
            }
            Middle::OtherwiseNamed(key) => {
                return Err(match read_segment(&key) {
                    Segment::Language => format!(
                        "`{other}` names the language `{key}` otherwise than BCP 47 writes it: name it \
                         `{stem}.{key}.{extension}`, the form of `{name}` in `{key}`"
                    ),
                    _ => format!(
                        "`{other}` names its form otherwise than Bails reads it: name it `{stem}.{key}.{extension}`, its \
                         variation, its style and its language in this order, the language as BCP 47 writes it"
                    ),
                });
            }
            Middle::NotAName(segment) => {
                return Err(format!(
                    "`{other}` names a form `{segment}` whose name is not one: a lower case letter, then lower case \
                     letters, digits and `-`, {NAME_LIMIT} at most"
                ));
            }
            Middle::Twice(segment) => {
                return Err(format!(
                    "`{other}` names a form with two variations, styles or languages, the second `{segment}`: a form \
                     has at most one of each"
                ));
            }
            Middle::Other => {}
        }
    }
    forms.sort_by_key(Form::key);
    Ok(forms)
}

/// Whether `code` is a language of ISO 639 (not `und`, `mul`, `mis`, `zxx`, nor `min`, the minified suffix).
pub fn is_language(code: &str) -> bool {
    LANGUAGES.binary_search(&code).is_ok()
}

/// The codes of [`is_language`], sorted: ISO 639-1, ISO 639-2 without a 639-1 code, and CLDR's three-letter ones.
const LANGUAGES: [&str; 535] = [
    "aa", "ab", "ace", "ach", "ada", "ady", "ae", "af", "afa", "afh", "agq", "ain", "ak", "akk", "ale", "alg", "alt",
    "am", "an", "ang", "anp", "apa", "ar", "arc", "arn", "arp", "art", "arw", "as", "asa", "ast", "ath", "aus", "av",
    "awa", "ay", "az", "ba", "bad", "bai", "bal", "ban", "bas", "bat", "be", "bej", "bem", "ber", "bez", "bg", "bh",
    "bho", "bi", "bik", "bin", "bla", "bm", "bn", "bnt", "bo", "br", "bra", "brx", "bs", "btk", "bua", "bug", "byn",
    "ca", "cad", "cai", "car", "cau", "ccp", "ce", "ceb", "cel", "cgg", "ch", "chb", "chg", "chk", "chm", "chn", "cho",
    "chp", "chr", "chy", "ckb", "cmc", "cnr", "co", "cop", "cpe", "cpf", "cpp", "cr", "crh", "crp", "cs", "csb", "cu",
    "cus", "cv", "cy", "da", "dak", "dar", "dav", "day", "de", "del", "den", "dgr", "din", "dje", "doi", "dra", "dsb",
    "dua", "dum", "dv", "dyo", "dyu", "dz", "ebu", "ee", "efi", "egy", "eka", "el", "elx", "en", "enm", "eo", "es",
    "et", "eu", "ewo", "fa", "fan", "fat", "ff", "fi", "fil", "fiu", "fj", "fo", "fon", "fr", "frm", "fro", "frr",
    "frs", "fur", "fy", "ga", "gaa", "gay", "gba", "gd", "gem", "gez", "gil", "gl", "gmh", "gn", "goh", "gon", "gor",
    "got", "grb", "grc", "gsw", "gu", "guz", "gv", "gwi", "ha", "hai", "haw", "he", "hi", "hil", "him", "hit", "hmn",
    "ho", "hr", "hsb", "ht", "hu", "hup", "hy", "hz", "ia", "iba", "id", "ie", "ig", "ii", "ijo", "ik", "ilo", "inc",
    "ine", "inh", "io", "ira", "iro", "is", "it", "iu", "ja", "jbo", "jgo", "jmc", "jpr", "jrb", "jv", "ka", "kaa",
    "kab", "kac", "kam", "kar", "kaw", "kbd", "kde", "kea", "kg", "kgp", "kha", "khi", "kho", "khq", "ki", "kj", "kk",
    "kkj", "kl", "kln", "km", "kmb", "kn", "ko", "kok", "kos", "kpe", "kr", "krc", "krl", "kro", "kru", "ks", "ksb",
    "ksf", "ksh", "ku", "kum", "kut", "kv", "kw", "ky", "la", "lad", "lag", "lah", "lam", "lb", "lez", "lg", "li",
    "lkt", "ln", "lo", "lol", "loz", "lrc", "lt", "lu", "lua", "lui", "lun", "luo", "lus", "luy", "lv", "mad", "mag",
    "mai", "mak", "man", "map", "mas", "mdf", "mdr", "men", "mer", "mfe", "mg", "mga", "mgh", "mgo", "mh", "mi", "mic",
    "mk", "mkh", "ml", "mn", "mnc", "mni", "mno", "moh", "mos", "mr", "ms", "mt", "mua", "mun", "mus", "mwl", "mwr",
    "my", "myn", "myv", "mzn", "na", "nah", "nai", "nap", "naq", "nb", "nd", "nds", "ne", "new", "ng", "nia", "nic",
    "niu", "nl", "nmg", "nn", "nnh", "no", "nog", "non", "nqo", "nr", "nso", "nub", "nus", "nv", "nwc", "ny", "nym",
    "nyn", "nyo", "nzi", "oc", "oj", "om", "or", "os", "osa", "ota", "oto", "pa", "paa", "pag", "pal", "pam", "pap",
    "pau", "pcm", "peo", "phi", "phn", "pi", "pl", "pon", "pra", "pro", "ps", "pt", "qu", "raj", "rap", "rar", "rm",
    "rn", "ro", "roa", "rof", "rom", "ru", "rup", "rw", "rwk", "sa", "sad", "sah", "sai", "sal", "sam", "saq", "sas",
    "sat", "sbp", "sc", "scn", "sco", "sd", "se", "seh", "sel", "sem", "ses", "sg", "sga", "sgn", "shi", "shn", "si",
    "sid", "sio", "sit", "sk", "sl", "sla", "sm", "sma", "smi", "smj", "smn", "sms", "sn", "snk", "so", "sog", "son",
    "sq", "sr", "srn", "srr", "ss", "ssa", "st", "su", "suk", "sus", "sux", "sv", "sw", "syc", "syr", "ta", "tai",
    "te", "tem", "teo", "ter", "tet", "tg", "th", "ti", "tig", "tiv", "tk", "tkl", "tl", "tlh", "tli", "tmh", "tn",
    "to", "tog", "tpi", "tr", "ts", "tsi", "tt", "tum", "tup", "tut", "tvl", "tw", "twq", "ty", "tyv", "tzm", "udm",
    "ug", "uga", "uk", "umb", "ur", "uz", "vai", "ve", "vi", "vo", "vot", "vun", "wa", "wae", "wak", "wal", "war",
    "was", "wen", "wo", "xal", "xh", "xog", "yao", "yap", "yav", "yi", "yo", "ypk", "yrl", "yue", "za", "zap", "zbl",
    "zen", "zgh", "zh", "znd", "zu", "zun", "zza",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_languages_are_sorted() {
        assert!(LANGUAGES.windows(2).all(|pair| pair[0] < pair[1]));
        for code in ["es", "en", "fr", "zh", "fil", "yue", "ckb", "haw", "gsw"] {
            assert!(is_language(code), "{code}");
        }
        for code in [
            "old", "bak", "tmp", "orig", "dev", "min", "und", "mul", "zxx", "mis", "e", "ES", "spa",
        ] {
            assert!(!is_language(code), "{code}");
        }
    }

    #[test]
    fn a_segment_is_a_language_as_bcp_47_writes_it() {
        for tag in ["es", "es-PA", "zh-Hant", "zh-Hant-TW", "es-419", "yue", "sr-Latn"] {
            assert_eq!(read_segment(tag), Segment::Language, "{tag}");
        }
        for (written, tag) in [
            ("ES", "es"),
            ("es-pa", "es-PA"),
            ("zh-hant-tw", "zh-Hant-TW"),
            ("sr-LATN", "sr-Latn"),
        ] {
            assert_eq!(read_segment(written), Segment::OtherCase(tag.to_owned()), "{written}");
        }
        for other in [
            "old",
            "bak",
            "backup",
            "orig",
            "v2",
            "min",
            "e",
            "",
            "es-",
            "es-PA-x",
            "es-PAN",
            "es-12",
            "es-Latn-Cyrl",
            "es-PA-Latn",
            "es_PA",
            "dark",
            "compact",
            "und",
        ] {
            assert_eq!(read_segment(other), Segment::Other, "{other}");
        }
    }

    #[test]
    fn a_request_takes_the_closest_form() {
        assert_eq!(
            truncations("zh-Hant-TW").collect::<Vec<_>>(),
            ["zh-Hant-TW", "zh-Hant", "zh"]
        );
        assert_eq!(truncations("es").collect::<Vec<_>>(), ["es"]);
        let form = |variation: Option<&str>, style: Option<&str>, tag: Option<&str>| Form {
            variation: variation.map(str::to_owned),
            style: style.map(str::to_owned),
            tag: tag.map(str::to_owned),
            name: String::new(),
            file: PathBuf::new(),
        };
        let forms = [
            form(None, None, Some("es")),
            form(None, None, Some("es-PA")),
            form(None, None, Some("fr-CA")),
        ];
        let best_tag = |tag| best(None, None, Some(tag), &forms).map(Form::key);
        assert_eq!(best_tag("es-PA").as_deref(), Some("es-PA"));
        assert_eq!(best_tag("es-MX").as_deref(), Some("es"));
        assert_eq!(best_tag("fr"), None);
        assert_eq!(best_tag("de"), None);
    }

    #[test]
    fn the_candidates_go_closest_first() {
        let keys = |variation, style, tag| {
            candidates(variation, style, tag)
                .map(|(variation, style, tag)| key(variation, style, tag))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(Some("compact"), Some("dark"), Some("es-PA")),
            [
                "variation-compact.style-dark.es-PA",
                "variation-compact.style-dark.es",
                "variation-compact.style-dark",
                "style-dark.es-PA",
                "style-dark.es",
                "style-dark",
                "variation-compact.es-PA",
                "variation-compact.es",
                "variation-compact",
                "es-PA",
                "es",
            ]
        );
        assert_eq!(
            keys(None, Some("dark"), Some("es")),
            ["style-dark.es", "style-dark", "es"]
        );
        assert_eq!(keys(Some("compact"), None, None), ["variation-compact"]);
        assert!(keys(None, None, None).is_empty());

        let form = |variation: Option<&str>, style: Option<&str>, tag: Option<&str>| Form {
            variation: variation.map(str::to_owned),
            style: style.map(str::to_owned),
            tag: tag.map(str::to_owned),
            name: String::new(),
            file: PathBuf::new(),
        };
        let forms = [
            form(None, None, Some("es")),
            form(None, Some("dark"), None),
            form(Some("compact"), None, Some("es")),
        ];
        let found = |variation, style, tag| best(variation, style, tag, &forms).map(Form::key);
        // The style comes before the variation, and both before the language alone.
        assert_eq!(
            found(Some("compact"), Some("dark"), Some("es")).as_deref(),
            Some("style-dark")
        );
        assert_eq!(
            found(Some("compact"), None, Some("es-PA")).as_deref(),
            Some("variation-compact.es")
        );
        assert_eq!(found(Some("compact"), None, Some("fr")), None);
        assert_eq!(found(None, Some("light"), Some("es")).as_deref(), Some("es"));
    }

    #[test]
    fn a_middle_names_a_variation_a_style_and_a_language_in_this_order() {
        let form = |variation: Option<&str>, style: Option<&str>, tag: Option<&str>| Middle::Form {
            variation: variation.map(str::to_owned),
            style: style.map(str::to_owned),
            tag: tag.map(str::to_owned),
        };
        assert_eq!(read_middle("es"), form(None, None, Some("es")));
        assert_eq!(read_middle("style-dark"), form(None, Some("dark"), None));
        assert_eq!(read_middle("variation-compact"), form(Some("compact"), None, None));
        assert_eq!(
            read_middle("variation-compact.style-high-contrast2.zh-Hant"),
            form(Some("compact"), Some("high-contrast2"), Some("zh-Hant"))
        );
        for (middle, key) in [
            ("es.style-dark", "style-dark.es"),
            ("style-dark.variation-compact", "variation-compact.style-dark"),
            ("style-dark.es-pa", "style-dark.es-PA"),
        ] {
            assert_eq!(read_middle(middle), Middle::OtherwiseNamed(key.to_owned()), "{middle}");
        }
        for segment in [
            "style-Dark",
            "style-",
            "variation-2col",
            "style-dark_mode",
            &format!("style-{}", "a".repeat(33)),
        ] {
            assert_eq!(read_middle(segment), Middle::NotAName(segment.to_owned()), "{segment}");
        }
        assert_eq!(read_middle("style-a.style-b"), Middle::Twice("style-b".to_owned()));
        assert_eq!(read_middle("es.fr"), Middle::Twice("fr".to_owned()));
        // A copy kept by hand, a minified form, or anything else is no form.
        for middle in ["old", "bak", "es.min", "style-dark.min", "Style-dark", "v2", "es.old"] {
            assert_eq!(read_middle(middle), Middle::Other, "{middle}");
        }
        assert!(is_name(&"a".repeat(32)));
        assert!(!is_name(&"a".repeat(33)));
    }

    /// A folder of its own in the temporary folder, emptied.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bails-forms-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_forms_are_the_files_next_to_it_named_with_a_language() {
        let dir = folder("found");
        for name in [
            "page.html",
            "page.es.html",
            "page.es-PA.html",
            "page.zh-Hant.html",
            "page.style-dark.html",
            "page.variation-compact.style-dark.es.html",
            "page.style-dark.min.html",
            "page.old.html",
            "page.bak.html",
            "page.v2.html",
            "page.es.min.html",
            "page.es.css",
            "pages.es.html",
            "other.es.html",
        ] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let forms = forms_of(&dir.join("page.html")).unwrap();
        let keys: Vec<String> = forms.iter().map(Form::key).collect();
        assert_eq!(
            keys,
            [
                "es",
                "es-PA",
                "style-dark",
                "variation-compact.style-dark.es",
                "zh-Hant"
            ]
        );
        assert_eq!(forms[0].name, "page.es.html");
        assert_eq!(forms[0].file, dir.canonicalize().unwrap().join("page.es.html"));
        // A file without an extension has none.
        assert_eq!(forms_of(&dir.join("page")).unwrap(), []);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_language_written_otherwise_or_a_form_that_is_not_a_file_is_an_error() {
        let dir = folder("errors");
        std::fs::write(dir.join("logo.svg"), "").unwrap();
        std::fs::write(dir.join("logo.es-pa.svg"), "").unwrap();
        let error = forms_of(&dir.join("logo.svg")).unwrap_err();
        assert!(
            error.contains("`logo.es-pa.svg` names the language `es-PA` otherwise"),
            "{error}"
        );
        assert!(error.contains("name it `logo.es-PA.svg`"), "{error}");
        std::fs::remove_file(dir.join("logo.es-pa.svg")).unwrap();
        for (name, expected) in [
            ("logo.es.style-dark.svg", "name it `logo.style-dark.es.svg`"),
            ("logo.style-Dark.svg", "names a form `style-Dark` whose name is not one"),
            (
                "logo.style-a.style-b.svg",
                "with two variations, styles or languages, the second `style-b`",
            ),
        ] {
            std::fs::write(dir.join(name), "").unwrap();
            let error = forms_of(&dir.join("logo.svg")).unwrap_err();
            assert!(error.contains(expected), "{error}");
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        std::fs::create_dir(dir.join("logo.fr.svg")).unwrap();
        let error = forms_of(&dir.join("logo.svg")).unwrap_err();
        assert!(
            error.contains("the form of `logo.svg` in `fr`") && error.ends_with("is not a file"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_form_is_a_file_of_the_folder_even_through_a_symbolic_link() {
        let dir = folder("links");
        std::fs::create_dir(dir.join("assets")).unwrap();
        std::fs::write(dir.join("assets/logo.svg"), "").unwrap();
        std::fs::write(dir.join("assets/logo.es.svg"), "").unwrap();
        // A link to another file of the folder is the form it names.
        std::os::unix::fs::symlink("logo.es.svg", dir.join("assets/logo.es-PA.svg")).unwrap();
        let forms = forms_of(&dir.join("assets/logo.svg")).unwrap();
        assert_eq!(forms[1].tag.as_deref(), Some("es-PA"));
        assert_eq!(forms[1].name, "logo.es-PA.svg");
        assert_eq!(forms[1].file, dir.canonicalize().unwrap().join("assets/logo.es.svg"));
        // A link out of the folder is refused, rather than serve what it leads to.
        std::fs::write(dir.join("secret.txt"), "").unwrap();
        std::os::unix::fs::symlink("../secret.txt", dir.join("assets/logo.fr.svg")).unwrap();
        let error = forms_of(&dir.join("assets/logo.svg")).unwrap_err();
        assert!(
            error.contains("the form of `logo.svg` in `fr`") && error.contains("leads out of its folder"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
