//! Git backend for version control operations.
//!
//! Implements the `VersionControlSystem` trait using git commands.
use crate::{
    command::{run_command, run_command_raw},
    f_string::{PythonFormatString, Value},
    vcs::{RevisionInfo, TagAndRevision, TagInfo, VersionControlSystem},
};
use async_process::Command;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Git VCS error type.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// The commit message could not be written to the temporary file git reads it from.
    #[error("could not write the commit message to a temporary file")]
    Io(#[from] std::io::Error),

    /// Git printed output that is not valid UTF-8.
    #[error("git output is not valid UTF-8")]
    Utf8(#[from] std::str::Utf8Error),

    /// A git command could not be run or exited with an error.
    #[error(transparent)]
    CommandFailed(#[from] crate::command::Error),

    /// The symlinks in a path could not be resolved.
    #[error("could not resolve {}", path.display())]
    Resolve {
        /// The path that was to be resolved.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// The pattern that extracts the version from a tag could not be compiled.
    #[error("could not build the tag version pattern")]
    Regex(#[from] regex::Error),

    /// Failed to parse tag output.
    #[error(transparent)]
    InvalidTag(#[from] InvalidTagError),

    /// A template could not be rendered.
    #[error("failed to template {format_string}")]
    Format {
        /// Underlying formatting error.
        #[source]
        source: crate::f_string::FormatError,
        /// Template that failed to format.
        format_string: PythonFormatString,
    },
}

/// Errors parsing git tag strings into version metadata.
#[derive(thiserror::Error, Debug)]
pub enum InvalidTagError {
    /// Tag output did not include a commit SHA.
    #[error("tag {0:?} is missing commit SHA")]
    MissingCommitSha(String),

    /// Tag output did not include the distance to the latest tag.
    #[error("tag {0:?} is missing distance to latest tag")]
    MissingDistanceToLatestTag(String),

    /// Distance to latest tag could not be parsed.
    #[error("invalid distance to latest tag for {tag:?}")]
    InvalidDistanceToLatestTag {
        /// Underlying parse error.
        #[source]
        source: std::num::ParseIntError,
        /// The tag string that contained the invalid distance.
        tag: String,
    },

    /// Tag output did not include the tag name.
    #[error("tag {0:?} is missing current tag")]
    MissingCurrentTag(String),

    /// Tag output did not include the version string.
    #[error("tag {0:?} is missing version")]
    MissingVersion(String),
}

/// Represents a git repository at a given filesystem path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[expect(
    clippy::module_name_repetitions,
    reason = "the public name distinguishes this implementation from other repository types"
)]
pub struct GitRepository {
    path: PathBuf,
}

static FLAG_PATTERN: LazyLock<regex::Regex> = LazyLock::new(|| {
    #[expect(
        clippy::unwrap_used,
        reason = "static regex pattern is a hard-coded literal and is guaranteed to be valid"
    )]
    regex::RegexBuilder::new(r"^(\(\?[aiLmsux]+\))")
        .build()
        .unwrap()
});

/// Extract the regex flags from the regex pattern.
///
/// # Returns
/// The tuple `(pattern_without flags, flags)`.
fn extract_regex_flags(pattern: &str) -> (&str, &str) {
    let bits: Vec<_> = FLAG_PATTERN.split(pattern).collect();
    let Some(pattern_without_flags) = bits.get(1).copied() else {
        return (pattern, "");
    };
    let flags = bits.first().copied().unwrap_or("");
    (pattern_without_flags, flags)
}

/// Return the version from a tag
///
/// # Errors
/// - When the given `parse_version_regex` cannot be transformed to extract the
///   current version from the git tag
fn get_version_from_tag<'a>(
    tag: &'a str,
    tag_name: &PythonFormatString,
    parse_version_regex: &regex::Regex,
) -> Result<Option<&'a str>, regex::Error> {
    let parse_pattern = parse_version_regex.as_str();
    let version_pattern = parse_pattern.replace(r"\\", r"\");
    let (version_pattern, regex_flags) = extract_regex_flags(&version_pattern);
    let PythonFormatString(values) = tag_name;

    let mut prefix = String::new();
    let mut suffix = String::new();
    if let Some(idx) = values
        .iter()
        .position(|value| value == &Value::Argument("new_version".to_string()))
    {
        for value in values.iter().take(idx) {
            prefix.push_str(&value.to_string());
        }
        for value in values.iter().skip(idx + 1) {
            suffix.push_str(&value.to_string());
        }
    }

    let pattern = format!(
        "{regex_flags}{}(?P<current_version>{version_pattern}){}",
        regex::escape(&prefix),
        regex::escape(&suffix),
    );
    let tag_regex = regex::RegexBuilder::new(&pattern).build()?;
    let version = tag_regex
        .captures_iter(tag)
        .filter_map(|m| m.name("current_version"))
        .map(|m| m.as_str())
        .next();
    Ok(version)
}

