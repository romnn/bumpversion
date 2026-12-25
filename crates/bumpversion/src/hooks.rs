//! Hook execution for setup, pre-commit, and post-commit scripts.
//!
//! Runs user-defined shell commands with enriched environment variables.
use crate::{
    command::{self, Error as CommandError, Output},
    logging::LogExt,
    vcs::TagAndRevision,
    version::Version,
};
use async_process::Command;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

/// Prefix applied to environment variables for hook scripts.
pub const ENV_PREFIX: &str = "BVHOOK_";

/// Provide the base environment variables
fn base_env() -> impl Iterator<Item = (String, String)> {
    vec![
        (
            format!("{ENV_PREFIX}NOW"),
            chrono::Local::now().to_rfc3339(),
        ),
        (
            format!("{ENV_PREFIX}UTCNOW"),
            chrono::Utc::now().to_rfc3339(),
        ),
    ]
    .into_iter()
}

/// Provide the VCS environment variables.
fn vcs_env(tag_and_revision: &TagAndRevision) -> impl Iterator<Item = (String, String)> {
    let TagAndRevision { tag, revision } = tag_and_revision;
    let tag = tag.clone().unwrap_or_default();
    let revision = revision.clone().unwrap_or_default();
    vec![
        (
            format!("{ENV_PREFIX}SHORT_COMMIT_SHA"),
            revision.short_commit_sha().to_string(),
        ),
        (format!("{ENV_PREFIX}COMMIT_SHA"), revision.commit_sha),
        (
            format!("{ENV_PREFIX}DISTANCE_TO_LATEST_TAG"),
            tag.distance_to_latest_tag.to_string(),
        ),
        (format!("{ENV_PREFIX}IS_DIRTY"), revision.dirty.to_string()),
        (
            format!("{ENV_PREFIX}CURRENT_VERSION"),
            tag.current_version.unwrap_or_default(),
        ),
        (format!("{ENV_PREFIX}CURRENT_TAG"), tag.current_tag),
        (format!("{ENV_PREFIX}BRANCH_NAME"), revision.branch_name),
        (
            format!("{ENV_PREFIX}SHORT_BRANCH_NAME"),
            revision.short_branch_name,
        ),
    ]
    .into_iter()
}

/// Provide the environment variables for each version component with a prefix
fn version_env<'a>(
    version: Option<&'a Version>,
    version_prefix: &'a str,
) -> impl Iterator<Item = (String, String)> + use<'a> {
    let iter = version.map(|version| version.iter()).unwrap_or_default();
    iter.map(move |(comp_name, comp)| {
        (
            format!("{ENV_PREFIX}{version_prefix}{}", comp_name.to_uppercase()),
            comp.value().unwrap_or_default().to_string(),
        )
    })
}

/// Provide the environment dictionary for `new_version` serialized and tag name.
fn new_version_env<'a>(
    new_version_serialized: &str,
    tag: Option<&str>,
) -> impl Iterator<Item = (String, String)> + use<'a> {
    let tag = tag.unwrap_or_default();
    vec![
        (
            format!("{ENV_PREFIX}NEW_VERSION"),
            new_version_serialized.to_string(),
        ),
        // The tag the bump is about to create, rendered from `tag_name`. Empty when
        // tagging is disabled — a hook that needs a name regardless should build one
        // from `NEW_VERSION`.
        (format!("{ENV_PREFIX}NEW_TAG"), tag.to_string()),
        (format!("{ENV_PREFIX}NEW_VERSION_TAG"), tag.to_string()),
    ]
    .into_iter()
}

/// Provide the environment dictionary for `setup_hook`s.
///
/// Only the hook-specific variables are listed.
///
/// The child inherits the caller's environment on its own, so copying it in adds
/// nothing and would place every exported secret in the command's `Debug` output.
fn setup_hook_env<'a>(
    tag_and_revision: &'a TagAndRevision,
    current_version: Option<&'a Version>,
) -> impl Iterator<Item = (String, String)> + use<'a> {
    base_env()
        .chain(vcs_env(tag_and_revision))
        .chain(version_env(current_version, "CURRENT_"))
}

