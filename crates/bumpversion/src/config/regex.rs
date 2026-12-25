use crate::f_string::{FormatError, PythonFormatString};
use std::collections::HashMap;

/// A `parse` pattern, which can be ordered and hashed.
///
/// Read from a string, it ignores whitespace and `#` comments, as Python's `re.VERBOSE` does.
#[derive(Debug, Clone)]
pub struct Regex(pub regex::Regex);

impl std::ops::Deref for Regex {
    type Target = regex::Regex;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::str::FromStr for Regex {
    type Err = regex::Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        regex::RegexBuilder::new(value)
            .ignore_whitespace(true)
            .build()
            .map(Self)
    }
}

impl std::fmt::Display for Regex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl Ord for Regex {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        std::cmp::Ord::cmp(self.0.as_str(), other.0.as_str())
    }
}

impl PartialOrd for Regex {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(std::cmp::Ord::cmp(&self, &other))
    }
}

impl PartialEq for Regex {
    fn eq(&self, other: &Self) -> bool {
        std::cmp::PartialEq::eq(self.0.as_str(), other.0.as_str())
    }
}

impl Eq for Regex {}

impl std::hash::Hash for Regex {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.as_str().hash(state);
    }
}

impl From<regex::Regex> for Regex {
    fn from(value: regex::Regex) -> Self {
        Self(value)
    }
}

/// Errors that can occur when formatting a [`RegexTemplate`].
#[derive(thiserror::Error, Debug, PartialEq)]
pub enum RegexTemplateError {
    /// A template could not be rendered.
    #[error(transparent)]
    Format(#[from] FormatError),
    /// Regex compilation error.
    #[error(transparent)]
    Regex(#[from] regex::Error),
}

/// Errors in the replacement for the matches of a regular expression.
#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum ReplacementError {
    /// The replacement refers to a capture group that the search does not have.
    #[error("the search has no capture group {0:?}")]
    UnknownGroup(String),
    /// A backslash starts none of the known escapes.
    #[error(r"invalid escape `{0}`, write `\\` for a backslash")]
    InvalidEscape(String),
}

/// Translate a replacement in the syntax of Python's `re.sub` to the one of [`regex::Regex`].
///
/// A capture group of `search` is `\1`, `\g<1>` or `\g<name>`, and a `$` is a dollar sign.
fn translate_replacement(
    replacement: &str,
    search: &regex::Regex,
) -> Result<String, ReplacementError> {
    let reference = |group: &str| {
        let exists = match group.parse::<usize>() {
            Ok(index) => index < search.captures_len(),
            Err(_) => search.capture_names().flatten().any(|name| name == group),
        };
        if exists {
            Ok(format!("${{{group}}}"))
        } else {
            Err(ReplacementError::UnknownGroup(group.to_string()))
        }
    };

    let mut translated = String::new();
    let mut rest = replacement;
    while let Some((text, escape)) = rest.split_once('\\') {
        translated.push_str(&text.replace('$', "$$"));

        let named = escape.strip_prefix("g<");
        if let Some((group, after)) = named.and_then(|named| named.split_once('>')) {
            translated.push_str(&reference(group)?);
            rest = after;
            continue;
        }

        // A number has up to two digits, and a zero in front makes it an octal escape.
        let digits = escape.chars().take(2).take_while(char::is_ascii_digit);
        let (number, after) = escape.split_at(digits.count());
        if number.starts_with('0') {
            return Err(ReplacementError::InvalidEscape(format!(r"\{number}")));
        }
        if !number.is_empty() {
            translated.push_str(&reference(number)?);
            rest = after;
            continue;
        }

        let mut after = escape.chars();
        match after.next() {
            Some('n') => translated.push('\n'),
            Some('r') => translated.push('\r'),
            Some('t') => translated.push('\t'),
            Some('\\') => translated.push('\\'),
            Some(letter) if letter.is_ascii_alphabetic() => {
                return Err(ReplacementError::InvalidEscape(format!(r"\{letter}")));
            }
            None => return Err(ReplacementError::InvalidEscape(r"\".to_string())),
            // Before anything else, the backslash stands for itself.
            Some(_) => {
                translated.push('\\');
                rest = escape;
                continue;
            }
        }
        rest = after.as_str();
    }
    translated.push_str(&rest.replace('$', "$$"));
    Ok(translated)
}

/// Template for producing regex patterns from format strings.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegexTemplate {
    /// The formatted string is treated as a regex (values are escaped).
    Regex(PythonFormatString),
    /// The formatted string is escaped so it matches literally.
    Escaped(PythonFormatString),
}

impl std::fmt::Display for RegexTemplate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_ref())
    }
}

