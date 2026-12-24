//! The limits a form gives what a submit of it brings (#1584).

use super::ValidationError;
use super::uploaded::human_size;

/// The key of the message of a form whose fields together are larger than it takes: `$size`.
const TOO_LARGE: &str = "form-too-large";

/// The key of the message of a form whose files together are larger than it takes: `$size`.
const FILES_TOO_LARGE: &str = "form-files-too-large";

/// The key of the message of a form with more files than it takes: `$count`.
const TOO_MANY_FILES: &str = "form-too-many-files";

/// The format of the limits in a grant, which its MAC covers: a change to them needs a new one.
const FORMAT: &str = "v1-";

/// The limits of a form for what its events bring (#1584), as Wicket's `Form#setMaxSize`, `setFileMaxSize` and
/// `setFileCountMax`, larger or smaller than the application's; `None` for the application's own. See
/// [`Form::body_limit`](super::Form::body_limit), [`Form::file_limit`](super::Form::file_limit) and
/// [`Form::file_count_limit`](super::Form::file_count_limit).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormLimits {
    /// The largest the fields may be together, in bytes.
    pub body: Option<usize>,
    /// The largest the files may be together, in bytes.
    pub files: Option<u64>,
    /// The most files.
    pub file_count: Option<usize>,
}

/// What a submit brought: the bytes of its fields and of its files, and how many files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Brought {
    pub(crate) body: usize,
    pub(crate) files: u64,
    pub(crate) file_count: usize,
}

impl FormLimits {
    /// The larger of each of these limits and those of a form around, whose fields a browser sends too.
    pub(crate) fn or_larger(self, around: Self) -> Self {
        Self {
            body: self.body.max(around.body),
            files: self.files.max(around.files),
            file_count: self.file_count.max(around.file_count),
        }
    }

    /// Why the form refuses a submit that `brought` more than it takes: one error for each limit passed.
    pub(crate) fn refusals(&self, brought: &Brought) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if let Some(most) = self.body.filter(|most| brought.body > *most) {
            errors.push(ValidationError::new(TOO_LARGE).with("size", human_size(most as u64)));
        }
        if let Some(most) = self.files.filter(|most| brought.files > *most) {
            errors.push(ValidationError::new(FILES_TOO_LARGE).with("size", human_size(most)));
        }
        if let Some(most) = self.file_count.filter(|most| brought.file_count > *most) {
            errors.push(ValidationError::new(TOO_MANY_FILES).with("count", most));
        }
        errors
    }

    /// The limits as a grant holds them: `v1-<body>-<files>-<count>`, in decimal, 0 for the application's.
    pub(crate) fn encode(&self) -> String {
        format!(
            "{FORMAT}{}-{}-{}",
            self.body.unwrap_or(0),
            self.files.unwrap_or(0),
            self.file_count.unwrap_or(0)
        )
    }

    /// The limits `text` holds, as [`encode`](Self::encode) writes them; `None` for another format.
    pub(crate) fn decode(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix(FORMAT)?.split('-');
        let mut next = || parts.next().and_then(|part| part.parse::<u64>().ok());
        let some = |value: u64| (value > 0).then_some(value);
        let limits = Self {
            body: some(next()?).map(usize::try_from).transpose().ok()?,
            files: some(next()?),
            file_count: some(next()?).map(usize::try_from).transpose().ok()?,
        };
        parts.next().is_none().then_some(limits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limits_of_a_grant_read_as_they_were_written() {
        let limits = FormLimits {
            body: Some(10),
            files: None,
            file_count: Some(3),
        };
        assert_eq!(limits.encode(), "v1-10-0-3");
        assert_eq!(FormLimits::decode("v1-10-0-3"), Some(limits));
        for other in [
            "10-0-3",
            "v2-10-0-3",
            "v1-10-0",
            "v1-10-0-3-4",
            "v1--1-0-3",
            "v1-a-0-3",
            "",
        ] {
            assert_eq!(FormLimits::decode(other), None, "{other}");
        }
    }

    #[test]
    fn each_limit_passed_is_an_error_and_a_limit_reached_is_none() {
        let limits = FormLimits {
            body: Some(10),
            files: Some(20),
            file_count: Some(0),
        };
        let brought = |body, files, file_count| Brought {
            body,
            files,
            file_count,
        };
        let refused = |brought| -> Vec<String> {
            let errors = limits.refusals(&brought);
            errors.iter().map(|error| error.key().unwrap().to_owned()).collect()
        };
        assert!(refused(brought(10, 20, 0)).is_empty());
        assert_eq!(
            refused(brought(11, 21, 1)),
            [TOO_LARGE, FILES_TOO_LARGE, TOO_MANY_FILES]
        );
        assert!(
            FormLimits::default()
                .refusals(&brought(usize::MAX, u64::MAX, usize::MAX))
                .is_empty()
        );
    }
}