/// Provide the environment dictionary for `pre_commit_hook` and `post_commit_hook`s
///
/// As with [`setup_hook_env`], the caller's own environment is inherited rather
/// than copied in.
fn pre_and_post_commit_hook_env<'a>(
    tag_and_revision: &'a TagAndRevision,
    current_version: Option<&'a Version>,
    new_version: Option<&'a Version>,
    new_version_serialized: &str,
    new_version_tag: Option<&str>,
) -> impl Iterator<Item = (String, String)> + use<'a> {
    base_env()
        .chain(vcs_env(tag_and_revision))
        .chain(version_env(current_version, "CURRENT_"))
        .chain(version_env(new_version, "NEW_"))
        .chain(new_version_env(new_version_serialized, new_version_tag))
}

/// A placeholder in a hook command cannot be filled in.
#[derive(thiserror::Error, Debug)]
#[error(
    "a hook command cannot take {value:?} for `{{{name}}}`, because the shell gives one of its \
     characters a meaning, so use a `{ENV_PREFIX}` variable instead"
)]
pub struct UnsafeValue {
    /// The name of the placeholder.
    name: String,
    /// The value that it stands for.
    value: String,
}

/// Fill the versions in `context` into hook commands, such as `{new_version}` or `{current_major}`.
///
/// Other braces are the command's own, and so is a shell variable such as `${new_version}`.
///
/// # Errors
///
/// Returns [`UnsafeValue`] for a value that is not plain text to the shell.
/// How to quote it would depend on the quotes and substitutions around the placeholder.
pub(crate) fn fill_in(
    hooks: &[String],
    context: &HashMap<String, String>,
) -> Result<Vec<String>, UnsafeValue> {
    #[expect(
        clippy::expect_used,
        reason = "static regex is a compile-time literal and known to be valid"
    )]
    static PLACEHOLDER: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\$?\{((?:current|new)_\w+)\}")
            .expect("static placeholder regex must be valid")
    });
    let fill_in = |hook: &String| {
        let mut refused = None;
        let filled = PLACEHOLDER.replace_all(hook, |found: &regex::Captures<'_>| {
            let (text, [name]) = found.extract();
            let Some(value) = context.get(name).filter(|_| !text.starts_with('$')) else {
                return text.to_string();
            };
            if !is_plain_text(value) {
                let (name, value) = (name.to_string(), value.clone());
                refused = Some(UnsafeValue { name, value });
            }
            value.clone()
        });
        let filled = filled.into_owned();
        refused.map_or(Ok(filled), Err)
    };
    hooks.iter().map(fill_in).collect()
}

/// Whether the shell reads `value` as it is, in and outside of quotes.
///
/// Version schemes use letters, digits and these characters.
fn is_plain_text(value: &str) -> bool {
    value
        .chars()
        .all(|character| character.is_alphanumeric() || "._-+~!:^/@=,%".contains(character))
}

