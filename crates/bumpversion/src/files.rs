//! File operations for searching and replacing version strings in project files.
//!
//! Handles reading, modifying, and writing files based on configuration.
use crate::{
    config::{self, FileChange, InputFile, VersionComponentConfigs},
    f_string::{self, PythonFormatString},
    version::{self, Version},
};
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

// /// Does the search pattern match any part of the contents?
// fn contains_pattern(contents: &str, search_pattern: &regex::Regex) -> bool {
//     let matches = search_pattern.captures_iter(contents);
//     let Some(m) = matches.into_iter().next() else {
//         return false;
//     };
//     let Some(m) = m.iter().next().flatten() else {
//         return false;
//     };
//     let line_num = contents[..m.start()].chars().filter(|c| *c == '\n').count() + 1;
//     tracing::info!(
//         "found {:?} at line {}: {:?}",
//         search_pattern.as_str(),
//         line_num,
//         m.as_str(),
//     );
//     true
// }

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
    /// TOML editing error.
    #[error(transparent)]
    Toml(#[from] toml_edit::TomlError),
}

/// Apply a list of `changes` to the input `before` content,
/// producing the modified text and a record of replacements.
///
/// # Errors
/// Returns `ReplaceVersionError` if serialization, I/O, or formatting fails.
pub fn replace_version<'a, K, V, S>(
    before: String,
    changes: &'a [FileChange],
    current_version: &'a Version,
    new_version: &'a Version,
    ctx: &'a HashMap<K, V, S>,
) -> Result<Modification, ReplaceVersionError>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
    V: AsRef<str> + std::fmt::Debug,
    S: std::hash::BuildHasher,
{
    let mut after = before.clone();
    let mut replacements = vec![];
    for change in changes {
        tracing::debug!(
            search = ?change.search,
            replace = ?change.replace,
            "update",
        );

        // we need to update the version because each file may serialize versions differently
        let current_version_serialized =
            current_version.serialize(&change.serialize_version_patterns, ctx)?;
        let new_version_serialized =
            new_version.serialize(&change.serialize_version_patterns, ctx)?;

        let ctx: HashMap<&str, &str> = ctx
            .iter()
            .map(|(k, v)| (k.borrow(), v.as_ref()))
            .chain([
                ("current_version", current_version_serialized.as_str()),
                ("new_version", new_version_serialized.as_str()),
            ])
            .collect();

        let search_pattern = &change.search;
        let search_regex = search_pattern.format(&ctx, true)?;

        let replace_pattern = &change.replace;
        let replacement = PythonFormatString::parse(replace_pattern)?;
        let replacement = replacement.format(&ctx, true)?;

        // TODO(roman): i don't think we need to check if the change pattern is present?
        // // does the file contain the change pattern?
        // let contains_change_pattern: bool = {
        //     if contains_pattern(&before, &search_regex) {
        //         return Ok(true);
        //     }
        //
        //     // The `search` pattern did not match, but the original supplied
        //     // version number (representing the same version component values) might
        //     // match instead. This is probably the case if environment variables are used.
        //     let file_uses_global_search_pattern = file_change.search == version_config.search;
        //
        //     let pattern = regex::RegexBuilder::new(regex::escape(version.original)).build()?;
        //
        //     if file_uses_global_search_pattern && contains_pattern(&before, &pattern) {
        //         // The original version is present, and we're not looking for something
        //         // more specific -> this is accepted as a match
        //         return Ok(true);
        //     }
        //
        //     Ok(false)
        // }?;
        //
        // if !contains_change_pattern {
        //     if file_change.ignore_missing_version {
        //         tracing::warn!("did not find {:?} in file {path:?}", search_regex.as_str());
        //     } else {
        //         eyre::bail!("did not find {:?} in file {path:?}", search_regex.as_str());
        //     }
        //     return Ok(());
        // }

        after = search_regex.replace_all(&after, &replacement).to_string();

        replacements.push(Replacement {
            search_pattern: search_pattern.to_string(),
            search: search_regex.as_str().to_string(),
            replace_pattern: replace_pattern.clone(),
            replace: replacement,
        });
    }

    let modification = Modification {
        before,
        after,
        replacements,
    };
    Ok(modification)
}

