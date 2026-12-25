//! Parsing support for Python-style format strings used in version templates.
//!
//! Provides utilities to split format strings into literal text and argument placeholders,
//! and to unescape double curly braces.
pub use parser::ParseError;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;

/// A segment of a format string: either literal text or a placeholder.
///
/// `Value::String` holds literal content, while `Value::Argument` represents `{name}` and
/// `Value::FormattedArgument` represents `{name:format}`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Value {
    /// Literal string content.
    String(String),
    /// Placeholder argument name.
    Argument(String),
    /// Placeholder argument with a format, such as `{utcnow:%Y-%m-%d}` or `{month:02d}`.
    FormattedArgument {
        /// The name of the argument.
        name: String,
        /// How to write its value.
        format: String,
    },
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::String(s) => write!(f, "{s}"),
            Self::Argument(arg) => write!(f, "{{{arg}}}"),
            Self::FormattedArgument { name, format } => write!(f, "{{{name}:{format}}}"),
        }
    }
}

impl Value {
    /// If this is an argument placeholder, return its name, otherwise `None`.
    ///
    /// # Examples
    /// ```
    /// use bumpversion::f_string::Value;
    /// assert_eq!(Value::Argument("x".to_string()).as_argument(), Some("x"));
    /// assert_eq!(Value::String("x".to_string()).as_argument(), None);
    /// ```
    #[must_use]
    pub fn as_argument(&self) -> Option<&str> {
        match self {
            Self::Argument(name) | Self::FormattedArgument { name, .. } => Some(name),
            Self::String(_) => None,
        }
    }

    /// Returns `true` if this value is a placeholder.
    ///
    /// # Examples
    /// ```
    /// use bumpversion::f_string::Value;
    /// assert!(Value::Argument("y".to_string()).is_argument());
    /// assert!(!Value::String("y".to_string()).is_argument());
    /// ```
    #[must_use]
    pub fn is_argument(&self) -> bool {
        !matches!(self, Self::String(_))
    }

    /// Return literal text as it is, and for a placeholder what `values` has under its name,
    /// written in its format.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError`] if a placeholder has no value or an invalid format.
    pub(crate) fn resolve<'a, K, V>(
        &'a self,
        values: &'a HashMap<K, V>,
    ) -> Result<Cow<'a, str>, FormatError>
    where
        K: std::borrow::Borrow<str>,
        K: std::hash::Hash + Eq,
        V: AsRef<str>,
    {
        let value = |name: &String| {
            let value = values.get(name.as_str()).map(AsRef::as_ref);
            value.ok_or_else(|| FormatError::MissingArgument(name.clone()))
        };
        let (name, format) = match self {
            Self::String(literal) => return Ok(literal.into()),
            Self::Argument(name) => return value(name).map(Cow::Borrowed),
            Self::FormattedArgument { name, format } => (name, format),
        };
        let value = value(name)?;
        if let Ok(date) = chrono::DateTime::parse_from_rfc3339(value) {
            let mut formatted = String::new();
            // chrono reports an invalid format as a failure to display the date.
            return match write!(formatted, "{}", date.format(format)) {
                Ok(()) => Ok(formatted.into()),
                Err(_) => Err(FormatError::InvalidDateFormat(format!("{name}:{format}"))),
            };
        }
        let width = zero_padded_width(format)
            .ok_or_else(|| FormatError::InvalidNumberFormat(format!("{name}:{format}")))?;
        // As in bump-my-version, a value that is no number stays as it is.
        let number = value.parse::<i128>();
        Ok(number.map_or(value.into(), |number| format!("{number:0width$}").into()))
    }
}

impl<'a> From<parser::Value<'a>> for Value {
    fn from(value: parser::Value<'a>) -> Self {
        match value {
            parser::Value::String(s) => Self::String(s.clone()),
            parser::Value::Argument(s) => match s.split_once(':') {
                Some((name, format)) if !format.is_empty() => Self::FormattedArgument {
                    name: name.to_string(),
                    format: format.to_string(),
                },
                Some((name, _)) => Self::Argument(name.to_string()),
                None => Self::Argument(s.to_string()),
            },
        }
    }
}