/// Regex used to remove non-alphanumeric characters from branch names.
pub static BRANCH_NAME_REGEX: LazyLock<regex::Regex> = LazyLock::new(|| {
    #[expect(
        clippy::unwrap_used,
        reason = "static regex pattern is a hard-coded literal and is guaranteed to be valid"
    )]
    regex::RegexBuilder::new(r"([^a-zA-Z0-9]*)")
        .build()
        .unwrap()
});

/// Resolves the symlinks in `path`.
fn resolve(path: &Path) -> Result<PathBuf, Error> {
    path.canonicalize().map_err(|source| Error::Resolve {
        path: path.to_path_buf(),
        source,
    })
}

impl GitRepository {
    /// Whether `file` is below the root of the working tree.
    ///
    /// Git names the root, and the operating system resolves the symlinks in both paths.
    /// They are then spelled the same way, in whatever form `file` is given and git prints.
    ///
    /// This says where the file is, not whether git tracks it: a file in a submodule is below the
    /// root as well.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CommandFailed`] if git cannot be run or has no working tree here,
    /// [`Error::Resolve`] if one of the two paths cannot be resolved, and [`Error::Utf8`] if git
    /// prints a root that the platform cannot take as a path.
    pub async fn contains(&self, file: &Path) -> Result<bool, Error> {
        // Relative to the directory, the root is `../../` or the like, which reads the same
        // however git spells paths on the platform.
        let mut cmd = Command::new("git");
        cmd.args(["rev-parse", "--path-format=relative", "--show-toplevel"])
            .current_dir(&self.path);
        let output = run_command_raw(&mut cmd).await?;
        let line = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
        // The line names a directory only if `GIT_WORK_TREE` or `core.worktree` puts the tree
        // somewhere else.
        // Such a name is any bytes on Unix, and UTF-8 elsewhere.
        let to_root = cfg_select! {
            unix => { <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(line) }
            _ => { std::str::from_utf8(line)? }
        };
        let root = resolve(&self.path.join(to_root))?;
        Ok(resolve(file)?.starts_with(root))
    }

    /// Fail unless `git ls-files` with the options `select` lists every one of `files`.
    ///
    /// `git add --dry-run` is no substitute: before Git 2.45, `--update` skips an untracked file
    /// without an error.
    async fn check_listed<P>(
        &self,
        select: &[&str],
        files: impl IntoIterator<Item = P>,
    ) -> Result<(), Error>
    where
        P: AsRef<std::ffi::OsStr>,
    {
        let mut cmd = Command::new("git");
        cmd.args(["--literal-pathspecs", "ls-files", "--error-unmatch"])
            .args(select)
            .arg("--")
            .args(files)
            // The list of files git found would bury the others in the error report.
            .stdout(async_process::Stdio::null())
            .current_dir(&self.path);
        run_command(&mut cmd).await?;
        Ok(())
    }

    /// Returns a dictionary containing revision information.
    async fn revision_info(&self) -> Result<Option<RevisionInfo>, Error> {
        let mut cmd = Command::new("git");
        cmd.args(["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"])
            .current_dir(&self.path);

        let res = run_command(&mut cmd).await?;
        let mut lines = res.stdout.lines().map(str::trim);
        let Some(repository_root) = lines.next().map(PathBuf::from) else {
            return Ok(None);
        };
        let Some(branch_name) = lines.next() else {
            return Ok(None);
        };
        let short_branch_name: String = BRANCH_NAME_REGEX
            .replace_all(branch_name, "")
            .to_lowercase()
            .chars()
            .take(20)
            .collect();

        Ok(Some(RevisionInfo {
            branch_name: branch_name.to_string(),
            short_branch_name,
            repository_root,
        }))
    }