impl AsRef<PythonFormatString> for RegexTemplate {
    fn as_ref(&self) -> &PythonFormatString {
        match self {
            Self::Regex(s) | Self::Escaped(s) => s,
        }
    }
}

impl RegexTemplate {
    /// Create the template for a search that is a regular expression or literal text.
    #[must_use]
    pub fn new(search: PythonFormatString, is_regex: bool) -> Self {
        if is_regex {
            Self::Regex(search)
        } else {
            Self::Escaped(search)
        }
    }

    /// Returns `true` if this template produces a regex pattern.
    #[must_use]
    pub fn is_regex(&self) -> bool {
        matches!(self, Self::Regex(_))
    }

    /// Returns `true` if this template produces an escaped literal pattern.
    #[must_use]
    pub fn is_escaped(&self) -> bool {
        matches!(self, Self::Escaped(_))
    }

    /// Returns `text` with every match of `search`, which was made from this template, replaced.
    ///
    /// The replacement for a literal search is written as it is.
    ///
    /// # Errors
    ///
    /// Returns [`ReplacementError`] if this template is a regular expression and the replacement
    /// has an unknown capture group or escape.
    pub(crate) fn replace_all(
        &self,
        search: &regex::Regex,
        text: &str,
        replacement: &str,
    ) -> Result<String, ReplacementError> {
        let replaced = match self {
            Self::Regex(_) => search.replace_all(text, translate_replacement(replacement, search)?),
            Self::Escaped(_) => search.replace_all(text, regex::NoExpand(replacement)),
        };
        Ok(replaced.into_owned())
    }

    /// Format this template using `values` and compile it into a [`regex::Regex`].
    ///
    /// # Errors
    ///
    /// Returns [`RegexTemplateError`] if a required template argument is missing or the formatted
    /// pattern is not a valid regular expression.
    pub fn format<K, V>(
        &self,
        values: &HashMap<K, V>,
        strict: bool,
    ) -> Result<regex::Regex, RegexTemplateError>
    where
        K: std::borrow::Borrow<str>,
        K: std::hash::Hash + Eq,
        V: AsRef<str>,
    {
        let raw_pattern = match self {
            Self::Regex(format_string) => {
                format_string.format_with(values, strict, regex::escape)?
            }
            Self::Escaped(format_string) => {
                let raw_pattern = format_string.format(values, strict)?;
                regex::escape(&raw_pattern)
            }
        };
        let pattern = regex::RegexBuilder::new(&raw_pattern)
            .multi_line(true)
            .dot_matches_new_line(true)
            .build()?;
        Ok(pattern)
    }
}

#[cfg(test)]
mod tests {
    use super::RegexTemplate;
    use color_eyre::eyre;
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::collections::HashMap;

    /// A placeholder in a regex stands for its value in the format it asks for, taken literally.
    #[test]
    fn test_values_in_a_regex() -> eyre::Result<()> {
        let search = r"^{version} \(.*{now:%Y.%m}, {offset:03d}\)".parse()?;
        let values = [
            ("version", "1.0+b"),
            ("now", "2026-12-24T18:00:00Z"),
            ("offset", "-7"),
        ];
        let regex = RegexTemplate::new(search, true).format(&HashMap::from(values), true)?;
        sim_assert_eq!(regex.as_str(), r"^1\.0\+b \(.*2026\.12, \-07\)");
        Ok(())
    }
}
