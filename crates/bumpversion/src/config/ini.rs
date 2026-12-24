use crate::{
    config::{
        self, FileConfig, GlobalConfig, InputFile, RegexTemplate, VersionComponentSpec,
        pyproject_toml::ValueKind,
    },
    diagnostics::{FileId, Span},
    f_string::{self, PythonFormatString},
    files,
};
use codespan_reporting::diagnostic::{Diagnostic, Label};
use serde_ini_spanned as ini;
use std::collections::HashMap;
use std::path::PathBuf;

/// Errors that can occur while parsing INI-based configuration.
#[derive(thiserror::Error, Debug)]
pub enum ParseError {
    /// A required key is missing from a section.
    #[error("{message}")]
    MissingKey {
        /// The missing key name.
        key: String,
        /// Human-friendly error message.
        message: String,
        /// Source span of the relevant config section.
        span: Span,
    },
    /// A value had an unexpected type.
    #[error("{message}")]
    UnexpectedType {
        /// Human-friendly error message.
        message: String,
        /// Expected TOML/INI value kinds.
        expected: Vec<ValueKind>,
        /// Source span of the offending value.
        span: Span,
    },
    /// A value could not be parsed as a Python-style format string.
    #[error("{message}")]
    InvalidFormatString {
        /// Underlying parse error.
        #[source]
        source: f_string::ParseError,
        /// Human-friendly error message.
        message: String,
        /// Source span of the offending value.
        span: Span,
    },
    /// A regex string could not be compiled.
    #[error("{message}")]
    InvalidRegex {
        /// Underlying regex compilation error.
        #[source]
        source: regex::Error,
        /// Human-friendly error message.
        message: String,
        /// Source span of the offending value.
        span: Span,
    },
    /// The name of a bumpversion section is misspelled.
    #[error("unknown config section `{name}`")]
    UnknownSection {
        /// The name of the section.
        name: String,
        /// Source span of the section.
        span: Span,
    },
    /// INI deserialization error.
    #[error(transparent)]
    Ini {
        /// Underlying INI parse error.
        source: ini::Error,
    },
}

mod diagnostics {
    use crate::config::pyproject_toml::ValueKind;
    use crate::diagnostics::ToDiagnostics;
    use codespan_reporting::diagnostic::{Diagnostic, Label};

    impl ToDiagnostics for super::ParseError {
        fn to_diagnostics<F: Copy + PartialEq>(&self, file_id: F) -> Vec<Diagnostic<F>> {
            match self {
                Self::InvalidRegex {
                    source,
                    message,
                    span,
                    ..
                } => vec![
                    Diagnostic::error()
                        .with_message("invalid regular expression".to_string())
                        .with_labels(vec![
                            Label::primary(file_id, span.clone()).with_message(source.to_string()),
                            Label::secondary(file_id, span.clone()).with_message(message),
                        ]),
                ],
                Self::InvalidFormatString {
                    source,
                    message,
                    span,
                    ..
                } => vec![
                    Diagnostic::error()
                        .with_message("invalid format string".to_string())
                        .with_labels(vec![
                            Label::primary(file_id, span.clone()).with_message(source.to_string()),
                            Label::secondary(file_id, span.clone()).with_message(message),
                        ]),
                ],
                Self::MissingKey {
                    message, key, span, ..
                } => vec![
                    Diagnostic::error()
                        .with_message(format!("missing required key `{key}`"))
                        .with_labels(vec![
                            Label::secondary(file_id, span.clone()).with_message(message),
                        ]),
                ],
                Self::UnexpectedType {
                    expected,
                    // found,
                    span,
                    ..
                } => {
                    let expected = expected
                        .iter()
                        .map(|ty| format!("`{ty:?}`"))
                        .collect::<Vec<_>>()
                        .join(", or ");
                    let note = indoc::formatdoc! {"
                        expected type {expected}
                           found type `{found:?}`
                        ",
                        found = ValueKind::String,
                    };
                    let diagnostic = Diagnostic::error()
                        .with_message(self.to_string())
                        .with_labels(vec![
                            Label::primary(file_id, span.clone())
                                .with_message(format!("expected {expected}")),
                        ])
                        .with_notes(vec![note]);
                    vec![diagnostic]
                }
                Self::UnknownSection { span, .. } => vec![
                    Diagnostic::error()
                        .with_message(self.to_string())
                        .with_labels(vec![Label::primary(file_id, span.clone()).with_message(
                            "expected `bumpversion`, `bumpversion:file:<path>`, \
                             `bumpversion:glob:<pattern>` or `bumpversion:part:<name>`",
                        )]),
                ],
                Self::Ini { source } => source.to_diagnostics(file_id),
            }
        }
    }
}

/// Parse a boolean from an INI value.
///
/// # Errors
///
/// Returns [`ParseError::UnexpectedType`] if the value is not `true` or `false`.
#[inline]
pub fn as_bool(value: &ini::Spanned<String>) -> Result<bool, ParseError> {
    match value.as_ref().trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(ParseError::UnexpectedType {
            message: "expected a boolean".to_string(),
            expected: vec![ValueKind::String],
            span: value.span.clone(),
        }),
    }
}

/// Parse a [`PythonFormatString`] from an INI value.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormatString`] if the value is not a valid format string.
#[inline]
pub fn as_format_string(value: ini::Spanned<String>) -> Result<PythonFormatString, ParseError> {
    let ini::Spanned { inner, span } = value;
    PythonFormatString::parse(&inner).map_err(|source| ParseError::InvalidFormatString {
        source,
        message: "invalid format string".to_string(),
        span,
    })
}

