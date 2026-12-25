//! File operations for searching and replacing version strings in project files.
//!
//! Handles reading, modifying, and writing files based on configuration.
use crate::{
    config::{self, FinalizedFileConfig, InputFile},
    f_string::{self, PythonFormatString},
    version::{self, Version},
};
use indexmap::{IndexMap, IndexSet, map::Entry};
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
/// `ctx` holds the versions as the config spells them, and `serialize_version_patterns` are the
/// ones that the config is written with.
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
    serialize_version_patterns: &[PythonFormatString],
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

        // A file can hold the version as it is serialized or as the config spells it, such as
        // `1.2` and `1.2.0`.
        let mut spellings = vec![as_serialized.as_str()];
        spellings.extend(as_configured);
        if change.serialize_version_patterns == serialize_version_patterns {
            // Both are the same version, and one can be the beginning of the other.
            spellings.sort_by_key(|spelling| std::cmp::Reverse(spelling.len()));
        }
        let mut found = None;
        for spelling in spellings {
            ctx.insert("current_version", spelling);
            let search = change.search.format(&ctx, true)?;
            if search.is_match(&modification.after) {
                found = Some(search);
                break;
            }
        }
        let Some(search) = found else {
            if change.ignore_missing_version {
                continue;
            }
            ctx.insert("current_version", &as_serialized);
            return Err(ReplaceVersionError::VersionNotFound {
                path: path.to_path_buf(),
                search: change.search.as_ref().format(&ctx, true)?,
            });
        };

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

/// How every glob pattern matches paths.
const GLOB_OPTIONS: glob::MatchOptions = glob::MatchOptions {
    case_sensitive: false,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

/// A glob pattern to match paths with, however either is spelled.
struct GlobMatcher(glob::Pattern);

impl GlobMatcher {
    fn new(pattern: &str) -> Result<Self, glob::PatternError> {
        let pattern = Self::normalize(Path::new(pattern));
        glob::Pattern::new(&pattern.to_string_lossy()).map(Self)
    }

    /// Spell `path` without a `.`, a doubled separator or one at the end.
    fn normalize(path: &Path) -> PathBuf {
        let components = path.components();
        components
            .filter(|component| *component != Component::CurDir)
            .collect()
    }

    fn matches(&self, path: &Path, options: glob::MatchOptions) -> bool {
        self.0.matches_path_with(&Self::normalize(path), options)
    }
}

/// Return the files and directories that `pattern` matches, sorted by path.
///
/// A wildcard does not match a leading dot, as in a shell.
fn expand_glob(pattern: &str) -> Result<Vec<PathBuf>, GlobError> {
    let matcher = GlobMatcher::new(pattern)?;
    // Searching with this option would also skip `.config*`, which spells out the dot, and panic
    // on a name that is not valid UTF-8.
    let options = glob::MatchOptions {
        require_literal_leading_dot: true,
        ..GLOB_OPTIONS
    };
    let mut found: Vec<PathBuf> =
        glob::glob_with(pattern, GLOB_OPTIONS)?.collect::<Result<_, _>>()?;
    found.retain(|path| matcher.matches(path, options));
    // `glob` yields the matches in an unspecified order, and they are changed and logged in
    // this one.
    found.sort();
    Ok(found)
}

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

/// Return an `additional_files` pattern, which is relative to `base_dir`, as an absolute one.
fn absolute_pattern(pattern: &Path, base_dir: &Path) -> String {
    let mut absolute = literal_glob_prefix(base_dir);
    // One by one, because a canonical Windows path does not take a `/` for a separator.
    absolute.extend(pattern.components());
    absolute.to_string_lossy().into_owned()
}

/// Return the `dirty` files that no pattern in `allow_dirty_files` matches.
///
/// The patterns are those of Python's `fnmatch`, as in bump-my-version, so `docs/*` allows
/// everything below `docs`.
#[must_use]
pub fn disallowed_dirty_files(
    mut dirty: Vec<PathBuf>,
    allow_dirty_files: &[String],
) -> Vec<PathBuf> {
    // On Windows neither the case nor the kind of a separator tells two paths apart.
    let normalize = |text: &str| -> Vec<char> {
        if cfg!(windows) {
            text.to_lowercase().replace('\\', "/").chars().collect()
        } else {
            text.chars().collect()
        }
    };
    for pattern in allow_dirty_files {
        let pattern = normalize(pattern);
        dirty.retain(|file| !fnmatch(&pattern, &normalize(&file.to_string_lossy())));
    }
    dirty
}

/// Whether `name` matches `pattern`, as Python's `fnmatch` decides it.
///
/// A `*` also matches a `/`, and every pattern is valid, since a `[` that no `]` closes stands for
/// itself.
fn fnmatch(mut pattern: &[char], mut name: &[char]) -> bool {
    // The pattern after the last `*`, and the part of the name it was last tried on.
    let mut after_star: Option<(&[char], &[char])> = None;
    loop {
        match (pattern, name) {
            (['*', rest @ ..], _) => {
                after_star = Some((rest, name));
                pattern = rest;
                continue;
            }
            ([], []) => return true,
            ([first, rest @ ..], [character, tail @ ..]) => {
                let (matches, rest) = match first {
                    '?' => (true, rest),
                    '[' => match_set(rest, *character).unwrap_or((*character == '[', rest)),
                    _ => (first == character, rest),
                };
                if matches {
                    (pattern, name) = (rest, tail);
                    continue;
                }
            }
            _ => {}
        }
        // The `*` takes one more character.
        let Some((rest, [_, tail @ ..])) = after_star else {
            return false;
        };
        after_star = Some((rest, tail));
        (pattern, name) = (rest, tail);
    }
}

/// Whether the set after a `[` holds `character`, and the pattern after its `]`, or `None` when no
/// `]` closes it.
fn match_set(pattern: &[char], character: char) -> Option<(bool, &[char])> {
    let (negated, set) = match pattern {
        ['!', set @ ..] => (true, set),
        set => (false, set),
    };
    // A `]` in first place is a member.
    let (_, end) = set
        .iter()
        .zip(0..)
        .skip(1)
        .find(|(member, _)| **member == ']')?;
    let (mut members, rest) = set.split_at(end);
    let mut found = false;
    while let [first, others @ ..] = members {
        let (last, others) = match others {
            ['-', last, others @ ..] => (last, others),
            others => (first, others),
        };
        found |= (first..=last).contains(&&character);
        members = others;
    }
    Some((found != negated, rest.get(1..)?))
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
        GlobMatcher::new(&absolute_pattern(entry, base_dir))?;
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
        let matches = expand_glob(&absolute_pattern(entry, base_dir))?;
        if matches.is_empty() {
            tracing::warn!(
                "additional_files pattern {} did not match any files",
                entry.display()
            );
        }
        resolved.extend(matches);
    }
    Ok(resolved)
}