pub mod parser {
    //! Internal module implementing the parser for format strings.
    //!
    //! Users should call `escape_double_curly_braces` or `parse_format_arguments`.
    use winnow::combinator::{alt, delimited, repeat};
    use winnow::error::InputError;
    use winnow::prelude::*;

    use winnow::token::take_while;

    /// Parsed format string segment.
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Value<'a> {
        /// Literal string content.
        String(String),
        /// Placeholder argument name.
        Argument(&'a str),
    }

    fn any_except_curly_bracket0<'a>(s: &mut &'a str) -> ModalResult<&'a str, InputError<&'a str>> {
        take_while(0.., |c| c != '{' && c != '}')
            .context("any_except_curly_bracket0")
            .parse_next(s)
    }

    fn any_except_curly_bracket1<'a>(s: &mut &'a str) -> ModalResult<&'a str, InputError<&'a str>> {
        take_while(1.., |c| c != '{' && c != '}')
            .context("any_except_curly_bracket1")
            .parse_next(s)
    }

    fn text_including_escaped_brackets<'a>(
        s: &mut &'a str,
    ) -> ModalResult<String, InputError<&'a str>> {
        repeat(
            1..,
            alt((any_except_curly_bracket1, "{{".value("{"), "}}".value("}"))),
        )
        .fold(String::new, |mut string, c| {
            string.push_str(c);
            string
        })
        .context("text_including_escaped_brackets")
        .parse_next(s)
    }

    fn non_escaped_bracket_argument<'a>(
        s: &mut &'a str,
    ) -> ModalResult<Value<'a>, InputError<&'a str>> {
        delimited("{", any_except_curly_bracket0, "}")
            .map(Value::Argument)
            .context("non_escaped_bracket_argument")
            .parse_next(s)
    }

    fn text_or_argument<'a>(s: &mut &'a str) -> ModalResult<Value<'a>, InputError<&'a str>> {
        alt((
            text_including_escaped_brackets.map(Value::String),
            non_escaped_bracket_argument,
        ))
        .context("text_or_argument")
        .parse_next(s)
    }

    /// Parser error for invalid Python-style format strings.
    #[derive(thiserror::Error, Debug, PartialEq, Eq)]
    #[error("invalid format: {format_string:?}")]
    pub struct ParseError {
        /// The input string that failed to parse.
        pub format_string: String,
    }

    /// Unescape doubled braces (`{{` -> `{`, `}}` -> `}`) in `value`.
    ///
    /// # Errors
    /// Returns `ParseError` if the input is not valid.
    pub fn escape_double_curly_braces(value: &str) -> Result<String, ParseError> {
        let test = text_including_escaped_brackets
            .parse(value)
            .map_err(|_| ParseError {
                format_string: value.to_string(),
            })?;
        Ok(test)
    }

    /// Parse a format string into a sequence of `Value` segments.
    ///
    /// # Examples
    /// ```no_run
    /// use bumpversion::f_string::parser::parse_format_arguments;
    /// let parts = parse_format_arguments("v{major}.{minor}.{patch}")?;
    /// # Ok::<(), bumpversion::f_string::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if `value` is not a valid Python-style format string.
    pub fn parse_format_arguments(value: &str) -> Result<Vec<Value<'_>>, ParseError> {
        let test = repeat(0.., text_or_argument)
            .parse(value)
            .map_err(|_| ParseError {
                format_string: value.to_string(),
            })?;
        Ok(test)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use color_eyre::eyre;
        use similar_asserts::assert_eq as sim_assert_eq;

        #[test]
        fn parses_complex_arguments() -> eyre::Result<()> {
            crate::tests::init();

            sim_assert_eq!(
                parse_format_arguments("this is a {test} value")?,
                vec![
                    Value::String("this is a ".to_string()),
                    Value::Argument("test"),
                    Value::String(" value".to_string()),
                ]
            );

            sim_assert_eq!(
                parse_format_arguments("{jane!s}")?,
                vec![Value::Argument("jane!s")]
            );

            sim_assert_eq!(
                parse_format_arguments("Magic wand: {bag['wand']:^10}")?,
                vec![
                    Value::String("Magic wand: ".to_string()),
                    Value::Argument("bag['wand']:^10"),
                ]
            );
            Ok(())
        }

        #[test]
        fn parses_version_pattern() {
            sim_assert_eq!(
                parse_format_arguments(
                    "{major}.{minor}.{patch}.{dev}{$PR_NUMBER}.dev{distance_to_latest_tag}"
                ),
                Ok(vec![
                    Value::Argument("major"),
                    Value::String(".".to_string()),
                    Value::Argument("minor"),
                    Value::String(".".to_string()),
                    Value::Argument("patch"),
                    Value::String(".".to_string()),
                    Value::Argument("dev"),
                    Value::Argument("$PR_NUMBER"),
                    Value::String(".dev".to_string()),
                    Value::Argument("distance_to_latest_tag"),
                ])
            );
        }

        #[test]
        fn escapes_double_curly_brackets() {
            sim_assert_eq!(
                text_including_escaped_brackets.parse(" hello world"),
                Ok(" hello world".to_string())
            );

            sim_assert_eq!(
                text_including_escaped_brackets.parse(" hello {{ world }}"),
                Ok(" hello { world }".to_string())
            );

            sim_assert_eq!(
                non_escaped_bracket_argument.parse("{test}"),
                Ok(Value::Argument("test"))
            );

            sim_assert_eq!(
                repeat(1.., text_or_argument).parse("this is a {test} for parsing {arguments}"),
                Ok(vec![
                    Value::String("this is a ".to_string()),
                    Value::Argument("test"),
                    Value::String(" for parsing ".to_string()),
                    Value::Argument("arguments"),
                ])
            );

            sim_assert_eq!(
                parse_format_arguments("this }} {{ is a "),
                Ok(vec![Value::String("this } { is a ".to_string())])
            );

            sim_assert_eq!(
                non_escaped_bracket_argument.parse("{}"),
                Ok(Value::Argument(""))
            );

            sim_assert_eq!(
                text_including_escaped_brackets.parse(" hello {{ world }}"),
                Ok(" hello { world }".to_string())
            );

            sim_assert_eq!(
                parse_format_arguments("this }} {{ is a {test}"),
                Ok(vec![
                    Value::String("this } { is a ".to_string()),
                    Value::Argument("test"),
                ])
            );

            sim_assert_eq!(
                parse_format_arguments("this }} {{ is a {test} for parsing {arguments}"),
                Ok(vec![
                    Value::String("this } { is a ".to_string()),
                    Value::Argument("test"),
                    Value::String(" for parsing ".to_string()),
                    Value::Argument("arguments"),
                ])
            );
        }
    }
}

