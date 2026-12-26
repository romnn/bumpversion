//! Version control integration layer.
//!
//! Defines the `VersionControlSystem` trait and related data structures
//! for interacting with git and other VCS backends.
pub mod git;

/// Test utilities for VCS interactions.
#[cfg(test)]
pub mod temp;

use crate::f_string::PythonFormatString;
use std::future::Future;
use std::path::{Path, PathBuf};

/// Information about the latest release tag.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TagInfo {
    /// The distance to the latest tag.
    pub distance_to_latest_tag: usize,
    /// The current tag.
    pub current_tag: String,
    /// The version in the current tag, or `None` if `tag_name` does not contain the version.
    pub current_version: Option<String>,
}

/// Information about the current VCS revision.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RevisionInfo {
    /// The current commit SHA hash.
    pub commit_sha: String,
    /// Whether the repository contains dirty files
    pub dirty: bool,
    /// The name of the current branch.
    pub branch_name: String,
    /// The short branch name.
    ///
    /// Consists of 20 lowercase characters of the branch name with special characters removed.
    pub short_branch_name: String,
    /// The root directory of the repository.
    pub repository_root: PathBuf,
}

impl RevisionInfo {
    /// Returns the first seven characters of the commit SHA hash.
    #[must_use]
    pub fn short_commit_sha(&self) -> &str {
        self.commit_sha.get(..7).unwrap_or(&self.commit_sha)
    }
}

/// Combined container for both optional `TagInfo` and `RevisionInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TagAndRevision {
    /// The latest release tag, if there is one in the history of the current commit.
    pub tag: Option<TagInfo>,
    /// The current revision, or `None` before the first commit.
    pub revision: Option<RevisionInfo>,
}

/// Abstract interface for version control systems.
///
/// Implementors can open repositories, add/commit files, tag releases, and query history.
pub trait VersionControlSystem {
    /// Error type returned by this VCS implementation.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Open the VCS repository at the given path.
    ///
    /// # Errors
    ///
    /// Returns the implementation's error if `path` is not a usable repository.
    fn open(path: impl Into<PathBuf>) -> Result<Self, Self::Error>
    where
        Self: Sized;

    /// Return the directory that the version control commands run in.
    fn path(&self) -> &Path;

    /// Stage changes to files the repository already tracks.
    ///
    /// Untracked files are never staged.
    fn add<P>(
        &self,
        files: impl IntoIterator<Item = P>,
    ) -> impl Future<Output = Result<(), Self::Error>>
    where
        P: AsRef<std::ffi::OsStr>;

    /// Fail unless every one of `files` is tracked.
    fn check_tracked<P>(
        &self,
        files: impl IntoIterator<Item = P>,
    ) -> impl Future<Output = Result<(), Self::Error>>
    where
        P: AsRef<std::ffi::OsStr>;

    /// Whether `name` can be the name of a tag.
    fn is_valid_tag_name(&self, name: &str) -> impl Future<Output = Result<bool, Self::Error>>;

    /// Fail unless every one of `files` is tracked, or new and not ignored.
    fn check_not_ignored<P>(
        &self,
        files: impl IntoIterator<Item = P>,
    ) -> impl Future<Output = Result<(), Self::Error>>
    where
        P: AsRef<std::ffi::OsStr>;

    /// Stage every change at the given paths, including untracked files.
    ///
    /// A directory is staged recursively, so new, renamed, and deleted files below it are all
    /// included.
    fn add_all<P>(
        &self,
        paths: impl IntoIterator<Item = P>,
    ) -> impl Future<Output = Result<(), Self::Error>>
    where
        P: AsRef<std::ffi::OsStr>;

    /// Create a commit with the given message and environment.
    fn commit<A, E, AS, EK, EV>(
        &self,
        message: &str,
        extra_args: A,
        env: E,
    ) -> impl Future<Output = Result<(), Self::Error>>
    where
        A: IntoIterator<Item = AS>,
        E: IntoIterator<Item = (EK, EV)>,
        AS: AsRef<std::ffi::OsStr>,
        EK: AsRef<std::ffi::OsStr>,
        EV: AsRef<std::ffi::OsStr>;

    /// Create a new tag (annotated or lightweight) in the repository.
    fn tag(
        &self,
        name: &str,
        message: Option<&str>,
        sign: bool,
    ) -> impl Future<Output = Result<(), Self::Error>>;

    /// Create the lightweight tag `name` at the current commit, or move it there.
    fn move_tag(&self, name: &str) -> impl Future<Output = Result<(), Self::Error>>;

    /// Whether the repository has a remote called `origin`, which tags are pushed to.
    fn has_origin(&self) -> impl Future<Output = Result<bool, Self::Error>>;

    /// Push the tag `name` to `origin`, in place of the one there if `replace` is set.
    fn push_tag(&self, name: &str, replace: bool) -> impl Future<Output = Result<(), Self::Error>>;

    /// List all tags in the repository.
    fn tags(&self) -> impl Future<Output = Result<Vec<String>, Self::Error>>;

    /// List tracked files with uncommitted changes, relative to the root of the repository.
    fn dirty_files(&self) -> impl Future<Output = Result<Vec<PathBuf>, Self::Error>>;

    /// Retrieve the current revision and the latest tag that the template `tag_name` can make of a
    /// version that `parse_version_regex` reads.
    fn latest_tag_and_revision(
        &self,
        tag_name: &PythonFormatString,
        parse_version_regex: &regex::Regex,
    ) -> impl Future<Output = Result<TagAndRevision, Self::Error>>;
}
