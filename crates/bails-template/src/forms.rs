//! The forms of a template's or an asset's file in other languages, `page.es.html` next to `page.html` (#245).

use std::path::{Path, PathBuf};

/// A form of a file in another language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// The language: `es`, `es-PA`, `zh-Hant`.
    pub tag: String,
    /// The file's name, as listed: `page.es.html`.
    pub name: String,
    /// The file's canonical path.
    pub file: PathBuf,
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

/// The form of `forms` a request in `tag` takes.
pub fn best<'f>(tag: &str, forms: &'f [Form]) -> Option<&'f Form> {
    truncations(tag).find_map(|tag| forms.iter().find(|form| form.tag == tag))
}

/// The forms of `file` in other languages, next to it, sorted by tag.
///
/// # Errors
///
/// When the folder cannot be listed, or a form is named in other case, is not a file or leads out of the folder.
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
            .filter(|middle| !middle.is_empty() && !middle.contains('.'))
        else {
            continue;
        };
        let form = folder.join(&other);
        match read_segment(middle) {
            Segment::Language if form.is_file() => {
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
                    tag: middle.to_owned(),
                    name: other.to_string_lossy().into_owned(),
                    file,
                });
            }
            Segment::Language => {
                return Err(format!(
                    "the form of `{name}` in `{middle}`, {}, is not a file",
                    form.display()
                ));
            }
            Segment::OtherCase(tag) => {
                return Err(format!(
                    "`{}` names the language `{tag}` otherwise than BCP 47 writes it: name it \
                     `{stem}.{tag}.{extension}`, the form of `{name}` in `{tag}`",
                    other.to_string_lossy()
                ));
            }
            Segment::Other => {}
        }
    }
    forms.sort_by(|a, b| a.tag.cmp(&b.tag));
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
        let form = |tag: &str| Form {
            tag: tag.to_owned(),
            name: format!("page.{tag}.html"),
            file: PathBuf::from(format!("page.{tag}.html")),
        };
        let forms = [form("es"), form("es-PA"), form("fr-CA")];
        assert_eq!(best("es-PA", &forms).map(|form| form.tag.as_str()), Some("es-PA"));
        assert_eq!(best("es-MX", &forms).map(|form| form.tag.as_str()), Some("es"));
        assert_eq!(best("fr", &forms), None);
        assert_eq!(best("de", &forms), None);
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
        let tags: Vec<&str> = forms.iter().map(|form| form.tag.as_str()).collect();
        assert_eq!(tags, ["es", "es-PA", "zh-Hant"]);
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
        assert_eq!(forms[1].tag, "es-PA");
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
