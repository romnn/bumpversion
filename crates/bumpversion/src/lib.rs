//! # Bumpversion
//!
//! A library for bumping version numbers in projects based on configuration files
//! and version control metadata.
//!
//! # Examples
//!
//! ```no_run
//! use bumpversion::{
//!   BumpVersion,
//!   Bump,
//!   diagnostics::Printer,
//!   vcs::{TagAndRevision, VersionControlSystem, git::GitRepository},
//!   logging,
//!   config,
//! };
//! use std::path::PathBuf;
//!
//! # async fn example() -> color_eyre::eyre::Result<()> {
//! // Locate and parse the configuration
//! let repo_path: PathBuf = ".".into();
//! let printer = Printer::stderr(None);
//!
//! // find and parse configuration
//! // `None` searches the default candidate names; `Some(path)` reads just that file
//! let (config_file, mut config) = bumpversion::find_config(
//!   &repo_path,
//!   None,
//!   &Default::default(),
//!   &printer,
//! ).await?.unwrap();
//!
//! // open version control system
//! let repo = GitRepository::open(&repo_path)?;
//! let components = config::version::version_component_configs(&config);
//!
//! // build resolved file map
//! let file_map = bumpversion::files::resolve_files_from_config(
//!   &mut config,
//!   &components,
//!   Some(repo.path()),
//! )?;
//!
//! let TagAndRevision { tag, revision } = repo.latest_tag_and_revision(
//!   &config.global.tag_name,
//!   &config.global.parse_version_pattern,
//! )
//! .await?;
//!
//! let logger = logging::TracingLogger::new(logging::Verbosity::High);
//! let manager = BumpVersion {
//!   repo,
//!   config,
//!   logger,
//!   tag_and_revision: TagAndRevision { tag, revision },
//!   file_map,
//!   components,
//!   config_file: Some(config_file),
//! };
//! manager.bump(Bump::Component("patch")).await?;
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]
// #![warn(missing_docs)]

pub mod command;
pub mod config;
pub mod context;
pub mod diagnostics;
pub mod f_string;
pub mod files;
pub mod hooks;
pub mod logging;
pub mod vcs;
/// Version parsing, bumping, and serialization.
pub mod version;

