//! Configuration parsing and merging.
//!
//! Provides support for reading bumpversion configuration from various file formats (TOML, INI),
//! applying defaults, and finalizing settings for version bump operations.
/// Configuration change-set types.
pub mod change;
/// Default values and helpers.
pub mod defaults;
/// File configuration sections.
pub mod file;
/// Global configuration values.
pub mod global;
/// INI parser and compatibility handling.
pub mod ini;
/// `pyproject.toml` parsing.
pub mod pyproject_toml;
/// Regex wrapper types and templates.
pub mod regex;
/// `.bumpversion.toml` parsing.
pub mod toml;
/// Version component specifications.
pub mod version;

pub use change::FileChange;
pub use file::{FileConfig, FinalizedFileConfig};
pub use global::{GlobalConfig, GlobalConfigFinalized};
pub use regex::{Regex, RegexTemplate};
pub use version::{VersionComponentConfigs, VersionComponentSpec};

use crate::files::{IoError, ReplaceVersionError, Replacement};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Errors that can occur while reading or parsing configuration files.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// I/O error accessing config file.
    #[error(transparent)]
    IoError(#[from] IoError),
    /// TOML parsing error for a config file.
    #[error("failed to parse {path:?}")]
    Toml {
        /// Path to the problematic config file.
        path: PathBuf,
        /// Underlying parse error.
        #[source]
        source: pyproject_toml::ParseError,
    },
    /// INI parsing error for a config file.
    #[error("failed to parse {path:?}")]
    Ini {
        /// Path to the problematic config file.
        path: PathBuf,
        /// Underlying parse error.
        #[source]
        source: ini::ParseError,
    },
    /// Cargo.toml parsing not yet supported or failed.
    #[error("failed to parse {path:?}")]
    CargoToml {
        /// Path to the Cargo.toml file.
        path: PathBuf,
        // #[source]
        // source: ini::ParseError,
    },
    /// Background task join error.
    #[error("failed to join spawned task")]
    Join(#[from] tokio::task::JoinError),
    /// Error reported via diagnostics emission.
    #[error(transparent)]
    Diagnostics(#[from] crate::diagnostics::Error),
}

/// How a configuration file is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigFormat {
    /// TOML with a `[tool.bumpversion]` table, as in `.bumpversion.toml` and `pyproject.toml`.
    Toml,
    /// INI with a `[bumpversion]` section, as in `.bumpversion.cfg`.
    BumpversionCfg,
    /// INI in the layout of `setup.cfg`.
    SetupCfg,
    /// `Cargo.toml`, which is not read yet.
    CargoToml,
}

/// A configuration file and its format.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConfigFile {
    /// The format, chosen by the name the file was given by, before symlinks are resolved.
    pub format: ConfigFormat,
    /// The path of the file.
    pub path: PathBuf,
}

impl ConfigFile {
    /// Classify a config file by its file name.
    ///
    /// A path given with `--config-file` can be called anything.
    /// A `.cfg` or `.ini` extension means the INI layout; anything else is read as TOML with a
    /// `[tool.bumpversion]` table, which is the format a file named for this tool would use.
    #[must_use]
    pub fn from_path(path: PathBuf) -> Self {
        let format = match path.file_name().and_then(std::ffi::OsStr::to_str) {
            Some("setup.cfg") => ConfigFormat::SetupCfg,
            Some("Cargo.toml") => ConfigFormat::CargoToml,
            _ => match path.extension().and_then(std::ffi::OsStr::to_str) {
                Some("cfg" | "ini") => ConfigFormat::BumpversionCfg,
                _ => ConfigFormat::Toml,
            },
        };
        Self { format, path }
    }
}

/// Return the list of config files to search in `dir` in order.
pub fn config_file_locations(dir: &Path) -> impl Iterator<Item = ConfigFile> + use<'_> {
    [
        ".bumpversion.toml",
        ".bumpversion.cfg",
        "pyproject.toml",
        "setup.cfg",
        "Cargo.toml",
    ]
    .into_iter()
    .map(|name| ConfigFile::from_path(dir.join(name)))
}

