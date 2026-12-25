use crate::{
    config::{
        self, FileConfig, GlobalConfig, InputFile, VersionComponentSpec,
        keys::{KnownKeys, is_typo_of},
        pyproject_toml::ValueKind,
    },
    diagnostics::{FileId, Span},
    f_string::{self, PythonFormatString},
    files::{Modification, ReplaceVersionError},
};
use codespan_reporting::diagnostic::{Diagnostic, Label};
use serde_ini_spanned as ini;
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
    /// A key is misspelled.
    #[error(transparent)]
    MisspelledKey(config::keys::MisspelledKey),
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
                Self::MisspelledKey(source) => source.to_diagnostics(file_id),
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
            expected: vec![ValueKind::Boolean],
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
    inner.parse().map_err(|source| ParseError::InvalidRegex {
        source,
        message: format!("invalid regular expression: {inner:?}"),
        span,
    })
}

/// Parse a list from an INI value, which has an item on each line or commas between them.
///
/// A trailing comma, a blank line or an empty value is no item.
#[inline]
#[must_use]
pub fn as_array(value: &ini::Spanned<String>) -> Vec<ini::Spanned<String>> {
    let ini::Spanned { inner, span } = value;
    // A value that starts below its key has a line break, so a comma belongs to its only item.
    let separator = if inner.contains('\n') { '\n' } else { ',' };
    let items = inner.split(separator).map(str::trim);
    items
        .filter(|item| !item.is_empty())
        .map(|item| ini::Spanned::new(span.clone(), item.to_string()))
        .collect()
}

/// A section of the config, which keeps track of the options that are read from it.
struct ConfigSection<'a> {
    section: ini::SectionProxy<'a>,
    known: KnownKeys,
}

impl<'a> ConfigSection<'a> {
    fn new(section: ini::SectionProxy<'a>) -> Self {
        Self {
            section,
            known: KnownKeys::default(),
        }
    }

