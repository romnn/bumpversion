use super::{
    global,
    regex::{Regex, RegexTemplate},
};
use crate::f_string::PythonFormatString;

/// Per-file configuration options as parsed from configuration sources.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileConfig {
    /// Regex parsing the version string
    pub parse_version_pattern: Option<Regex>,
    /// How to serialize back to a version
    pub serialize_version_patterns: Option<Vec<PythonFormatString>>,
    /// Template for complete string to search
    pub search: Option<PythonFormatString>,
    /// Treat the search as a regular expression
    pub regex: Option<bool>,
    /// Template for complete string to replace
    pub replace: Option<String>,
    /// Ignore missing file when searching and replacing version
    pub ignore_missing_file: Option<bool>,
    /// Ignore any missing version when searching and replacing version
    pub ignore_missing_version: Option<bool>,
    /// The version components whose bumps change the file, which are all of them by default.
    pub include_bumps: Option<Vec<String>>,
    /// The version components whose bumps leave the file as it is.
    pub exclude_bumps: Option<Vec<String>>,
}

/// Per-file configuration options with defaults applied.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FinalizedFileConfig {
    /// Regex parsing the version string
    pub parse_version_pattern: Regex,
    /// How to serialize back to a version
    pub serialize_version_patterns: Vec<PythonFormatString>,
    /// Template for complete string to search
    pub search: RegexTemplate,
    /// Template for complete string to replace
    pub replace: String,
    /// Ignore missing file when searching and replacing version
    pub ignore_missing_file: bool,
    /// Ignore any missing version when searching and replacing version
    pub ignore_missing_version: bool,
    /// The version components whose bumps change the file, or `None` for all of them.
    pub include_bumps: Option<Vec<String>>,
    /// The version components whose bumps leave the file as it is, even if they are included.
    pub exclude_bumps: Vec<String>,
}

impl FinalizedFileConfig {
    /// Whether a bump of `component` changes the file.
    #[must_use]
    pub fn applies_to(&self, component: &str) -> bool {
        let names_component = |bumps: &Vec<String>| bumps.iter().any(|bump| bump == component);
        self.include_bumps.as_ref().is_none_or(names_component)
            && !names_component(&self.exclude_bumps)
    }
}

impl FileConfig {
    /// Create an empty [`FileConfig`] with all options unset.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            parse_version_pattern: None,
            serialize_version_patterns: None,
            search: None,
            regex: None,
            replace: None,
            ignore_missing_file: None,
            ignore_missing_version: None,
            include_bumps: None,
            exclude_bumps: None,
        }
    }
}

/// Default parse regex used when no explicit `parse_version_pattern` is configured.
pub static PARSE_VERSION_REGEX: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "static regex is a compile-time literal and known to be valid"
    )]
    let regex = regex::RegexBuilder::new(r"(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)")
        .build()
        .expect("static version parsing regex must be valid");
    regex.into()
});

impl Default for FinalizedFileConfig {
    fn default() -> Self {
        use crate::f_string::Value;
        let search = super::regex::RegexTemplate::Escaped(
            [Value::Argument("current_version".to_string())]
                .into_iter()
                .collect(),
        );
        let serialize_version_patterns = vec![PythonFormatString(vec![
            Value::Argument("major".to_string()),
            Value::String(".".to_string()),
            Value::Argument("minor".to_string()),
            Value::String(".".to_string()),
            Value::Argument("patch".to_string()),
        ])];

        Self {
            parse_version_pattern: PARSE_VERSION_REGEX.clone(),
            serialize_version_patterns,
            search,
            replace: "{new_version}".to_string(),
            ignore_missing_version: false,
            ignore_missing_file: false,
            include_bumps: None,
            exclude_bumps: vec![],
        }
    }
}

impl Default for FileConfig {
    fn default() -> Self {
        let default = FinalizedFileConfig::default();
        Self {
            parse_version_pattern: Some(default.parse_version_pattern),
            serialize_version_patterns: Some(default.serialize_version_patterns),
            search: Some(default.search.as_ref().clone()),
            regex: Some(default.search.is_regex()),
            replace: Some(default.replace),
            ignore_missing_version: Some(default.ignore_missing_version),
            ignore_missing_file: Some(default.ignore_missing_file),
            include_bumps: default.include_bumps,
            exclude_bumps: Some(default.exclude_bumps),
        }
    }
}

impl FileConfig {
    /// Finalize the file config.
    ///
    /// All unset configuration options will be set to their default value.
    #[must_use]
    pub fn finalize(self) -> FinalizedFileConfig {
        let default = FinalizedFileConfig::default();
        FinalizedFileConfig {
            parse_version_pattern: self
                .parse_version_pattern
                .unwrap_or(default.parse_version_pattern),
            serialize_version_patterns: self
                .serialize_version_patterns
                .unwrap_or(default.serialize_version_patterns),
            search: RegexTemplate::new(
                self.search
                    .unwrap_or_else(|| default.search.as_ref().clone()),
                self.regex.unwrap_or(default.search.is_regex()),
            ),
            replace: self.replace.unwrap_or(default.replace),
            ignore_missing_version: self
                .ignore_missing_version
                .unwrap_or(default.ignore_missing_version),
            ignore_missing_file: self
                .ignore_missing_file
                .unwrap_or(default.ignore_missing_file),
            include_bumps: self.include_bumps,
            exclude_bumps: self.exclude_bumps.unwrap_or(default.exclude_bumps),
        }
    }
}

impl<'a> super::MergeWith<&'a global::GlobalConfig> for FileConfig {
    fn merge_with(&mut self, other: &'a global::GlobalConfig) {
        self.parse_version_pattern
            .merge_with(other.parse_version_pattern.as_ref());
        self.serialize_version_patterns
            .merge_with(other.serialize_version_patterns.as_ref());
        self.search.merge_with(other.search.as_ref());
        self.regex.merge_with(other.regex.as_ref());
        self.replace.merge_with(other.replace.as_ref());
        self.ignore_missing_file
            .merge_with(other.ignore_missing_files.as_ref());
        self.ignore_missing_version
            .merge_with(other.ignore_missing_version.as_ref());
    }
}