/// Parse a compiled regex from an INI value.
///
/// # Errors
///
/// Returns [`ParseError::InvalidRegex`] if the value is not a valid regular expression.
#[inline]
pub fn as_regex(value: ini::Spanned<String>) -> Result<config::Regex, ParseError> {
    let ini::Spanned { inner, span } = value;
    // let inner = inner.replace("\\\\", "\\");
    // let inner = f_string::parser::escape_double_curly_braces(&inner).unwrap_or(inner);
    regex::Regex::new(&inner)
        .map(Into::into)
        .map_err(|source| ParseError::InvalidRegex {
            source,
            message: format!("invalid regular expression: {inner:?}"),
            span,
        })
}

/// Parse a list of strings from an INI value while preserving the input span.
///
/// # Errors
///
/// Returns [`ParseError::UnexpectedType`] if the value has no list delimiter and a single value is
/// not allowed.
#[inline]
pub fn as_spanned_string_array(
    value: ini::Spanned<String>,
    allow_single_value: bool,
) -> Result<Vec<ini::Spanned<String>>, ParseError> {
    let ini::Spanned { inner, span } = value;
    // TODO(roman): how to keep spans here?
    if inner.contains('\n') {
        Ok(inner
            .trim()
            .lines()
            .map(ToString::to_string)
            .map(|inner| ini::Spanned::new(span.clone(), inner))
            .collect())
    } else if inner.contains(',') {
        Ok(inner
            .trim()
            .split(',')
            .map(ToString::to_string)
            .map(|inner| ini::Spanned::new(span.clone(), inner))
            .collect())
    } else if allow_single_value {
        Ok(vec![ini::Spanned::new(span, inner)])
    } else {
        Err(ParseError::UnexpectedType {
            message: "expected a list".to_string(),
            expected: vec![ValueKind::Array],
            span,
        })
    }
}

/// Parse a list of strings from an INI value.
///
/// # Errors
///
/// Returns [`ParseError::UnexpectedType`] if the value has no list delimiter and a single value is
/// not allowed.
#[inline]
pub fn as_string_array(
    value: ini::Spanned<String>,
    allow_single_value: bool,
) -> Result<Vec<String>, ParseError> {
    let ini::Spanned { inner, span } = value;
    if inner.contains('\n') {
        Ok(inner.trim().lines().map(ToString::to_string).collect())
    } else if inner.contains(',') {
        Ok(inner.trim().split(',').map(ToString::to_string).collect())
    } else if allow_single_value {
        Ok(vec![inner])
    } else {
        Err(ParseError::UnexpectedType {
            message: "expected a list".to_string(),
            expected: vec![ValueKind::Array],
            span,
        })
    }
}

/// Treat the string literal `None` as absence.
#[inline]
#[must_use]
pub fn as_optional(value: ini::Spanned<String>) -> Option<ini::Spanned<String>> {
    if value.as_ref() == "None" {
        None
    } else {
        Some(value)
    }
}

pub(crate) fn parse_part_config(
    mut value: ini::SectionProxyMut<'_>,
) -> Result<VersionComponentSpec, ParseError> {
    let independent = value
        .remove_option("independent")
        .as_ref()
        .map(as_bool)
        .transpose()?;

    let optional_value = value
        .remove_option("optional_value")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);
    let values = value
        .remove_option("values")
        .map(|value| as_string_array(value, false))
        .transpose()?
        .unwrap_or_default();

    let first_value = value
        .remove_option("first_value")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);
    let always_increment = value
        .remove_option("always_increment")
        .as_ref()
        .map(as_bool)
        .transpose()?
        .unwrap_or_default();
    let calver_format = value
        .remove_option("calver_format")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);
    let depends_on = value
        .remove_option("depends_on")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);

    Ok(VersionComponentSpec {
        independent,
        optional_value,
        values,
        first_value,
        always_increment,
        calver_format,
        depends_on,
    })
}

fn parse_search_pattern(
    value: &mut ini::SectionProxyMut<'_>,
    is_regex: Option<bool>,
) -> Result<(Option<bool>, Option<RegexTemplate>), ParseError> {
    let search_is_regex_compat = value
        .remove_option("regex")
        .and_then(as_optional)
        .as_ref()
        .map(as_bool)
        .transpose()?
        .or(is_regex);
    let search = value
        .remove_option("search")
        .and_then(as_optional)
        .map(|search| {
            if search_is_regex_compat == Some(true) {
                let format_string = as_format_string(search)?;
                Ok(RegexTemplate::Regex(format_string))
            } else {
                let format_string = as_format_string(search)?;
                Ok(RegexTemplate::Escaped(format_string))
            }
        })
        .transpose()?;
    Ok((search_is_regex_compat, search))
}

fn remove_optional_bool(
    value: &mut ini::SectionProxyMut<'_>,
    key: &str,
) -> Result<Option<bool>, ParseError> {
    value
        .remove_option(key)
        .and_then(as_optional)
        .as_ref()
        .map(as_bool)
        .transpose()
}

fn remove_optional_string_array(
    value: &mut ini::SectionProxyMut<'_>,
    key: &str,
) -> Result<Option<Vec<String>>, ParseError> {
    value
        .remove_option(key)
        .and_then(as_optional)
        .map(|value| as_string_array(value, true))
        .transpose()
}

fn remove_optional_path_array(
    value: &mut ini::SectionProxyMut<'_>,
    key: &str,
) -> Result<Option<Vec<PathBuf>>, ParseError> {
    Ok(remove_optional_string_array(value, key)?
        .map(|values| values.into_iter().map(PathBuf::from).collect()))
}