/// Return the files that match `pattern` and none of the `exclude_patterns`, sorted by path.
fn resolve_glob_files(
    pattern: &str,
    exclude_patterns: &[String],
) -> Result<Vec<PathBuf>, GlobError> {
    let excluded: Vec<GlobMatcher> = exclude_patterns
        .iter()
        .map(|pattern| GlobMatcher::new(pattern))
        .collect::<Result<_, _>>()?;
    let mut files = expand_glob(pattern)?;
    if files.is_empty() {
        tracing::warn!("glob {pattern} did not match any files");
    }
    files.retain(|file| !excluded.iter().any(|glob| glob.matches(file, GLOB_OPTIONS)));
    Ok(files)
}

/// Mapping from the paths of the files that a bump changes to the changes that their entries make.
///
/// A path is the one that its `[[files]]` entry produces, and it is staged under that path.
/// Several paths can lead to one file, which [`Modifications`] finds out when it reads them.
pub type FileMap = IndexMap<PathBuf, Vec<FinalizedFileConfig>>;

/// Return the path of the file that `path` leads to, which is the same for every path to it.
///
/// A path that leads to no file is only made absolute.
fn resolve_path(path: &Path, base_dir: &Path) -> Result<PathBuf, IoError> {
    let path = base_dir.join(path);
    match path.canonicalize() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(path),
        resolved => resolved.map_err(|source| IoError::new(source, path)),
    }
}

/// Find the files that a bump changes, expanding glob patterns and relative paths.
///
/// These are the `named` files and, unless `skip_configured` is set, the files of the entries in
/// `config`, without its `excluded_paths` that are not among its `included_paths`.
/// A named file without an entry is changed as the global settings say.
///
/// A relative path is resolved under `base_dir`.
/// A relative glob pattern is expanded in the current directory.
///
/// # Errors
///
/// Returns [`Error`] if a glob is invalid, a glob match cannot be read, or the path to an existing
/// file cannot be resolved.
pub fn resolve_files(
    config: &config::FinalizedConfig,
    named: &[PathBuf],
    skip_configured: bool,
    base_dir: &Path,
) -> Result<FileMap, Error> {
    let mut files = FileMap::new();
    for (file, changes) in &config.files {
        let paths = match file {
            InputFile::GlobPattern {
                pattern,
                exclude_patterns,
            } => resolve_glob_files(pattern, exclude_patterns.as_deref().unwrap_or_default())?,
            InputFile::Path(path) => vec![path.clone()],
        };
        for path in paths {
            // An absolute path stays as it is written, because a setup hook can still change where
            // it leads.
            let path = if path.is_absolute() {
                path
            } else {
                resolve_path(&path, base_dir)?
            };
            files.entry(path).or_default().push(changes.clone());
        }
    }

    let resolve_all = |paths: &[PathBuf]| -> Result<IndexSet<PathBuf>, IoError> {
        let paths = paths.iter().map(|path| resolve_path(path, base_dir));
        paths.collect()
    };
    let excluded = resolve_all(config.global.excluded_paths.as_deref().unwrap_or_default())?;
    let included = resolve_all(config.global.included_paths.as_deref().unwrap_or_default())?;
    let named = resolve_all(named)?;

    let mut configured = HashSet::new();
    let mut selected = FileMap::new();
    for (path, changes) in files {
        let file = resolve_path(&path, base_dir)?;
        let is_configured = included.contains(&file) || !excluded.contains(&file);
        if named.contains(&file) || (is_configured && !skip_configured) {
            selected.insert(path, changes);
        }
        configured.insert(file);
    }
    for file in named {
        if !configured.contains(&file) {
            selected.insert(file, vec![config.file_defaults.clone()]);
        }
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::{disallowed_dirty_files, resolve_additional_files};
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

    /// `allow_dirty_files` patterns match what Python's `fnmatch.fnmatchcase` matches.
    #[test]
    fn dirty_files_match_like_fnmatch() {
        for (file, pattern, matches) in [
            ("a.md", "./*", false),
            ("docs/a/b.md", "docs/*", true),
            ("docs/a.md", "docs/**.md", true),
            ("docs", "docs/", false),
            ("notes[1.md", "notes[1.md", true),
            ("[]", "[]", true),
            ("]", "[]]", true),
            ("b-", "[!a][a-c-]", true),
            ("a-", "[!a][a-c-]", false),
            ("d", "[a-c]", false),
            ("docs/a", "docs?a", true),
        ] {
            let left = disallowed_dirty_files(vec![file.into()], &[pattern.to_string()]);
            sim_assert_eq!(left.is_empty(), matches, "{file} {pattern}");
        }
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