/// Merge one configuration value into another.
pub trait MergeWith<T> {
    /// Merge `other` into `self`.
    fn merge_with(&mut self, other: T);
}

impl<'a, T> MergeWith<Option<&'a T>> for Option<T>
where
    T: Clone,
{
    fn merge_with(&mut self, other: Option<&'a T>) {
        if self.is_none() {
            *self = other.cloned();
        }
    }
}

/// Specifies an input file path or glob pattern to include in version replacement.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputFile {
    /// A specific file path.
    Path(PathBuf),
    /// A glob pattern matching multiple files.
    GlobPattern {
        /// Glob pattern string, e.g., `src/**/*.rs`.
        pattern: String,
        /// Optional list of patterns to exclude.
        exclude_patterns: Option<Vec<String>>,
    },
}

impl InputFile {
    /// Create an [`InputFile::GlobPattern`] from a glob string.
    pub fn glob(pattern: impl Into<String>) -> Self {
        Self::GlobPattern {
            pattern: pattern.into(),
            exclude_patterns: None,
        }
    }

    /// Return the contained path, if this is a concrete [`InputFile::Path`].
    #[must_use]
    pub fn as_path(&self) -> Option<&Path> {
        match self {
            Self::Path(path) => Some(path.as_path()),
            Self::GlobPattern { .. } => None,
        }
    }
}

/// Mutable configuration collected from parsing sources, before defaults are applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Global configuration settings.
    pub global: global::GlobalConfig,
    /// File-specific configuration entries.
    pub files: Vec<(InputFile, file::FileConfig)>,
    /// Version components to parse and serialize.
    pub components: version::VersionComponentConfigs,
}

/// Finalized configuration with defaults applied, ready for version bump operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedConfig {
    /// Fully resolved global configuration with defaults applied.
    pub global: global::GlobalConfigFinalized,
    /// Finalized per-file configurations.
    pub files: Vec<(InputFile, file::FinalizedFileConfig)>,
    /// Version component specifications.
    pub components: version::VersionComponentConfigs,
}

impl FinalizedConfig {
    /// Apply the global search and replace to `text`, the part of the config file around the
    /// `current_version` that is `value` at the moment.
    ///
    /// Returns the new text and the replacement that led to it, or `None` if `text` stays.
    /// That is so if the config is one of the configured files, and its own entry has already
    /// replaced the version.
    /// If the search does not match, a warning says that the config keeps the old version.
    ///
    /// # Errors
    ///
    /// Returns [`ReplaceVersionError`] if the search or replace template cannot be rendered.
    pub(crate) fn replace_current_version<K, V>(
        &self,
        value: &str,
        text: &str,
        ctx: &HashMap<K, V>,
    ) -> Result<Option<(String, Replacement)>, ReplaceVersionError>
    where
        K: std::borrow::Borrow<str> + std::hash::Hash + Eq,
        V: AsRef<str>,
    {
        let new_version = ctx.get("new_version");
        if new_version.is_some_and(|new_version| new_version.as_ref() == value) {
            return Ok(None);
        }
        let replacement = Replacement::render(&self.global.search, &self.global.replace, ctx)?;
        let updated = replacement.apply(text);
        if updated.is_none() {
            tracing::warn!(
                "current_version stays {value:?} in the config file, because the search {:?} does \
                 not match it",
                replacement.searched(),
            );
        }
        Ok(updated.map(|updated| (updated, replacement)))
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            global: global::GlobalConfig::empty(),
            files: Vec::new(),
            components: version::VersionComponentConfigs::default(),
        }
    }
}

impl Config {
    /// Merge global settings into each file-specific configuration.
    pub fn merge_file_configs_with_global_config(&mut self) {
        for (_, file_config) in &mut self.files {
            file_config.merge_with(&self.global);
        }
    }