/// A parsed Python-style format string.
///
/// Stores literal and placeholder segments and can be formatted using a map of values.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PythonFormatString(pub Vec<Value>);

impl std::fmt::Display for PythonFormatString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for value in &self.0 {
            write!(f, "{value}")?;
        }
        Ok(())
    }
}

impl FromIterator<Value> for PythonFormatString {
    fn from_iter<T: IntoIterator<Item = Value>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for PythonFormatString {
    type Item = Value;
    type IntoIter = <Vec<Value> as IntoIterator>::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PythonFormatString {
    type Item = &'a Value;
    type IntoIter = std::slice::Iter<'a, Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl AsRef<Vec<Value>> for PythonFormatString {
    fn as_ref(&self) -> &Vec<Value> {
        &self.0
    }
}

impl std::str::FromStr for PythonFormatString {
    type Err = parser::ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Errors that can occur when a format string is rendered.
#[derive(thiserror::Error, Debug, PartialEq, Eq, PartialOrd, Hash)]
pub enum FormatError {
    /// A placeholder has no value.
    #[error("missing argument {0:?}")]
    MissingArgument(String),
    /// A placeholder such as `{now:%Q}` has a date format that is not valid.
    #[error("invalid date format in {0:?}")]
    InvalidDateFormat(String),
    /// A placeholder such as `{month:x}` has a format other than a zero-padded number.
    #[error("invalid number format in {0:?}, expected one such as `:02d`")]
    InvalidNumberFormat(String),
}

/// Returns the width in a Python number format such as `02d` or `02`, which pads a number with zeros.
fn zero_padded_width(format: &str) -> Option<usize> {
    let digits = format.strip_suffix('d').unwrap_or(format);
    let width = digits.strip_prefix('0')?;
    let is_number = width.bytes().all(|byte| byte.is_ascii_digit());
    let width: u8 = width.parse().ok().filter(|_| is_number)?;
    Some(width.into())
}

impl PythonFormatString {
    /// Parse a Python-style format string.
    ///
    /// # Errors
    ///
    /// Returns [`parser::ParseError`] if `value` contains invalid format-string syntax.
    pub fn parse(value: &str) -> Result<Self, parser::ParseError> {
        let arguments = parser::parse_format_arguments(value)?;
        Ok(Self(arguments.into_iter().map(Into::into).collect()))
    }

    /// Format this string with the given `values`.
    ///
    /// If `strict` is `true`, missing placeholders result in an error.
    ///
    /// # Errors
    ///
    /// Returns [`FormatError::MissingArgument`] when `strict` is `true` and a placeholder has no
    /// corresponding value, and [`FormatError::InvalidDateFormat`] or
    /// [`FormatError::InvalidNumberFormat`] when a value cannot be rendered in the format given.
    pub fn format<K, V>(&self, values: &HashMap<K, V>, strict: bool) -> Result<String, FormatError>
    where
        K: std::borrow::Borrow<str>,
        K: std::hash::Hash + Eq,
        V: AsRef<str>,
    {
        self.format_with(values, strict, ToString::to_string)
    }

    /// Format this string like [`Self::format`], and escape what each placeholder stands for.
    pub(crate) fn format_with<K, V>(
        &self,
        values: &HashMap<K, V>,
        strict: bool,
        escape: impl Fn(&str) -> String,
    ) -> Result<String, FormatError>
    where
        K: std::borrow::Borrow<str>,
        K: std::hash::Hash + Eq,
        V: AsRef<str>,
    {
        let mut formatted = String::new();
        for value in &self.0 {
            match value.resolve(values) {
                Err(FormatError::MissingArgument(_)) if !strict => {}
                text if value.is_argument() => formatted.push_str(&escape(&text?)),
                text => formatted.push_str(&text?),
            }
        }
        Ok(formatted)
    }

    /// Iterate over all placeholder argument names in this format string.
    pub fn named_arguments(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter_map(Value::as_argument)
    }

    /// Iterate over the parsed [`Value`] segments.
    pub fn iter(&self) -> std::slice::Iter<'_, Value> {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::{FormatError, PythonFormatString, Value};
    use color_eyre::eyre;
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::collections::HashMap;

    #[test]
    fn parse_f_string_simple() -> eyre::Result<()> {
        crate::tests::init();
        let fstring = PythonFormatString::parse("this is a formatted {value}!")?;
        sim_assert_eq!(
            fstring.as_ref().as_slice(),
            [
                Value::String("this is a formatted ".to_string()),
                Value::Argument("value".to_string()),
                Value::String("!".to_string()),
            ]
        );

        let strict = true;
        sim_assert_eq!(
            fstring
                .format(
                    &[("value", "text"), ("other", "not used")]
                        .into_iter()
                        .collect::<HashMap<&str, &str>>(),
                    strict
                )
                .as_deref(),
            Ok("this is a formatted text!")
        );
        Ok(())
    }

    /// A number is padded with zeros to the width given, and no other format is accepted.
    #[test]
    fn number_formats() -> eyre::Result<()> {
        let values = [
            ("month", "5"),
            ("padded", "0005"),
            ("offset", "-5"),
            ("label", "rc"),
        ];
        let values: HashMap<&str, &str> = values.into();
        let invalid = |argument: &str| Err(FormatError::InvalidNumberFormat(argument.to_string()));
        for (template, expected) in [
            ("{month:02d}", Ok("05")),
            ("{month:010d}", Ok("0000000005")),
            ("{month:02}", Ok("05")),
            ("{month:}", Ok("5")),
            ("{padded:02d}", Ok("05")),
            ("{offset:03d}", Ok("-05")),
            ("{label:02d}", Ok("rc")),
            ("{month:x}", invalid("month:x")),
            ("{month:2d}", invalid("month:2d")),
            ("{month:0+2d}", invalid("month:0+2d")),
            ("{month:099999d}", invalid("month:099999d")),
            (
                "{year:04d}",
                Err(FormatError::MissingArgument("year".to_string())),
            ),
        ] {
            let formatted = PythonFormatString::parse(template)?.format(&values, true);
            sim_assert_eq!(formatted, expected.map(ToString::to_string), "{template}");
        }
        Ok(())
    }

    #[test]
    fn parse_f_string_iter() -> eyre::Result<()> {
        crate::tests::init();
        let fstring = PythonFormatString::parse("this is a formatted {value}!")?;
        sim_assert_eq!(
            fstring.iter().collect::<Vec<_>>(),
            vec![
                &Value::String("this is a formatted ".to_string()),
                &Value::Argument("value".to_string()),
                &Value::String("!".to_string()),
            ]
        );
        Ok(())
    }

    #[test]
    fn parse_f_string_with_dollar_sign_argument() -> eyre::Result<()> {
        crate::tests::init();
        let fstring = PythonFormatString::parse("this is a formatted {$value1}, and {another1}!")?;
        sim_assert_eq!(
            fstring.as_ref().as_slice(),
            [
                Value::String("this is a formatted ".to_string()),
                Value::Argument("$value1".to_string()),
                Value::String(", and ".to_string()),
                Value::Argument("another1".to_string()),
                Value::String("!".to_string()),
            ]
        );

        let strict = true;
        sim_assert_eq!(
            fstring
                .format(
                    &[
                        ("$value1", "text"),
                        ("another1", "more"),
                        ("other", "unused")
                    ]
                    .into_iter()
                    .collect::<HashMap<&str, &str>>(),
                    strict
                )
                .as_deref(),
            Ok("this is a formatted text, and more!")
        );
        Ok(())
    }

    #[test]
    fn parse_f_string_with_missing_argument() -> eyre::Result<()> {
        crate::tests::init();
        let fstring = PythonFormatString::parse("this is a formatted {$value1}, and {another1}!")?;
        sim_assert_eq!(
            fstring.as_ref().as_slice(),
            [
                Value::String("this is a formatted ".to_string()),
                Value::Argument("$value1".to_string()),
                Value::String(", and ".to_string()),
                Value::Argument("another1".to_string()),
                Value::String("!".to_string()),
            ]
        );

        let strict = false;
        sim_assert_eq!(
            fstring
                .format(
                    &[
                        // ("$value1", "text"), // missing
                        ("another1", "more"),
                        ("other", "unused")
                    ]
                    .into_iter()
                    .collect::<HashMap<&str, &str>>(),
                    strict
                )
                .as_deref(),
            Ok("this is a formatted , and more!")
        );
        Ok(())
    }

    #[test]
    fn parse_f_string_with_missing_argument_strict() -> eyre::Result<()> {
        crate::tests::init();
        let fstring = PythonFormatString::parse("this is a formatted {$value1}, and {another1}!")?;
        sim_assert_eq!(
            fstring.as_ref().as_slice(),
            [
                Value::String("this is a formatted ".to_string()),
                Value::Argument("$value1".to_string()),
                Value::String(", and ".to_string()),
                Value::Argument("another1".to_string()),
                Value::String("!".to_string()),
            ]
        );

        let strict = true;
        sim_assert_eq!(
            fstring.format(
                &[
                    // ("$value1", "text"), // missing
                    ("another1", "more"),
                    ("other", "unused")
                ]
                .into_iter()
                .collect::<HashMap<&str, &str>>(),
                strict
            ),
            Err(super::FormatError::MissingArgument("$value1".to_string())),
        );
        Ok(())
    }

    #[test]
    fn f_string_display() -> eyre::Result<()> {
        crate::tests::init();
        let raw_fstring = "this is a formatted {$value1}, and {another1}!";
        let fstring = PythonFormatString::parse(raw_fstring)?;
        sim_assert_eq!(&fstring.to_string(), raw_fstring);
        Ok(())
    }
}
