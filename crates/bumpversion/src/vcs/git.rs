//! Git backend for version control operations.
//!
//! Implements the `VersionControlSystem` trait using git commands.
use crate::{
    command::{run_command, run_command_raw},
    context::prefixed_env,
    f_string::{PythonFormatString, Value},
    vcs::{RevisionInfo, TagAndRevision, TagInfo, VersionControlSystem},
};
use async_process::Command;
use std::cmp::Reverse;
use std::collections::HashMap;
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

    /// Git described the current commit in a form that is not known.
    #[error("could not read the output of git describe: {0:?}")]
    InvalidDescription(String),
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

/// The tags that a `tag_name` template makes.
#[derive(Debug)]
struct TagPattern<'a> {
    /// Matches the tags, and some others, in the syntax of `git describe --match`.
    glob: String,
    /// Matches what a tag has before the version, or all of it if the template has no version.
    before: regex::Regex,
    /// Matches what a tag has behind the version, if the template has one.
    behind: Option<regex::Regex>,
    /// Reads a version.
    parse: &'a regex::Regex,
}

impl<'a> TagPattern<'a> {
    /// Create the pattern for `tag_name` and the versions that `parse` reads.
    ///
    /// An environment variable stands for its value, so that packages that share a repository tell
    /// their tags apart.
    /// Any other placeholder can have another value in every tag, so it matches anything.
    fn new(tag_name: &PythonFormatString, parse: &'a regex::Regex) -> Result<Self, regex::Error> {
        let env: HashMap<String, String> = prefixed_env().collect();
        let mut glob = String::new();
        let mut before = String::new();
        let mut behind = None;
        for value in tag_name {
            if behind.is_none() && value.as_argument() == Some("new_version") {
                behind = Some(String::new());
                glob.push('*');
                continue;
            }
            let regex = behind.as_mut().unwrap_or(&mut before);
            let text = match value {
                Value::String(text) => Some(text),
                Value::Argument(name) => env.get(name),
            };
            let Some(text) = text else {
                glob.push('*');
                regex.push_str(".*");
                continue;
            };
            for character in text.chars() {
                if matches!(character, '*' | '?' | '[' | '\\') {
                    glob.push('\\');
                }
                glob.push(character);
            }
            regex.push_str(&regex::escape(text));
        }
        let whole = |regex: String| regex::Regex::new(&format!("^{regex}$"));
        Ok(Self {
            glob,
            before: whole(before)?,
            behind: behind.map(whole).transpose()?,
            parse,
        })
    }

    /// Returns what `tag` says about its release, or `None` if it is no release's tag, such as a
    /// `v1` that moves along with the releases `v1.2.3` and `v1.2.4`.
    fn tag_info(&self, tag: &str, distance_to_latest_tag: usize) -> Option<TagInfo> {
        let current_version = match &self.behind {
            Some(behind) => Some(self.version(tag, behind)?.to_string()),
            None if self.before.is_match(tag) => None,
            None => return None,
        };
        Some(TagInfo {
            distance_to_latest_tag,
            current_tag: tag.to_string(),
            current_version,
        })
    }

    /// Returns the version in `tag`, if it has one that can be read.
    ///
    /// `parse` reads a version from its start.
    /// Next to a placeholder that matches anything, more than one part of the tag can be the
    /// version.
    /// It is the one that `parse` leaves the least of, and of those the longest.
    fn version<'t>(&self, tag: &'t str, behind: &regex::Regex) -> Option<&'t str> {
        let splits = |text: &'t str| {
            let ends = text.char_indices().map(|(index, _)| index);
            ends.chain([text.len()])
                .map(move |index| text.split_at(index))
        };
        splits(tag)
            .filter(|(before, _)| self.before.is_match(before))
            .flat_map(|(_, rest)| splits(rest))
            .filter(|(_, rest)| behind.is_match(rest))
            .filter_map(|(version, _)| {
                let read = self.parse.find(version)?;
                let is_version = read.start() == 0 && !read.is_empty();
                is_version.then(|| (version.len() - read.len(), version))
            })
            .min_by_key(|(unread, version)| (*unread, Reverse(version.len())))
            .map(|(_, version)| version)
    }
}

/// What `git describe --long --always` prints about the current commit.
#[derive(Debug, PartialEq, Eq)]
struct Description<'a> {
    commit_sha: &'a str,
    dirty: bool,
    /// The closest matching tag and the number of commits since it.
    tag: Option<(&'a str, usize)>,
}

impl<'a> Description<'a> {
    /// Parse `<tag>-<distance>-g<commit>`, or the commit alone, with `-dirty` behind either.
    fn parse(output: &'a str) -> Option<Self> {
        let output = output.trim_end();
        let clean = output.strip_suffix("-dirty");
        let dirty = clean.is_some();
        let description = clean.unwrap_or(output);

        let Some((tag, commit_sha)) = description.rsplit_once("-g") else {
            let commit_sha = description;
            return Some(Self {
                commit_sha,
                dirty,
                tag: None,
            });
        };
        let (name, distance) = tag.rsplit_once('-')?;
        let tag = Some((name, distance.parse().ok()?));
        Some(Self {
            commit_sha,
            dirty,
            tag,
        })
    }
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