    /// Get the commit info for the repo.
    ///
    /// The `tag_name` is the tag name format used to locate the latest tag.
    /// The `parse_pattern` is a regular expression pattern used to parse the version from the tag.
    async fn latest_tag_info(
        &self,
        tag_name: &PythonFormatString,
        parse_version_regex: &regex::Regex,
    ) -> Result<Option<TagInfo>, Error> {
        let tag_pattern = tag_name
            .format(&[("new_version", "*")].into_iter().collect(), true)
            .map_err(|source| Error::Format {
                source,
                format_string: tag_name.clone(),
            })?;
        // let tag_pattern = tag_name.replace("{new_version}", "*");

        // get info about the latest tag in git
        let match_tag_pattern_flag = format!("--match={tag_pattern}");
        let mut cmd = Command::new("git");
        cmd.args([
            "describe",
            "--dirty",
            "--tags",
            "--long",
            "--abbrev=40",
            &match_tag_pattern_flag,
        ])
        .current_dir(&self.path);

        match run_command(&mut cmd).await {
            Ok(tag_info) => {
                let raw_tag = tag_info.stdout;
                let mut tag_parts: Vec<&str> = raw_tag.split('-').collect();

                let dirty = tag_parts
                    .last()
                    .is_some_and(|t| t.trim().eq_ignore_ascii_case("dirty"));
                if dirty {
                    let _ = tag_parts.pop();
                }

                let commit_sha = tag_parts
                    .pop()
                    .ok_or_else(|| InvalidTagError::MissingCommitSha(raw_tag.clone()))?
                    .trim_start_matches('g')
                    .to_string();

                let distance_to_latest_tag = tag_parts
                    .pop()
                    .ok_or_else(|| InvalidTagError::MissingDistanceToLatestTag(raw_tag.clone()))?
                    .parse::<usize>()
                    .map_err(|source| InvalidTagError::InvalidDistanceToLatestTag {
                        source,
                        tag: raw_tag.clone(),
                    })?;
                let current_tag = tag_parts.join("-");
                let version = get_version_from_tag(&current_tag, tag_name, parse_version_regex)?;
                let current_numeric_version = current_tag.trim_start_matches('v').to_string();
                let current_version = version
                    .unwrap_or(current_numeric_version.as_str())
                    .to_string();

                tracing::debug!(
                    dirty,
                    commit_sha,
                    distance_to_latest_tag,
                    current_tag,
                    version,
                    current_numeric_version,
                    current_version
                );

                Ok(Some(TagInfo {
                    dirty,
                    commit_sha,
                    distance_to_latest_tag,
                    current_tag,
                    current_version,
                }))
            }
            Err(err) => {
                if let crate::command::Error::Failed { ref output, .. } = err
                    && output
                        .stderr
                        .contains("No names found, cannot describe anything")
                {
                    return Ok(None);
                }
                Err(err.into())
            }
        }
    }
}

// #[async_trait::async_trait]
impl VersionControlSystem for GitRepository {
    type Error = Error;

    fn open(path: impl Into<PathBuf>) -> Result<Self, Error> {
        Ok(Self { path: path.into() })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    async fn commit<A, E, AS, EK, EV>(
        &self,
        message: &str,
        extra_args: A,
        env: E,
    ) -> Result<(), Error>
    where
        A: IntoIterator<Item = AS>,
        E: IntoIterator<Item = (EK, EV)>,
        AS: AsRef<std::ffi::OsStr>,
        EK: AsRef<std::ffi::OsStr>,
        EV: AsRef<std::ffi::OsStr>,
    {
        use tokio::io::AsyncWriteExt;

        let tmp = tempfile::TempDir::new()?;
        let tmp_file_path = tmp.path().join("commit-message.txt");
        let tmp_file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp_file_path)
            .await?;
        let mut writer = tokio::io::BufWriter::new(tmp_file);
        writer.write_all(message.as_bytes()).await?;
        writer.flush().await?;

        let mut cmd = Command::new("git");
        cmd.arg("commit");
        cmd.arg("-F");
        cmd.arg(tmp_file_path.to_string_lossy().to_string());
        cmd.args(extra_args);
        cmd.envs(env);
        cmd.current_dir(&self.path);
        let _commit_output = run_command(&mut cmd).await?;
        Ok(())
    }

