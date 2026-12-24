//! File operations for searching and replacing version strings in project files.
//!
//! Handles reading, modifying, and writing files based on configuration.
use crate::{
    config::{self, FinalizedFileConfig, InputFile},
    f_string::{self, PythonFormatString},
    version::{self, Version},
};
use indexmap::{IndexMap, map::Entry};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// Errors that can occur when replacing version strings in files.
#[derive(thiserror::Error, Debug)]
pub enum ReplaceVersionError {
    /// I/O error while reading or writing a file.
    #[error(transparent)]
    Io(#[from] IoError),
    /// Failed to serialize a version according to the configured patterns.
    #[error(transparent)]
    Serialize(#[from] version::SerializeError),
    /// A template could not be rendered.
    #[error(transparent)]
    Format(#[from] f_string::FormatError),
    /// Invalid Python-style format string.
    #[error(transparent)]
    InvalidFormatString(#[from] f_string::ParseError),

    /// Failed to format a regex template.
    #[error(transparent)]
    RegexTemplate(#[from] config::regex::RegexTemplateError),
    /// The replacement for a regular expression is invalid.
    #[error("invalid replacement {replace:?}")]
    Replacement {
        /// The replacement with the versions filled in.
        replace: String,
        /// What is wrong with it.
        #[source]
        source: config::regex::ReplacementError,
    },
    /// TOML editing error.
    #[error(transparent)]
    Toml(#[from] toml_edit::TomlError),
    /// The pending content of an INI configuration file is no valid configuration.
    #[error("the changes leave an INI config file that cannot be read")]
    Ini(#[source] config::ini::ParseError),
    /// The INI parser placed `current_version` where the file has no text.
    #[error("the INI parser placed current_version at bytes {span:?}, outside of the file")]
    IniSpan {
        /// The byte range that the parser reported for the value.
        span: std::ops::Range<usize>,
    },
    /// A file does not contain what a change to it searches for, and the change does not allow that.
    #[error("{} does not contain {search:?}", path.display())]
    VersionNotFound {
        /// The path as its entry produces it.
        path: PathBuf,
        /// The text or the regular expression that was searched for.
        search: String,
    },
    /// A path leads to no file, and a change to it does not allow that.
    #[error("{} does not exist", path.display())]
    Missing {
        /// The path as its entry produces it.
        path: PathBuf,
    },
    /// A path leads to a directory, a named pipe or anything else that is not a regular file.
    #[error("{} is not a regular file", path.display())]
    NotAFile {
        /// The canonical path.
        path: PathBuf,
    },
}

/// Apply `changes` to the pending content of a file, on top of the changes already made to it.
///
/// `ctx` holds the current version as the config spells it.
///
/// # Errors
///
/// Returns [`ReplaceVersionError`] if a version cannot be serialized, a template cannot be
/// rendered, or the content does not match the search of a change that does not ignore that.
pub fn replace_version<K, V, S>(
    path: &Path,
    modification: &mut Modification,
    changes: &[FinalizedFileConfig],
    current_version: &Version,
    new_version: &Version,
    ctx: &HashMap<K, V, S>,
) -> Result<(), ReplaceVersionError>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
    V: AsRef<str> + std::fmt::Debug,
    S: std::hash::BuildHasher,
{
    for change in changes {
        tracing::debug!(
            search = ?change.search,
            replace = ?change.replace,
            "update",
        );

        // Every change may serialize versions differently.
        let as_serialized = current_version.serialize(&change.serialize_version_patterns, ctx)?;
        let new_version = new_version.serialize(&change.serialize_version_patterns, ctx)?;

        let mut ctx: HashMap<&str, &str> =
            ctx.iter().map(|(k, v)| (k.borrow(), v.as_ref())).collect();
        ctx.insert("new_version", &new_version);
        let as_configured = ctx.insert("current_version", &as_serialized);

        let replace = PythonFormatString::parse(&change.replace)?.format(&ctx, true)?;

        // With `current_version = "1.2"`, a file can hold `1.2` although it serializes `1.2.0`.
        let mut is_found = false;
        for spelling in std::iter::once(as_serialized.as_str()).chain(as_configured) {
            ctx.insert("current_version", spelling);
            let search = change.search.format(&ctx, true)?;
            if !search.is_match(&modification.after) {
                continue;
            }
            is_found = true;
            let after = change
                .search
                .replace_all(&search, &modification.after, &replace)
                .map_err(|source| ReplaceVersionError::Replacement {
                    replace: replace.clone(),
                    source,
                })?;
            if after != modification.after {
                modification.after = after;
                modification.replacements.push(Replacement {
                    search: change.search.as_ref().format(&ctx, true)?,
                    search_pattern: change.search.to_string(),
                    replace,
                    replace_pattern: change.replace.clone(),
                });
                break;
            }
        }

        if !is_found && !change.ignore_missing_version {
            ctx.insert("current_version", &as_serialized);
            return Err(ReplaceVersionError::VersionNotFound {
                path: path.to_path_buf(),
                search: change.search.as_ref().format(&ctx, true)?,
            });
        }
    }

    Ok(())
}

/// A search and replacement made during a bump, for the report.
#[derive(Debug)]
pub struct Replacement {
    /// The text or the regular expression that was searched for.
    pub search: String,
    /// The template that the search was rendered from.
    pub search_pattern: String,
    /// The text or the regex replacement that was put in place of each match.
    pub replace: String,
    /// The template that the replacement was rendered from.
    pub replace_pattern: String,
}

/// Represents the overall result of modifying a file.
#[derive(Debug)]
pub struct Modification {
    /// Whether every line of the file ends as on Windows.
    ///
    /// `before` and `after` have Unix line endings then, so a search with several lines matches.
    pub(crate) has_windows_line_endings: bool,
    /// Original file content before any replacements.
    pub before: String,
    /// File content after applying all replacements.
    pub after: String,
    /// Detailed list of individual replacements performed.
    pub replacements: Vec<Replacement>,
}

impl Modification {
    /// Start without a change to `content`.
    pub(crate) fn new(content: String) -> Self {
        let mut lines = content.split("\r\n");
        let has_windows_line_endings =
            content.contains("\r\n") && lines.all(|line| !line.contains(['\r', '\n']));
        let before = if has_windows_line_endings {
            content.replace("\r\n", "\n")
        } else {
            content
        };
        Self {
            has_windows_line_endings,
            after: before.clone(),
            before,
            replacements: vec![],
        }
    }

    /// The changed content with the line endings of the file.
    pub(crate) fn content_to_write(&self) -> std::borrow::Cow<'_, str> {
        if self.has_windows_line_endings {
            // A replacement can hold a Windows line ending itself.
            let unix = self.after.replace("\r\n", "\n");
            unix.replace('\n', "\r\n").into()
        } else {
            self.after.as_str().into()
        }
    }

    /// Report that the `current_version` of the config file changed from `before` to `after`.
    pub(crate) fn report_current_version(&mut self, before: String, after: &str) {
        self.replacements.push(Replacement {
            search: before,
            search_pattern: "{current_version}".to_string(),
            replace: after.to_string(),
            replace_pattern: "{new_version}".to_string(),
        });
    }

    /// Generate a unified diff between original and modified content.
    ///
    /// If `path` is provided, include labels in the diff header.
    #[must_use]
    pub fn diff(&self, path: Option<&Path>) -> Option<String> {
        if self.before == self.after {
            None
        } else {
            let (label_before, label_after) = if let Some(path) = path {
                (
                    format!("{} (before)", path.display()),
                    format!("{} (after)", path.display()),
                )
            } else {
                ("before".to_string(), "after".to_string())
            };
            let diff = similar_asserts::SimpleDiff::from_str(
                &self.before,
                &self.after,
                &label_before,
                &label_after,
            );
            Some(diff.to_string())
        }
    }
}

/// Read the file at `path`.
///
/// # Errors
///
/// Returns an [`IoError`] that names the file.
pub(crate) async fn read(path: &Path) -> Result<String, IoError> {
    let content = tokio::fs::read_to_string(path).await;
    content.map_err(|source| IoError::new(source, path))
}

/// Open the existing file at `path` for writing, with its content as it is.
async fn open_for_writing(path: &Path) -> Result<tokio::fs::File, IoError> {
    let file = tokio::fs::OpenOptions::new().write(true).open(path).await;
    file.map_err(|source| IoError::new(source, path))
}

/// Replace the content of the existing file at `path`.
async fn write(path: &Path, content: &str) -> Result<(), IoError> {
    use tokio::io::AsyncWriteExt as _;

    let as_io_error = |source: std::io::Error| IoError::new(source, path);
    let mut file = open_for_writing(path).await?;
    file.set_len(0).await.map_err(as_io_error)?;
    file.write_all(content.as_bytes())
        .await
        .map_err(as_io_error)?;
    file.flush().await.map_err(as_io_error)
}

/// The modifications of a bump, worked out and not written yet.
///
/// A file is held once, under its canonical path, whichever paths lead to it.
/// Every change is made to the content that the changes before it left, so the changes to one file
/// add up and the file is written once.
#[derive(Debug, Default)]
pub struct Modifications {
    /// The files by canonical path.
    ///
    /// A path that leads to no file is kept as it was given, without a modification.
    files: IndexMap<PathBuf, Option<Modification>>,
}

impl Modifications {
    /// Returns the pending content of the file that `path` leads to, or `None` if no file is there.
    ///
    /// The file is read the first time a path leads to it.
    ///
    /// # Errors
    ///
    /// Returns [`ReplaceVersionError::Io`] if the path cannot be resolved or the file cannot be
    /// read, and [`ReplaceVersionError::NotAFile`] if the path leads to something else than a
    /// regular file.
    pub async fn open(
        &mut self,
        path: &Path,
    ) -> Result<Option<&mut Modification>, ReplaceVersionError> {
        let file = match tokio::fs::canonicalize(path).await {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.files.entry(path.to_path_buf()).or_insert(None);
                return Ok(None);
            }
            Err(source) => return Err(IoError::new(source, path).into()),
        };
        let modification = match self.files.entry(file) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let file = entry.key();
                // Checked before the file is opened, because opening a named pipe waits for a
                // process that writes to it.
                let metadata = tokio::fs::metadata(file).await;
                let metadata = metadata.map_err(|source| IoError::new(source, file))?;
                if !metadata.is_file() {
                    return Err(ReplaceVersionError::NotAFile { path: file.clone() });
                }
                let content = read(file).await?;
                entry.insert(Some(Modification::new(content)))
            }
        };
        Ok(modification.as_mut())
    }

    /// Sort the files by path.
    pub fn sort_by_path(&mut self) {
        self.files.sort_keys();
    }

    /// Write every file whose content changed.
    ///
    /// # Errors
    ///
    /// Returns an [`IoError`] that names the file that could not be written.
    /// No file has been written if one of them does not allow it, such as a read-only file.
    pub async fn write(&self) -> Result<(), IoError> {
        let changed = || {
            self.files.iter().filter_map(|(path, modification)| {
                let modification = modification.as_ref()?;
                (modification.before != modification.after).then_some((path, modification))
            })
        };
        for (path, _) in changed() {
            open_for_writing(path).await?;
        }
        for (path, modification) in changed() {
            write(path, &modification.content_to_write()).await?;
        }
        Ok(())
    }
}

/// The files in their order, each with its modification unless the path leads to no file.
impl IntoIterator for Modifications {
    type Item = (PathBuf, Option<Modification>);
    type IntoIter = indexmap::map::IntoIter<PathBuf, Option<Modification>>;

    fn into_iter(self) -> Self::IntoIter {
        self.files.into_iter()
    }
}

/// Errors encountered when resolving glob patterns to file paths.
#[derive(thiserror::Error, Debug)]
pub enum GlobError {
    /// Invalid glob pattern.
    #[error(transparent)]
    Pattern(#[from] glob::PatternError),
    /// Error while iterating glob matches.
    #[error(transparent)]
    Glob(#[from] glob::GlobError),
}

/// I/O error with optional path context.
#[derive(thiserror::Error, Debug)]
pub struct IoError {
    /// Underlying I/O error.
    #[source]
    pub source: std::io::Error,
    /// Path of the file that caused the error, if available.
    pub path: Option<PathBuf>,
}

impl IoError {
    /// Create a new [`IoError`] with a source error and a path.
    pub fn new(source: impl Into<std::io::Error>, path_or_stream: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            path: Some(path_or_stream.into()),
        }
    }
}

impl std::fmt::Display for IoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.path {
            Some(path) => write!(f, "io error for {}", path.display()),
            None => write!(f, "io error"),
        }
    }
}

/// Combined error type for file resolution operations.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// Error while resolving file globs.
    #[error(transparent)]
    Glob(#[from] GlobError),
    /// I/O error while resolving files.
    #[error(transparent)]
    Io(#[from] IoError),
}

/// Match options shared by every glob pattern bumpversion expands.
const GLOB_OPTIONS: glob::MatchOptions = glob::MatchOptions {
    case_sensitive: false,
    require_literal_separator: false,
    require_literal_leading_dot: false,
};

/// Whether `component` is the prefix or root of a path rather than a directory or file name.
fn is_path_root(component: Component<'_>) -> bool {
    matches!(component, Component::Prefix(_) | Component::RootDir)
}

/// Whether `path` contains a character that [`glob`] interprets.
///
/// The prefix and root are skipped: a canonical Windows path starts with the verbatim prefix
/// `\\?\`, whose `?` is not a wildcard.
pub(crate) fn is_glob_pattern(path: &Path) -> bool {
    path.components()
        .filter(|component| !is_path_root(*component))
        .any(|component| {
            component
                .as_os_str()
                .to_string_lossy()
                .contains(['*', '?', '['])
        })
}

/// Render `base_dir` as the literal start of a glob pattern.
///
/// Every directory name is escaped so a `*`, `?`, or `[` in it matches itself.
/// The prefix and root are kept as they are, because [`glob`] takes them as the directory to
/// search from rather than as a pattern, and escaping the `?` of a Windows verbatim prefix
/// `\\?\` turns a canonical path into one that matches nothing.
fn literal_glob_prefix(base_dir: &Path) -> PathBuf {
    let mut prefix = PathBuf::new();
    for component in base_dir.components() {
        match component {
            Component::Normal(name) => {
                prefix.push(glob::Pattern::escape(&name.to_string_lossy()));
            }
            _ => prefix.push(component.as_os_str()),
        }
    }
    prefix
}

/// Parse an `additional_files` pattern, which is relative to `base_dir`.
fn parse_additional_pattern(
    pattern: &Path,
    base_dir: &Path,
) -> Result<glob::Paths, glob::PatternError> {
    let pattern = literal_glob_prefix(base_dir).join(pattern);
    glob::glob_with(&pattern.to_string_lossy(), GLOB_OPTIONS)
}

/// Check the patterns among the `additional_files` entries without expanding them.
///
/// They are expanded after the pre-commit hooks, which may create matching files.
///
/// # Errors
///
/// Returns [`GlobError::Pattern`] for the first pattern that is invalid.
pub fn check_additional_files(entries: &[PathBuf], base_dir: &Path) -> Result<(), GlobError> {
    for entry in entries.iter().filter(|entry| is_glob_pattern(entry)) {
        parse_additional_pattern(entry, base_dir)?;
    }
    Ok(())
}

/// Resolve the `additional_files` entries to the paths staged with the release commit.
///
/// An entry with glob characters is expanded relative to `base_dir`.
/// A match may be a directory, which the VCS stages recursively, so `docs/*/generated` covers
/// every tracked file below each `generated` directory.
/// A pattern that matches nothing is skipped with a warning.
///
/// A plain path is returned as it is, joined to `base_dir` when relative, so the VCS reports a
/// file that does not exist.
///
/// # Errors
///
/// Returns [`GlobError`] if a pattern is invalid or a matched directory cannot be read.
pub fn resolve_additional_files(
    entries: &[PathBuf],
    base_dir: &Path,
) -> Result<Vec<PathBuf>, GlobError> {
    let mut resolved = Vec::new();
    for entry in entries {
        if !is_glob_pattern(entry) {
            resolved.push(if entry.is_absolute() {
                entry.clone()
            } else {
                base_dir.join(entry)
            });
            continue;
        }
        let mut matches: Vec<PathBuf> =
            parse_additional_pattern(entry, base_dir)?.collect::<Result<_, _>>()?;
        if matches.is_empty() {
            tracing::warn!(
                "additional_files pattern {} did not match any files",
                entry.display()
            );
        }
        // Sorted: `glob` yields matches in an unspecified order, and the staged
        // files are logged in the order they are resolved.
        matches.sort();
        resolved.extend(matches);
    }
    Ok(resolved)
}

/// Return a list of file configurations that match the glob pattern
fn resolve_glob_files(
    pattern: &str,
    exclude_patterns: &[String],
) -> Result<Vec<PathBuf>, GlobError> {
    let included: HashSet<PathBuf> =
        glob::glob_with(pattern, GLOB_OPTIONS)?.collect::<Result<_, _>>()?;
    if included.is_empty() {
        tracing::warn!("glob {pattern} did not match any files");
    }

    let excluded: HashSet<PathBuf> = exclude_patterns
        .iter()
        .map(|pattern| glob::glob_with(pattern, GLOB_OPTIONS))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flat_map(std::iter::IntoIterator::into_iter)
        .collect::<Result<_, _>>()?;

    // Sorted: `glob` yields matches in an unspecified order and the set difference
    // discards it entirely, so without this the files of one glob entry would be
    // rewritten — and logged — in a different order on every run.
    let mut matched: Vec<PathBuf> = included.difference(&excluded).cloned().collect();
    matched.sort();
    Ok(matched)
}

/// Mapping from file paths to the changes that its entries make.
///
/// A path is the one that its `[[files]]` entry produces.
/// `included_paths` and `excluded_paths` select it, and it is staged under that path.
/// Several paths can lead to one file, which [`Modifications`] finds out when it reads them.
pub type FileMap = IndexMap<PathBuf, Vec<FinalizedFileConfig>>;

/// Build the file map from `config`, expanding glob patterns and relative paths.
///
/// A relative path is resolved under `base_dir`.
/// A relative glob pattern is expanded in the current directory.
///
/// # Errors
///
/// Returns [`Error`] if a glob is invalid, a glob match cannot be read, or a relative path to an
/// existing file cannot be canonicalized.
pub fn resolve_files_from_config(
    config: &mut config::FinalizedConfig,
    base_dir: &Path,
) -> Result<FileMap, Error> {
    let files = config.files.drain(..);
    let new_files: Vec<_> = files
        .into_iter()
        .map(|(file, file_config)| {
            let new_files = match file {
                InputFile::GlobPattern {
                    pattern,
                    exclude_patterns,
                } => resolve_glob_files(&pattern, exclude_patterns.as_deref().unwrap_or_default()),
                InputFile::Path(path) => Ok(vec![path.clone()]),
            }?;

            Ok(new_files
                .into_iter()
                .map(|file| {
                    // An absolute path stays as it is written, so `excluded_paths` can name it
                    // and a setup hook can still change where it leads.
                    if file.is_absolute() {
                        Ok(file)
                    } else {
                        let file = base_dir.join(&file);
                        match file.canonicalize() {
                            // `ignore_missing_files` decides about a path that leads to no file.
                            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(file),
                            resolved => resolved.map_err(|source| IoError::new(source, file)),
                        }
                    }
                })
                .map(move |file| file.map(|file| (file, file_config.clone()))))
        })
        .collect::<Result<_, Error>>()?;

    let new_files = new_files.into_iter().flatten().try_fold(
        IndexMap::<PathBuf, Vec<FinalizedFileConfig>>::new(),
        |mut acc, res| {
            let (file, config) = res?;
            acc.entry(file).or_default().push(config);
            Ok::<_, Error>(acc)
        },
    )?;
    Ok(new_files)
}

/// Filter the `file_map` based on `config` include/exclude settings.
pub fn files_to_modify(
    config: &config::FinalizedConfig,
    file_map: FileMap,
) -> impl Iterator<Item = (PathBuf, Vec<FinalizedFileConfig>)> + use<'_> {
    let excluded_paths_from_config: HashSet<&PathBuf> = config
        .global
        .excluded_paths
        .as_deref()
        .unwrap_or_default()
        .iter()
        .collect();

    let included_paths_from_config: HashSet<&PathBuf> = config
        .global
        .included_paths
        .as_deref()
        .unwrap_or_default()
        .iter()
        .collect();

    let included_files: HashSet<&PathBuf> = file_map
        .keys()
        .collect::<HashSet<&PathBuf>>()
        .difference(&excluded_paths_from_config)
        .copied()
        .collect();

    let included_files: HashSet<PathBuf> = included_paths_from_config
        .union(&included_files)
        .copied()
        .cloned()
        .collect();

    file_map
        .into_iter()
        .filter(move |(file, _)| included_files.contains(file))
}

#[cfg(test)]
mod tests {
    use super::resolve_additional_files;
    use color_eyre::eyre;
    use similar_asserts::assert_eq as sim_assert_eq;
    use std::fs;
    use std::path::PathBuf;

    /// A repository with two generated directories and a lockfile, and its canonical root.
    ///
    /// The root is canonical because the CLI canonicalizes the repository path.
    /// On Windows that adds the verbatim prefix `\\?\`, whose `?` must not be read as a
    /// wildcard.
    fn repo() -> eyre::Result<(tempfile::TempDir, PathBuf)> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        for example in ["a", "b"] {
            let generated = root.join("docs/examples").join(example).join("generated");
            fs::create_dir_all(&generated)?;
            fs::write(generated.join("out.txt"), "generated")?;
        }
        fs::write(root.join("Cargo.lock"), "lock")?;
        Ok((temp, root))
    }

    /// `git add` does not descend into a directory matched by a wildcard, so the
    /// pattern must be expanded to the directories themselves.
    #[test]
    fn glob_expands_to_matched_directories() -> eyre::Result<()> {
        crate::tests::init();
        let (_temp, root) = repo()?;
        let entries = [PathBuf::from("docs/examples/*/generated")];
        let resolved = resolve_additional_files(&entries, &root)?;
        sim_assert_eq!(
            resolved,
            vec![
                root.join("docs/examples/a/generated"),
                root.join("docs/examples/b/generated"),
            ]
        );
        Ok(())
    }

    /// A plain path is not looked up, so a missing lockfile still reaches the
    /// VCS, which reports it.
    #[test]
    fn plain_paths_pass_through() -> eyre::Result<()> {
        crate::tests::init();
        let (_temp, root) = repo()?;
        let entries = [PathBuf::from("Cargo.lock"), PathBuf::from("missing.lock")];
        let resolved = resolve_additional_files(&entries, &root)?;
        sim_assert_eq!(
            resolved,
            vec![root.join("Cargo.lock"), root.join("missing.lock")]
        );
        Ok(())
    }

    /// A pattern without matches contributes nothing rather than an invalid
    /// pathspec.
    #[test]
    fn unmatched_glob_is_skipped() -> eyre::Result<()> {
        crate::tests::init();
        let (_temp, root) = repo()?;
        let entries = [PathBuf::from("nothing/*/here"), PathBuf::from("Cargo.lock")];
        let resolved = resolve_additional_files(&entries, &root)?;
        sim_assert_eq!(resolved, vec![root.join("Cargo.lock")]);
        Ok(())
    }

    #[test]
    fn invalid_glob_is_an_error() -> eyre::Result<()> {
        crate::tests::init();
        let (_temp, root) = repo()?;
        let entries = [PathBuf::from("docs/[unclosed")];
        assert!(resolve_additional_files(&entries, &root).is_err());
        Ok(())
    }

    /// The `?` in the verbatim prefix of a canonical Windows path is not a wildcard,
    /// so a plain absolute path stays a plain path.
    #[cfg(windows)]
    #[test]
    fn verbatim_prefix_is_not_a_glob() {
        assert!(!super::is_glob_pattern(std::path::Path::new(
            r"\\?\C:\repo\Cargo.lock"
        )));
        assert!(super::is_glob_pattern(std::path::Path::new(
            r"\\?\C:\repo\docs\*\generated"
        )));
    }
}