/// The `[bumpversion]` section of an INI document.
struct GlobalSection {
    config: GlobalConfig,
    search_is_regex_compat: Option<bool>,
    /// Where the document has the value of `config.current_version`.
    current_version_span: Option<Span>,
}

fn parse_global_config(mut value: ini::SectionProxyMut<'_>) -> Result<GlobalSection, ParseError> {
    let current_version = value.remove_option("current_version").and_then(as_optional);
    let current_version_span = current_version.as_ref().map(|version| version.span.clone());
    let current_version = current_version.map(ini::Spanned::into_inner);

    let (search_is_regex_compat, search) = parse_search_pattern(&mut value, None)?;

    let allow_dirty = remove_optional_bool(&mut value, "allow_dirty")?;
    let parse_version_pattern = value.remove_option("parse").map(as_regex).transpose()?;

    let serialize_version_patterns = value
        .remove_option("serialize")
        .and_then(as_optional)
        .map(|value| as_spanned_string_array(value, true))
        .transpose()?
        .map(|patterns| {
            patterns
                .into_iter()
                .map(as_format_string)
                .collect::<Result<_, _>>()
        })
        .transpose()?;

    let replace = value
        .remove_option("replace")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);

    let no_configured_files = remove_optional_bool(&mut value, "no_configured_files")?;
    let ignore_missing_files = remove_optional_bool(&mut value, "ignore_missing_files")?;
    let ignore_missing_version = remove_optional_bool(&mut value, "ignore_missing_version")?;
    let dry_run = remove_optional_bool(&mut value, "dry_run")?;
    let commit = remove_optional_bool(&mut value, "commit")?;
    let commit_all = remove_optional_bool(&mut value, "commit_all")?;
    let tag = remove_optional_bool(&mut value, "tag")?;
    let sign_tags = value
        .remove_option("sign_tag")
        .or(value.remove_option("sign_tags"))
        .and_then(as_optional)
        .as_ref()
        .map(as_bool)
        .transpose()?;
    let tag_name = value
        .remove_option("tag_name")
        .and_then(as_optional)
        .map(as_format_string)
        .transpose()?;
    let tag_message = value
        .remove_option("tag_message")
        .and_then(as_optional)
        .map(as_format_string)
        .transpose()?;
    let commit_message = value
        .remove_option("commit_message")
        .and_then(as_optional)
        .or(value.remove_option("message"))
        .map(as_format_string)
        .transpose()?;
    let commit_args = value
        .remove_option("commit_args")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);

    // extra stuff
    let setup_hooks = remove_optional_string_array(&mut value, "setup_hooks")?;
    let pre_commit_hooks = remove_optional_string_array(&mut value, "pre_commit_hooks")?;
    let post_commit_hooks = remove_optional_string_array(&mut value, "post_commit_hooks")?;
    let included_paths = remove_optional_path_array(&mut value, "included_paths")?;
    let excluded_paths = remove_optional_path_array(&mut value, "excluded_paths")?;
    let additional_files = remove_optional_path_array(&mut value, "additional_files")?;

    Ok(GlobalSection {
        search_is_regex_compat,
        current_version_span,
        config: GlobalConfig {
            allow_dirty,
            current_version,
            parse_version_pattern,
            serialize_version_patterns,
            search,
            replace,
            no_configured_files,
            ignore_missing_files,
            ignore_missing_version,
            dry_run,
            commit,
            commit_all,
            tag,
            sign_tags,
            tag_name,
            tag_message,
            commit_message,
            commit_args,
            // extra stuff
            setup_hooks,
            pre_commit_hooks,
            post_commit_hooks,
            included_paths,
            excluded_paths,
            additional_files,
        },
    })
}

pub(crate) fn parse_file_config(
    mut value: ini::SectionProxyMut<'_>,
    search_is_regex_compat: Option<bool>,
) -> Result<FileConfig, ParseError> {
    let (_, search) = parse_search_pattern(&mut value, search_is_regex_compat)?;
    let parse_version_pattern = value.remove_option("parse").map(as_regex).transpose()?;
    let serialize_version_patterns = value
        .remove_option("serialize")
        .and_then(as_optional)
        .map(|value| as_spanned_string_array(value, true))
        .transpose()?
        .map(|patterns| {
            patterns
                .into_iter()
                .map(as_format_string)
                .collect::<Result<_, _>>()
        })
        .transpose()?;

    let replace = value
        .remove_option("replace")
        .and_then(as_optional)
        .map(ini::Spanned::into_inner);

    let ignore_missing_file = value
        .remove_option("ignore_missing_files")
        .or(value.remove_option("ignore_missing_file"))
        .and_then(as_optional)
        .as_ref()
        .map(as_bool)
        .transpose()?;
    let ignore_missing_version = value
        .remove_option("ignore_missing_version")
        .and_then(as_optional)
        .as_ref()
        .map(as_bool)
        .transpose()?;

    Ok(FileConfig {
        parse_version_pattern,
        serialize_version_patterns,
        search,
        replace,
        ignore_missing_file,
        ignore_missing_version,
    })
}

/// The name of the section that holds the global configuration, and the first part of the name of
/// every other section of bumpversion.
const GLOBAL_SECTION: &str = "bumpversion";