    /// Returns the value that the section sets or inherits.
    fn get(&mut self, key: &'static str) -> Option<&'a ini::Spanned<String>> {
        self.known.add(key);
        self.section.get(key)
    }

    /// Returns the value that the section sets itself.
    fn get_own(&mut self, key: &'static str) -> Option<&'a ini::Spanned<String>> {
        self.known.add(key);
        self.section.section.get(key)
    }

    /// Fail at a misspelled option, and warn about any other option that has not been read.
    ///
    /// The options under `[DEFAULT]` can be meant for the sections of other tools.
    fn check_keys(
        &self,
        file_id: FileId,
        diagnostics: &mut Vec<Diagnostic<FileId>>,
    ) -> Result<(), ParseError> {
        let keys = self.section.section.keys();
        let keys = keys.map(|key| (key.as_ref().as_str(), key.span.clone()));
        self.known
            .check(keys, file_id, diagnostics)
            .map_err(ParseError::MisspelledKey)
    }
}

/// Returns the value of an option unless it is `None`.
fn unless_none(value: Option<&ini::Spanned<String>>) -> Option<&ini::Spanned<String>> {
    value.filter(|value| value.as_ref().trim() != "None")
}

/// Returns `value` without the whitespace around it, such as the line break of a value that starts
/// below its key.
fn trimmed(value: &ini::Spanned<String>) -> ini::Spanned<String> {
    ini::Spanned::new(value.span.clone(), value.as_ref().trim().to_string())
}

/// Returns the value of option `key`, which the section sets or inherits.
fn get_option(section: &mut ConfigSection<'_>, key: &'static str) -> Option<ini::Spanned<String>> {
    unless_none(section.get(key)).map(trimmed)
}

/// Returns the items of option `key`, which the section sets or inherits.
fn get_optional_array(
    section: &mut ConfigSection<'_>,
    key: &'static str,
) -> Option<Vec<ini::Spanned<String>>> {
    unless_none(section.get(key)).map(as_array)
}

/// Returns the value of option `key`, which can also be set under the name `alias`.
///
/// `key` wins over `alias`, and either of them in the section wins over an inherited one.
fn get_option_with_alias(
    section: &mut ConfigSection<'_>,
    key: &'static str,
    alias: &'static str,
) -> Option<ini::Spanned<String>> {
    let value = section
        .get_own(key)
        .or(section.get_own(alias))
        .or(section.get(key))
        .or(section.get(alias));
    unless_none(value).map(trimmed)
}

fn parse_part_config(value: &mut ConfigSection<'_>) -> Result<VersionComponentSpec, ParseError> {
    let independent = get_optional_bool(value, "independent")?;

    let optional_value = get_option(value, "optional_value").map(ini::Spanned::into_inner);
    let values = get_optional_string_array(value, "values").unwrap_or_default();

    let first_value = get_option(value, "first_value").map(ini::Spanned::into_inner);
    let calver_format = get_option(value, "calver_format")
        .map(as_format_string)
        .transpose()?
        .filter(|format| !format.0.is_empty());
    let always_increment =
        get_optional_bool(value, "always_increment")?.unwrap_or(calver_format.is_some());
    let depends_on = get_option(value, "depends_on").map(ini::Spanned::into_inner);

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

fn get_optional_bool(
    value: &mut ConfigSection<'_>,
    key: &'static str,
) -> Result<Option<bool>, ParseError> {
    get_option(value, key).as_ref().map(as_bool).transpose()
}

fn get_optional_string_array(
    value: &mut ConfigSection<'_>,
    key: &'static str,
) -> Option<Vec<String>> {
    let items = get_optional_array(value, key)?;
    Some(items.into_iter().map(ini::Spanned::into_inner).collect())
}

fn get_optional_path_array(
    value: &mut ConfigSection<'_>,
    key: &'static str,
) -> Option<Vec<PathBuf>> {
    let items = get_optional_string_array(value, key)?;
    Some(items.into_iter().map(PathBuf::from).collect())
}

fn get_optional_format_strings(
    value: &mut ConfigSection<'_>,
    key: &'static str,
) -> Result<Option<Vec<PythonFormatString>>, ParseError> {
    get_optional_array(value, key)
        .map(|items| items.into_iter().map(as_format_string).collect())
        .transpose()
}

/// The `[bumpversion]` section of an INI document.
struct GlobalSection {
    config: GlobalConfig,
    /// Where the document has the value of `config.current_version`.
    current_version_span: Option<Span>,
}

fn parse_global_config(value: &mut ConfigSection<'_>) -> Result<GlobalSection, ParseError> {
    let current_version = get_option(value, "current_version");
    let current_version_span = current_version.as_ref().map(|version| version.span.clone());
    let current_version = current_version.map(ini::Spanned::into_inner);

    let search = get_option(value, "search")
        .map(as_format_string)
        .transpose()?;
    let regex = get_optional_bool(value, "regex")?;

    let allow_dirty = get_optional_bool(value, "allow_dirty")?;
    let allow_dirty_files = get_optional_string_array(value, "allow_dirty_files");
    let parse_version_pattern = get_option(value, "parse").map(as_regex).transpose()?;

    let serialize_version_patterns = get_optional_format_strings(value, "serialize")?;

    let replace = get_option(value, "replace").map(ini::Spanned::into_inner);

    let no_configured_files = get_optional_bool(value, "no_configured_files")?;
    let ignore_missing_files = get_optional_bool(value, "ignore_missing_files")?;
    let ignore_missing_version = get_optional_bool(value, "ignore_missing_version")?;
    let dry_run = get_optional_bool(value, "dry_run")?;
    let commit = get_optional_bool(value, "commit")?;
    let commit_all = get_optional_bool(value, "commit_all")?;
    let tag = get_optional_bool(value, "tag")?;
    let sign_tags = get_option_with_alias(value, "sign_tags", "sign_tag")
        .as_ref()
        .map(as_bool)
        .transpose()?;
    let push_tag = get_optional_bool(value, "push_tag")?;
    let moveable_tags = get_optional_format_strings(value, "moveable_tags")?;
    let tag_name = get_option(value, "tag_name")
        .map(as_format_string)
        .transpose()?;
    let tag_message = get_option(value, "tag_message")
        .map(as_format_string)
        .transpose()?;
    let commit_message = get_option_with_alias(value, "message", "commit_message")
        .map(as_format_string)
        .transpose()?;
    let commit_args = get_option(value, "commit_args").map(ini::Spanned::into_inner);

    // extra stuff
    let setup_hooks = get_optional_string_array(value, "setup_hooks");
    let pre_commit_hooks = get_optional_string_array(value, "pre_commit_hooks");
    let post_commit_hooks = get_optional_string_array(value, "post_commit_hooks");
    let included_paths = get_optional_path_array(value, "included_paths");
    let excluded_paths = get_optional_path_array(value, "excluded_paths");
    let additional_files = get_optional_path_array(value, "additional_files");

    Ok(GlobalSection {
        current_version_span,
        config: GlobalConfig {
            allow_dirty,
            allow_dirty_files,
            current_version,
            parse_version_pattern,
            serialize_version_patterns,
            search,
            regex,
            replace,
            no_configured_files,
            ignore_missing_files,
            ignore_missing_version,
            dry_run,
            commit,
            commit_all,
            tag,
            sign_tags,
            push_tag,
            moveable_tags,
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

fn parse_file_config(value: &mut ConfigSection<'_>) -> Result<FileConfig, ParseError> {
    let search = get_option(value, "search")
        .map(as_format_string)
        .transpose()?;
    let regex = get_optional_bool(value, "regex")?;
    let parse_version_pattern = get_option(value, "parse").map(as_regex).transpose()?;
    let serialize_version_patterns = get_optional_format_strings(value, "serialize")?;

    let replace = get_option(value, "replace").map(ini::Spanned::into_inner);

    // An inherited `ignore_missing_files` is the setting of the global section.
    let ignore_missing_file = value
        .get_own("ignore_missing_files")
        .or(value.get("ignore_missing_file"));
    let ignore_missing_file = unless_none(ignore_missing_file).map(as_bool).transpose()?;
    let ignore_missing_version = get_optional_bool(value, "ignore_missing_version")?;
    let include_bumps = get_optional_string_array(value, "include_bumps");
    let exclude_bumps = get_optional_string_array(value, "exclude_bumps");

    Ok(FileConfig {
        parse_version_pattern,
        serialize_version_patterns,
        search,
        regex,
        replace,
        ignore_missing_file,
        ignore_missing_version,
        include_bumps,
        exclude_bumps,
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
/// Any other section belongs to another tool.
fn is_meant_for_bumpversion(name: &str) -> bool {
    let (first, _) = name.split_once(':').unwrap_or((name, ""));
    is_typo_of(&first.trim().to_lowercase(), GLOBAL_SECTION)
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
        let config = ini::from_str(text, ini::Options::default(), file_id, diagnostics)
            .map_err(|source| ParseError::Ini { source })?;

        let mut out = config::Config::default();
        let mut found = false;
        let mut current_version_span = None;

        let sections = config
            .section_names()
            .filter_map(|name| config.section(name));
        for section in sections {
            let section_name = &section.section.name;
            let mut section = ConfigSection::new(section);
            match Section::parse(section_name) {
                Some(Section::Global) => {
                    GlobalSection {
                        config: out.global,
                        current_version_span,
                    } = parse_global_config(&mut section)?;
                }
                Some(Section::File { path }) => {
                    let config = parse_file_config(&mut section)?;
                    out.files.push((InputFile::Path(path.into()), config));
                }
                Some(Section::Glob { pattern }) => {
                    let config = parse_file_config(&mut section)?;
                    out.files.push((InputFile::glob(pattern), config));
                }
                Some(Section::Part { name }) => {
                    let config = parse_part_config(&mut section)?;
                    out.components.insert(name.into(), config);
                }
                None if is_meant_for_bumpversion(section_name) => {
                    return Err(ParseError::UnknownSection {
                        name: section_name.to_string(),
                        span: section_name.span.clone(),
                    });
                }
                None => {
                    if !allow_other_sections {
                        let diagnostic = Diagnostic::warning()
                            .with_message(format!("unexpected section `{section_name}`"))
                            .with_labels(vec![
                                Label::primary(file_id, section_name.span.clone())
                                    .with_message("sections of other tools are ignored"),
                            ]);
                        diagnostics.push(diagnostic);
                    }
                    continue;
                }
            }
            section.check_keys(file_id, diagnostics)?;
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

/// Set `current_version` to `new_version` in the pending content of an INI configuration file.
///
/// The content is read like the configuration, and only the value that `current_version` is read
/// from changes.
///
/// # Errors
///
/// Returns [`ReplaceVersionError`] if the pending content is no valid configuration.
pub(crate) fn replace_version(
    modification: &mut Modification,
    new_version: &str,
) -> Result<(), ReplaceVersionError> {
    // The diagnostics of this file were reported when the configuration was read.
    let allow_other_sections = true;
    let document = Document::parse(&modification.after, 0, allow_other_sections, &mut vec![])
        .map_err(ReplaceVersionError::Ini)?;
    let Some(span) = document.and_then(|document| document.current_version_span) else {
        tracing::info!("the config file sets no current_version");
        return Ok(());
    };
    let Some(value) = modification.after.get(span.clone()) else {
        return Err(ReplaceVersionError::IniSpan { span });
    };
    // The value can start on the line below the key, after a comment.
    let version = value.rsplit(['\n', '\r']).next().unwrap_or(value);
    let version = version.trim_start().to_string();
    // A change to the config as one of the configured files can have set it already.
    if version == new_version {
        return Ok(());
    }

    let span = span.end - version.len()..span.end;
    modification.after.replace_range(span, new_version);
    modification.report_current_version(version, new_version);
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
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::path::PathBuf;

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
                        search: Some(
                            [Value::String("Unreleased".to_string())]
                                .into_iter()
                                .collect(),
                        ),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("CHANGELOG.md".into()),
                    FileConfig {
                        search: Some(
                            [
                                Value::Argument("current_version".to_string()),
                                Value::String("...HEAD".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        ),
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

    /// The whitespace around a value or a list item is not part of it, and a comma splits only a
    /// list that is on the line of its key.
    #[test]
    fn whitespace_around_ini_values() -> eyre::Result<()> {
        let config = indoc::indoc! {"
            [bumpversion]
            additional_files = NOTES.md, CHANGES.md,
            included_paths =
            pre_commit_hooks =
                echo one, two
            message =
                Release {new_version}

            [bumpversion:part:stage]
            values = alpha, final

            [bumpversion:part:build]
            values =
                one
                two

            [bumpversion:file:CHANGES.md]
            search = Unreleased
            replace =
                Unreleased
                {new_version}
        "};
        let (config, _, _) = parse_ini(config, &BufferedPrinter::default())?;
        let config = config?.ok_or_else(|| eyre::eyre!("no config"))?;

        let files = ["NOTES.md", "CHANGES.md"].map(PathBuf::from);
        sim_assert_eq!(config.global.additional_files.as_deref(), Some(&files[..]));
        sim_assert_eq!(config.global.included_paths.as_deref(), Some(&[][..]));
        let hooks = ["echo one, two".to_string()];
        sim_assert_eq!(config.global.pre_commit_hooks.as_deref(), Some(&hooks[..]));
        let message = PythonFormatString::parse("Release {new_version}")?;
        sim_assert_eq!(config.global.commit_message, Some(message));
        sim_assert_eq!(config.components["stage"].values, ["alpha", "final"]);
        sim_assert_eq!(config.components["build"].values, ["one", "two"]);
        let replace = config.files[0].1.replace.as_deref();
        let expected = indoc::indoc! {"
            Unreleased
            {new_version}"};
        sim_assert_eq!(replace, Some(expected));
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
                        search: Some(
                            [
                                Value::String(r#"version = ""#.to_string()),
                                Value::Argument("current_version".to_string()),
                                Value::String(r#"""#.to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        ),
                        replace: Some(r#"version = "{new_version}""#.to_string()),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("favico/__init__.py".into()),
                    FileConfig {
                        search: Some(
                            vec![
                                Value::String(r#"__version__ = ""#.to_string()),
                                Value::Argument("current_version".to_string()),
                                Value::String(r#"""#.to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        ),
                        replace: Some(r#"__version__ = "{new_version}""#.to_string()),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("file1".into()),
                    FileConfig {
                        search: Some(
                            [
                                Value::String("dots: ".to_string()),
                                Value::Argument("current_version".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        ),
                        replace: Some("dots: {new_version}".to_string()),
                        ..FileConfig::empty()
                    },
                ),
                (
                    InputFile::Path("file2".into()),
                    FileConfig {
                        search: Some(
                            [
                                Value::String("dashes: ".to_string()),
                                Value::Argument("current_version".to_string()),
                            ]
                            .into_iter()
                            .collect(),
                        ),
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
                        search: Some(
                            [Value::String("**unreleased**".to_string())]
                                .into_iter()
                                .collect(),
                        ),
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
                    search: Some(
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
                    ),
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
                    search: Some(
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
                    ),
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

    /// Every section inherits the options under `[DEFAULT]` that it does not set itself.
    #[test]
    fn sections_inherit_defaults() -> eyre::Result<()> {
        crate::tests::init();

        let config = indoc::indoc! {"
            [DEFAULT]
            replace = v{new_version}
            message = inherited
            sign_tags = True
            tag = True
            commit = True
            ignore_missing_files = True
            values = None
            first_value = 1

            [bumpversion]
            current_version = 1.0.0
            commit_message = own
            tag = None
            ignore_missing_files = False

            [bumpversion:file:VERSION]

            [bumpversion:file:README.md]
            replace = version {new_version}

            [bumpversion:part:patch]
        "};
        let mut diagnostics = vec![];
        let config = Config::from_ini(config, 0, &mut diagnostics)?;

        let file = |path: &str, replace: &str| {
            let config = FileConfig {
                replace: Some(replace.to_string()),
                ..FileConfig::empty()
            };
            (InputFile::Path(path.into()), config)
        };
        let patch = VersionComponentSpec {
            first_value: Some("1".to_string()),
            ..VersionComponentSpec::default()
        };
        let expected = Config {
            global: GlobalConfig {
                current_version: Some("1.0.0".to_string()),
                replace: Some("v{new_version}".to_string()),
                // The section's own value wins, also under the other name of the option.
                commit_message: Some(PythonFormatString(vec![Value::String("own".to_string())])),
                sign_tags: Some(true),
                // `None` clears a default.
                tag: None,
                commit: Some(true),
                ignore_missing_files: Some(false),
                ..GlobalConfig::empty()
            },
            files: vec![
                file("VERSION", "v{new_version}"),
                file("README.md", "version {new_version}"),
            ],
            components: [("patch".to_string(), patch)].into_iter().collect(),
        };
        similar_asserts::assert_eq!(config, Some(expected));
        similar_asserts::assert_eq!(diagnostics, vec![]);
        Ok(())
    }

    /// The `regex` of the global section applies to a file section before it as well.
    #[test]
    fn global_section_can_follow_file_sections() -> eyre::Result<()> {
        crate::tests::init();

        let config = indoc::indoc! {"
            [bumpversion:file:VERSION]
            search = ^version

            [bumpversion]
            regex = True
        "};
        let config = parse_ini(config, &BufferedPrinter::default())?.0?;
        let search = config
            .and_then(|config| config.finalize().files.into_iter().next())
            .map(|(_, file)| file.search);
        let expected = PythonFormatString(vec![Value::String("^version".to_string())]);
        similar_asserts::assert_eq!(search, Some(RegexTemplate::Regex(expected)));
        Ok(())
    }

    /// Bumps the `current_version` of an INI config to 1.2.4.
    fn bump(ini: &str) -> eyre::Result<String> {
        let mut modification = Modification::new(ini.to_string());
        super::replace_version(&mut modification, "1.2.4")?;
        Ok(modification.content_to_write().into_owned())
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
            // The line endings of Windows
            indoc::indoc! {"
                [bumpversion]
                current_version = <version>
                commit = True
            "}
            .replace('\n', "\r\n"),
            // Spaces around the value, and lines that end in a carriage return
            indoc::formatdoc! {r"
                [bumpversion]
                  current_version =  <version>{spaces}
                commit = True
            ", spaces = "  "}
            .replace('\n', "\r"),
            // A value below its key, after a comment
            indoc::indoc! {"
                [bumpversion]
                current_version =
                    # The same as in the manifest
                    <version>
                commit = True
            "}
            .to_string(),
            // The defaults of every section
            indoc::indoc! {"
                [bumpversion]
                commit = True
                [metadata]
                version = 1.2.3
                [DEFAULT]
                current_version = <version>
            "}
            .to_string(),
            // A version of its own that wins over the default
            indoc::indoc! {"
                [DEFAULT]
                current_version = 1.2.3
                [bumpversion]
                current_version = <version>
            "}
            .to_string(),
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
            let version = version.map(|version| version.trim().to_string());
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