/// A single substitution made during version replacement.
#[derive(Debug)]
pub struct Replacement {
    /// The regex string used to search for the existing version.
    pub search: String,
    /// Original search template from configuration before formatting.
    pub search_pattern: String,
    /// Replacement string generated with the new version.
    pub replace: String,
    /// Template used for replacement before formatting.
    pub replace_pattern: String,
}

/// Represents the overall result of modifying a file.
#[derive(Debug)]
pub struct Modification {
    /// Original file content before any replacements.
    pub before: String,
    /// File content after applying all replacements.
    pub after: String,
    /// Detailed list of individual replacements performed.
    pub replacements: Vec<Replacement>,
}

impl Modification {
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

/// Replace the content of the existing file at `path`.
///
/// # Errors
///
/// Returns an [`IoError`] that names the file.
pub(crate) async fn write(path: &Path, content: &str) -> Result<(), IoError> {
    use tokio::io::AsyncWriteExt as _;

    let as_io_error = |source: std::io::Error| IoError::new(source, path);
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
        .await
        .map_err(as_io_error)?;
    file.write_all(content.as_bytes())
        .await
        .map_err(as_io_error)?;
    file.flush().await.map_err(as_io_error)
}

/// Work out the version replacements in the file at `path`, without writing them.
///
/// Returns `None` if the file is missing and every change allows that.
///
/// # Errors
///
/// Returns [`ReplaceVersionError`] if the file cannot be read, or a configured version replacement
/// cannot be rendered.
pub async fn replace_version_in_file<K, V, S>(
    path: &Path,
    changes: &[FileChange],
    current_version: &Version,
    new_version: &Version,
    ctx: &HashMap<K, V, S>,
) -> Result<Option<Modification>, ReplaceVersionError>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq + std::fmt::Debug,
    V: AsRef<str> + std::fmt::Debug,
    S: std::hash::BuildHasher,
{
    if !path.is_file() {
        if changes.iter().all(|change| change.ignore_missing_file) {
            tracing::info!(?path, "file not found");
            return Ok(None);
        }
        let not_found = std::io::Error::new(std::io::ErrorKind::NotFound, "not found");
        return Err(IoError::new(not_found, path).into());
    }

    let before = read(path).await?;
    let modification = replace_version(before, changes, current_version, new_version, ctx)?;

    if modification.before == modification.after {
        // tracing::warn!(?path, "no change after version replacement");
        // TODO(roman): can we also not do this?
        // && current_version.original {
        // og_context = deepcopy(context)
        // og_context["current_version"] = current_version.original
        // search_for_og, _ = self.file_change.get_search_pattern(og_context)
        // file_content_after = search_for_og.sub(replace_with, file_content_before)
        // return Ok(());
    }

    Ok(Some(modification))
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
        let pattern = if entry.is_absolute() {
            entry.clone()
        } else {
            literal_glob_prefix(base_dir).join(entry)
        };
        let mut matches: Vec<PathBuf> =
            glob::glob_with(&pattern.to_string_lossy(), GLOB_OPTIONS)?.collect::<Result<_, _>>()?;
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

/// Mapping from file paths to the list of version `FileChange`s to apply.
pub type FileMap = IndexMap<PathBuf, Vec<FileChange>>;

/// Build the file map from `config`, expanding glob patterns and relative paths.
///
/// Applies `parts` (version component configs) and resolves paths under `base_dir`.
/// A relative glob pattern is expanded in the current directory.
///
/// # Errors
///
/// Returns [`Error`] if a glob is invalid, a glob match cannot be read, or a relative path cannot
/// be canonicalized.
pub fn resolve_files_from_config(
    config: &mut config::FinalizedConfig,
    parts: &VersionComponentConfigs,
    base_dir: Option<&Path>,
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

            let file_change = FileChange::new(file_config, parts);
            Ok(new_files
                .into_iter()
                .map(|file| {
                    if file.is_absolute() {
                        Ok(file)
                    } else if let Some(base_dir) = base_dir {
                        let file = base_dir.join(&file);
                        file.canonicalize()
                            .map_err(|source| IoError::new(source, file))
                    } else {
                        Ok(file)
                    }
                })
                .map(move |file| file.map(|file| (file, file_change.clone()))))
        })
        .collect::<Result<_, Error>>()?;

    let new_files = new_files.into_iter().flatten().try_fold(
        IndexMap::<PathBuf, Vec<FileChange>>::new(),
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
) -> impl Iterator<Item = (PathBuf, Vec<FileChange>)> + use<'_> {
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