use crate::{
    files::FileMap,
    vcs::{TagAndRevision, VersionControlSystem},
};
use colored::{Color, Colorize};
use files::IoError;
use futures::stream::{StreamExt, TryStreamExt};
use indexmap::{IndexMap, IndexSet};
use logging::{LogExt, Verbosity};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Specifies which version bump to perform.
///
/// Variants:
/// - `Component(name)`: increment the named component (e.g., "major", "minor", "patch").
/// - `NewVersion(version)`: set the version to the given value.
pub enum Bump<'a> {
    /// Increment the named version component (e.g., "major", "minor", "patch").
    Component(&'a str),
    /// Set the version to the specified new version string.
    NewVersion(&'a str),
}

/// Parse `contents` in the format `config_file` denotes.
///
/// Diagnostics are appended whether or not parsing succeeds, so a failed parse can still be
/// reported at its location in the file.
fn parse_config(
    config_file: &config::ConfigFile,
    contents: &str,
    file_id: diagnostics::FileId,
    diagnostics: &mut Vec<codespan_reporting::diagnostic::Diagnostic<diagnostics::FileId>>,
) -> Result<Option<config::Config>, config::Error> {
    use diagnostics::ToDiagnostics;
    let strict = true;
    let path = config_file.path.clone();
    match config_file.format {
        config::ConfigFormat::Toml => {
            let res = config::Config::from_pyproject_toml(contents, file_id, strict, diagnostics);
            if let Err(ref err) = res {
                diagnostics.extend(err.to_diagnostics(file_id));
            }
            res.map_err(|source| config::Error::Toml { source, path })
        }
        config::ConfigFormat::BumpversionCfg => {
            let options = config::ini::Options::default();
            let res = config::Config::from_ini(contents, options, file_id, strict, diagnostics);
            if let Err(ref err) = res {
                diagnostics.extend(err.to_diagnostics(file_id));
            }
            res.map_err(|source| config::Error::Ini { source, path })
        }
        config::ConfigFormat::SetupCfg => {
            let options = config::ini::Options::default();
            let res =
                config::Config::from_setup_cfg_ini(contents, options, file_id, strict, diagnostics);
            if let Err(ref err) = res {
                diagnostics.extend(err.to_diagnostics(file_id));
            }
            res.map_err(|source| config::Error::Ini { source, path })
        }
        config::ConfigFormat::CargoToml => Ok(None),
    }
}

/// Find config file in one of the default config file locations.
///
/// When `config_file` is given, only that file is considered and the usual
/// candidate list in `dir` is skipped entirely.
///
/// The returned path is canonical, so a symlinked config is the file it points to from here on.
///
/// # Errors
///
/// Returns [`config::Error`] if a discovered configuration file cannot be resolved, read or
/// parsed.
pub async fn find_config<W>(
    dir: &Path,
    config_file: Option<&Path>,
    config_overrides: &config::GlobalConfig,
    printer: &diagnostics::Printer<W>,
) -> Result<Option<(config::ConfigFile, config::FinalizedConfig)>, config::Error>
where
    W: codespan_reporting::term::WriteStyle + Send + Sync + 'static,
    // W: codespan_reporting::term::termcolor::WriteColor + Send + Sync + 'static,
{
    let config_files: Vec<config::ConfigFile> = match config_file {
        Some(path) => vec![config::ConfigFile::from_path(path.to_path_buf())],
        None => config::config_file_locations(dir).collect(),
    };

    let config_files = futures::stream::iter(config_files)
        .then(|config_file| async move {
            if !config_file.path.is_file() {
                return Ok(None);
            }
            let path = config_file
                .path
                .canonicalize()
                .map_err(|source| IoError::new(source, &config_file.path))
                .map_err(config::Error::from)?;
            let config_file = config::ConfigFile {
                path,
                ..config_file
            };
            let config = tokio::fs::read_to_string(&config_file.path)
                .await
                .map_err(|source| IoError::new(source, &config_file.path))
                .map_err(config::Error::from)?;

            let file_id = printer.add_source_file(&config_file.path, config.clone());

            let parsed_config_file = config_file.clone();
            let parse_config_task = tokio::task::spawn_blocking(move || {
                let mut diagnostics = vec![];
                let config_res =
                    parse_config(&parsed_config_file, &config, file_id, &mut diagnostics);
                (config_res, diagnostics)
            });

            let (config_res, diagnostics) = parse_config_task.await?;

            // Emitted before the result is inspected: a parse error is reported at
            // its location in the file, not only by its message.
            for diagnostic in &diagnostics {
                printer.emit(diagnostic).map_err(diagnostics::Error::from)?;
            }

            config_res.map(|config| config.map(|config| (config_file, config)))
        })
        .filter_map(|res| async move { res.transpose() });

    futures::pin_mut!(config_files);

    config_files
        .next()
        .await
        .transpose()?
        .map(|(config_file, mut config)| {
            use crate::config::MergeWith;

            let mut global_config = config_overrides.clone();
            global_config.merge_with(&config.global);
            config.global = global_config;

            Ok::<_, config::Error>((config_file, config.finalize()))
        })
        .transpose()
}

/// Errors that can occur when performing a version bump.
///
/// This includes missing versions, hook failures, serialization errors,
/// file replacement failures, and version control errors.
#[derive(thiserror::Error, Debug)]
pub enum BumpError<VCS>
where
    VCS: VersionControlSystem,
{
    /// Current version was not found in configuration or tags.
    #[error("missing current version")]
    MissingCurrentVersion,
    /// No previous tagged version is available for finalization.
    #[error("cannot finalize without a previous tagged version")]
    MissingPreviousVersion,
    /// The configured version already matches the latest tag.
    #[error("version {0} is already tagged")]
    AlreadyFinalized(String),
    /// Parsed version string was empty or invalid.
    #[error("version is empty")]
    EmptyVersion,
    /// A configured setup hook failed.
    #[error("setup hook failed")]
    SetupHook(#[source] crate::hooks::Error),
    /// A configured pre-commit hook failed.
    #[error("pre-commit hook failed")]
    PreCommitHook(#[source] crate::hooks::Error),
    /// A configured post-commit hook failed.
    #[error("post-commit hook failed")]
    PostCommitHook(#[source] crate::hooks::Error),
    /// An error occurred while bumping the version component.
    #[error("failed to bump version")]
    Bump(#[from] crate::version::BumpError),
    /// Failed to serialize the new version string.
    #[error("failed to serialize version")]
    Serialize(#[from] crate::version::SerializeError),
    /// Error replacing version in project files.
    #[error("failed to replace version")]
    ReplaceVersion(#[from] crate::files::ReplaceVersionError),
    /// A template could not be rendered.
    #[error(transparent)]
    Format(#[from] f_string::FormatError),
    /// `commit_args` cannot be split like a shell command line.
    #[error("commit_args has an unclosed quote or a trailing backslash: {0}")]
    InvalidCommitArgs(String),
    /// An `additional_files` entry could not be resolved.
    #[error("failed to resolve additional_files")]
    AdditionalFiles(#[source] crate::files::GlobError),
    /// The repository does not track every file that holds the version.
    ///
    /// No version was written yet.
    #[error("failed to find every release file in git")]
    CheckTracked(#[source] VCS::Error),
    /// Staging the release files failed.
    ///
    /// The version changes are still in the working tree.
    #[error("failed to stage the release files")]
    Add(#[source] VCS::Error),
    /// Creating the release commit failed.
    ///
    /// The version changes are still in the working tree.
    #[error("failed to create the release commit")]
    Commit(#[source] VCS::Error),
    /// Creating the release tag failed.
    ///
    /// The release commit already exists.
    #[error("failed to create the release tag")]
    Tag(#[source] VCS::Error),
}

/// The commit and the tag of a release.
///
/// They are rendered before the first write, so a template that cannot be rendered does not stop
/// the bump halfway.
#[derive(Debug)]
pub struct Release {
    /// The commit, unless the config disables it.
    pub commit: Option<ReleaseCommit>,
    /// The tag, unless the config disables it.
    pub tag: Option<ReleaseTag>,
}

impl Release {
    fn tag_name(&self) -> Option<&str> {
        self.tag.as_ref().map(|tag| tag.name.as_str())
    }
}

/// The commit of a [`Release`].
#[derive(Debug)]
pub struct ReleaseCommit {
    /// The commit message.
    pub message: String,
    /// The arguments for `git commit` besides the message.
    pub args: Vec<String>,
}

/// The tag of a [`Release`].
#[derive(Debug)]
pub struct ReleaseTag {
    /// The name of the tag.
    pub name: String,
    /// The message of the tag.
    pub message: String,
}

/// Manager for performing version bumps in a repository.
///
/// Holds the VCS interface, configuration, and file mappings needed to
/// update version numbers, run hooks, and commit/tag changes.
#[derive(Debug)]
pub struct BumpVersion<VCS, L> {
    /// Interface to the version control system (e.g., Git).
    pub repo: VCS,
    /// Finalized bumpversion configuration.
    pub config: config::FinalizedConfig,
    /// Logger for outputting messages and diffs.
    pub logger: L,
    /// Metadata about the current tag and repository revision.
    pub tag_and_revision: TagAndRevision,
    /// Mapping of files to their associated version change instructions.
    pub file_map: FileMap,
    /// Component definitions for parsing and serializing versions.
    pub components: config::version::VersionComponentConfigs,
    /// The configuration file to rewrite and commit, if it belongs to the repository.
    pub config_file: Option<config::ConfigFile>,
}

/// Apply configured version modifications to all configured files.
///
/// Returns a list of file paths paired with their modifications (or `None` if no changes were made).
///
/// # Errors
///
/// Returns [`BumpError`] if a configured file cannot be read or written, or its replacement cannot
/// be rendered.
pub async fn apply_modifications<'a, VCS, S>(
    configured_files: &'a IndexMap<PathBuf, Vec<config::change::FileChange>>,
    current_version: &version::Version,
    new_version: &version::Version,
    ctx_with_new_version: &HashMap<String, String, S>,
    dry_run: bool,
) -> Result<Vec<(&'a PathBuf, Option<files::Modification>)>, BumpError<VCS>>
where
    VCS: VersionControlSystem,
    S: std::hash::BuildHasher + Clone,
{
    let mut modifications: Vec<(&PathBuf, Option<files::Modification>)> =
        futures::stream::iter(configured_files.iter())
            .map(|file| async move { file })
            .buffer_unordered(8)
            .then(|(path, change)| {
                let current_version = current_version.clone();
                let new_version = new_version.clone();
                let ctx_with_new_version = ctx_with_new_version.clone();
                async move {
                    debug_assert!(path.is_absolute());
                    let modification = files::replace_version_in_file(
                        path,
                        change,
                        &current_version,
                        &new_version,
                        &ctx_with_new_version,
                        dry_run,
                    )
                    .await?;
                    Ok::<_, BumpError<VCS>>((path, modification))
                }
            })
            .try_collect()
            .await?;

    modifications.sort_by_key(|(path, _)| (*path).clone());
    Ok(modifications)
}

impl<VCS, L> BumpVersion<VCS, L>
where
    VCS: VersionControlSystem,
    L: logging::Log,
{
    fn configured_files(&self) -> FileMap {
        files::files_to_modify(&self.config, self.file_map.clone()).collect()
    }

    /// The files that hold the version: the configured files and the config file.
    ///
    /// They are insertion-ordered, because the verbose report lists them in this order and must
    /// not differ between identical runs.
    fn version_files<'a>(&'a self, configured_files: &'a FileMap) -> IndexSet<&'a Path> {
        configured_files
            .keys()
            .map(PathBuf::as_path)
            .chain(self.config_file.iter().map(|file| file.path.as_path()))
            .collect()
    }

    /// Fail if git does not know a version file, because staging it would stop the bump halfway.
    ///
    /// A version file has to be tracked.
    /// If a plain `additional_files` entry names it, it can also be new, unless git ignores it.
    async fn check_version_files(&self, configured_files: &FileMap) -> Result<(), VCS::Error> {
        let additional_files = self.config.global.additional_files.as_deref();
        let (named, others): (Vec<&Path>, Vec<&Path>) = self
            .version_files(configured_files)
            .into_iter()
            .partition(|file| {
                let mut entries = additional_files.unwrap_or_default().iter();
                entries.any(|entry| {
                    !files::is_glob_pattern(entry) && self.repo.path().join(entry) == *file
                })
            });
        if !named.is_empty() {
            self.repo.check_not_ignored(named).await?;
        }
        self.repo.check_tracked(others).await
    }

    fn additional_files(&self) -> Result<Vec<PathBuf>, BumpError<VCS>> {
        let entries = self
            .config
            .global
            .additional_files
            .as_deref()
            .unwrap_or_default();
        files::resolve_additional_files(entries, self.repo.path())
            .map_err(BumpError::AdditionalFiles)
    }

    /// Render the commit and the tag that the config asks for.
    fn release(&self, context: &HashMap<String, String>) -> Result<Release, BumpError<VCS>> {
        let global = &self.config.global;
        let commit = if global.commit {
            let commit_args = global.commit_args.as_deref().unwrap_or_default();
            let mut args = shlex::split(commit_args)
                .ok_or_else(|| BumpError::InvalidCommitArgs(commit_args.to_string()))?;
            if global.commit_all {
                args.insert(0, "--all".to_string());
            }
            let message = global.commit_message.format(context, true)?;
            Some(ReleaseCommit { message, args })
        } else {
            None
        };
        let tag = if global.tag {
            Some(ReleaseTag {
                name: global.tag_name.format(context, true)?,
                message: global.tag_message.format(context, true)?,
            })
        } else {
            None
        };
        Ok(Release { commit, tag })
    }

    async fn apply_version_bump(
        &self,
        bump: Bump<'_>,
        current_version: version::Version,
        current_version_serialized: &str,
        new_version: version::Version,
        new_version_serialized: String,
    ) -> Result<(), BumpError<VCS>> {
        if current_version_serialized == new_version_serialized {
            tracing::info!(
                version = new_version_serialized,
                "next version matches current version"
            );
            return Ok(());
        }

        if self.config.global.dry_run {
            tracing::info!("dry run active, won't touch any files.");
        }

        let mut configured_files = self.configured_files();

        // filter the files that are not valid for this bump
        if let Bump::Component(version_component_to_bump) = bump {
            for changes in configured_files.values_mut() {
                changes.retain(|change| change.will_bump_component(version_component_to_bump));
                changes.retain(|change| !change.will_not_bump_component(version_component_to_bump));
            }
        }

        let ctx_with_new_version: HashMap<String, String> = context::get_context(
            Some(&self.tag_and_revision),
            Some(&current_version),
            Some(&new_version),
            Some(current_version_serialized),
            Some(&new_version_serialized),
        )
        .collect();

        let configured_files = Arc::new(configured_files);

        // Hooks see the name of the tag this bump is about to create rather than the one already
        // in the repository.
        let release = self.release(&ctx_with_new_version)?;

        if self.config.global.commit && !self.config.global.dry_run {
            self.check_version_files(&configured_files)
                .await
                .map_err(BumpError::CheckTracked)?;
        }

        let modifications = apply_modifications(
            &configured_files,
            &current_version,
            &new_version,
            &ctx_with_new_version,
            self.config.global.dry_run,
        )
        .await?;

        for (path, modification) in modifications {
            self.logger.log(Verbosity::Low, "");
            self.logger.log_modification(path, modification);
        }

        if let Some(ref config_file) = self.config_file {
            let modification = self
                .update_config_file(config_file, &ctx_with_new_version)
                .await?;
            self.logger.log(Verbosity::Low, "");
            self.logger
                .log_modification(&config_file.path, modification);
        }

        self.run_pre_commit_hooks(
            Some(&current_version),
            Some(&new_version),
            &new_version_serialized,
            release.tag_name(),
        )
        .await
        .map_err(BumpError::PreCommitHook)?;

        let additional_files = self.additional_files()?;

        // TODO: warn for files that dirty but not in either configured or additional files
        self.commit_changes(
            &configured_files,
            &additional_files,
            current_version_serialized.to_string(),
            new_version_serialized.clone(),
            &release,
        )
        .await?;

        self.run_post_commit_hooks(
            Some(&current_version),
            Some(&new_version),
            &new_version_serialized,
            release.tag_name(),
        )
        .await
        .map_err(BumpError::PostCommitHook)?;

        Ok(())
    }

    /// Bump the desired version component to the next value or set the version to `new_version`.
    ///
    /// # Errors
    /// - When the no current version is present.
    /// - When the current or next version are empty.
    /// - When one of the user-provided setup, pre, or post-commit hooks fails.
    /// - When the current version component cannot be bumped.
    /// - When the next version cannot be serialized.
    /// - When a version in a file cannot be replaced.
    pub async fn bump(&self, bump: Bump<'_>) -> Result<(), BumpError<VCS>> {
        let current_version_serialized = self
            .config
            .global
            .current_version
            .as_ref()
            .ok_or_else(|| BumpError::MissingCurrentVersion)?;

        tracing::debug!(
            version = current_version_serialized,
            "parsing current version"
        );

        let parse_version_pattern = &self.config.global.parse_version_pattern;
        let version_spec = version::VersionSpec::from_components(self.components.clone());
        let current_version = version::Version::parse(
            current_version_serialized,
            parse_version_pattern,
            &version_spec,
        );
        // let current_version = self.current_version()?;
        let current_version = current_version.ok_or_else(|| BumpError::EmptyVersion)?;

        self.logger
            .log(Verbosity::Low, &format!("{}", "[current version]".blue()));
        self.logger.log(
            Verbosity::Low,
            &format!("\t{}", current_version_serialized.yellow().bold()),
        );
        self.logger.log(
            Verbosity::Medium,
            &format!(
                "\t{}",
                crate::logging::format_version(&current_version, Color::Cyan)
            ),
        );

        self.run_setup_hooks(Some(&current_version))
            .await
            .map_err(BumpError::SetupHook)?;

        let new_version = match bump {
            Bump::Component(comp_name) => {
                tracing::info!(
                    component = comp_name.to_string(),
                    "attempting to increment version component"
                );
                current_version.bump(comp_name).map_err(Into::into)
            }
            Bump::NewVersion(new_version) => {
                tracing::info!(new_version, "parse new version");
                version::Version::parse(new_version, parse_version_pattern, &version_spec)
                    .ok_or_else(|| BumpError::EmptyVersion)
            }
        }?;

        tracing::info!(new_version = new_version.to_string(), "next version");

        let ctx_without_new_version: HashMap<String, String> = context::get_context(
            Some(&self.tag_and_revision),
            Some(&current_version),
            None,
            Some(current_version_serialized),
            None,
        )
        .collect();

        let serialize_version_patterns = &self.config.global.serialize_version_patterns;
        let new_version_serialized =
            new_version.serialize(serialize_version_patterns, &ctx_without_new_version)?;
        tracing::info!(version = new_version_serialized, "next version");

        self.logger
            .log(Verbosity::Low, &format!("{}", "[new version]".blue()));
        self.logger.log(
            Verbosity::Low,
            &format!("\t{}", new_version_serialized.yellow().bold()),
        );
        self.logger.log(
            Verbosity::Medium,
            &format!(
                "\t{}",
                crate::logging::format_version(&new_version, Color::Cyan)
            ),
        );

        self.apply_version_bump(
            bump,
            current_version,
            current_version_serialized,
            new_version,
            new_version_serialized,
        )
        .await
    }

    /// Finalizes a version bump that is already applied to the working tree.
    ///
    /// The latest VCS tag supplies the previous version, and the configured current version is the
    /// release target.
    /// This method does not replace version strings or rerun setup hooks.
    /// It reruns pre-commit hooks before committing configured and additional files, creates the
    /// configured tag, and then runs post-commit hooks.
    ///
    /// # Errors
    ///
    /// Returns an error when either version is unavailable or invalid, the configured version is
    /// already tagged, a hook fails, a template cannot be rendered, or the VCS operation fails.
    pub async fn finalize(&self) -> Result<(), BumpError<VCS>> {
        let new_version_serialized = self
            .config
            .global
            .current_version
            .as_ref()
            .ok_or(BumpError::MissingCurrentVersion)?;
        let current_version_serialized = self
            .tag_and_revision
            .tag
            .as_ref()
            .map(|tag| &tag.current_version)
            .ok_or(BumpError::MissingPreviousVersion)?;

        if current_version_serialized == new_version_serialized {
            return Err(BumpError::AlreadyFinalized(new_version_serialized.clone()));
        }

        let parse_version_pattern = &self.config.global.parse_version_pattern;
        let version_spec = version::VersionSpec::from_components(self.components.clone());
        let current_version = version::Version::parse(
            current_version_serialized,
            parse_version_pattern,
            &version_spec,
        )
        .ok_or(BumpError::EmptyVersion)?;
        let new_version =
            version::Version::parse(new_version_serialized, parse_version_pattern, &version_spec)
                .ok_or(BumpError::EmptyVersion)?;

        let context: HashMap<String, String> = context::get_context(
            Some(&self.tag_and_revision),
            Some(&current_version),
            Some(&new_version),
            Some(current_version_serialized),
            Some(new_version_serialized),
        )
        .collect();
        let release = self.release(&context)?;

        self.run_pre_commit_hooks(
            Some(&current_version),
            Some(&new_version),
            new_version_serialized,
            release.tag_name(),
        )
        .await
        .map_err(BumpError::PreCommitHook)?;

        let configured_files = self.configured_files();
        let additional_files = self.additional_files()?;
        self.commit_changes(
            &configured_files,
            &additional_files,
            current_version_serialized.clone(),
            new_version_serialized.clone(),
            &release,
        )
        .await?;

        self.run_post_commit_hooks(
            Some(&current_version),
            Some(&new_version),
            new_version_serialized,
            release.tag_name(),
        )
        .await
        .map_err(BumpError::PostCommitHook)?;

        Ok(())
    }

    /// Update the version string in the bumpversion configuration file.
    ///
    /// Detects the file format (INI or TOML), applies version replacement using the provided
    /// template context, and writes the file if modified (unless dry-run is enabled).
    /// Supports:
    /// - `.bumpversion.cfg` and `setup.cfg` (INI)
    /// - `.bumpversion.toml` and `pyproject.toml` (TOML)
    ///
    /// # Arguments
    /// * `config_file` - The configuration file variant indicating path and format.
    /// * `ctx` - Mapping of template variables for version substitution.
    ///
    /// # Returns
    /// * `Ok(Some(modification))` when the file was updated and a diff is available.
    /// * `Ok(None)` when bumpversion does not write the format.
    ///
    /// # Errors
    /// Returns `BumpError::ReplaceVersion` if the version replacement fails due to
    /// I/O, serialization, or template errors.
    pub async fn update_config_file<K, V>(
        &self,
        config_file: &config::ConfigFile,
        ctx: &HashMap<K, V>,
    ) -> Result<Option<files::Modification>, BumpError<VCS>>
    where
        K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
        V: AsRef<str> + std::fmt::Debug,
    {
        let path = &config_file.path;
        let dry_run = self.config.global.dry_run;
        let modification = match config_file.format {
            config::ConfigFormat::SetupCfg | config::ConfigFormat::BumpversionCfg => {
                config::ini::replace_version(path, &self.config, ctx, dry_run).await
            }
            config::ConfigFormat::Toml => {
                config::toml::replace_version(path, &self.config, ctx, dry_run).await
            }
            config::ConfigFormat::CargoToml => Ok(None),
        }?;
        Ok(modification)
    }

    /// Stage the release files.
    ///
    /// `tracked` has only its changes to already tracked files staged, while `explicit` is staged
    /// in full, untracked files included.
    async fn stage(
        &self,
        tracked: &IndexSet<&Path>,
        explicit: &IndexSet<&Path>,
    ) -> Result<(), BumpError<VCS>> {
        // Without any path, `git add --update` stages every change in the repository.
        if !tracked.is_empty() {
            self.repo.add(tracked).await.map_err(BumpError::Add)?;
        }
        if !explicit.is_empty() {
            self.repo.add_all(explicit).await.map_err(BumpError::Add)?;
        }
        Ok(())
    }

    /// Stage and commit versioned files, and optionally create a VCS tag.
    ///
    /// This will:
    /// 1. Collect files modified according to `configured_files` and any `additional_files`.
    /// 2. Stage these files along with the configuration file if present.
    /// 3. Commit with the configured commit message and arguments, along with every other modified
    ///    tracked file if `commit_all` is set.
    /// 4. If tagging is enabled in config, create a new tag with the configured name and message.
    ///
    /// # Arguments
    /// * `configured_files` - Map of file paths to their version change instructions.
    /// * `additional_files` - Extra paths to include in the commit. Unlike the configured files,
    ///   these are staged with untracked files included, so a file a hook creates or renames
    ///   below a listed path is committed too.
    /// * `current_version_serialized` - Previous version string before bump.
    /// * `next_version_serialized` - New version string after bump.
    /// * `release` - The commit and the tag to create.
    ///
    /// # Errors
    /// Returns [`BumpError::Add`], [`BumpError::Commit`], or [`BumpError::Tag`] for the VCS step
    /// that failed, so a caller can tell whether the changes are still uncommitted.
    pub async fn commit_changes(
        &self,
        configured_files: &IndexMap<PathBuf, Vec<config::change::FileChange>>,
        additional_files: &[impl AsRef<Path>],
        current_version_serialized: String,
        next_version_serialized: String,
        release: &Release,
    ) -> Result<(), BumpError<VCS>> {
        // Listing a path in `additional_files` opts in to everything under it, new files included.
        // The remaining version files only have their changes staged.
        let explicit_paths: IndexSet<&Path> = additional_files
            .iter()
            .map(std::convert::AsRef::as_ref)
            .collect();
        let mut files_to_commit = self.version_files(configured_files);
        files_to_commit.retain(|path| !explicit_paths.contains(path));

        if let Some(commit) = &release.commit {
            self.logger
                .log(Verbosity::Low, &format!("{}", "[commit]".magenta()));

            let commit_all = self.config.global.commit_all;
            let added = files_to_commit
                .iter()
                .chain(&explicit_paths)
                .map(|path| path.to_string_lossy())
                .chain(commit_all.then_some("all modified tracked files".into()));
            for name in added {
                self.logger.log(
                    Verbosity::Low,
                    &format!("\t{} {}", "   add".dimmed(), name.cyan()),
                );
            }
            if !self.config.global.dry_run {
                self.stage(&files_to_commit, &explicit_paths).await?;
            }

            tracing::info!(msg = commit.message, "commit");

            self.logger.log(
                Verbosity::Low,
                &format!("\t{} {}", "commit".dimmed(), commit.message.cyan()),
            );

            if !self.config.global.dry_run {
                // Only the commit-specific variables. `git` inherits the rest from
                // this process, so copying them in adds nothing and would expose
                // them in any `Debug` rendering of the command.
                let env = [
                    ("HGENCODING".to_string(), "utf-8".to_string()),
                    (
                        "BUMPVERSION_CURRENT_VERSION".to_string(),
                        current_version_serialized,
                    ),
                    (
                        "BUMPVERSION_NEW_VERSION".to_string(),
                        next_version_serialized,
                    ),
                ];
                self.repo
                    .commit(commit.message.as_str(), commit.args.clone(), env)
                    .await
                    .map_err(BumpError::Commit)?;
            }
        }

        if let Some(tag) = &release.tag {
            let sign_tag = self.config.global.sign_tags;
            let ReleaseTag {
                name: tag_name,
                message: tag_message,
            } = tag;

            tracing::info!(msg = tag_message, name = tag_name, "tag");

            let existing_tags = self.repo.tags().await.map_err(BumpError::Tag)?;

            self.logger
                .log(Verbosity::Low, &format!("{}", "[tag]".magenta()));

            if existing_tags.contains(tag_name) {
                self.logger.log(
                    Verbosity::Low,
                    &format!(
                        "\t{}",
                        format!("tag {tag_name} already exists and will not be created").dimmed()
                    ),
                );
                tracing::warn!("tag {tag_name:?} already exists and will not be created");
            } else {
                self.logger.log(
                    Verbosity::Low,
                    &format!("\t{}{}", "tag = ".dimmed(), tag_name.yellow()),
                );
                self.logger.log(
                    Verbosity::Low,
                    &format!("\t{}{}", "message = ".dimmed(), tag_message.yellow()),
                );
                self.logger.log(
                    Verbosity::Low,
                    &format!("\t{}{}", "sign = ".dimmed(), sign_tag.to_string().yellow()),
                );
                if !self.config.global.dry_run {
                    self.repo
                        .tag(tag_name.as_str(), Some(tag_message), sign_tag)
                        .await
                        .map_err(BumpError::Tag)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    //! Crate-level testing utilities.

    use similar_asserts::assert_eq as sim_assert_eq;

    macro_rules! sim_assert_eq_sorted {
        ($left:expr, $right:expr $(,)?) => {
            $left.sort();
            $right.sort();
            similar_asserts::assert_eq!($left, $right);
        };
        ($left:expr, $right:expr, $($arg:tt)+) => {
            $left.sort();
            $right.sort();
            similar_asserts::assert_eq!($left, $right, $($arg)+);
        };
    }
    pub(crate) use sim_assert_eq_sorted;

    static INIT: std::sync::Once = std::sync::Once::new();

    /// Initialize test
    ///
    /// This ensures `color_eyre` is setup once.
    pub(crate) fn init() {
        INIT.call_once(|| {
            color_eyre::install().ok();
        });
    }

    #[test]
    fn test_verbosity_ord() {
        use super::Verbosity;

        let mut verbosities = [Verbosity::Medium, Verbosity::Low, Verbosity::High];
        verbosities.sort();
        sim_assert_eq!(
            verbosities,
            [Verbosity::Low, Verbosity::Medium, Verbosity::High]
        );
    }
}