    async fn add<P>(&self, files: impl IntoIterator<Item = P>) -> Result<(), Error>
    where
        P: AsRef<std::ffi::OsStr>,
    {
        let mut cmd = Command::new("git");
        cmd.args(["--literal-pathspecs", "add", "--update", "--"])
            .args(files)
            .current_dir(&self.path);
        let _add_output = run_command(&mut cmd).await?;
        Ok(())
    }

    async fn check_tracked<P>(&self, files: impl IntoIterator<Item = P>) -> Result<(), Error>
    where
        P: AsRef<std::ffi::OsStr>,
    {
        self.check_listed(&["--cached"], files).await
    }

    async fn check_not_ignored<P>(&self, files: impl IntoIterator<Item = P>) -> Result<(), Error>
    where
        P: AsRef<std::ffi::OsStr>,
    {
        self.check_listed(&["--cached", "--others", "--exclude-standard"], files)
            .await
    }

    async fn add_all<P>(&self, paths: impl IntoIterator<Item = P>) -> Result<(), Error>
    where
        P: AsRef<std::ffi::OsStr>,
    {
        // `--` keeps a path that starts with a dash from being read as an option.
        let mut cmd = Command::new("git");
        cmd.args(["--literal-pathspecs", "add", "--"])
            .args(paths)
            .current_dir(&self.path);
        let _add_output = run_command(&mut cmd).await?;
        Ok(())
    }

    async fn dirty_files(&self) -> Result<Vec<PathBuf>, Error> {
        let mut cmd = Command::new("git");
        cmd.args(["status", "-u", "--porcelain"])
            .current_dir(&self.path);

        let status_output = run_command(&mut cmd).await?;
        let dirty = status_output
            .stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .filter(|line| !line.starts_with("??"))
            .filter_map(|line| line.split_once(' '))
            .map(|(_, file)| self.path().join(file))
            .collect();
        Ok(dirty)
    }

    async fn tag(&self, name: &str, message: Option<&str>, sign: bool) -> Result<(), Error> {
        let mut cmd = Command::new("git");
        cmd.current_dir(&self.path);
        cmd.args(["tag", name]);
        if sign {
            cmd.arg("--sign");
        }
        if let Some(message) = message {
            cmd.args(["--message", message]);
        }
        let _tag_output = run_command(&mut cmd).await?;
        Ok(())
    }

    async fn is_valid_tag_name(&self, name: &str) -> Result<bool, Error> {
        // `git tag` reads such a name as an option.
        if name.starts_with('-') {
            return Ok(false);
        }
        let mut cmd = Command::new("git");
        cmd.arg("check-ref-format")
            .arg(format!("refs/tags/{name}"))
            .current_dir(&self.path);
        match run_command(&mut cmd).await {
            Ok(_) => Ok(true),
            Err(crate::command::Error::Failed { output, .. })
                if output.status.code() == Some(1) =>
            {
                Ok(false)
            }
            Err(err) => Err(err.into()),
        }
    }

    async fn tags(&self) -> Result<Vec<String>, Error> {
        let mut cmd = Command::new("git");
        cmd.current_dir(&self.path);
        cmd.args(["tag", "--list"]);
        let output = run_command(&mut cmd).await?;
        Ok(output
            .stdout
            .lines()
            .map(|line| line.trim().to_string())
            .collect())
    }

    async fn latest_tag_and_revision(
        &self,
        tag_name: &PythonFormatString,
        parse_version_regex: &regex::Regex,
    ) -> Result<TagAndRevision, Error> {
        let mut cmd = Command::new("git");
        cmd.args(["update-index", "--refresh", "-q"])
            .current_dir(&self.path);
        if let Err(err) = run_command(&mut cmd).await {
            tracing::debug!("failed to update git index: {err}");
        }

        let tag = self.latest_tag_info(tag_name, parse_version_regex).await?;
        let revision = self.revision_info().await.ok().flatten();

        Ok(TagAndRevision { tag, revision })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        command::run_command,
        f_string::PythonFormatString,
        tests::sim_assert_eq_sorted,
        vcs::{VersionControlSystem, git, temp::EphemeralRepository},
    };
    use async_process::Command;
    use color_eyre::eyre;