    // /// Apply defaults.
    // pub fn apply_defaults(&mut self, defaults: &global::GlobalConfig) {
    //     self.global.merge_with(defaults);
    //     for (_, file_config) in &mut self.files {
    //         file_config.merge_with(defaults);
    //     }
    // }

    /// Finalize and resolve all configuration options.
    ///
    /// Unset values are filled with defaults from global settings.
    #[must_use]
    pub fn finalize(mut self) -> FinalizedConfig {
        self.merge_file_configs_with_global_config();
        FinalizedConfig {
            global: self.global.finalize(),
            files: self
                .files
                .into_iter()
                .map(|(path, config)| (path, config.finalize()))
                .collect(),
            components: self.components,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Config, global,
        version::{self, VersionComponentConfigs, VersionComponentSpec},
    };
    use color_eyre::eyre;
    use indexmap::IndexMap;
    use similar_asserts::assert_eq as sim_assert_eq;

    #[test]
    fn test_get_all_component_configs_dependent() -> eyre::Result<()> {
        crate::tests::init();
        let config = Config {
            global: global::GlobalConfig {
                parse_version_pattern: Some(
                    regex::Regex::new(r"(?P<major>\d+)-(?P<minor>\d+)-(?P<patch>\d+)")?.into(),
                ),
                ..global::GlobalConfig::empty()
            },
            files: vec![],
            components: [].into_iter().collect(),
        };
        let config = config.finalize();
        let component_configs = version::version_component_configs(&config);
        sim_assert_eq!(
            component_configs,
            [
                (
                    "major".to_string(),
                    VersionComponentSpec {
                        independent: Some(false),
                        ..VersionComponentSpec::default()
                    }
                ),
                (
                    "minor".to_string(),
                    VersionComponentSpec {
                        independent: Some(false),
                        ..VersionComponentSpec::default()
                    }
                ),
                (
                    "patch".to_string(),
                    VersionComponentSpec {
                        independent: Some(false),
                        ..VersionComponentSpec::default()
                    }
                ),
            ]
            .into_iter()
            .collect::<IndexMap<_, _>>()
        );

        Ok(())
    }

    #[test]
    fn test_get_all_component_configs_with_parts() -> eyre::Result<()> {
        crate::tests::init();
        let config = Config {
            global: global::GlobalConfig {
                parse_version_pattern: Some(
                    regex::Regex::new(r"(?P<major>\d+)-(?P<minor>\d+)-(?P<patch>\d+)")?.into(),
                ),
                ..global::GlobalConfig::empty()
            },
            files: vec![],
            components: [
                (
                    "major".to_string(),
                    VersionComponentSpec {
                        independent: Some(false),
                        values: vec!["value1".to_string(), "value2".to_string()],
                        ..VersionComponentSpec::default()
                    },
                ),
                (
                    "minor".to_string(),
                    VersionComponentSpec {
                        independent: Some(true),
                        values: vec!["value3".to_string(), "value4".to_string()],
                        ..VersionComponentSpec::default()
                    },
                ),
            ]
            .into_iter()
            .collect(),
        };
        let config = config.finalize();
        let component_configs = version::version_component_configs(&config);
        sim_assert_eq!(
            component_configs,
            [
                (
                    "major".to_string(),
                    VersionComponentSpec {
                        independent: Some(false),
                        values: vec!["value1".to_string(), "value2".to_string()],
                        ..VersionComponentSpec::default()
                    }
                ),
                (
                    "minor".to_string(),
                    VersionComponentSpec {
                        independent: Some(true),
                        values: vec!["value3".to_string(), "value4".to_string()],
                        ..VersionComponentSpec::default()
                    }
                ),
                (
                    "patch".to_string(),
                    VersionComponentSpec {
                        independent: Some(false),
                        ..VersionComponentSpec::default()
                    }
                ),
            ]
            .into_iter()
            .collect::<VersionComponentConfigs>()
        );

        Ok(())
    }
}