    /// Whether the repository has a commit.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CommandFailed`] if git cannot be run or there is no repository.
    async fn has_commit(&self) -> Result<bool, Error> {
        let mut cmd = Command::new("git");
        cmd.args(["rev-parse", "--verify", "--quiet", "HEAD"])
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

    /// Returns the names of the current branch and the root of the working tree.
    async fn revision_info(
        &self,
        commit_sha: &str,
        dirty: bool,
    ) -> Result<Option<RevisionInfo>, Error> {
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
            commit_sha: commit_sha.to_string(),
            dirty,
            branch_name: branch_name.to_string(),
            short_branch_name,
            repository_root,
        }))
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

        if !self.has_commit().await? {
            return Ok(TagAndRevision::default());
        }

        let pattern = TagPattern::new(tag_name, parse_version_regex)?;
        let mut others: Vec<String> = Vec::new();
        loop {
            let mut cmd = Command::new("git");
            // `--always` describes a commit without a matching tag by its hash, where git would
            // fail with a message in the user's language.
            cmd.args(["describe", "--dirty", "--tags", "--long", "--always"])
                .args(["--abbrev=64", &format!("--match={}", pattern.glob)])
                .args(others.iter().map(|name| format!("--exclude={name}")))
                .current_dir(&self.path);
            let output = run_command(&mut cmd).await?.stdout;
            let description = Description::parse(&output)
                .ok_or_else(|| Error::InvalidDescription(output.clone()))?;
            tracing::debug!(?description);

            let tag = match description.tag {
                Some((name, distance)) => {
                    let Some(tag) = pattern.tag_info(name, distance) else {
                        others.push(name.to_string());
                        continue;
                    };
                    Some(tag)
                }
                None => None,
            };
            let revision = self
                .revision_info(description.commit_sha, description.dirty)
                .await?;
            return Ok(TagAndRevision { tag, revision });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        command::run_command,
        f_string::PythonFormatString,
        tests::sim_assert_eq_sorted,
        vcs::{
            VersionControlSystem,
            git::{self, Description, TagPattern},
            temp::EphemeralRepository,
        },
    };
    use async_process::Command;
    use color_eyre::eyre;

    use similar_asserts::assert_eq as sim_assert_eq;

    use std::io::Write;
    use std::path::PathBuf;

    #[test]
    fn test_description_of_a_commit() {
        for (output, commit_sha, dirty, tag) in [
            ("c1a7e8f\n", "c1a7e8f", false, None),
            ("c1a7e8f-dirty\n", "c1a7e8f", true, None),
            ("v1.2.3-0-gc1a7e8f\n", "c1a7e8f", false, Some(("v1.2.3", 0))),
            (
                "my-gem-v1.2.3-rc.1-14-gc1a7e8f-dirty\n",
                "c1a7e8f",
                true,
                Some(("my-gem-v1.2.3-rc.1", 14)),
            ),
        ] {
            sim_assert_eq!(
                Description::parse(output),
                Some(Description {
                    commit_sha,
                    dirty,
                    tag
                })
            );
        }
    }

    /// The tags to look for follow from `tag_name`, and `parse` tells the version in one, however
    /// it is written and whatever stands next to the version.
    #[test]
    fn test_tag_pattern() -> eyre::Result<()> {
        let dated = "v{new_version}-{utcnow:%Y-%m-%d}";
        for (tag_name, glob, tag, version) in [
            ("v{new_version}", "v*", "v2.1.4", Some(Some("2.1.4"))),
            (
                "{utcnow:%Y-%m-%d}-{new_version}+build",
                "*-*+build",
                "2026-12-25-2.1.4-rc.1+build",
                Some(Some("2.1.4-rc.1")),
            ),
            (dated, "v*-*", "v2.1.4-2026-12-25", Some(Some("2.1.4"))),
            (
                dated,
                "v*-*",
                "v2.1.4-rc.1-2026-12-25",
                Some(Some("2.1.4-rc.1")),
            ),
            ("v{new_major}.{new_minor}", "v*.*", "v2.1", Some(None)),
            // Tags of something else
            ("v{new_version}", "v*", "v2", None),
            ("v{new_version}", "v*", "vnext", None),
            ("v{new_version}", "v*", "venv-3.12.0", None),
            (dated, "v*-*", "v2.1.4", None),
            // No tag has one of these characters, but an environment variable can.
            ("a[1]*-{new_version}", r"a\[1]\*-*", "a1-2.1.4", None),
        ] {
            for parse in [
                r"(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)(-rc\.(?P<rc>\d+))?",
                r"(?x) ^ (?P<major>\d+) \. (?P<minor>\d+) \. (?P<patch>\d+) (-rc\.(?P<rc>\d+))? $",
            ] {
                let parse = regex::Regex::new(parse)?;
                let pattern = TagPattern::new(&PythonFormatString::parse(tag_name)?, &parse)?;
                sim_assert_eq!(pattern.glob, glob);
                let found = pattern.tag_info(tag, 0).map(|tag| tag.current_version);
                let found = found.as_ref().map(Option::as_deref);
                sim_assert_eq!(found, version, "{tag} of {tag_name}");
            }
        }

        // `serialize` can write more than `parse` reads.
        let parse = regex::Regex::new(r"(?P<major>\d+)\.(?P<minor>\d+)")?;
        let pattern = TagPattern::new(&PythonFormatString::parse("v{new_version}")?, &parse)?;
        let found = pattern.tag_info("v1.2+b45", 0);
        let version = found.and_then(|tag| tag.current_version);
        sim_assert_eq!(version.as_deref(), Some("1.2+b45"));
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