impl<VCS, L> crate::BumpVersion<VCS, L>
where
    VCS: crate::vcs::VersionControlSystem,
    L: crate::logging::Log,
{
    /// Run the setup hooks
    ///
    /// # Errors
    /// When one of the user-provided setup hooks exits with a non-zero exit code.
    pub async fn run_setup_hooks(
        &self,
        setup_hooks: &[String],
        current_version: Option<&Version>,
    ) -> Result<(), CommandError> {
        let env = setup_hook_env(&self.tag_and_revision, current_version);

        self.logger.log_hooks("setup", setup_hooks);

        run_hooks(
            setup_hooks,
            self.repo.path(),
            env,
            self.config.global.dry_run,
        )
        .await
    }

    /// Run the pre-commit hooks
    ///
    /// # Errors
    /// When one of the user-provided pre-commit hooks exits with a non-zero exit code.
    pub async fn run_pre_commit_hooks(
        &self,
        pre_commit_hooks: &[String],
        current_version: Option<&Version>,
        new_version: Option<&Version>,
        new_version_serialized: &str,
        new_version_tag: Option<&str>,
    ) -> Result<(), CommandError> {
        let env = pre_and_post_commit_hook_env(
            &self.tag_and_revision,
            current_version,
            new_version,
            new_version_serialized,
            new_version_tag,
        );

        self.logger.log_hooks("pre-commit", pre_commit_hooks);

        run_hooks(
            pre_commit_hooks,
            self.repo.path(),
            env,
            self.config.global.dry_run,
        )
        .await
    }

    /// Run the post-commit hooks
    ///
    /// # Errors
    /// When one of the user-provided post-commit hooks exits with a non-zero exit code.
    pub async fn run_post_commit_hooks(
        &self,
        post_commit_hooks: &[String],
        current_version: Option<&Version>,
        new_version: Option<&Version>,
        new_version_serialized: &str,
        new_version_tag: Option<&str>,
    ) -> Result<(), CommandError> {
        let env = pre_and_post_commit_hook_env(
            &self.tag_and_revision,
            current_version,
            new_version,
            new_version_serialized,
            new_version_tag,
        );

        self.logger.log_hooks("post-commit", post_commit_hooks);

        run_hooks(
            post_commit_hooks,
            self.repo.path(),
            env,
            self.config.global.dry_run,
        )
        .await
    }
}

/// Runs command-line programs using the shell
async fn run_hook(
    script: &str,
    working_dir: &Path,
    env: &HashMap<String, String>,
) -> Result<Output, CommandError> {
    let mut cmd = Command::new("sh");
    // `sh -c` takes the whole script as one argument. Passing the split tokens
    // instead made only the first word the script and turned the rest into
    // positional parameters, so `echo hi` ran `echo` with `$0` set to `hi` and
    // printed an empty line.
    cmd.args(["-c", script]);
    cmd.envs(env);
    cmd.current_dir(working_dir);
    let output = command::run_command(&mut cmd).await?;
    Ok(output)
}

/// Run command-line hooks using the shell.
async fn run_hooks(
    hooks: &[String],
    working_dir: &Path,
    env: impl Iterator<Item = (String, String)>,
    dry_run: bool,
) -> Result<(), CommandError> {
    let env = env.collect();
    for script in hooks {
        if dry_run {
            tracing::info!(?script, "would run hook");
            continue;
        }
        tracing::info!(?script, "running");
        match run_hook(script, working_dir, &env).await {
            Ok(output) => {
                tracing::debug!(code = output.status.code(), "hook completed");
                tracing::debug!(output.stdout);
                tracing::debug!(output.stderr);
            }
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use similar_asserts::assert_eq as sim_assert_eq;

    /// Only a placeholder that names a version is filled in, and only with plain text.
    #[test]
    fn test_fill_in() {
        let context = [
            ("new_version", "1!2.0.1~rc1+b-7"),
            ("new_label", "rc 1"),
            ("branch_name", "main"),
        ];
        let context = context.map(|(name, value)| (name.to_string(), value.to_string()));
        for (hook, expected) in [
            ("tag {new_version}", Some("tag 1!2.0.1~rc1+b-7")),
            (
                r#"sed "s/X/{new_version}/" '{new_version}'"#,
                Some(r#"sed "s/X/1!2.0.1~rc1+b-7/" '1!2.0.1~rc1+b-7'"#),
            ),
            ("echo {new_label} {new_version}", None),
            (
                "echo {new_major} {branch_name} {}",
                Some("echo {new_major} {branch_name} {}"),
            ),
            ("awk '{print $1}'", Some("awk '{print $1}'")),
            (
                "echo ${new_version} ${new_label}",
                Some("echo ${new_version} ${new_label}"),
            ),
        ] {
            let filled = super::fill_in(&[hook.to_string()], &context.clone().into());
            let expected = expected.map(|hook| vec![hook.to_string()]);
            sim_assert_eq!(filled.ok(), expected, "{hook}");
        }
    }
}