    use similar_asserts::assert_eq as sim_assert_eq;

    use std::io::Write;
    use std::path::PathBuf;

    #[test]
    fn test_get_version_from_tag() -> eyre::Result<()> {
        crate::tests::init();
        let regex_pattern =
            regex::RegexBuilder::new(r"(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)").build()?;
        let tag_name = PythonFormatString::parse("v{new_version}")?;
        let version = super::get_version_from_tag("v2.1.4", &tag_name, &regex_pattern)?;
        sim_assert_eq!(version, Some("2.1.4"));
        Ok(())
    }

    #[ignore = "wip"]
    #[tokio::test]
    async fn test_create_empty_git_repo() -> eyre::Result<()> {
        crate::tests::init();
        let repo: EphemeralRepository<git::GitRepository> = EphemeralRepository::new().await?;
        let status = run_command(
            Command::new("git")
                .args(["status"])
                .current_dir(repo.path()),
        )
        .await?;
        assert!(status.stdout.contains("No commits yet"));
        Ok(())
    }

    #[ignore = "wip"]
    #[tokio::test]
    async fn test_tag() -> eyre::Result<()> {
        crate::tests::init();
        let repo: EphemeralRepository<git::GitRepository> = EphemeralRepository::new().await?;
        let tags = vec![
            None,
            Some(("tag1", Some("tag1 message"))),
            Some(("tag2", Some("tag2 message"))),
        ];
        // add a single file so we can commit and get a HEAD
        let initial_file = repo.path().join("README.md");
        std::fs::File::create(&initial_file)?.write_all(b"Hello, world!")?;

        repo.add(&[initial_file]).await?;
        repo.commit::<_, _, &str, &str, &str>("initial commit", [], [])
            .await?;
        similar_asserts::assert_eq!(repo.dirty_files().await?.len(), 0);

        for (_tag, _previous) in tags.iter().skip(1).zip(&tags) {
            // let latest = repo.latest_tag_info(None)?.map(|t| t.current_version);
            // let previous = previous.map(|t| t.0.to_string());
            // similar_asserts::assert_eq!(&previous, &latest);
            // if let Some((tag_name, tag_message)) = *tag {
            //     repo.tag(tag_name, tag_message, false)?;
            // }
        }
        Ok(())
    }

    #[ignore = "wip"]
    #[tokio::test]
    async fn test_dirty_tree() -> eyre::Result<()> {
        crate::tests::init();
        let repo: EphemeralRepository<git::GitRepository> = EphemeralRepository::new().await?;
        similar_asserts::assert_eq!(repo.dirty_files().await?.len(), 0);

        // add some dirty files
        let mut dirty_files: Vec<PathBuf> = ["foo.txt", "dir/bar.txt"]
            .iter()
            .map(|f| repo.path().join(f))
            .collect();

        for dirty_file in &dirty_files {
            use tokio::io::AsyncWriteExt;
            if let Some(parent) = dirty_file.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let file = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(dirty_file)
                .await?;
            let mut writer = tokio::io::BufWriter::new(file);
            writer.write_all(b"Hello, world!").await?;
        }
        similar_asserts::assert_eq!(repo.dirty_files().await?.len(), 0);

        // track first file
        let first_dirty_file = dirty_files
            .first()
            .ok_or_else(|| eyre::eyre!("expected at least one dirty file"))?
            .clone();
        let mut expected_first_dirty_files = vec![first_dirty_file];
        repo.add(expected_first_dirty_files.as_slice()).await?;
        let mut actual_dirty_files = repo.dirty_files().await?;
        sim_assert_eq_sorted!(actual_dirty_files, expected_first_dirty_files);

        // track all files
        repo.add(&dirty_files).await?;
        let mut actual_dirty_files = repo.dirty_files().await?;
        sim_assert_eq_sorted!(actual_dirty_files, dirty_files);
        Ok(())
    }
}