enum Section<'a> {
    Global,
    File { path: &'a str },
    Glob { pattern: &'a str },
    Part { name: &'a str },
}

impl<'a> Section<'a> {
    /// Reads the name of a section, which is `None` unless it is spelled as one of bumpversion's.
    fn parse(name: &'a str) -> Option<Self> {
        let parts = name.split(':').map(str::trim).collect::<Vec<_>>();
        match parts[..] {
            [GLOBAL_SECTION] => Some(Self::Global),
            // bump-my-version accepts any text after the kind, such as `file (label)`.
            [GLOBAL_SECTION, kind, value] if !value.is_empty() => {
                if kind.starts_with("file") {
                    Some(Self::File { path: value })
                } else if kind.starts_with("glob") {
                    Some(Self::Glob { pattern: value })
                } else if kind.starts_with("part") {
                    Some(Self::Part { name: value })
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// Whether the first part of a section name is `bumpversion`, give or take its case and one typing
/// mistake.
///
/// A typing mistake is a wrong, missing or extra character, or two neighboring ones swapped.
/// Any other section belongs to another tool.
fn is_meant_for_bumpversion(name: &str) -> bool {
    let (first, _) = name.split_once(':').unwrap_or((name, ""));
    strsim::osa_distance(&first.trim().to_lowercase(), GLOBAL_SECTION) <= 1
}

/// The bumpversion configuration of an INI document.
struct Document {
    config: config::Config,
    /// Where the document has the value of `config.global.current_version`.
    current_version_span: Option<Span>,
}

impl Document {
    /// Reads the bumpversion configuration of an INI document, which is `None` if it has none.
    ///
    /// The sections of other tools are skipped, with a warning unless `allow_other_sections` is set.
    ///
    /// Every read of an INI configuration goes through here, [`replace_version`] included, so the
    /// `current_version` that a bump rewrites is the one that it reads.
    fn parse(
        text: &str,
        file_id: FileId,
        allow_other_sections: bool,
        diagnostics: &mut Vec<Diagnostic<FileId>>,
    ) -> Result<Option<Self>, ParseError> {
        let mut config = ini::from_str(text, ini::Options::default(), file_id, diagnostics)
            .map_err(|source| ParseError::Ini { source })?;

        if !allow_other_sections {
            for (key, _) in config.defaults() {
                let diagnostic = Diagnostic::warning()
                    .with_message("global config values have no effect")
                    .with_labels(vec![
                        Label::primary(file_id, key.span.clone())
                            .with_message("this configuration will be ignored"),
                    ]);
                diagnostics.push(diagnostic);
            }
        }

        let mut out = config::Config::default();
        let mut found = false;
        let mut search_is_regex_compat = None;
        let mut current_version_span = None;

        let section_names = config.section_names().cloned().collect::<Vec<_>>();
        for section_name in section_names {
            let Some(section) = config.section_mut(&section_name) else {
                continue;
            };
            match Section::parse(&section_name) {
                Some(Section::Global) => {
                    GlobalSection {
                        config: out.global,
                        search_is_regex_compat,
                        current_version_span,
                    } = parse_global_config(section)?;
                }
                Some(Section::File { path }) => {
                    let config = parse_file_config(section, search_is_regex_compat)?;
                    out.files.push((InputFile::Path(path.into()), config));
                }
                Some(Section::Glob { pattern }) => {
                    let config = parse_file_config(section, search_is_regex_compat)?;
                    out.files.push((InputFile::glob(pattern), config));
                }
                Some(Section::Part { name }) => {
                    let config = parse_part_config(section)?;
                    out.components.insert(name.into(), config);
                }
                None if is_meant_for_bumpversion(&section_name) => {
                    return Err(ParseError::UnknownSection {
                        name: section_name.to_string(),
                        span: section.span().clone(),
                    });
                }
                None => {
                    if !allow_other_sections {
                        let diagnostic = Diagnostic::warning()
                            .with_message(format!("unexpected section `{section_name}`"))
                            .with_labels(vec![
                                Label::primary(file_id, section.span().clone())
                                    .with_message("sections of other tools are ignored"),
                            ]);
                        diagnostics.push(diagnostic);
                    }
                    continue;
                }
            }
            found = true;
        }

        Ok(found.then_some(Self {
            config: out,
            current_version_span,
        }))
    }
}

impl config::Config {
    /// Parse bumpversion configuration from an INI string.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the INI document, a section or a configuration value is invalid.
    pub fn from_ini(
        config: &str,
        file_id: FileId,
        diagnostics: &mut Vec<Diagnostic<FileId>>,
    ) -> Result<Option<Self>, ParseError> {
        let allow_other_sections = false;
        let document = Document::parse(config, file_id, allow_other_sections, diagnostics)?;
        Ok(document.map(|document| document.config))
    }

    /// Parse bumpversion configuration from a `setup.cfg` INI string.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the INI document, a bumpversion section or a configuration value
    /// is invalid.
    pub fn from_setup_cfg_ini(
        config: &str,
        file_id: FileId,
        diagnostics: &mut Vec<Diagnostic<FileId>>,
    ) -> Result<Option<Self>, ParseError> {
        let allow_other_sections = true;
        let document = Document::parse(config, file_id, allow_other_sections, diagnostics)?;
        Ok(document.map(|document| document.config))
    }
}

/// Updates `current_version` in the pending content of an INI configuration file.
///
/// The content is read like the configuration, and the global search sees only the line that
/// `current_version` is read from, without its line ending.
/// Every other line stays, such as one with the same version.
///
/// Crate-internal, matching [`super::toml::replace_version`]: both are driven by
/// the bump itself rather than called directly.
///
/// # Errors
///
/// Returns [`files::ReplaceVersionError`] if the search or replace template cannot be rendered, or
/// if the pending content is no valid configuration.
pub(crate) fn replace_version<K, V>(
    modification: &mut files::Modification,
    config: &config::FinalizedConfig,
    ctx: &HashMap<K, V>,
) -> Result<(), files::ReplaceVersionError>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
    V: AsRef<str> + std::fmt::Debug,
{
    let search_pattern = &config.global.search;
    let search_regex = search_pattern.format(ctx, true)?;
    let replace_pattern = &config.global.replace;
    let replacement = PythonFormatString::parse(replace_pattern)?.format(ctx, true)?;

    let text = &modification.after;
    // The diagnostics of this file were reported when the configuration was read.
    let allow_other_sections = true;
    let document = Document::parse(text, 0, allow_other_sections, &mut vec![])
        .map_err(files::ReplaceVersionError::Ini)?;
    let Some(value_span) = document.and_then(|document| document.current_version_span) else {
        tracing::info!("the config file sets no current_version");
        return Ok(());
    };

    // The line on which the value starts, without its ending
    let outside_of_text = || files::ReplaceVersionError::IniSpan {
        span: value_span.clone(),
    };
    let line_ending = ['\n', '\r'];
    let before_value = text.get(..value_span.start).ok_or_else(outside_of_text)?;
    let from_value = text.get(value_span.start..).ok_or_else(outside_of_text)?;
    let line_start = before_value.rfind(line_ending).map_or(0, |end| end + 1);
    let line_length = from_value.find(line_ending).unwrap_or(from_value.len());
    let line_span = line_start..value_span.start + line_length;
    let line = text.get(line_span.clone()).ok_or_else(outside_of_text)?;

    if !search_regex.is_match(line) {
        // A change to the config as one of the configured files can have replaced the version.
        let value = text.get(value_span.clone()).ok_or_else(outside_of_text)?;
        if ctx.get("new_version").map(AsRef::as_ref) != Some(value) {
            tracing::warn!(
                "current_version stays {value:?} in the config file, because the search {} does \
                 not match it",
                search_regex.as_str(),
            );
        }
        return Ok(());
    }

    let updated = search_regex.replace(line, &replacement).into_owned();
    modification.after.replace_range(line_span, &updated);
    modification.replacements.push(files::Replacement {
        search_pattern: search_pattern.to_string(),
        search: search_regex.as_str().to_string(),
        replace_pattern: replace_pattern.clone(),
        replace: replacement,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        config::{
            Config, FileConfig, GlobalConfig, InputFile, RegexTemplate, VersionComponentSpec,
        },
        diagnostics::{BufferedPrinter, ToDiagnostics},
        f_string::{PythonFormatString, Value},
        files::Modification,
    };
    use codespan_reporting::diagnostic::Diagnostic;
    use color_eyre::eyre;
    use std::collections::HashMap;

    type ParseIniResult = (
        Result<Option<Config>, super::ParseError>,
        usize,
        Vec<Diagnostic<usize>>,
    );

    fn parse_ini(config: &str, printer: &BufferedPrinter) -> eyre::Result<ParseIniResult> {
        let mut diagnostics = vec![];
        let file_id = printer.add_source_file("bumpversion.cfg".to_string(), config.to_string());
        let config = Config::from_ini(config, file_id, &mut diagnostics);
        if let Err(ref err) = config {
            diagnostics.extend(err.to_diagnostics(file_id));
        }
        for diagnostic in &diagnostics {
            printer.emit(diagnostic).map_err(eyre::Error::from)?;
        }
        printer.print().map_err(eyre::Error::from)?;
        Ok((config, file_id, diagnostics))
    }

    #[test]
    fn parse_cfg_ini_simple() -> eyre::Result<()> {
        crate::tests::init();

        let bumpversion_cfg = indoc::indoc! {r"
            [bumpversion:file:coolapp/__init__.py]

            [bumpversion:file(version heading):CHANGELOG.md]
            search = Unreleased

            [bumpversion:file(previous version):CHANGELOG.md]
            search = {current_version}...HEAD
            replace = {current_version}...{new_version}
        "};

        let config = parse_ini(bumpversion_cfg, &BufferedPrinter::default())?.0?;

        let expected = Config {
            global: GlobalConfig::empty(),
            files: vec![
                (
                    InputFile::Path("coolapp/__init__.py".into()),
                    FileConfig::empty(),
                ),
                (
                    InputFile::Path("CHANGELOG.md".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            [Value::String("Unreleased".to_string())]
                                .into_iter()
                                .collect(),
                        )),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("CHANGELOG.md".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            [
                                Value::Argument("current_version".to_string()),
                                Value::String("...HEAD".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        )),
                        replace: Some("{current_version}...{new_version}".to_string()),
                        ..FileConfig::empty()
                    },
                ),
            ],
            components: [].into_iter().collect(),
        };
        similar_asserts::assert_eq!(config, Some(expected));
        Ok(())
    }

    #[test]
    fn parse_python_setup_cfg_ini() -> eyre::Result<()> {
        crate::tests::init();

        // note: in ini files, there are fewer conventions compared to TOML
        // for example, we can write 0.1.8 without quotes, just as treat "True" as boolean true
        let setup_cfg_ini = indoc::indoc! {r#"
            [bumpversion]
            current_version = 0.1.8
            commit = True
            tag = True
            message = DO NOT BUMP VERSIONS WITH THIS FILE

            [bumpversion:glob:*.txt]
            [bumpversion:glob:**/*.txt]

            [bumpversion:file:setup.py]
            search = version = "{current_version}"
            replace = version = "{new_version}"

            [bumpversion:file:favico/__init__.py]
            search = __version__ = "{current_version}"
            replace = __version__ = "{new_version}"

            [bumpversion:file_with_dotted_version:file1]
            search = dots: {current_version}
            replace = dots: {new_version}

            [bumpversion:file_with_dotted_version:file2]
            search = dashes: {current_version}
            replace = dashes: {new_version}
            parse = (?P<major>\d+)-(?P<minor>\d+)-(?P<patch>\d+)
            serialize = {major}-{minor}-{patch}

            [bdist_wheel]
            universal = 1

            [metadata]
            description-file = README.rst

            [flake8]
            exclude = docs
            ignore = E203, E266, E501, W503
            max-line-length = 88
            max-complexity = 18
            select = B,C,E,F,W,T4
        "#};

        let config = parse_ini(setup_cfg_ini, &BufferedPrinter::default())?.0?;

        let expected = Config {
            global: GlobalConfig {
                current_version: Some("0.1.8".to_string()),
                commit: Some(true),
                tag: Some(true),
                commit_message: Some(PythonFormatString(vec![Value::String(
                    "DO NOT BUMP VERSIONS WITH THIS FILE".to_string(),
                )])),
                ..GlobalConfig::empty()
            },
            files: vec![
                (InputFile::glob("*.txt"), FileConfig::empty()),
                (InputFile::glob("**/*.txt"), FileConfig::empty()),
                (
                    InputFile::Path("setup.py".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            [
                                Value::String(r#"version = ""#.to_string()),
                                Value::Argument("current_version".to_string()),
                                Value::String(r#"""#.to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        )),
                        replace: Some(r#"version = "{new_version}""#.to_string()),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("favico/__init__.py".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            vec![
                                Value::String(r#"__version__ = ""#.to_string()),
                                Value::Argument("current_version".to_string()),
                                Value::String(r#"""#.to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        )),
                        replace: Some(r#"__version__ = "{new_version}""#.to_string()),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("file1".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            [
                                Value::String("dots: ".to_string()),
                                Value::Argument("current_version".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        )),
                        replace: Some("dots: {new_version}".to_string()),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("file2".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            [
                                Value::String("dashes: ".to_string()),
                                Value::Argument("current_version".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        )),
                        replace: Some("dashes: {new_version}".to_string()),
                        parse_version_pattern: Some(
                            regex::Regex::new(r"(?P<major>\d+)-(?P<minor>\d+)-(?P<patch>\d+)")?
                                .into(),
                        ),
                        serialize_version_patterns: Some(vec![
                            [
                                Value::Argument("major".to_string()),
                                Value::String("-".to_string()),
                                Value::Argument("minor".to_string()),
                                Value::String("-".to_string()),
                                Value::Argument("patch".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        ]),
                        ..FileConfig::empty()
                    },
                ),
            ],
            components: [].into_iter().collect(),
        };
        similar_asserts::assert_eq!(config, Some(expected));
        Ok(())
    }

    /// Taken from <https://github.com/callowayproject/bump-my-version/blob/master/tests/fixtures/basic_cfg.cfg>
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the compatibility fixture and its complete expected configuration form one test case"
    )]
    fn parse_compat_basic_cfg_cfg() -> eyre::Result<()> {
        crate::tests::init();

        let bumpversion_cfg = indoc::indoc! {r"
            [options.packages.find]
            exclude =
                example*
                tests*
                docs*
                build

            [bumpversion]
            commit = True
            tag = True
            current_version = 1.0.0
            parse = (?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)(\-(?P<release>[a-z]+))?
            serialize =
                {major}.{minor}.{patch}-{release}
                {major}.{minor}.{patch}

            [darglint]
            ignore = DAR402

            [bumpversion:file:setup.py]

            [bumpversion:file:bumpversion/__init__.py]

            [bumpversion:file:CHANGELOG.md]
            search = **unreleased**
            replace = **unreleased**
                **v{new_version}**

            [bumpversion:part:release]
            optional_value = gamma
            values =
                dev
                gamma
        "};

        let config = parse_ini(bumpversion_cfg, &BufferedPrinter::default())?.0?;
        let expected = Config {
            global: GlobalConfig {
                commit: Some(true),
                tag: Some(true),
                current_version: Some("1.0.0".to_string()),
                parse_version_pattern: Some(
                    regex::Regex::new(
                        r"(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)(\-(?P<release>[a-z]+))?",
                    )?
                    .into(),
                ),
                serialize_version_patterns: Some(vec![
                    [
                        Value::Argument("major".to_string()),
                        Value::String(".".to_string()),
                        Value::Argument("minor".to_string()),
                        Value::String(".".to_string()),
                        Value::Argument("patch".to_string()),
                        Value::String("-".to_string()),
                        Value::Argument("release".to_string()),
                    ]
                    .into_iter()
                    .collect(),
                    [
                        Value::Argument("major".to_string()),
                        Value::String(".".to_string()),
                        Value::Argument("minor".to_string()),
                        Value::String(".".to_string()),
                        Value::Argument("patch".to_string()),
                    ]
                    .into_iter()
                    .collect(),
                ]),
                ..GlobalConfig::empty()
            },
            files: vec![
                (InputFile::Path("setup.py".into()), FileConfig::empty()),
                (
                    InputFile::Path("bumpversion/__init__.py".into()),
                    FileConfig::empty(),
                ),
                (
                    InputFile::Path("CHANGELOG.md".into()),
                    FileConfig {
                        search: Some(RegexTemplate::Escaped(
                            [Value::String("**unreleased**".to_string())]
                                .into_iter()
                                .collect(),
                        )),
                        replace: Some(
                            indoc::indoc! {
                                r"
                                **unreleased**
                                **v{new_version}**"
                            }
                            .to_string(),
                        ),

                        ..FileConfig::empty()
                    },
                ),
            ],
            components: [(
                "release".to_string(),
                VersionComponentSpec {
                    optional_value: Some("gamma".to_string()),
                    values: vec!["dev".to_string(), "gamma".to_string()],
                    ..VersionComponentSpec::default()
                },
            )]
            .into_iter()
            .collect(),
        };
        similar_asserts::assert_eq!(config, Some(expected));
        Ok(())
    }

    /// Taken from <https://github.com/callowayproject/bump-my-version/blob/master/tests/fixtures/legacy_multiline_search.cfg>
    #[test]
    fn parse_compat_legacy_multiline_search_cfg() -> eyre::Result<()> {
        crate::tests::init();

        let bumpversion_cfg = indoc::indoc! {r"
            [bumpversion]
            current_version = 1.0.0

            [bumpversion:file:MULTILINE_SEARCH.md]
            search = **unreleased**
                **v{current_version}**
            replace = **unreleased**
                **v{new_version}**
        "};

        let config = parse_ini(bumpversion_cfg, &BufferedPrinter::default())?.0?;
        let expected = Config {
            global: GlobalConfig {
                current_version: Some("1.0.0".to_string()),
                ..GlobalConfig::empty()
            },
            files: vec![(
                InputFile::Path("MULTILINE_SEARCH.md".into()),
                FileConfig {
                    search: Some(RegexTemplate::Escaped(
                        [
                            Value::String(
                                indoc::indoc! {"
                                    **unreleased**
                                    **v"}
                                .to_string(),
                            ),
                            Value::Argument("current_version".to_string()),
                            Value::String("**".to_string()),
                        ]
                        .into_iter()
                        .collect(),
                    )),
                    replace: Some(
                        indoc::indoc! {"
                            **unreleased**
                            **v{new_version}**"}
                        .to_string(),
                    ),
                    ..FileConfig::empty()
                },
            )],
            components: [].into_iter().collect(),
        };
        similar_asserts::assert_eq!(config, Some(expected));
        Ok(())
    }

    /// Taken from <https://github.com/callowayproject/bump-my-version/blob/master/tests/fixtures/legacy_multiline_search_comma.cfg>
    #[test]
    fn parse_compat_legacy_multiline_search_comma_cfg() -> eyre::Result<()> {
        crate::tests::init();

        let bumpversion_cfg = indoc::indoc! {r"
            [bumpversion]
            current_version = 1.0.0

            [bumpversion:file:MULTILINE_SEARCH.md]
            search = **unreleased**,
                **v{current_version}**,
            replace = **unreleased**,
                **v{new_version}**,
        "};

        let config = parse_ini(bumpversion_cfg, &BufferedPrinter::default())?.0?;
        let expected = Config {
            global: GlobalConfig {
                current_version: Some("1.0.0".to_string()),
                ..GlobalConfig::empty()
            },
            files: vec![(
                InputFile::Path("MULTILINE_SEARCH.md".into()),
                FileConfig {
                    search: Some(RegexTemplate::Escaped(
                        [
                            Value::String(
                                indoc::indoc! {"
                                    **unreleased**,
                                    **v"}
                                .to_string(),
                            ),
                            Value::Argument("current_version".to_string()),
                            Value::String("**,".to_string()),
                        ]
                        .into_iter()
                        .collect(),
                    )),
                    replace: Some(
                        indoc::indoc! {"
                            **unreleased**,
                            **v{new_version}**,"}
                        .to_string(),
                    ),
                    ..FileConfig::empty()
                },
            )],
            components: [].into_iter().collect(),
        };
        similar_asserts::assert_eq!(config, Some(expected));
        Ok(())
    }

    /// Bumps an INI config from 1.2.3 to 1.2.4 with the `search` and `replace` that it configures.
    fn bump(ini: &str) -> eyre::Result<String> {
        let config = Config::from_ini(ini, 0, &mut vec![])?;
        let config = config.unwrap_or_default().finalize();
        let ctx = HashMap::from([("current_version", "1.2.3"), ("new_version", "1.2.4")]);
        let mut modification = Modification {
            before: ini.to_string(),
            after: ini.to_string(),
            replacements: vec![],
        };
        super::replace_version(&mut modification, &config, &ctx)?;
        Ok(modification.after)
    }

    /// A bump rewrites the `current_version` that the reader finds and nothing else, whatever the
    /// config looks like.
    #[test]
    fn current_version_is_replaced_where_it_is_read() -> eyre::Result<()> {
        crate::tests::init();

        // `<version>` is where the reader finds the version.
        for ini in [
            // A section name that the reader accepts, after one that it skips
            indoc::indoc! {"
                [bumpversion-release]
                current_version = 1.2.3
                [bumpversion ]
                current_version = <version>
            "}
            .to_string(),
            // The last of several global sections, which sets the option twice
            indoc::indoc! {"
                [bumpversion]
                current_version = 1.0.0
                [bumpversion ]
                current_version = 1.1.0
                [metadata]
                version = 1.2.3
                [bumpversion ]
                CURRENT_VERSION : <version>
                # 1.2.3 was the first release
            "}
            .to_string(),
            // Lines of a multi-line value that look like a section and like the option
            indoc::indoc! {"
                [bumpversion]
                message = Release {new_version}
                  [bumpversion]
                  current_version = 1.2.3
                current_version = <version>
            "}
            .to_string(),
            // A search for the key and the value, and the line endings of Windows
            indoc::indoc! {"
                [bumpversion]
                current_version = <version>
                search = current_version = {current_version}
                replace = current_version = {new_version}
            "}
            .replace('\n', "\r\n"),
            // A regular expression for the whole line with the spaces at its end, and lines that end
            // in a carriage return
            indoc::formatdoc! {r"
                [bumpversion]
                  current_version =  <version>{spaces}
                regex = True
                search = ^(?P<key>\s*\w+ *= *){{current_version}}(?P<spaces> *)$
                replace = ${{{{key}}}}{{new_version}}${{{{spaces}}}}
            ", spaces = "  "}
            .replace('\n', "\r"),
            // A version that the reader does not find
            indoc::indoc! {"
                [bumpversion-release]
                current_version = 1.2.3
            "}
            .to_string(),
            indoc::indoc! {"
                [bumpversion]
                current_version = None
                # 1.2.3
            "}
            .to_string(),
        ] {
            let before = ini.replace("<version>", "1.2.3");
            let config = Config::from_ini(&before, 0, &mut vec![])?;
            let version = config.and_then(|config| config.global.current_version);
            let expected_version = ini.contains("<version>").then(|| "1.2.3".to_string());
            similar_asserts::assert_eq!(version, expected_version, "{ini:?}");
            similar_asserts::assert_eq!(bump(&before)?, ini.replace("<version>", "1.2.4"));
        }
        Ok(())
    }

    /// Parses a config that holds nothing but the section `name`.
    fn parse_section(name: &str) -> eyre::Result<Result<Option<Config>, super::ParseError>> {
        let config = indoc::formatdoc! {"
            [{name}]
        "};
        let (config, _, _) = parse_ini(&config, &BufferedPrinter::default())?;
        Ok(config)
    }

    /// Every form of section that bump-my-version reads is read, also with a label or suffix after
    /// the kind.
    #[test]
    fn sections_of_bumpversion_are_read() -> eyre::Result<()> {
        crate::tests::init();

        let config = parse_section("bumpversion")?.ok();
        similar_asserts::assert_eq!(config, Some(Some(Config::default())));

        let path = |path: &str| InputFile::Path(path.into());
        for (name, file) in [
            ("bumpversion:file:VERSION", path("VERSION")),
            ("bumpversion : file : VERSION", path("VERSION")),
            ("bumpversion:file (label):VERSION", path("VERSION")),
            ("bumpversion:file(label):VERSION", path("VERSION")),
            (
                "bumpversion:file_with_dotted_version:VERSION",
                path("VERSION"),
            ),
            ("bumpversion:glob:**/*.txt", InputFile::glob("**/*.txt")),
            (
                "bumpversion:glob (docs):docs/*.rst",
                InputFile::glob("docs/*.rst"),
            ),
        ] {
            let expected = Config {
                files: vec![(file, FileConfig::empty())],
                ..Config::default()
            };
            let config = parse_section(name)?.ok();
            similar_asserts::assert_eq!(config, Some(Some(expected)), "{name}");
        }

        for name in [
            "bumpversion:part:release",
            "bumpversion:part (label):release",
        ] {
            let expected = Config {
                components: [("release".to_string(), VersionComponentSpec::default())]
                    .into_iter()
                    .collect(),
                ..Config::default()
            };
            let config = parse_section(name)?.ok();
            similar_asserts::assert_eq!(config, Some(Some(expected)), "{name}");
        }
        Ok(())
    }

    /// A section meant for bumpversion is an error unless it is spelled as one of its sections.
    #[test]
    fn misspelled_sections_are_errors() -> eyre::Result<()> {
        crate::tests::init();

        for name in [
            // The kind
            "bumpversion:path:VERSION",
            "bumpversion:fil:VERSION",
            "bumpversion:File:VERSION",
            // The word `bumpversion`
            "bumpverison",
            "bumpverison:file:VERSION",
            "bumpverison:file (label):VERSION",
            "bumpverison:path:VERSION",
            "bumversion:file:VERSION",
            "bumpversionn:glob:*.txt",
            "bumpversiom:part:release",
            "bump2version",
            "bump-version:file:VERSION",
            "Bumpversion",
            "BUMPVERSION:file:VERSION",
            // A missing or extra part
            "bumpversion:",
            "bumpversion:VERSION",
            "bumpversion:file",
            "bumpversion:file:",
            "bumpversion::VERSION",
            "bumpversion:part:patch:",
            "bumpversion:part:patch:release",
            "bumpversion:glob::docs/*.rst",
        ] {
            let config = parse_section(name)?;
            let is_unknown = matches!(
                &config,
                Err(super::ParseError::UnknownSection { name: unknown, .. }) if unknown == name
            );
            assert!(is_unknown, "{name}: {config:?}");
        }
        Ok(())
    }

    /// The sections of other tools are skipped whatever they are called, and a file that holds
    /// nothing else is no bumpversion config.
    #[test]
    fn sections_of_other_tools_are_skipped() -> eyre::Result<()> {
        crate::tests::init();

        for name in [
            "DEFAULT",
            "metadata",
            "options.packages.find",
            "darglint",
            "tool:pytest",
            "mypy-package.*",
            "coverage:run",
            "tox:files:lint",
            "x:global:y",
            "file:VERSION",
            "part:release",
            // Tools that bump versions as well
            "bumpver",
            "bumpver:file_patterns",
            "bump-my-version",
            "bumpversion-release",
            "versioneer",
            // More than one typing mistake
            "bmupverison:file:VERSION",
        ] {
            let config = parse_section(name)?;
            assert!(matches!(config, Ok(None)), "{name}: {config:?}");
        }
        Ok(())
    }
}
