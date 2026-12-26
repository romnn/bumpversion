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
//! let (config_file, config) = bumpversion::find_config(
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
//! // find the files to change
//! let file_map = bumpversion::files::resolve_files(&config, &[], false, repo.path())?;
//!
//! let TagAndRevision { tag, revision } =
//!   repo.latest_tag_and_revision(
//!     &config.global.tag_name,
//!     &config.global.parse_version_pattern,
//!   ).await?;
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
use futures::stream::StreamExt;
use indexmap::IndexSet;
use logging::{LogExt, Verbosity};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    let path = config_file.path.clone();
    match config_file.format {
        config::ConfigFormat::Toml | config::ConfigFormat::PyprojectToml => {
            let res = config::Config::from_pyproject_toml(contents, file_id, diagnostics);
            if let Err(ref err) = res {
                diagnostics.extend(err.to_diagnostics(file_id));
            }
            res.map_err(|source| config::Error::Toml { source, path })
        }
        config::ConfigFormat::BumpversionCfg => {
            let res = config::Config::from_ini(contents, file_id, diagnostics);
            if let Err(ref err) = res {
                diagnostics.extend(err.to_diagnostics(file_id));
            }
            res.map_err(|source| config::Error::Ini { source, path })
        }
        config::ConfigFormat::SetupCfg => {
            let res = config::Config::from_setup_cfg_ini(contents, file_id, diagnostics);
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
            let path = match config_file.path.canonicalize() {
                Ok(path) if path.is_file() => path,
                Ok(_) => return Ok(None),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(source) => return Err(IoError::new(source, &config_file.path).into()),
            };
            let config_file = config::ConfigFile {
                path,
                ..config_file
            };
            // Like Python, so that a value with several lines is the same with Windows line endings.
            let config = files::read(&config_file.path).await?.replace("\r\n", "\n");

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
    /// The `calver_format` of a component is invalid.
    #[error(transparent)]
    Calver(#[from] version::InvalidCalverFormat),
    /// The current or the new version does not match the `parse` pattern.
    #[error(transparent)]
    InvalidVersion(#[from] version::InvalidVersion),
    /// A version cannot be filled into a hook command.
    #[error(transparent)]
    HookPlaceholder(#[from] hooks::UnsafeValue),
    /// A configured setup hook failed.
    #[error("setup hook failed")]
    SetupHook(#[source] command::Error),
    /// A configured pre-commit hook failed.
    #[error("pre-commit hook failed")]
    PreCommitHook(#[source] command::Error),
    /// A configured post-commit hook failed.
    #[error("post-commit hook failed")]
    PostCommitHook(#[source] command::Error),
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
    /// The tag name could not be checked.
    #[error("failed to check the tag name")]
    CheckTagName(#[source] VCS::Error),
    /// Git does not accept a rendered `tag_name` or an entry of `moveable_tags`.
    #[error("{key} renders to {name:?}, which is not a valid tag name")]
    InvalidTagName {
        /// The config key of the template.
        key: &'static str,
        /// The rendered name.
        name: String,
    },
    /// The repository already has the tag that the release would create.
    ///
    /// Nothing was written yet.
    #[error("tag {0:?} already exists")]
    TagExists(String),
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
    /// Moving one of the `moveable_tags` failed.
    ///
    /// The release commit and its tag already exist.
    #[error("failed to move a tag to the release")]
    MoveTag(#[source] VCS::Error),
    /// Pushing a tag failed.
    ///
    /// The release commit and all tags already exist in the repository.
    #[error("failed to push the release tags")]
    PushTag(#[source] VCS::Error),
}

/// The commit and the tag of a release, and the hooks around them.
///
/// They are rendered before the first write, so a template that cannot be rendered does not stop
/// the bump halfway.
#[derive(Debug)]
struct Release {
    /// The commit, unless the config disables it.
    commit: Option<ReleaseCommit>,
    /// The tag, unless the config disables it.
    tag: Option<ReleaseTag>,
    pre_commit_hooks: Vec<String>,
    post_commit_hooks: Vec<String>,
}

impl Release {
    fn tag_name(&self) -> Option<&str> {
        self.tag.as_ref().map(|tag| tag.name.as_str())
    }
}

/// The commit of a [`Release`].
#[derive(Debug)]
struct ReleaseCommit {
    /// The commit message.
    message: String,
    /// The arguments for `git commit` besides the message.
    args: Vec<String>,
}

/// The tag of a [`Release`].
#[derive(Debug)]
struct ReleaseTag {
    /// The name of the tag.
    name: String,
    /// The message of the tag.
    message: String,
    /// The other tags to move to the release.
    moveable: Vec<String>,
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
    /// The files to change and how, see [`files::resolve_files`].
    pub file_map: FileMap,
    /// Component definitions for parsing and serializing versions.
    pub components: config::version::VersionComponentConfigs,
    /// The configuration file to rewrite and commit, if it belongs to the repository.
    pub config_file: Option<config::ConfigFile>,
}

/// Whether every entry for a file allows that it does not exist.
fn may_be_missing(changes: &[config::FinalizedFileConfig]) -> bool {
    changes.iter().all(|change| change.ignore_missing_file)
}

impl<VCS, L> BumpVersion<VCS, L>
where
    VCS: VersionControlSystem,
    L: logging::Log,
{
    /// The files that hold the version: the configured files and the config file.
    ///
    /// Git stages a symlink as the link it is, so the file that it leads to is listed as well.
    /// A missing file that `ignore_missing_files` allows is left out, because git may not know it.
    ///
    /// They are insertion-ordered, because the verbose report lists them in this order and must
    /// not differ between identical runs.
    fn version_files(&self, configured_files: &FileMap) -> Result<IndexSet<PathBuf>, IoError> {
        let config_file = self.config_file.iter().map(|file| &file.path);
        let mut version_files = IndexSet::new();
        for path in configured_files.keys().chain(config_file) {
            let target = match path.canonicalize() {
                Ok(target) => Some(target),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(source) => return Err(IoError::new(source, path)),
            };
            let changes = configured_files.get(path);
            if target.is_none() && changes.is_some_and(|changes| may_be_missing(changes)) {
                continue;
            }
            version_files.insert(path.clone());
            version_files.extend(target.filter(|_| path.is_symlink()));
        }
        Ok(version_files)
    }

    /// Fail if git does not know a version file, because staging it would stop the bump halfway.
    ///
    /// A version file has to be tracked.
    /// If a plain `additional_files` entry names it, it can also be new, unless git ignores it.
    async fn check_version_files(
        &self,
        version_files: &IndexSet<PathBuf>,
    ) -> Result<(), VCS::Error> {
        let (named, others): (Vec<&PathBuf>, Vec<&PathBuf>) =
            version_files.iter().partition(|file| {
                let mut entries = self.additional_entries().iter();
                entries.any(|entry| {
                    !files::is_glob_pattern(entry) && self.repo.path().join(entry) == **file
                })
            });
        if !named.is_empty() {
            self.repo.check_not_ignored(named).await?;
        }
        self.repo.check_tracked(others).await
    }

    /// The `additional_files` entries, which only a commit stages.
    fn additional_entries(&self) -> &[PathBuf] {
        let global = &self.config.global;
        let entries = global.additional_files.as_deref();
        entries.filter(|_| global.commit).unwrap_or_default()
    }

    fn additional_files(&self) -> Result<Vec<PathBuf>, BumpError<VCS>> {
        files::resolve_additional_files(self.additional_entries(), self.repo.path())
            .map_err(BumpError::AdditionalFiles)
    }

    /// Render a tag name from the template at a config key, and check that git accepts it.
    async fn render_tag_name(
        &self,
        key: &'static str,
        template: &f_string::PythonFormatString,
        context: &HashMap<String, String>,
    ) -> Result<String, BumpError<VCS>> {
        let name = template.format(context, true)?;
        let is_valid = self.repo.is_valid_tag_name(&name).await;
        if !is_valid.map_err(BumpError::CheckTagName)? {
            return Err(BumpError::InvalidTagName { key, name });
        }
        Ok(name)
    }

    /// Render the commit and the tag that the config asks for, and check the other settings that
    /// are used after the files have been rewritten.
    async fn release(&self, context: &HashMap<String, String>) -> Result<Release, BumpError<VCS>> {
        let global = &self.config.global;
        files::check_additional_files(self.additional_entries(), self.repo.path())
            .map_err(BumpError::AdditionalFiles)?;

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
            let name = self
                .render_tag_name("tag_name", &global.tag_name, context)
                .await?;
            let existing_tags = self.repo.tags().await.map_err(BumpError::CheckTagName)?;
            if existing_tags.contains(&name) {
                return Err(BumpError::TagExists(name));
            }
            let mut moveable = Vec::new();
            for template in &global.moveable_tags {
                let name = self.render_tag_name("moveable_tags", template, context);
                moveable.push(name.await?);
            }
            Some(ReleaseTag {
                name,
                message: global.tag_message.format(context, true)?,
                moveable,
            })
        } else {
            None
        };
        Ok(Release {
            commit,
            tag,
            pre_commit_hooks: hooks::fill_in(&global.pre_commit_hooks, context)?,
            post_commit_hooks: hooks::fill_in(&global.post_commit_hooks, context)?,
        })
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

        let mut configured_files = self.file_map.clone();

        // filter the files that are not valid for this bump
        if let Bump::Component(version_component_to_bump) = bump {
            configured_files.retain(|_, changes| {
                changes.retain(|change| change.applies_to(version_component_to_bump));
                !changes.is_empty()
            });
        }

        let ctx_with_new_version: HashMap<String, String> = context::get_context(
            Some(&self.tag_and_revision),
            Some(&current_version),
            Some(&new_version),
            Some(current_version_serialized),
            Some(&new_version_serialized),
        )
        .collect();

        // Hooks see the name of the tag this bump is about to create rather than the one already
        // in the repository.
        let release = self.release(&ctx_with_new_version).await?;

        // Listed before the hooks and the rewrite, which can delete a file or a link.
        let version_files = self
            .version_files(&configured_files)
            .map_err(files::ReplaceVersionError::from)?;
        let modifications = self
            .modifications(
                &configured_files,
                &current_version,
                &new_version,
                current_version_serialized,
                &new_version_serialized,
                &ctx_with_new_version,
            )
            .await?;

        if self.config.global.commit {
            self.check_version_files(&version_files)
                .await
                .map_err(BumpError::CheckTracked)?;
        }

        if !self.config.global.dry_run {
            let written = modifications.write().await;
            written.map_err(files::ReplaceVersionError::from)?;
        }
        for (path, modification) in modifications {
            self.logger.log(Verbosity::Low, "");
            self.logger.log_modification(&path, modification);
        }

        self.run_pre_commit_hooks(
            &release.pre_commit_hooks,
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
            &version_files,
            &additional_files,
            current_version_serialized.to_string(),
            new_version_serialized.clone(),
            &release,
        )
        .await?;

        self.run_post_commit_hooks(
            &release.post_commit_hooks,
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
        let version_spec = version::VersionSpec::from_components(self.components.clone())?;
        let current_version = version::Version::parse(
            current_version_serialized,
            parse_version_pattern,
            &version_spec,
        )?;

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

        let ctx_without_new_version: HashMap<String, String> = context::get_context(
            Some(&self.tag_and_revision),
            Some(&current_version),
            None,
            Some(current_version_serialized),
            None,
        )
        .collect();
        let setup_hooks =
            hooks::fill_in(&self.config.global.setup_hooks, &ctx_without_new_version)?;
        self.run_setup_hooks(&setup_hooks, Some(&current_version))
            .await
            .map_err(BumpError::SetupHook)?;

        let new_version = match bump {
            Bump::Component(comp_name) => {
                tracing::info!(
                    component = comp_name.to_string(),
                    "attempting to increment version component"
                );
                current_version.bump(comp_name)?
            }
            Bump::NewVersion(new_version) => {
                tracing::info!(new_version, "parse new version");
                version::Version::parse(new_version, parse_version_pattern, &version_spec)?
            }
        };

        tracing::info!(new_version = new_version.to_string(), "next version");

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
            .and_then(|tag| tag.current_version.as_ref())
            .ok_or(BumpError::MissingPreviousVersion)?;

        if current_version_serialized == new_version_serialized {
            return Err(BumpError::AlreadyFinalized(new_version_serialized.clone()));
        }

        let parse_version_pattern = &self.config.global.parse_version_pattern;
        let version_spec = version::VersionSpec::from_components(self.components.clone())?;
        let current_version = version::Version::parse(
            current_version_serialized,
            parse_version_pattern,
            &version_spec,
        )?;
        let new_version =
            version::Version::parse(new_version_serialized, parse_version_pattern, &version_spec)?;

        let context: HashMap<String, String> = context::get_context(
            Some(&self.tag_and_revision),
            Some(&current_version),
            Some(&new_version),
            Some(current_version_serialized),
            Some(new_version_serialized),
        )
        .collect();
        let release = self.release(&context).await?;
        let version_files = self
            .version_files(&self.file_map)
            .map_err(files::ReplaceVersionError::from)?;

        self.run_pre_commit_hooks(
            &release.pre_commit_hooks,
            Some(&current_version),
            Some(&new_version),
            new_version_serialized,
            release.tag_name(),
        )
        .await
        .map_err(BumpError::PreCommitHook)?;

        let additional_files = self.additional_files()?;
        self.commit_changes(
            &version_files,
            &additional_files,
            current_version_serialized.clone(),
            new_version_serialized.clone(),
            &release,
        )
        .await?;

        self.run_post_commit_hooks(
            &release.post_commit_hooks,
            Some(&current_version),
            Some(&new_version),
            new_version_serialized,
            release.tag_name(),
        )
        .await
        .map_err(BumpError::PostCommitHook)?;

        Ok(())
    }

    /// Work out the changes to the configured files and the config file, without writing them.
    ///
    /// The paths are resolved here, after the setup hooks, which may change where they lead.
    /// The changes to a file are made in the order of `configured_files`, and the versions in the
    /// config file are replaced last.
    ///
    /// The files are sorted by path and followed by the config file, unless it is one of them.
    async fn modifications(
        &self,
        configured_files: &FileMap,
        current_version: &version::Version,
        new_version: &version::Version,
        current_version_serialized: &str,
        new_version_serialized: &str,
        ctx: &HashMap<String, String>,
    ) -> Result<files::Modifications, files::ReplaceVersionError> {
        let missing = |path: &Path| files::ReplaceVersionError::Missing {
            path: path.to_path_buf(),
        };

        let mut modifications = files::Modifications::default();
        for (path, changes) in configured_files {
            match modifications.open(path).await? {
                Some(modification) => {
                    files::replace_version(
                        path,
                        modification,
                        changes,
                        current_version,
                        new_version,
                        &self.config.global.serialize_version_patterns,
                        ctx,
                    )?;
                }
                None if may_be_missing(changes) => {
                    tracing::info!(?path, "file not found");
                }
                None => return Err(missing(path)),
            }
        }
        modifications.sort_by_path();

        if let Some(config_file) = &self.config_file {
            let path = config_file.path.as_path();
            let modification = modifications.open(path).await?;
            let modification = modification.ok_or_else(|| missing(path))?;
            match config_file.format {
                config::ConfigFormat::SetupCfg | config::ConfigFormat::BumpversionCfg => {
                    config::ini::replace_version(modification, new_version_serialized)?;
                }
                config::ConfigFormat::Toml => {
                    config::toml::replace_version(modification, new_version_serialized)?;
                }
                config::ConfigFormat::PyprojectToml => {
                    config::toml::replace_version(modification, new_version_serialized)?;
                    config::toml::replace_project_version(
                        modification,
                        current_version_serialized,
                        new_version_serialized,
                    )?;
                }
                // bumpversion does not write this format yet.
                config::ConfigFormat::CargoToml => {}
            }
        }

        Ok(modifications)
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
    /// 1. Collect the `version_files` and any `additional_files`.
    /// 2. Stage these files.
    /// 3. Commit with the configured commit message and arguments, along with every other modified
    ///    tracked file if `commit_all` is set.
    /// 4. If tagging is enabled in config, create a new tag with the configured name and message,
    ///    move the `moveable_tags`, and push the tags that belong on `origin`.
    ///
    /// # Arguments
    /// * `version_files` - The files that hold the version.
    /// * `additional_files` - Extra paths to include in the commit. Unlike the version files,
    ///   these are staged with untracked files included, so a file a hook creates or renames
    ///   below a listed path is committed too.
    /// * `current_version_serialized` - Previous version string before bump.
    /// * `next_version_serialized` - New version string after bump.
    /// * `release` - The commit and the tag to create.
    ///
    /// # Errors
    /// Returns [`BumpError::Add`], [`BumpError::Commit`], [`BumpError::Tag`],
    /// [`BumpError::MoveTag`], or [`BumpError::PushTag`] for the VCS step that failed, so a caller
    /// can tell whether the changes are still uncommitted.
    async fn commit_changes(
        &self,
        version_files: &IndexSet<PathBuf>,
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
        let mut files_to_commit: IndexSet<&Path> =
            version_files.iter().map(PathBuf::as_path).collect();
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
                    .commit(commit.message.as_str(), &commit.args, env)
                    .await
                    .map_err(BumpError::Commit)?;
            }
        }

        if let Some(tag) = &release.tag {
            let sign_tag = self.config.global.sign_tags;
            let ReleaseTag {
                name: tag_name,
                message: tag_message,
                moveable,
            } = tag;

            tracing::info!(msg = tag_message, name = tag_name, "tag");

            self.logger
                .log(Verbosity::Low, &format!("{}", "[tag]".magenta()));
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
            // Moving the release tag itself would replace it with a lightweight one.
            for name in moveable.iter().filter(|name| *name != tag_name) {
                self.logger.log(
                    Verbosity::Low,
                    &format!("\t{}{}", "move = ".dimmed(), name.yellow()),
                );
                if !self.config.global.dry_run {
                    let moved = self.repo.move_tag(name).await;
                    moved.map_err(BumpError::MoveTag)?;
                }
            }
            self.push_tags(tag).await?;
        }
        Ok(())
    }

    /// Push the release tag, if the config says so, and the moved tags to `origin`.
    async fn push_tags(&self, tag: &ReleaseTag) -> Result<(), BumpError<VCS>> {
        let global = &self.config.global;
        let push_release_tag = global.push_tag && !tag.moveable.contains(&tag.name);
        let release_tag = push_release_tag.then_some((&tag.name, false));
        let moved_tags = tag.moveable.iter().map(|name| (name, true));
        let pushed: Vec<(&String, bool)> = release_tag.into_iter().chain(moved_tags).collect();
        if pushed.is_empty() {
            return Ok(());
        }
        if !self.repo.has_origin().await.map_err(BumpError::PushTag)? {
            tracing::warn!("the repository has no remote called origin, so no tag is pushed");
            return Ok(());
        }
        for (name, replace) in pushed {
            self.logger.log(
                Verbosity::Low,
                &format!("\t{}{}", "push = ".dimmed(), name.yellow()),
            );
            if !global.dry_run {
                let pushed = self.repo.push_tag(name, replace).await;
                pushed.map_err(BumpError::PushTag)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    //! Crate-level testing utilities.

    use similar_asserts::assert_eq as sim_assert_eq;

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
