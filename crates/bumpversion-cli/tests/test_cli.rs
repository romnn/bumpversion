//! Integration tests for the `bumpversion` CLI binary.

use assert_cmd::Command;
use color_eyre::eyre::{self, OptionExt as _};
use indoc::{formatdoc, indoc};
use predicates::prelude::*;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The usage line clap prints for `subcommand`.
///
/// clap derives the usage line from the file name of `argv[0]`, which carries a
/// `.exe` suffix on Windows.
fn usage(subcommand: &str) -> String {
    let bin = Path::new(env!("CARGO_BIN_EXE_bumpversion"))
        .file_name()
        .unwrap_or_else(|| OsStr::new("bumpversion"))
        .to_string_lossy();
    format!("Usage: {bin} {subcommand}")
}

/// A `.bumpversion.toml` at `1.2.3` with `commit` and `tag` enabled, in a fresh
/// repository — the shape that made the `cargo-bumpversion` argument bug
/// destructive rather than merely wrong.
fn armed_repo() -> eyre::Result<tempfile::TempDir> {
    let temp = tempfile::tempdir()?;
    fs::write(
        temp.path().join(".bumpversion.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            tag = true

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(temp.path().join("VERSION"), "1.2.3")?;
    git_init(temp.path())?;
    Ok(temp)
}

/// Assert the repository is exactly as `armed_repo` left it.
fn assert_untouched(dir: &Path) -> eyre::Result<()> {
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.3");
    assert!(
        fs::read_to_string(dir.join(".bumpversion.toml"))?.contains(r#"current_version = "1.2.3""#),
        "config version must not have changed"
    );
    let tags = std::process::Command::new("git")
        .args(["tag", "-l"])
        .current_dir(dir)
        .output()?;
    assert!(
        tags.stdout.is_empty(),
        "no tag may have been created, found: {}",
        String::from_utf8_lossy(&tags.stdout)
    );
    Ok(())
}

fn git_init(dir: &Path) -> eyre::Result<()> {
    let output = std::process::Command::new("git")
        .arg("init")
        .current_dir(dir)
        .output()?;
    assert!(
        output.status.success(),
        "failed to init git repo: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[test]
fn test_show_help() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.arg("show").arg("--help");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(usage("show")));
}

#[test]
fn test_show_bump_help() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.arg("show-bump").arg("--help");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(usage("show-bump")));
}

/// `cargo-bumpversion --help` must print help. It used to fall through to the
/// bump path, and in a repository with `commit`/`tag` enabled that committed and
/// tagged a real release.
#[test]
fn test_cargo_bumpversion_help_does_not_bump() -> eyre::Result<()> {
    let temp = armed_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-bumpversion"));
    cmd.current_dir(temp.path()).arg("--help");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("Usage:"));

    assert_untouched(temp.path())
}

/// The exact invocation that caused the incident: cargo execs this binary as
/// `cargo-bumpversion bumpversion show-bump major`. `show-bump` is read-only and
/// must stay read-only.
#[test]
fn test_cargo_subcommand_show_bump_is_read_only() -> eyre::Result<()> {
    let temp = armed_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-bumpversion"));
    cmd.current_dir(temp.path())
        .arg("bumpversion")
        .arg("show-bump")
        .arg("major");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("old_version=1.2.3"))
        .stdout(predicate::str::contains("new_version=2.0.0"));

    assert_untouched(temp.path())
}

/// The same command invoked directly, without cargo's injected subcommand name.
#[test]
fn test_cargo_bumpversion_direct_show_bump_is_read_only() -> eyre::Result<()> {
    let temp = armed_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-bumpversion"));
    cmd.current_dir(temp.path()).arg("show-bump").arg("major");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("new_version=2.0.0"));

    assert_untouched(temp.path())
}

/// Both invocation styles must reach the same parse, so a real bump still works.
#[test]
fn test_cargo_subcommand_bump_matches_direct_invocation() -> eyre::Result<()> {
    for prefix in [vec!["bumpversion"], vec![]] {
        let temp = armed_repo()?;

        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-bumpversion"));
        cmd.current_dir(temp.path())
            .args(prefix)
            .arg("bump")
            .arg("patch")
            .arg("--allow-dirty")
            .arg("--no-commit")
            .arg("--no-tag");
        cmd.assert().success();

        assert_eq!(fs::read_to_string(temp.path().join("VERSION"))?, "1.2.4");
    }
    Ok(())
}

/// With no component and no `--new-version`, both binaries must refuse rather
/// than guess.
#[test]
fn test_cargo_subcommand_without_component_fails() -> eyre::Result<()> {
    let temp = armed_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-bumpversion"));
    cmd.current_dir(temp.path()).arg("bumpversion");
    cmd.assert().failure().stderr(predicate::str::contains(
        "missing version component to bump",
    ));

    assert_untouched(temp.path())
}

/// Write `contents` to `name` in a fresh repository.
fn repo_with(name: &str, contents: &str) -> eyre::Result<tempfile::TempDir> {
    let temp = tempfile::tempdir()?;
    fs::write(temp.path().join(name), contents)?;
    git_init(temp.path())?;
    Ok(temp)
}

/// `--config-file` was parsed and then never read, so a config under any
/// non-default name was silently ignored.
#[test]
fn test_config_file_flag_selects_the_file() -> eyre::Result<()> {
    let temp = repo_with(
        "custom-release.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "9.9.9"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--config-file", "custom-release.toml"])
        .args(["show", "current_version"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("9.9.9"));

    // Without the flag there is no config file to discover at all.
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["show", "current_version"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains(
            "error: no bumpversion configuration found in",
        ))
        .stderr(predicate::str::contains(
            "bumpversion reads .bumpversion.toml, .bumpversion.cfg, pyproject.toml, setup.cfg.",
        ));
    Ok(())
}

/// A relative `--config-file` is rewritten and committed like a discovered config.
#[test]
fn test_relative_config_file_is_bumped() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir(dir.join("release"))?;
    fs::write(
        dir.join("release/config.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(dir.join("VERSION"), "1.2.3\n")?;
    git_init(dir)?;
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["--config-file", "release/config.toml", "patch"])
        .assert()
        .success();

    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.4\n");
    assert!(
        fs::read_to_string(dir.join("release/config.toml"))?
            .contains(r#"current_version = "1.2.4""#)
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    Ok(())
}

/// With `--dir`, globs and their exclusions are relative to that directory, while `--config-file`
/// stays relative to the directory the command runs in.
#[test]
fn test_dir_is_the_base_of_globs() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let project = temp.path().join("project");
    for package in ["a", "b", "internal"] {
        let package = project.join("packages").join(package);
        fs::create_dir_all(&package)?;
        fs::write(package.join("VERSION"), "1.2.3\n")?;
    }
    fs::write(
        project.join("release.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [[tool.bumpversion.files]]
            glob = "packages/*/VERSION"
            glob_exclude = ["packages/internal/VERSION"]
        "#},
    )?;
    git_init(&project)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(temp.path())
        .args(["--dir", "project", "--config-file", "project/release.toml"])
        .arg("patch")
        .assert()
        .success();

    for (package, version) in [("a", "1.2.4\n"), ("b", "1.2.4\n"), ("internal", "1.2.3\n")] {
        assert_eq!(
            fs::read_to_string(project.join("packages").join(package).join("VERSION"))?,
            version,
        );
    }
    assert!(
        fs::read_to_string(project.join("release.toml"))?.contains(r#"current_version = "1.2.4""#)
    );
    Ok(())
}

/// A wildcard skips hidden files and directories unless the pattern spells out the dot, and
/// `glob_exclude` takes files out of the matches.
#[test]
fn test_files_that_a_glob_matches() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    for file in [
        "top.toml",
        "pkg/widget.toml",
        "pkg/vendor/deep/lib.toml",
        ".venv/lib/other.toml",
        ".github/labels.toml",
    ] {
        let file = dir.join(file);
        fs::create_dir_all(file.parent().ok_or_eyre("the file has no parent")?)?;
        fs::write(file, "1.2.3\n")?;
    }
    git_init(dir)?;

    let (top, widget, vendored) = ("top.toml", "pkg/widget.toml", "pkg/vendor/deep/lib.toml");
    for (glob, exclude, files) in [
        ("**/*.toml", "", vec![vendored, widget, top]),
        ("./**/*.toml", "", vec![vendored, widget, top]),
        (".git*/*.toml", "", vec![".github/labels.toml"]),
        (".venv/**/*.toml", "", vec![".venv/lib/other.toml"]),
        ("**/*.toml", "pkg/vendor/**", vec![widget, top]),
        ("././**/*.toml", "././pkg/vendor/**", vec![widget, top]),
        ("pkg/**/*.toml", "pkg/*", vec![vendored]),
        (".venv/**/*.toml", ".venv/**", vec![]),
    ] {
        fs::write(
            dir.join(".bumpversion.toml"),
            formatdoc! {r#"
                [tool.bumpversion]
                current_version = "1.2.3"

                [[tool.bumpversion.files]]
                glob = "{glob}"
                glob_exclude = ["{exclude}"]
            "#},
        )?;
        let shown = shown_files(dir, &[])?;
        assert_eq!(shown, files, "{glob} without {exclude}");
    }
    Ok(())
}

/// The files that `show files` lists for a bump in `dir`, relative to it and with `/` in between.
fn shown_files(dir: &Path, args: &[&str]) -> eyre::Result<Vec<String>> {
    let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(args)
        .args(["show", "files"])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let root = dir.canonicalize()?;
    String::from_utf8(output.stdout)?
        .lines()
        .filter(|line| !line.is_empty())
        .map(|file| {
            let file = Path::new(file).strip_prefix(&root)?;
            Ok(file.to_string_lossy().replace('\\', "/"))
        })
        .collect()
}

/// A file named on the command line is changed as the global settings say, or as its entry does if
/// it has one, and next to the configured files unless they are switched off.
#[test]
fn test_files_named_on_the_command_line() -> eyre::Result<()> {
    let all = vec![".bumpversion.toml", "NOTES", "VERSION"];
    for (args, changed) in [
        (vec!["patch"], vec![".bumpversion.toml", "VERSION"]),
        (vec!["patch", "NOTES"], all.clone()),
        (vec!["bump", "patch", "NOTES"], all.clone()),
        (vec!["bump", "patch", "./NOTES", "VERSION"], all),
        (
            vec!["--no-configured-files", "patch", "NOTES"],
            vec![".bumpversion.toml", "NOTES"],
        ),
        (
            vec!["--no-configured-files", "patch", "VERSION"],
            vec![".bumpversion.toml", "VERSION"],
        ),
    ] {
        let temp = repo_with(
            ".bumpversion.toml",
            indoc! {r#"
                [tool.bumpversion]
                current_version = "1.2.3"
                search = "release {current_version}"
                replace = "release {new_version}"

                [[tool.bumpversion.files]]
                filename = "VERSION"
                search = "{current_version}"
                replace = "{new_version}"
            "#},
        )?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), "1.2.3\n")?;
        fs::write(dir.join("NOTES"), "release 1.2.3, not 1.2.3\n")?;
        git_commit_all(dir)?;

        report(dir, &args)?;

        let files = git_stdout(dir, &["diff", "--name-only"])?;
        assert_eq!(files.lines().collect::<Vec<_>>(), changed, "{args:?}");
        if changed.contains(&"NOTES") {
            let notes = fs::read_to_string(dir.join("NOTES"))?;
            assert_eq!(notes, "release 1.2.4, not 1.2.3\n");
        }
    }
    Ok(())
}

/// A bump whose tag exists stops before it changes anything, in a dry run too.
#[test]
fn test_existing_tag_stops_the_bump() -> eyre::Result<()> {
    let temp = ini_repo(".bumpversion.cfg", "bumpversion:file:OTHER")?;
    let dir = temp.path();
    git_stdout(dir, &["tag", "v1.2.4"])?;
    let bump = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
        command.current_dir(dir).args(args);
        command.assert()
    };

    for args in [vec!["patch"], vec!["--dry-run", "patch"]] {
        bump(&args)
            .failure()
            .stderr(predicate::str::contains(r#"tag "v1.2.4" already exists"#));
        assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
        assert_eq!(git_stdout(dir, &["rev-list", "--count", "HEAD"])?, "1");
    }

    // Without a tag to create, the existing one is in nobody's way.
    bump(&["--no-tag", "patch"]).success();
    assert_eq!(git_stdout(dir, &["show", "HEAD:VERSION"])?, "1.2.4");
    Ok(())
}

/// A path that does not exist must be reported, not silently fall back to
/// discovery.
#[test]
fn test_config_file_flag_rejects_a_missing_file() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--config-file", "nope.toml"])
        .args(["show", "current_version"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("does not exist"));
    Ok(())
}

/// Every value that TOML has can be in the file, also in the tables of other tools and if the
/// config is in another file.
#[test]
fn test_other_tables_in_pyproject_toml() -> eyre::Result<()> {
    let other = indoc! {r"
        [tool.widget]
        released = 2026-01-01
        at = 2026-01-01T07:32:00Z
        daily = 07:32:00
        limits = { lowest = -inf, mask = 0xff }

    "};
    let toml = indoc! {r#"
        [tool.bumpversion]
        current_version = "1.0.0"
    "#};
    let ini = indoc! {"
        [bumpversion]
        current_version = 1.0.0
    "};
    for (pyproject, setup_cfg) in [(format!("{other}{toml}"), ""), (other.to_string(), ini)] {
        let temp = repo_with("pyproject.toml", &pyproject)?;
        let dir = temp.path();
        fs::write(dir.join("setup.cfg"), setup_cfg)?;
        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["--allow-dirty", "patch"])
            .assert()
            .success()
            .stderr("");
        let read = |name: &str| fs::read_to_string(dir.join(name));
        assert_eq!(read("pyproject.toml")?, pyproject.replace("1.0.0", "1.0.1"));
        assert_eq!(read("setup.cfg")?, setup_cfg.replace("1.0.0", "1.0.1"));
    }
    Ok(())
}

/// A config that does not parse is reported at its location in the file.
/// The diagnostics used to be dropped on the error path, and the cause was
/// printed twice.
#[test]
fn test_config_parse_error_is_reported_with_its_location() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            tag_name = "v{new_version"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["show", "current_version"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains(".bumpversion.toml:3:12"))
        .stderr(predicate::str::contains("error: failed to parse"))
        .stderr(predicate::str::contains(indoc! {r#"
            Caused by:
              invalid format string
              invalid format: "v{new_version"
        "#}))
        .stderr(predicate::str::contains("Backtrace omitted").not());
    Ok(())
}

/// A repository whose `VERSION` file needs a regex to match.
fn regex_search_repo() -> eyre::Result<tempfile::TempDir> {
    let temp = tempfile::tempdir()?;
    fs::write(
        temp.path().join(".bumpversion.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(temp.path().join("VERSION"), "version = \"1.0.0\"\n")?;
    git_init(temp.path())?;
    Ok(temp)
}

const REGEX_SEARCH: &str = r#"version = "[0-9]+\.[0-9]+\.[0-9]+""#;
const REGEX_REPLACE: &str = r#"version = "{new_version}""#;

/// `--regex` had no effect at all; the search was always matched literally.
#[test]
fn test_regex_flag_enables_regex_search() -> eyre::Result<()> {
    let temp = regex_search_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--no-commit", "--no-tag", "--regex"])
        .args(["--search", REGEX_SEARCH])
        .args(["--replace", REGEX_REPLACE])
        .args(["bump", "patch"]);
    cmd.assert().success();

    assert_eq!(
        fs::read_to_string(temp.path().join("VERSION"))?,
        "version = \"1.0.1\"\n"
    );
    Ok(())
}

/// The same search without `--regex` is a literal string, so it matches nothing.
#[test]
fn test_no_regex_treats_search_literally() -> eyre::Result<()> {
    let temp = regex_search_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--no-commit", "--no-tag", "--no-regex"])
        .args(["--search", REGEX_SEARCH])
        .args(["--replace", REGEX_REPLACE])
        .args(["bump", "patch"]);
    let _ = cmd.assert();

    assert_eq!(
        fs::read_to_string(temp.path().join("VERSION"))?,
        "version = \"1.0.0\"\n",
        "a literal search must not match"
    );
    Ok(())
}

/// `--allow-dirty` used to be what actually selected regex mode, so an unrelated
/// flag changed how `search` was interpreted.
#[test]
fn test_allow_dirty_does_not_enable_regex() -> eyre::Result<()> {
    let temp = regex_search_repo()?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--no-commit", "--no-tag", "--allow-dirty"])
        .args(["--search", REGEX_SEARCH])
        .args(["--replace", REGEX_REPLACE])
        .args(["bump", "patch"]);
    let _ = cmd.assert();

    assert_eq!(
        fs::read_to_string(temp.path().join("VERSION"))?,
        "version = \"1.0.0\"\n",
        "--allow-dirty must not imply --regex"
    );
    Ok(())
}

/// `--tag-message` took its value from `--tag-name`, so the tag message could
/// never be set from the command line.
#[test]
fn test_tag_message_is_independent_of_tag_name() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--dry-run", "-v", "--tag"])
        .args(["--tag-name", "rel-{new_version}"])
        .args(["--tag-message", "shipping {new_version}"])
        .args(["bump", "minor"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("tag = rel-1.1.0"))
        .stdout(predicate::str::contains("message = shipping 1.1.0"));
    Ok(())
}

/// A bump updates the `current_version` of an INI config, and stops when it cannot.
#[test]
fn test_ini_config_updates_current_version() -> eyre::Result<()> {
    // Bumps `2.1.0` in a repository with this config and a `VERSION` file.
    let bump = |config: &str| -> eyre::Result<(std::process::Output, tempfile::TempDir)> {
        let temp = repo_with(".bumpversion.cfg", config)?;
        fs::write(temp.path().join("VERSION"), "2.1.0")?;
        let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(temp.path())
            .args(["--allow-dirty", "--no-commit", "--no-tag", "patch"])
            .output()?;
        Ok((output, temp))
    };
    let read = |temp: &tempfile::TempDir, name: &str| fs::read_to_string(temp.path().join(name));

    // The config is updated once and without a warning, also as one of the configured files.
    for files in ["VERSION", ".bumpversion.cfg"] {
        let config = |version: &str| {
            formatdoc! {"
                [bumpversion]
                current_version = {version}

                [bumpversion:file:{files}]
            "}
        };
        let (output, temp) = bump(&config("2.1.0"))?;
        assert!(output.status.success());
        let stderr = String::from_utf8(output.stderr)?;
        assert!(!stderr.contains("WARN"), "{stderr}");
        assert_eq!(read(&temp, ".bumpversion.cfg")?, config("2.1.1"));
    }

    // A file entry that breaks the syntax of the config stops the bump before it writes a file.
    let config = indoc! {"
        [bumpversion]
        current_version = 2.1.0

        [bumpversion:file:VERSION]

        [bumpversion:file:.bumpversion.cfg]
        search = [bumpversion]
        replace = [bumpversion
    "};
    let (output, temp) = bump(config)?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains("INI config file that cannot be read"),
        "{stderr}"
    );
    assert_eq!(read(&temp, ".bumpversion.cfg")?, config);
    assert_eq!(read(&temp, "VERSION")?, "2.1.0");
    Ok(())
}

/// Whitespace and comments in `parse` only lay it out, wherever it comes from.
#[test]
fn test_parse_can_be_spread_over_lines() -> eyre::Result<()> {
    let parse = indoc! {r"

          (?P<major>\d+)\.   # breaking changes
          (?P<minor>\d+)\.
          (?P<patch>\d+)
    "};
    let toml = indoc! {"
        [tool.bumpversion]
        current_version = '1.0.0'
    "};
    let ini = indoc! {"
        [bumpversion]
        current_version = 1.0.0
    "};
    // An indented line continues the value above it.
    let indented = parse.replace('\n', "\n  ");
    for (name, config, args) in [
        (
            ".bumpversion.toml",
            format!("{toml}parse = '''{parse}'''\n"),
            vec![],
        ),
        (
            ".bumpversion.cfg",
            format!("{ini}parse ={indented}"),
            vec![],
        ),
        (
            ".bumpversion.toml",
            toml.to_string(),
            vec!["--parse", parse],
        ),
    ] {
        let temp = repo_with(name, &config)?;
        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(temp.path())
            .args(&args)
            .args(["show-bump", "patch"])
            .assert()
            .success()
            .stdout(predicate::str::contains("1.0.1"));
    }
    Ok(())
}

/// A component can be padded with zeros wherever a template writes it.
#[test]
fn test_zero_padded_components() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "2026.04"
            parse = '(?P<year>\d+)\.(?P<month>\d+)'
            serialize = ["{year}.{month:02d}"]
            commit = true
            tag = true
            tag_name = "{new_year}-{new_month:03d}"
            message = "from {current_month:02d} to {new_version}"

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    let dir = temp.path();
    fs::write(dir.join("VERSION"), "2026.04\n")?;
    git_commit_all(dir)?;
    for (component, version, message, tag) in [
        ("month", "2026.05", "from 04 to 2026.05", "2026-005"),
        ("year", "2027.00", "from 05 to 2027.00", "2027-000"),
    ] {
        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["bump", component])
            .assert()
            .success();
        assert_eq!(fs::read_to_string(dir.join("VERSION"))?.trim(), version);
        assert_eq!(git_stdout(dir, &["log", "-1", "--format=%s"])?, message);
        assert_eq!(git_stdout(dir, &["tag", "--points-at", "HEAD"])?, tag);
    }
    Ok(())
}

/// A version that `parse` does not match is named together with the pattern.
#[test]
fn test_version_that_parse_does_not_match() -> eyre::Result<()> {
    let config = indoc! {"
        [tool.bumpversion]
        current_version = '1.0'
    "};
    let temp = repo_with(".bumpversion.toml", config)?;
    for args in [
        &["--allow-dirty", "patch"][..],
        &[
            "--allow-dirty",
            "--current-version=1.0.0",
            "--new-version=1.0",
            "patch",
        ],
        &["show-bump", "patch"],
    ] {
        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(temp.path())
            .args(args)
            .assert()
            .failure()
            .stderr(predicate::str::contains(
                r#"version "1.0" does not match `parse`: (?P<major>\d+)\.(?P<minor>\d+)"#,
            ));
    }
    Ok(())
}

/// `RUST_LOG` was passed to `with_env_var`, which expects a variable *name*, so
/// every setting failed to resolve and fell back to the defaults.
#[test]
fn test_rust_log_env_var_is_honored() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .env("RUST_LOG", "bumpversion=debug")
        .args(["show", "current_version"]);
    cmd.assert()
        .success()
        .stdout("1.2.3\n")
        .stderr(predicate::str::contains("DEBUG"))
        .stderr(predicate::str::contains("invalid log filter").not());
    Ok(())
}

/// `--color` decides for the whole report, the diffs included, whatever the environment asks for.
#[test]
fn test_color_flag_controls_the_whole_report() -> eyre::Result<()> {
    let temp = armed_repo()?;
    git_commit_all(temp.path())?;
    let report = |color: &str, clicolor_force: &str| -> eyre::Result<String> {
        let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(temp.path())
            .env("CLICOLOR_FORCE", clicolor_force)
            .args(["--color", color, "--dry-run", "-v", "patch"])
            .output()?;
        assert!(output.status.success());
        Ok(String::from_utf8(output.stdout)?)
    };

    // The diff's header reads like this only when it has no colors.
    let plain_header = "Differences (-before|+after)";

    let colored = report("always", "0")?;
    assert!(colored.contains("Differences"));
    assert!(!colored.contains(plain_header));

    let plain = report("never", "1")?;
    assert!(plain.contains(plain_header));
    assert!(!plain.contains('\x1b'));
    Ok(())
}

/// `first_value` was never read from the config, so a reset always went to the
/// first entry of `values` (or `0`) and could not be pointed elsewhere.
#[test]
fn test_parts_first_value_is_read() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [tool.bumpversion.parts.patch]
            first_value = "1"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["show-bump", "minor"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("new_version=1.3.1"));
    Ok(())
}

/// The idiomatic pre-release ladder: with `first_value` set to the optional
/// value, a component bump collapses the suffix instead of reopening it.
#[test]
fn test_parts_first_value_collapses_a_pre_release() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.0-alpha.1"
            parse = '(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)(\-(?P<pre_label>[a-z]+)\.(?P<pre_n>\d+))?'
            serialize = [
              "{major}.{minor}.{patch}-{pre_label}.{pre_n}",
              "{major}.{minor}.{patch}",
            ]

            [tool.bumpversion.parts.pre_label]
            values = ["alpha", "beta", "rc", "final"]
            optional_value = "final"
            first_value = "final"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["show-bump", "patch"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("new_version=1.2.1"));
    Ok(())
}

/// Configure a git identity and commit everything, so the repository is in the
/// state a real bump runs against: a clean tree of tracked files. `git add
/// --update` only stages files git already knows about.
fn git_commit_all(dir: &Path) -> eyre::Result<()> {
    for (key, value) in [
        ("user.email", "test@example.com"),
        ("user.name", "test"),
        ("commit.gpgsign", "false"),
    ] {
        let output = std::process::Command::new("git")
            .args(["config", key, value])
            .current_dir(dir)
            .output()?;
        assert!(
            output.status.success(),
            "failed to configure git: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for args in [vec!["add", "-A"], vec!["commit", "-m", "initial commit"]] {
        let output = std::process::Command::new("git")
            .args(&args)
            .current_dir(dir)
            .output()?;
        assert!(
            output.status.success(),
            "failed to run git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

/// `finalize` resumes after replacements and pre-commit checks without applying another bump.
#[test]
fn test_finalize_commits_and_tags_an_applied_bump() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join(".bumpversion.toml");
    let initial_config = indoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"
        commit = true
        tag = true
        pre_commit_hooks = ['printf "%s->%s\n" "$BVHOOK_CURRENT_VERSION" "$BVHOOK_NEW_VERSION" > Cargo.lock']
        additional_files = ["Cargo.lock"]

        [[tool.bumpversion.files]]
        filename = "VERSION"
    "#};
    fs::write(&config_path, initial_config)?;
    fs::write(temp.path().join("VERSION"), "1.2.3\n")?;
    fs::write(temp.path().join("Cargo.lock"), "1.2.3->pending\n")?;
    git_init(temp.path())?;
    git_commit_all(temp.path())?;

    let tag = std::process::Command::new("git")
        .args(["tag", "v1.2.3"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        tag.status.success(),
        "failed to tag previous version: {}",
        String::from_utf8_lossy(&tag.stderr)
    );

    fs::write(&config_path, initial_config.replace("1.2.3", "1.2.4"))?;
    fs::write(temp.path().join("VERSION"), "1.2.4\n")?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["finalize", "--allow-dirty"]);
    cmd.assert().success();

    assert_eq!(fs::read_to_string(temp.path().join("VERSION"))?, "1.2.4\n");
    assert_eq!(
        fs::read_to_string(temp.path().join("Cargo.lock"))?,
        "1.2.3->1.2.4\n"
    );

    let subject = std::process::Command::new("git")
        .args(["log", "-1", "--format=%s"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        subject.status.success(),
        "failed to read release commit: {}",
        String::from_utf8_lossy(&subject.stderr)
    );
    assert_eq!(
        String::from_utf8(subject.stdout)?.trim(),
        "Bump version: 1.2.3 → 1.2.4"
    );

    let tags = std::process::Command::new("git")
        .args(["tag", "--points-at", "HEAD"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        tags.status.success(),
        "failed to inspect release tag: {}",
        String::from_utf8_lossy(&tags.stderr)
    );
    assert_eq!(String::from_utf8(tags.stdout)?.trim(), "v1.2.4");

    let status = std::process::Command::new("git")
        .args(["status", "--short"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        status.status.success(),
        "failed to inspect git status: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(
        status.stdout.is_empty(),
        "finalized repository must be clean"
    );
    Ok(())
}

/// The last release is found whatever else `tag_name` contains, however `parse` is written and
/// whatever other tags are on its commit.
#[test]
fn test_last_release_is_found_for_every_tag_name() -> eyre::Result<()> {
    let default_parse = r"(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)";
    for (tag_name, parse, old_tag, new_tag, old_version) in [
        (
            "{$WIDGET}-v{new_version}",
            default_parse,
            "gadget-v1.2.3",
            "gadget-v1.2.4",
            "1.2.3",
        ),
        (
            "{$LINE:03d}-v{new_version}",
            default_parse,
            "007-v1.2.3",
            "007-v1.2.4",
            "1.2.3",
        ),
        (
            "v{new_version}-{utcnow:%Y-%m-%d}",
            default_parse,
            "v1.2.3-2025-12-24",
            "v1.2.4-",
            "1.2.3",
        ),
        (
            "widget-{new_version}",
            r"(?x) (?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)",
            "widget-1.2.3",
            "widget-1.2.4",
            "1.2.3",
        ),
        (
            "release/{new_version}",
            r"^(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)$",
            "release/1.2.3",
            "release/1.2.4",
            "1.2.3",
        ),
    ] {
        let config = formatdoc! {"
            [tool.bumpversion]
            current_version = '1.2.4'
            commit = true
            tag = true
            tag_name = '{tag_name}'
            parse = '{parse}'
        "};
        let temp = repo_with(".bumpversion.toml", &config.replace("1.2.4", "1.2.3"))?;
        let dir = temp.path();
        git_commit_all(dir)?;
        git_stdout(dir, &["tag", old_tag])?;
        // The tag of another package, and ones that move along with the releases
        for tag in ["zipper-v9.9.9", "v1", "vnext", "release/latest", "widget-1"] {
            git_stdout(dir, &["tag", tag])?;
        }

        let bumpversion = |args: &[&str]| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
            cmd.current_dir(dir).args(args);
            cmd.env("WIDGET", "gadget").env("LINE", "7");
            cmd.assert().success()
        };
        bumpversion(&["show", "current_tag"])
            .stdout(format!("{old_tag}\n"))
            .stderr("");

        // `finalize` takes the previous version from the tag.
        fs::write(dir.join(".bumpversion.toml"), &config)?;
        bumpversion(&["finalize", "--allow-dirty"]);
        assert_eq!(
            git_stdout(dir, &["log", "-1", "--format=%s"])?,
            format!("Bump version: {old_version} → 1.2.4")
        );
        let tag = git_stdout(dir, &["tag", "--points-at", "HEAD"])?;
        assert!(tag.starts_with(new_tag), "{tag_name}: {tag}");
    }
    Ok(())
}

/// A `tag_name` without the version bumps, but `finalize` cannot tell the previous version.
#[test]
fn test_tag_name_without_the_version() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            tag = true
            tag_name = "v{new_major}.{new_minor}"
        "#},
    )?;
    let dir = temp.path();
    git_commit_all(dir)?;
    git_stdout(dir, &["tag", "v1.2"])?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(dir).arg("minor");
    cmd.assert().success().stderr("");
    assert_eq!(git_stdout(dir, &["tag", "--points-at", "HEAD"])?, "v1.3");

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(dir).arg("finalize");
    cmd.assert().failure().stderr(predicate::str::contains(
        "cannot finalize without a previous tagged version",
    ));
    Ok(())
}

/// A repository whose release tags are not in the history of `HEAD` is like one without tags.
///
/// The commit is known all the same.
#[test]
fn test_no_release_tag_is_reachable() -> eyre::Result<()> {
    let temp = armed_repo()?;
    let dir = temp.path();
    git_commit_all(dir)?;

    let show = |dir: &Path| -> eyre::Result<String> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
        cmd.current_dir(dir)
            // Git translates its messages, if translations are installed.
            .env("LANGUAGE", "de")
            .args(["show", "current_version", "commit_sha", "current_tag"]);
        let output = cmd.assert().success().stderr("").get_output().clone();
        Ok(String::from_utf8(output.stdout)?)
    };
    let expected = |dir: &Path| -> eyre::Result<String> {
        let commit_sha = git_stdout(dir, &["rev-parse", "HEAD"])?;
        Ok(formatdoc! {"
            current_version=1.2.3
            commit_sha={commit_sha}
            current_tag=
        "})
    };
    assert_eq!(show(dir)?, expected(dir)?);

    // The tag is on a branch of its own.
    git_stdout(dir, &["commit", "--allow-empty", "-m", "release"])?;
    git_stdout(dir, &["tag", "v1.2.3"])?;
    git_stdout(dir, &["reset", "--keep", "HEAD~1"])?;
    assert_eq!(show(dir)?, expected(dir)?);
    Ok(())
}

/// `{commit_sha}` is the commit before the bump and nothing else.
#[test]
fn test_commit_sha_in_a_template() -> eyre::Result<()> {
    let temp = armed_repo()?;
    let dir = temp.path();
    git_commit_all(dir)?;
    git_stdout(dir, &["tag", "v1.2.3"])?;
    let commit_sha = git_stdout(dir, &["rev-parse", "HEAD"])?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(dir)
        .args(["patch", "--message", "Release (from {commit_sha})"]);
    cmd.assert().success();
    assert_eq!(
        git_stdout(dir, &["log", "-1", "--format=%B"])?,
        format!("Release (from {commit_sha})")
    );
    Ok(())
}

/// A failed pre-commit check prints its output once and ends with recovery instructions.
#[test]
fn test_pre_commit_failure_has_recovery_guidance() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    fs::write(
        temp.path().join(".bumpversion.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            tag = true
            pre_commit_hooks = ['printf "check stdout\n"; printf "check stderr\n" >&2; exit 7']

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(temp.path().join("VERSION"), "1.2.3\n")?;
    git_init(temp.path())?;
    git_commit_all(temp.path())?;

    let tag = std::process::Command::new("git")
        .args(["tag", "v1.2.3"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        tag.status.success(),
        "failed to tag previous version: {}",
        String::from_utf8_lossy(&tag.stderr)
    );

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "minor"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains(indoc! {"
            error: pre-commit hook failed with exit code 7
              cd "}))
        .stderr(predicate::str::contains(indoc! {"
            stdout:
              check stdout"}))
        .stderr(predicate::str::contains(indoc! {"
            stderr:
              check stderr"}))
        .stderr(predicate::str::contains("WARN bumpversion::hooks").not())
        .stderr(predicate::str::contains("Backtrace omitted").not())
        .stderr(predicate::str::ends_with(indoc! {"
            Either revert them and start over, or fix the issue and run this with the bump's options, except --current-version and --new-version:

              bumpversion finalize --allow-dirty
        "}));

    assert_eq!(fs::read_to_string(temp.path().join("VERSION"))?, "1.3.0\n");
    let tags = std::process::Command::new("git")
        .args(["tag", "--points-at", "HEAD"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        tags.status.success(),
        "failed to inspect tags: {}",
        String::from_utf8_lossy(&tags.stderr)
    );
    assert_eq!(String::from_utf8(tags.stdout)?.trim(), "v1.2.3");
    Ok(())
}

/// A failed `git add` left the bump half done with only a backtrace to show for
/// it.
/// It is the same situation as a failed pre-commit hook, and gets the same way
/// out.
#[test]
fn test_stage_failure_has_recovery_guidance() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            tag = true
            additional_files = ["missing.lock"]

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(temp.path().join("VERSION"), "1.2.3\n")?;
    git_commit_all(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "minor"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains(indoc! {"
            error: failed to stage the release files with exit code 128
              cd "}))
        .stderr(predicate::str::contains(" add -- "))
        .stderr(predicate::str::contains(indoc! {"
            stderr:
              fatal: pathspec"}))
        .stderr(predicate::str::contains("did not match any files"))
        .stderr(predicate::str::contains("Backtrace omitted").not())
        .stderr(predicate::str::ends_with(indoc! {"
            Either revert them and start over, or fix the issue and run this with the bump's options, except --current-version and --new-version:

              bumpversion finalize --allow-dirty
        "}));

    assert_eq!(fs::read_to_string(temp.path().join("VERSION"))?, "1.3.0\n");
    let tags = std::process::Command::new("git")
        .args(["tag", "-l"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        tags.status.success(),
        "failed to inspect tags: {}",
        String::from_utf8_lossy(&tags.stderr)
    );
    assert!(
        tags.stdout.is_empty(),
        "no tag may exist after a failed stage, found: {}",
        String::from_utf8_lossy(&tags.stdout)
    );
    Ok(())
}

/// `git add 'docs/examples/*/generated'` matches nothing: git does not descend
/// into a directory a wildcard names.
/// The pattern has to be expanded to the directories before git sees it.
#[test]
fn test_additional_files_glob_stages_directories() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            commit = true
            tag = false
            pre_commit_hooks = ['for dir in docs/examples/*/generated; do printf "version=%s\n" "$BVHOOK_NEW_VERSION" > "$dir/out.txt"; done']
            additional_files = ["docs/examples/*/generated"]

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(temp.path().join("VERSION"), "1.0.0")?;
    for example in ["alpha", "beta"] {
        let generated = temp
            .path()
            .join("docs/examples")
            .join(example)
            .join("generated");
        fs::create_dir_all(&generated)?;
        fs::write(generated.join("out.txt"), "version=1.0.0\n")?;
    }
    git_commit_all(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "minor"]);
    cmd.assert().success();

    for example in ["alpha", "beta"] {
        let committed = std::process::Command::new("git")
            .args([
                "show",
                &format!("HEAD:docs/examples/{example}/generated/out.txt"),
            ])
            .current_dir(temp.path())
            .output()?;
        assert!(
            committed.status.success(),
            "failed to read committed file for {example}: {}",
            String::from_utf8_lossy(&committed.stderr)
        );
        assert_eq!(String::from_utf8(committed.stdout)?, "version=1.1.0\n");
    }
    let status = std::process::Command::new("git")
        .args(["status", "--short"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        status.status.success(),
        "failed to inspect git status: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(
        status.stdout.is_empty(),
        "generated files must be in the bump commit: {}",
        String::from_utf8_lossy(&status.stdout)
    );
    Ok(())
}

/// A dirty working tree is an everyday situation, not a crash.
/// It gets the files by their repository paths and the flag that proceeds
/// anyway, not a backtrace.
#[test]
fn test_dirty_working_directory_is_reported_cleanly() -> eyre::Result<()> {
    let temp = armed_repo()?;
    fs::write(temp.path().join("notes.txt"), "draft\n")?;
    git_commit_all(temp.path())?;
    fs::write(temp.path().join("notes.txt"), "edited draft\n")?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "patch"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains(indoc! {"
            error: working directory is not clean

              notes.txt
        "}))
        .stderr(predicate::str::contains("--allow-dirty"))
        .stderr(predicate::str::contains("Backtrace omitted").not())
        .stderr(predicate::str::contains("Location:").not());
    assert_untouched(temp.path())?;
    Ok(())
}

/// Files that `allow_dirty_files` matches can have changes, whichever kind, and all others are
/// listed.
#[test]
fn test_allow_dirty_files() -> eyre::Result<()> {
    for (patterns, expected) in [
        (r#""*""#, &[][..]),
        (r#""docs/*", "*.md", "old name", "nöte""#, &[]),
        (r#""docs/**", "**.md", "[no]*""#, &[]),
        (r#""docs/*", "*.md", "nöte""#, &["old name"]),
        (
            r#""docs", "a.md""#,
            &["CHANGELOG.md", "docs/a/b.md", "nöte", "old name"],
        ),
    ] {
        let temp = armed_repo()?;
        let dir = temp.path();
        fs::create_dir_all(dir.join("docs/a"))?;
        for name in ["CHANGELOG.md", "docs/a/b.md", "old name"] {
            fs::write(dir.join(name), "before\n")?;
        }
        let config = formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            allow_dirty_files = [{patterns}]
            files = [{{ filename = "VERSION" }}]
        "#};
        fs::write(dir.join(".bumpversion.toml"), config)?;
        git_commit_all(dir)?;

        fs::write(dir.join("CHANGELOG.md"), "after\n")?;
        fs::write(dir.join("docs/a/b.md"), "after\n")?;
        git_stdout(dir, &["add", "docs"])?;
        git_stdout(dir, &["mv", "old name", "nöte"])?;
        fs::write(dir.join("untracked"), "")?;

        let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["--color", "never", "patch"])
            .output()?;
        let stderr = String::from_utf8(output.stderr)?;
        assert_eq!(output.status.success(), expected.is_empty(), "{stderr}");
        let listed = stderr.lines().filter_map(|line| line.strip_prefix("  "));
        let mut listed: Vec<String> = listed.map(|file| file.replace('\\', "/")).collect();
        listed.sort();
        assert_eq!(listed, expected, "{patterns}");
        if !expected.is_empty() {
            assert_untouched(dir)?;
        }
    }
    Ok(())
}

/// An untracked config stops a bump that commits before it writes anything, and its dry run.
#[test]
fn test_untracked_config_stops_the_bump_before_it_writes() -> eyre::Result<()> {
    let temp = armed_repo()?;
    git_commit_all(temp.path())?;
    git_stdout(temp.path(), &["rm", "--cached", ".bumpversion.toml"])?;
    git_stdout(temp.path(), &["commit", "-m", "untrack the config"])?;
    let bump = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
        cmd.current_dir(temp.path()).args(["bump", "patch"]);
        cmd
    };

    bump()
        .arg("--dry-run")
        .assert()
        .failure()
        .stderr(predicate::str::contains(".bumpversion.toml' did not match"));
    bump()
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "error: failed to find every release file in git",
        ))
        .stderr(predicate::str::contains(".bumpversion.toml' did not match"))
        // The files git does track are not listed.
        .stderr(predicate::str::contains("VERSION\n").not())
        .stderr(predicate::str::ends_with(indoc! {"

            No version was written yet. Commit the files git does not know, then bump again.
        "}));
    assert_untouched(temp.path())?;

    git_commit_all(temp.path())?;
    bump().assert().success();
    assert_eq!(fs::read_to_string(temp.path().join("VERSION"))?, "1.2.4");
    Ok(())
}

/// An error without a command behind it shows what failed and why, one cause per
/// line.
#[test]
fn test_unknown_component_shows_the_cause() -> eyre::Result<()> {
    let temp = armed_repo()?;
    git_commit_all(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "flavor"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::ends_with(indoc! {r#"
        error: failed to bump version

        Caused by:
          invalid version component "flavor"
    "#}));
    assert_untouched(temp.path())?;
    Ok(())
}

/// Hook scripts were shlex-split before being handed to `sh -c`, which takes the
/// whole script as one argument — so only the first word ran and the rest became
/// positional parameters. Any hook with arguments or a redirect did nothing.
#[test]
fn test_hooks_run_the_whole_script() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            commit = true
            tag = true
            pre_commit_hooks = ["echo pre > pre.txt"]
            post_commit_hooks = ["echo post > post.txt"]
        "#},
    )?;
    git_commit_all(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "minor"]);
    cmd.assert().success();

    assert_eq!(fs::read_to_string(temp.path().join("pre.txt"))?, "pre\n");
    assert_eq!(fs::read_to_string(temp.path().join("post.txt"))?, "post\n");
    Ok(())
}

/// The pattern is expanded after the hook, which creates the file.
#[test]
fn test_pre_commit_hook_additional_file_reaches_commit() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            commit = true
            tag = false
            pre_commit_hooks = ['printf "version=%s\n" "$BVHOOK_NEW_VERSION" > Cargo.lock']
            additional_files = ["*.lock"]

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(temp.path().join("VERSION"), "1.0.0")?;
    git_commit_all(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "minor"]);
    cmd.assert().success();

    let committed_lock = std::process::Command::new("git")
        .args(["show", "HEAD:Cargo.lock"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        committed_lock.status.success(),
        "failed to read committed Cargo.lock: {}",
        String::from_utf8_lossy(&committed_lock.stderr)
    );
    assert_eq!(String::from_utf8(committed_lock.stdout)?, "version=1.1.0\n");
    let status = std::process::Command::new("git")
        .args(["status", "--short"])
        .current_dir(temp.path())
        .output()?;
    assert!(
        status.status.success(),
        "failed to inspect git status: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(
        status.stdout.is_empty(),
        "hook-generated files must not remain outside the bump commit: {}",
        String::from_utf8_lossy(&status.stdout)
    );
    Ok(())
}

/// The report has a section for each stage with hooks, and none for the others.
#[test]
fn test_report_leaves_out_stages_without_hooks() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            pre_commit_hooks = ["echo pre"]
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .args(["--dry-run", "-vv", "patch"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("[pre-commit]"))
        .stdout(predicate::str::contains("running echo pre"))
        .stdout(predicate::str::contains("[setup]").not())
        .stdout(predicate::str::contains("[post-commit]").not());
    Ok(())
}

/// `BVHOOK_NEW_VERSION_TAG` carried the tag already on the repository instead of
/// the one the bump was about to create.
#[test]
fn test_hook_sees_the_tag_being_created() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            commit = true
            tag = true
            tag_name = "rel-{new_version}"
            post_commit_hooks = ['echo "$BVHOOK_NEW_VERSION_TAG" > saw.txt']
        "#},
    )?;
    git_commit_all(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).args(["bump", "minor"]);
    cmd.assert().success();

    assert_eq!(
        fs::read_to_string(temp.path().join("saw.txt"))?.trim(),
        "rel-1.1.0",
        "the hook must see the tag being created, not the previous one"
    );
    Ok(())
}

/// Every stage gets the placeholders of the versions it knows, and the report shows the command as
/// it runs.
#[test]
fn test_hook_placeholders() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            commit = true
            tag = true
            message = "from {short_commit_sha}"
            setup_hooks = ['echo {current_version} {current_patch} {new_version} > setup.txt']
            pre_commit_hooks = ["echo 'from {current_version}' > notes-{new_version}.txt"]
            post_commit_hooks = ['echo {current_patch} {new_patch} $BVHOOK_NEW_TAG $BVHOOK_SHORT_COMMIT_SHA > post.txt']
        "#},
    )?;
    let dir = temp.path();
    git_commit_all(dir)?;
    let commit = git_stdout(dir, &["rev-parse", "--short=7", "HEAD"])?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["-v", "patch"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "echo 'from 1.0.0' > notes-1.0.1.txt",
        ));

    let read = |name: &str| fs::read_to_string(dir.join(name));
    assert_eq!(read("setup.txt")?, "1.0.0 0 {new_version}\n");
    assert_eq!(read("notes-1.0.1.txt")?, "from 1.0.0\n");
    assert_eq!(read("post.txt")?, format!("0 1 v1.0.1 {commit}\n"));
    let subject = git_stdout(dir, &["log", "-1", "--format=%s"])?;
    assert_eq!(subject, format!("from {commit}"));

    // `finalize` finds the new version in the config, and the current one in the last tag.
    let config = read(".bumpversion.toml")?.replace("1.0.1", "1.0.2");
    fs::write(dir.join(".bumpversion.toml"), config)?;
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["--allow-dirty", "finalize"])
        .assert()
        .success();
    assert_eq!(read("notes-1.0.2.txt")?, "from 1.0.1\n");
    Ok(())
}

/// The release tag is pushed if the config says so, and `moveable_tags` follow every release, also
/// on the remote.
#[test]
fn test_push_and_move_tags() -> eyre::Result<()> {
    let toml = |push_tag: bool, moveable_tags: &str| {
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            commit = true
            tag = true
            push_tag = {push_tag}
            moveable_tags = [{moveable_tags}]
        "#}
    };
    let ini = indoc! {"
        [bumpversion]
        current_version = 1.0.0
        commit = True
        tag = True
        push_tag = False
        moveable_tags =
            v{new_major}
            latest
    "};
    let others = r#""v{new_major}", "latest""#;
    let release_too = r#""v{new_major}", "latest", "v{new_version}""#;
    let both = &["v1.0.1", "v1.0.2"][..];
    for (name, config, pushed) in [
        (".bumpversion.toml", toml(true, others), both),
        (".bumpversion.toml", toml(true, release_too), both),
        (".bumpversion.toml", toml(false, release_too), both),
        (".bumpversion.cfg", ini.to_string(), &[]),
    ] {
        let temp = repo_with(name, &config)?;
        let dir = temp.path();
        git_commit_all(dir)?;
        let origin = tempfile::tempdir()?;
        git_stdout(origin.path(), &["init", "--bare"])?;
        let url = origin.path().to_string_lossy();
        git_stdout(dir, &["remote", "add", "origin", &url])?;

        for version in ["v1.0.1", "v1.0.2"] {
            let bump = |args: &[&str]| {
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
                cmd.current_dir(dir).args(["-v", "patch"]).args(args);
                cmd.assert()
                    .success()
                    .stdout(predicate::str::contains("move = latest"))
                    .stdout(predicate::str::contains("push = latest"));
            };
            let tags = git_stdout(dir, &["tag"])?;
            let remote_tags = git_stdout(origin.path(), &["tag"])?;
            bump(&["--dry-run"]);
            assert_eq!(git_stdout(dir, &["tag"])?, tags);
            assert_eq!(git_stdout(origin.path(), &["tag"])?, remote_tags);

            bump(&[]);
            let head = git_stdout(dir, &["rev-parse", "HEAD"])?;
            for repo in [dir, origin.path()] {
                for tag in ["v1", "latest"] {
                    assert_eq!(git_stdout(repo, &["rev-parse", tag])?, head, "{name} {tag}");
                }
            }
            let release = git_stdout(dir, &["rev-parse", &format!("{version}^{{commit}}")])?;
            assert_eq!(release, head, "{name}");
            // The release tag stays annotated, also where `moveable_tags` names it.
            let kind = git_stdout(dir, &["cat-file", "-t", version])?;
            assert_eq!(kind, "tag", "{name}");
        }
        let pushed_releases = git_stdout(origin.path(), &["tag", "--list", "v1.*"])?;
        assert_eq!(pushed_releases, pushed.join("\n"), "{name}");
    }
    Ok(())
}

/// A failed push shows what git said and that the release itself is done.
#[test]
fn test_failed_push_says_what_is_left() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            tag = true
            push_tag = true
        "#},
    )?;
    let dir = temp.path();
    git_commit_all(dir)?;
    git_stdout(dir, &["remote", "add", "origin", "./missing"])?;
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .failure()
        .stderr(predicate::str::contains("with exit code 128"))
        .stderr(predicate::str::contains("stderr:"))
        .stderr(predicate::str::contains("Do not bump again."));
    assert_eq!(git_stdout(dir, &["tag"])?, "v1.2.4");
    Ok(())
}

/// Without a remote called `origin`, the tags are created and a warning says that none is pushed.
#[test]
fn test_push_without_origin() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            tag = true
            push_tag = true
        "#},
    )?;
    let dir = temp.path();
    git_commit_all(dir)?;
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success()
        .stderr(predicate::str::contains("no remote called origin"));
    assert_eq!(git_stdout(dir, &["tag"])?, "v1.2.4");
    Ok(())
}

#[test]
fn test_show_current_version() -> eyre::Result<()> {
    // We need to run this in a context with a valid config
    // Let's use a temporary directory and create a config file
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join("pyproject.toml");

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
        "#},
    )?;

    // Initialize a git repo so bumpversion doesn't complain (though show might not strict check it depending on implementation)
    // Actually our implementation checks git unless we handle it, but we removed check_is_dirty for show.
    // However, it still tries to open the repo: `let repo = GitRepository::open(&dir)?;` in common.rs
    // So we must init a git repo.

    git_init(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .arg("show")
        .arg("current_version");

    cmd.assert()
        .success()
        .stdout(predicate::str::contains("1.2.3"));
    Ok(())
}

#[test]
fn test_show_bump_major() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join(".bumpversion.toml");

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
        "#},
    )?;

    git_init(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).arg("show-bump").arg("major");

    cmd.assert()
        .success()
        .stdout(predicate::str::contains("old_version=1.2.3"))
        .stdout(predicate::str::contains("new_version=2.0.0"));
    Ok(())
}

#[test]
fn test_values_bump_scenario() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join("pyproject.toml");

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0"
            parse = "(?P<major>\\d+)\\.(?P<minor>\\d+)\\.(?P<patch>\\d+)(?:-(?P<release>[a-z]+))?"
            serialize = ["{major}.{minor}.{patch}-{release}", "{major}.{minor}.{patch}"]

            [tool.bumpversion.parts.release]
            values = ["alpha", "beta", "rc", "final"]
            optional_value = "final"
        "#},
    )?;

    git_init(temp.path())?;

    // Test bump from 1.0.0 to 1.0.0-alpha (bumping release)
    // Wait, 1.0.0 matches the second pattern. Bumping release (which is currently "final" implicitly?)
    // If optional_value="final", then 1.0.0 is effectively 1.0.0-final.
    // Bumping "final" -> error (max reached).

    // Ah, wait. If we want to go from 1.0.0 to 1.0.0-alpha, we aren't bumping "release" part directly if it's already at max?
    // Actually, usually you bump 'patch' to get 1.0.1, then 'release' to get 1.0.1-alpha?
    // Or if we have 1.0.0-alpha, bumping release gives 1.0.0-beta.

    // Let's test explicit component bumping if we start with pre-release.
    // Reset config to have current_version = "1.0.0-alpha"

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.0.0-alpha"
            parse = "(?P<major>\\d+)\\.(?P<minor>\\d+)\\.(?P<patch>\\d+)(?:-(?P<release>[a-z]+))?"
            serialize = ["{major}.{minor}.{patch}-{release}", "{major}.{minor}.{patch}"]

            [tool.bumpversion.parts.release]
            values = ["alpha", "beta", "rc", "final"]
            optional_value = "final"
        "#},
    )?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path()).arg("show-bump").arg("release");

    cmd.assert()
        .success()
        .stdout(predicate::str::contains("old_version=1.0.0-alpha"))
        .stdout(predicate::str::contains("new_version=1.0.0-beta"));
    Ok(())
}

#[test]
fn test_bump_modifies_file() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join(".bumpversion.toml");
    let source_path = temp.path().join("VERSION");

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;

    fs::write(&source_path, "1.2.3")?;

    git_init(temp.path())?;

    // We need to configure git user for commit to work (if bumpversion commits by default, which it might not if --no-commit or default is false)
    // Default config: commit = false. So we should be fine without git config unless we enable it.
    // However, to be safe and allow dirty check to pass (or fail if we don't commit), let's see.
    // We'll pass --allow-dirty to avoid git strictness issues in test env.

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .arg("bump")
        .arg("patch")
        .arg("--allow-dirty")
        .arg("--no-commit")
        .arg("--no-tag");

    cmd.assert().success();

    let content = fs::read_to_string(&source_path)?;
    assert_eq!(content, "1.2.4");

    let config_content = fs::read_to_string(&config_path)?;
    assert!(config_content.contains(r#"current_version = "1.2.4""#));
    Ok(())
}

#[test]
fn test_bump_custom_search_replace() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join(".bumpversion.toml");
    let source_path = temp.path().join("VERSION");

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            search = "my-version: {current_version}"
            replace = "my-version: {new_version}"

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;

    fs::write(&source_path, "my-version: 1.2.3")?;

    git_init(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .arg("bump")
        .arg("patch")
        .arg("--allow-dirty")
        .arg("--no-commit")
        .arg("--no-tag");

    cmd.assert().success();

    let content = fs::read_to_string(&source_path)?;
    assert_eq!(content, "my-version: 1.2.4");
    Ok(())
}

#[test]
fn test_bump_dry_run() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join(".bumpversion.toml");
    let source_path = temp.path().join("VERSION");

    fs::write(
        &config_path,
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;

    let initial_content = "1.2.3";
    fs::write(&source_path, initial_content)?;

    git_init(temp.path())?;

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bumpversion"));
    cmd.current_dir(temp.path())
        .arg("bump")
        .arg("patch")
        .arg("--dry-run")
        .arg("--allow-dirty")
        .arg("--no-commit")
        .arg("--no-tag");

    cmd.assert().success();

    let content = fs::read_to_string(&source_path)?;
    assert_eq!(
        content, initial_content,
        "File should not change in dry-run"
    );

    let config_content = fs::read_to_string(&config_path)?;
    assert!(
        config_content.contains(r#"current_version = "1.2.3""#),
        "Config should not change in dry-run"
    );
    Ok(())
}

/// Run `git` in `dir` and return its trimmed stdout.
fn git_stdout(dir: &Path, args: &[&str]) -> eyre::Result<String> {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()?;
    assert!(
        output.status.success(),
        "failed to run git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_string())
}

/// A committed repository at `1.2.3` that lists `additional_files` and has a tracked runbook
/// directory, a tracked `docs/a.md` and `docs/b.md`, and a tracked `notes.txt`.
fn additional_files_repo(additional_files: &str) -> eyre::Result<tempfile::TempDir> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::write(
        dir.join(".bumpversion.toml"),
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            additional_files = {additional_files}

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    fs::write(dir.join("VERSION"), "1.2.3\n")?;
    fs::create_dir_all(dir.join("deployment/runbooks"))?;
    fs::write(
        dir.join("deployment/runbooks/unreleased.md"),
        "# Unreleased\n",
    )?;
    fs::create_dir_all(dir.join("docs"))?;
    fs::write(dir.join("docs/a.md"), "a\n")?;
    fs::write(dir.join("docs/b.md"), "b\n")?;
    fs::write(dir.join("notes.txt"), "notes\n")?;
    git_init(dir)?;
    git_commit_all(dir)?;
    Ok(temp)
}

/// Run `bumpversion patch --allow-dirty` in `dir`.
fn bump_patch_allow_dirty(dir: &Path) {
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["patch", "--allow-dirty"])
        .assert()
        .success();
}

/// The files changed by the latest commit, as `status<TAB>path` lines sorted by path.
fn release_commit_changes(dir: &Path) -> eyre::Result<Vec<String>> {
    let out = git_stdout(
        dir,
        &["show", "--name-status", "--no-renames", "--format=", "HEAD"],
    )?;
    let mut lines: Vec<String> = out.lines().map(str::to_string).collect();
    lines.sort_by(|a, b| a.split('\t').nth(1).cmp(&b.split('\t').nth(1)));
    Ok(lines)
}

/// A file renamed under a listed directory lands in the release commit, with nothing left over.
#[test]
fn test_additional_files_commits_rename_under_listed_directory() -> eyre::Result<()> {
    let temp = additional_files_repo(r#"["deployment/runbooks"]"#)?;
    let dir = temp.path();
    fs::rename(
        dir.join("deployment/runbooks/unreleased.md"),
        dir.join("deployment/runbooks/v1.2.4.md"),
    )?;

    bump_patch_allow_dirty(dir);

    assert_eq!(
        release_commit_changes(dir)?,
        [
            "M\t.bumpversion.toml",
            "M\tVERSION",
            "D\tdeployment/runbooks/unreleased.md",
            "A\tdeployment/runbooks/v1.2.4.md",
        ]
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    Ok(())
}

/// A new untracked file below a listed directory is committed, and so is a stray one: listing a
/// directory opts in to everything under it.
#[test]
fn test_additional_files_commits_untracked_files_under_listed_directory() -> eyre::Result<()> {
    let temp = additional_files_repo(r#"["deployment/runbooks"]"#)?;
    let dir = temp.path();
    fs::create_dir_all(dir.join("deployment/runbooks/nested"))?;
    fs::write(dir.join("deployment/runbooks/nested/new.md"), "new\n")?;
    fs::write(dir.join("deployment/runbooks/stray.tmp"), "stray\n")?;
    fs::write(dir.join("untracked-elsewhere.txt"), "elsewhere\n")?;

    bump_patch_allow_dirty(dir);

    assert_eq!(
        release_commit_changes(dir)?,
        [
            "M\t.bumpversion.toml",
            "M\tVERSION",
            "A\tdeployment/runbooks/nested/new.md",
            "A\tdeployment/runbooks/stray.tmp",
        ]
    );
    // Paths outside the listed ones stay untouched.
    assert_eq!(
        git_stdout(dir, &["status", "--short"])?,
        "?? untracked-elsewhere.txt"
    );
    Ok(())
}

/// A listed tracked file that was modified is committed, while an unlisted modified file is not.
#[test]
fn test_additional_files_commits_modified_tracked_file() -> eyre::Result<()> {
    let temp = additional_files_repo(r#"["notes.txt"]"#)?;
    let dir = temp.path();
    fs::write(dir.join("notes.txt"), "changed\n")?;
    fs::write(dir.join("docs/a.md"), "changed\n")?;

    bump_patch_allow_dirty(dir);

    assert_eq!(
        release_commit_changes(dir)?,
        ["M\t.bumpversion.toml", "M\tVERSION", "M\tnotes.txt"]
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "M docs/a.md");
    Ok(())
}

/// A listed tracked file that a hook deleted is committed as a deletion.
#[test]
fn test_additional_files_commits_deleted_tracked_file() -> eyre::Result<()> {
    let temp = additional_files_repo(r#"["notes.txt", "deployment/runbooks"]"#)?;
    let dir = temp.path();
    fs::remove_file(dir.join("notes.txt"))?;
    fs::remove_file(dir.join("deployment/runbooks/unreleased.md"))?;

    bump_patch_allow_dirty(dir);

    assert_eq!(
        release_commit_changes(dir)?,
        [
            "M\t.bumpversion.toml",
            "M\tVERSION",
            "D\tdeployment/runbooks/unreleased.md",
            "D\tnotes.txt",
        ]
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    Ok(())
}

/// A glob entry expands to its matches, including new files.
#[test]
fn test_additional_files_glob_commits_new_and_modified_files() -> eyre::Result<()> {
    let temp = additional_files_repo(r#"["docs/*.md"]"#)?;
    let dir = temp.path();
    fs::write(dir.join("docs/a.md"), "changed\n")?;
    fs::write(dir.join("docs/c.md"), "new\n")?;
    fs::write(dir.join("docs/skip.txt"), "skip\n")?;

    bump_patch_allow_dirty(dir);

    assert_eq!(
        release_commit_changes(dir)?,
        [
            "M\t.bumpversion.toml",
            "M\tVERSION",
            "M\tdocs/a.md",
            "A\tdocs/c.md",
        ]
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "?? docs/skip.txt");
    Ok(())
}

/// `--commit-all` commits every modified tracked file, those a pre-commit hook changed included.
/// An untracked file is committed only if `additional_files` lists it.
#[test]
fn test_commit_all_commits_every_modified_tracked_file() -> eyre::Result<()> {
    let temp = additional_files_repo(r#"["deployment"]"#)?;
    let dir = temp.path();
    let config = fs::read_to_string(dir.join(".bumpversion.toml"))?;
    fs::write(
        dir.join(".bumpversion.toml"),
        config.replace(
            "commit = true",
            indoc! {r#"
                commit = true
                allow_dirty = false
                pre_commit_hooks = ["echo hook > docs/b.md"]"#},
        ),
    )?;
    fs::write(dir.join("notes.txt"), "changed\n")?;
    fs::write(dir.join("untracked.txt"), "untracked\n")?;
    fs::write(dir.join("deployment/new.md"), "new\n")?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["patch", "-a"])
        .assert()
        .success();

    assert_eq!(
        release_commit_changes(dir)?,
        [
            "M\t.bumpversion.toml",
            "M\tVERSION",
            "A\tdeployment/new.md",
            "M\tdocs/b.md",
            "M\tnotes.txt",
        ]
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "?? untracked.txt");
    Ok(())
}

/// `commit_all` in the config allows a dirty tree too, unless `--no-allow-dirty` forbids it.
#[test]
fn test_commit_all_in_the_config_respects_no_allow_dirty() -> eyre::Result<()> {
    let temp = additional_files_repo("[]")?;
    let dir = temp.path();
    let config = fs::read_to_string(dir.join(".bumpversion.toml"))?;
    fs::write(
        dir.join(".bumpversion.toml"),
        config.replace("additional_files = []", "commit_all = true"),
    )?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["patch", "--no-allow-dirty"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("working directory is not clean"));

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success();
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    Ok(())
}

/// The command line wins over the environment, and the environment over the config, whichever flag of
/// a pair each of them uses.
#[test]
fn test_flags_override_the_environment_and_the_config() -> eyre::Result<()> {
    let temp = armed_repo()?;
    git_commit_all(temp.path())?;

    // The arguments, the environment, and whether the bump would create a tag.
    // The config sets `tag = true`.
    for (args, env, tags) in [
        (vec!["patch"], None, true),
        (
            vec!["--no-tag", "patch"],
            Some(("BUMPVERSION_TAG", "true")),
            false,
        ),
        (
            vec!["patch", "--no-tag"],
            Some(("BUMPVERSION_TAG", "true")),
            false,
        ),
        (
            vec!["patch", "--tag"],
            Some(("BUMPVERSION_NO_TAG", "true")),
            true,
        ),
        (vec!["patch"], Some(("BUMPVERSION_TAG", "false")), false),
        (vec!["patch"], Some(("BUMPVERSION_NO_TAG", "true")), false),
        (vec!["patch"], Some(("BUMPVERSION_NO_TAG", "false")), true),
        (vec!["patch", "--tag", "--no-tag"], None, true),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(temp.path())
            .env_remove("BUMPVERSION_TAG")
            .env_remove("BUMPVERSION_NO_TAG")
            .args(["--dry-run", "-v", "--color", "never"])
            .args(&args)
            .envs(env)
            .output()?;
        assert!(output.status.success());
        let report = String::from_utf8(output.stdout)?;
        assert_eq!(
            report.contains("tag = v1.2.4"),
            tags,
            "args {args:?} with {env:?}"
        );
    }
    Ok(())
}

/// `--commit-all` allows a dirty tree over the environment, while `--no-commit-all` leaves a
/// configured `allow_dirty` in effect.
#[test]
fn test_commit_all_flags_and_allow_dirty() -> eyre::Result<()> {
    let temp = additional_files_repo("[]")?;
    let dir = temp.path();
    let config = fs::read_to_string(dir.join(".bumpversion.toml"))?;
    fs::write(
        dir.join(".bumpversion.toml"),
        config.replace("additional_files = []", "allow_dirty = true"),
    )?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["patch", "--no-commit-all"])
        .assert()
        .success();

    fs::write(dir.join("notes.txt"), "changed\n")?;
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .env("BUMPVERSION_ALLOW_DIRTY", "false")
        .args(["patch", "--commit-all"])
        .assert()
        .success();
    Ok(())
}

/// A config outside the repository supplies settings, and is neither rewritten nor staged.
/// With no other file to stage, an unrelated change stays out of the commit too.
#[test]
fn test_config_outside_the_repository_is_left_alone() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let shared = indoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"
        commit = true
        allow_dirty = true
        commit_args = "--allow-empty"
    "#};
    fs::write(temp.path().join("shared.toml"), shared)?;
    let dir = temp.path().join("project");
    fs::create_dir(&dir)?;
    fs::write(dir.join("notes.txt"), "notes\n")?;
    git_init(&dir)?;
    git_commit_all(&dir)?;
    fs::write(dir.join("notes.txt"), "changed\n")?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(&dir)
        .args(["--config-file", "../shared.toml", "patch"])
        .assert()
        .success()
        .stderr(predicate::str::contains("outside of the repository"));

    assert_eq!(fs::read_to_string(temp.path().join("shared.toml"))?, shared);
    assert_eq!(
        git_stdout(&dir, &["log", "-1", "--format=%s"])?,
        "Bump version: 1.2.3 → 1.2.4"
    );
    assert_eq!(release_commit_changes(&dir)?, Vec::<String>::new());
    assert_eq!(git_stdout(&dir, &["status", "--short"])?, "M notes.txt");
    Ok(())
}

/// `--dir` names a directory of the repository, and a config elsewhere in the repository still
/// belongs to the release.
#[test]
fn test_config_above_dir_is_bumped() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir_all(dir.join("packages/widget"))?;
    fs::write(dir.join("packages/widget/VERSION"), "1.2.3\n")?;
    fs::write(
        dir.join("release.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#},
    )?;
    git_init(dir)?;
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["--dir", "packages/widget"])
        .args(["--config-file", "release.toml", "patch"])
        .assert()
        .success();

    assert_eq!(
        release_commit_changes(dir)?,
        ["M\tpackages/widget/VERSION", "M\trelease.toml"]
    );
    assert!(git_stdout(dir, &["show", "HEAD:release.toml"])?.contains(r#""1.2.4""#));
    Ok(())
}

/// A symlinked config is the file it points to: that file is rewritten and committed.
/// Its format still follows from the name of the link, whatever the name of the target suggests.
#[cfg(unix)]
#[test]
fn test_symlinked_config_commits_its_target() -> eyre::Result<()> {
    for (link, target, config, bumped) in [
        (
            ".bumpversion.cfg",
            "settings/release.conf",
            indoc! {"
                [bumpversion]
                current_version = 1.2.3
                commit = True
            "},
            "current_version = 1.2.4",
        ),
        (
            ".bumpversion.toml",
            "settings/release.cfg",
            indoc! {r#"
                [tool.bumpversion]
                current_version = "1.2.3"
                commit = true
            "#},
            r#"current_version = "1.2.4""#,
        ),
    ] {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        fs::create_dir(dir.join("settings"))?;
        fs::write(dir.join(target), config)?;
        std::os::unix::fs::symlink(target, dir.join(link))?;
        git_init(dir)?;
        git_commit_all(dir)?;

        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .arg("patch")
            .assert()
            .success();

        assert_eq!(release_commit_changes(dir)?, [format!("M\t{target}")]);
        assert!(git_stdout(dir, &["show", &format!("HEAD:{target}")])?.contains(bumped));
        assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    }
    Ok(())
}

/// A linked worktree has a root of its own, and the config in it belongs to its release.
#[test]
fn test_config_in_a_linked_worktree_is_bumped() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let main = temp.path().join("main");
    let linked = temp.path().join("linked");
    fs::create_dir(&main)?;
    fs::write(
        main.join(".bumpversion.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
        "#},
    )?;
    git_init(&main)?;
    git_commit_all(&main)?;
    git_stdout(&main, &["worktree", "add", "../linked"])?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(&linked)
        .arg("patch")
        .assert()
        .success();

    assert_eq!(release_commit_changes(&linked)?, ["M\t.bumpversion.toml"]);
    assert!(git_stdout(&linked, &["show", "HEAD:.bumpversion.toml"])?.contains(r#""1.2.4""#));
    Ok(())
}

/// A repository has a root before its first commit, so that commit can be the release.
#[test]
fn test_bump_is_the_first_commit() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
        "#},
    )?;
    let dir = temp.path();
    for (key, value) in [
        ("user.email", "test@example.com"),
        ("user.name", "test"),
        ("commit.gpgsign", "false"),
    ] {
        git_stdout(dir, &["config", key, value])?;
    }
    git_stdout(dir, &["add", "--all"])?;

    bump_patch_allow_dirty(dir);

    assert_eq!(release_commit_changes(dir)?, ["A\t.bumpversion.toml"]);
    assert!(git_stdout(dir, &["show", "HEAD:.bumpversion.toml"])?.contains(r#""1.2.4""#));
    Ok(())
}

/// A release script can export `GIT_DIR` for a working tree that the command does not run in.
/// Git then names the root by its path, which need not be valid UTF-8 on Linux.
#[cfg(target_os = "linux")]
#[test]
fn test_config_in_a_working_tree_elsewhere_is_bumped() -> eyre::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;

    let temp = tempfile::tempdir()?;
    let git_dir = temp.path().join("git");
    let tree = temp.path().join(OsStr::from_bytes(b"tree-\xff"));
    let elsewhere = temp.path().join("elsewhere");
    fs::create_dir(&tree)?;
    fs::create_dir(&elsewhere)?;
    fs::write(
        tree.join(".bumpversion.toml"),
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
        "#},
    )?;
    // The git directory has a UTF-8 path, so the environment of the bump stays valid UTF-8.
    // Git finds the tree through `core.worktree`.
    for args in [
        [
            OsStr::new("init"),
            OsStr::new("--separate-git-dir"),
            git_dir.as_os_str(),
        ],
        [
            OsStr::new("config"),
            OsStr::new("core.worktree"),
            tree.as_os_str(),
        ],
    ] {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(&tree)
            .output()?;
        assert!(
            output.status.success(),
            "failed to run git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    git_commit_all(&tree)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(&elsewhere)
        .env("GIT_DIR", &git_dir)
        .arg("--config-file")
        .arg(tree.join(".bumpversion.toml"))
        .arg("patch")
        .assert()
        .success();

    assert_eq!(release_commit_changes(&tree)?, ["M\t.bumpversion.toml"]);
    assert!(git_stdout(&tree, &["show", "HEAD:.bumpversion.toml"])?.contains(r#""1.2.4""#));
    Ok(())
}

/// A config inside a submodule is below the root, but the commit cannot take a file of another
/// repository.
/// The bump stops before it writes anything.
#[test]
fn test_config_in_a_submodule_stops_the_bump_before_it_writes() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let submodule = dir.join("vendor/library");
    fs::create_dir_all(&submodule)?;
    let config = indoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"
        commit = true
    "#};
    fs::write(submodule.join(".bumpversion.toml"), config)?;
    git_init(&submodule)?;
    git_commit_all(&submodule)?;
    // Adding a directory that is a repository records it as a submodule.
    git_init(dir)?;
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["--config-file", "vendor/library/.bumpversion.toml", "patch"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "error: failed to find every release file in git",
        ));

    assert_eq!(
        fs::read_to_string(submodule.join(".bumpversion.toml"))?,
        config
    );
    assert_eq!(git_stdout(dir, &["log", "--format=%s"])?, "initial commit");
    Ok(())
}

/// A repository at `1.2.3` whose `version_file` is new, and is named in both `[[files]]` and
/// `additional_files`.
fn new_version_file_repo(version_file: &str) -> eyre::Result<tempfile::TempDir> {
    let temp = repo_with(
        ".bumpversion.toml",
        &formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true
            additional_files = ["{version_file}"]

            [[tool.bumpversion.files]]
            filename = "{version_file}"
        "#},
    )?;
    git_commit_all(temp.path())?;
    let path = temp.path().join(version_file);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, "1.2.3\n")?;
    Ok(temp)
}

/// `additional_files` opts in to untracked files, so a new file it names can also hold the version.
#[test]
fn test_additional_files_commits_a_new_version_file() -> eyre::Result<()> {
    let temp = new_version_file_repo("VERSION")?;
    let dir = temp.path();

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success();

    assert_eq!(
        release_commit_changes(dir)?,
        ["M\t.bumpversion.toml", "A\tVERSION"]
    );
    assert_eq!(git_stdout(dir, &["show", "HEAD:VERSION"])?, "1.2.4");
    Ok(())
}

/// Git refuses to add an ignored file, and `additional_files` reads `[slug]` as a pattern that does
/// not match the directory of that name.
/// Either way the file could not be staged, so the bump stops before it writes.
#[test]
fn test_new_version_file_that_cannot_be_staged_stops_the_bump() -> eyre::Result<()> {
    for version_file in ["VERSION", "app/[slug]/VERSION"] {
        let temp = new_version_file_repo(version_file)?;
        let dir = temp.path();
        fs::write(dir.join(".git/info/exclude"), "/VERSION\n")?;

        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .arg("patch")
            .assert()
            .failure()
            .stderr(predicate::str::contains("VERSION' did not match"));
        assert_eq!(fs::read_to_string(dir.join(version_file))?, "1.2.3\n");
    }
    Ok(())
}

/// Every command reads the environment for `{$VAR}` placeholders, so a variable that is not valid
/// UTF-8 must not crash it.
#[cfg(unix)]
#[test]
fn test_environment_variable_that_is_not_utf8() -> eyre::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;

    let temp = armed_repo()?;
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(temp.path())
        .env("LEGACY", OsStr::from_bytes(b"\xff"))
        .args(["show", "current_version"])
        .assert()
        .success()
        .stdout("1.2.3\n");
    Ok(())
}

/// A setting that cannot be used stops the bump before it writes any file, in a dry run too.
#[test]
fn test_invalid_settings_stop_the_bump_before_it_writes() -> eyre::Result<()> {
    let version_file = r#"files = [{ filename = "VERSION" }]"#;
    for (settings, error) in [
        (
            formatdoc! {r#"
                message = "release {{now:%Q}}"
                {version_file}"#},
            r#"invalid date format in "now:%Q""#,
        ),
        (
            formatdoc! {r#"
                tag_message = "{{unknown}}"
                {version_file}"#},
            r#"missing argument "unknown""#,
        ),
        (
            formatdoc! {r#"
                commit_args = "--trailer 'Reviewed"
                {version_file}"#},
            "commit_args has an unclosed quote",
        ),
        (
            formatdoc! {r#"
                tag_name = "release {{new_version}}"
                {version_file}"#},
            r#"tag_name renders to "release 1.2.4""#,
        ),
        (
            formatdoc! {r#"
                tag_name = "-{{new_version}}"
                {version_file}"#},
            r#"tag_name renders to "-1.2.4""#,
        ),
        (
            formatdoc! {r#"
                moveable_tags = ["v{{new_major}}", "latest release"]
                {version_file}"#},
            r#"moveable_tags renders to "latest release""#,
        ),
        (
            formatdoc! {r#"
                additional_files = ["docs/*["]
                {version_file}"#},
            "failed to resolve additional_files",
        ),
        (
            formatdoc! {r#"
                serialize = ["{{major}}.{{minor}}.{{patch}}(final)"]
                post_commit_hooks = ["echo {{new_version}}"]
                {version_file}"#},
            r#"a hook command cannot take "1.2.4(final)" for `{new_version}`"#,
        ),
        // The second file fails, after the first one was read without a problem.
        (
            r#"files = [{ filename = "VERSION" }, { filename = "OTHER", replace = "{unknown}" }]"#
                .to_string(),
            r#"missing argument "unknown""#,
        ),
    ] {
        let temp = repo_with(
            ".bumpversion.toml",
            &formatdoc! {r#"
                [tool.bumpversion]
                current_version = "1.2.3"
                commit = true
                tag = true
                {settings}
            "#},
        )?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), "1.2.3\n")?;
        fs::write(dir.join("OTHER"), "1.2.3\n")?;
        git_commit_all(dir)?;
        let head = git_stdout(dir, &["rev-parse", "HEAD"])?;

        for args in [vec!["patch"], vec!["--dry-run", "patch"]] {
            Command::new(env!("CARGO_BIN_EXE_bumpversion"))
                .current_dir(dir)
                .args(args)
                .assert()
                .code(1)
                .stderr(predicate::str::contains(error));
            assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
            assert_eq!(git_stdout(dir, &["rev-parse", "HEAD"])?, head);
            assert_eq!(git_stdout(dir, &["tag"])?, "");
        }
    }
    Ok(())
}

/// A hook runs as the shell reads it, so an apostrophe in a comment is no open quote.
#[test]
fn test_hook_with_an_apostrophe_in_a_comment_runs() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            setup_hooks = ["echo ok > ran.txt;# it's done"]
        "#},
    )?;
    let dir = temp.path();
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success();
    assert_eq!(fs::read_to_string(dir.join("ran.txt"))?, "ok\n");
    Ok(())
}

/// The changes for a file and for a symlink to it add up, also when it is the config file.
#[cfg(unix)]
#[test]
fn test_changes_to_a_file_and_its_symlink_add_up() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let link = dir.join("link.toml");
    std::os::unix::fs::symlink("pyproject.toml", &link)?;
    fs::write(
        dir.join("pyproject.toml"),
        formatdoc! {r#"
            [project]
            version = "1.2.3"
            release = "v1.2.3"

            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true

            [[tool.bumpversion.files]]
            filename = "{link}"
            search = "\nversion = \"{{current_version}}\""
            replace = "\nversion = \"{{new_version}}\""

            [[tool.bumpversion.files]]
            filename = "pyproject.toml"
            search = "v{{current_version}}"
            replace = "v{{new_version}}"
        "#, link = link.display()},
    )?;
    git_init(dir)?;
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success();

    let committed = git_stdout(dir, &["show", "HEAD:pyproject.toml"])?;
    assert_eq!(committed.matches("1.2.4").count(), 3, "{committed}");
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    Ok(())
}

/// Run `bumpversion` with `args` in `dir` and return its report without colors.
fn report(dir: &Path, args: &[&str]) -> eyre::Result<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["--color", "never", "--allow-dirty", "-v"])
        .args(args)
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

/// The entries for one file change it one after the other, in the order of the config.
/// The report has one block for each file: the configured files by path, then the config file.
/// A dry run reports the same changes and writes none of them.
#[test]
fn test_changes_to_one_file_add_up_in_config_order() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let config = formatdoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"

        [[tool.bumpversion.files]]
        filename = "VERSION"

        # A second path to the file, with a search that matches only what the entry above leaves.
        [[tool.bumpversion.files]]
        filename = '{version_file}'
        search = "version {{new_version}}"
        replace = "release {{new_version}}"

        [[tool.bumpversion.files]]
        filename = "UNCHANGED"
        ignore_missing_version = true
    "#, version_file = dir.join("tools").join("..").join("VERSION").display()};
    fs::write(dir.join(".bumpversion.toml"), &config)?;
    fs::create_dir(dir.join("tools"))?;
    fs::write(dir.join("VERSION"), "version 1.2.3\n")?;
    fs::write(dir.join("UNCHANGED"), "no version\n")?;
    git_init(dir)?;
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(dir.join("UNCHANGED"))?
        .set_modified(long_ago)?;

    let dry_run = report(dir, &["--dry-run", "patch"])?;
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "version 1.2.3\n");
    assert_eq!(fs::read_to_string(dir.join(".bumpversion.toml"))?, config);

    let bump = report(dir, &["patch"])?;
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "release 1.2.4\n");
    let bumped_config = fs::read_to_string(dir.join(".bumpversion.toml"))?;
    assert!(bumped_config.contains(r#"current_version = "1.2.4""#));
    // A file without a change is not written.
    assert_eq!(fs::metadata(dir.join("UNCHANGED"))?.modified()?, long_ago);

    assert_eq!(dry_run.replace(" [DRY-RUN] ", ""), bump);
    let blocks: Vec<&str> = bump
        .lines()
        .filter_map(|line| line.strip_prefix('[')?.strip_suffix(']'))
        .filter_map(|heading| Path::new(heading).file_name()?.to_str())
        .collect();
    assert_eq!(
        blocks,
        [
            "current version",
            "new version",
            "UNCHANGED",
            "VERSION",
            ".bumpversion.toml"
        ]
    );
    Ok(())
}

/// A file without the searched text stops the bump before it writes, and a dry run says the same.
/// `ignore_missing_version` lets the bump go on without that file.
#[test]
fn test_file_without_the_version_stops_the_bump_before_it_writes() -> eyre::Result<()> {
    let config = |global: &str, entry: &str| {
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            {global}

            [[tool.bumpversion.files]]
            filename = "VERSION"

            [[tool.bumpversion.files]]
            filename = "OTHER"
            search = 'version = "{{current_version}}"'
            {entry}
        "#}
    };
    let (ignore, require) = (
        "ignore_missing_version = true",
        "ignore_missing_version = false",
    );
    for (global, entry, args, is_ignored) in [
        ("", "", vec![], false),
        ("", "", vec!["--dry-run"], false),
        (ignore, require, vec![], false),
        ("", require, vec!["--ignore-missing-version"], false),
        ("", ignore, vec![], true),
        (ignore, "", vec![], true),
        ("", "", vec!["--ignore-missing-version"], true),
    ] {
        let temp = repo_with(".bumpversion.toml", &config(global, entry))?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), "1.2.3\n")?;
        fs::write(dir.join("OTHER"), "version = \"1.2.2\"\n")?;

        let bump = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["patch", "--allow-dirty"])
            .args(&args)
            .assert();

        let version = if is_ignored {
            bump.success();
            "1.2.4\n"
        } else {
            bump.failure().stderr(predicate::str::contains(
                r#"OTHER does not contain "version = \"1.2.3\"""#,
            ));
            "1.2.3\n"
        };
        assert_eq!(fs::read_to_string(dir.join("VERSION"))?, version);
        assert_eq!(
            fs::read_to_string(dir.join("OTHER"))?,
            "version = \"1.2.2\"\n"
        );
    }
    Ok(())
}

/// A file can hold the version as its `serialize` writes it or as the config spells it, whichever
/// of the two is the longer one.
#[test]
fn test_version_is_found_in_both_spellings() -> eyre::Result<()> {
    let full = r#"["{major}.{minor}.{patch}"]"#;
    let short = r#"["{major}.{minor}.{patch}", "{major}.{minor}"]"#;
    for (configured, serialize, component, after) in [
        ("1.2", full, "patch", "1.2.1"),
        ("1.2", full, "minor", "1.3.0"),
        ("1.2.0", short, "patch", "1.2.1"),
        ("1.2.0", short, "minor", "1.3"),
    ] {
        for before in ["1.2", "1.2.0"] {
            let temp = repo_with(
                ".bumpversion.toml",
                &formatdoc! {r#"
                    [tool.bumpversion]
                    current_version = "{configured}"
                    parse = '(?P<major>\d+)\.(?P<minor>\d+)(\.(?P<patch>\d+))?'
                    serialize = {serialize}

                    [[tool.bumpversion.files]]
                    filename = "VERSION"
                "#},
            )?;
            let dir = temp.path();
            fs::write(dir.join("VERSION"), before)?;

            report(dir, &[component])?;
            assert_eq!(
                fs::read_to_string(dir.join("VERSION"))?,
                after,
                "{before} with {configured} in the config"
            );
        }
    }
    Ok(())
}

/// An entry that writes only a part of the version leaves the full version alone, which is another
/// entry's.
#[test]
fn test_entries_for_the_full_version_and_a_part_of_it() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [[tool.bumpversion.files]]
            filename = "TAGS"
            search = "`{current_version}`"
            replace = "`{new_version}`"
            serialize = ["{major}.{minor}"]

            [[tool.bumpversion.files]]
            filename = "TAGS"
            search = "`{current_version}`"
            replace = "`{new_version}`"
        "#},
    )?;
    let tags = temp.path().join("TAGS");
    fs::write(&tags, "`1.2.3`, `1.2`")?;
    for (component, after) in [("patch", "`1.2.4`, `1.2`"), ("minor", "`1.3.0`, `1.3`")] {
        report(temp.path(), &[component])?;
        assert_eq!(fs::read_to_string(&tags)?, after);
    }
    Ok(())
}

/// Bump `before` from 1.2.3 to 1.2.4 as the content of a file with the given `[[files]]` settings.
///
/// Returns the new content or what the command prints to stderr.
fn bump_file(entry: &str, before: &str) -> eyre::Result<Result<String, String>> {
    let config = formatdoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"

        [[tool.bumpversion.files]]
        filename = "file"
        {entry}
    "#};
    let temp = repo_with(".bumpversion.toml", &config)?;
    let file = temp.path().join("file");
    fs::write(&file, before)?;
    let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(temp.path())
        .args(["patch", "--allow-dirty"])
        .output()?;
    let after = fs::read_to_string(&file)?;
    if output.status.success() {
        return Ok(Ok(after));
    }
    assert_eq!(after, before);
    Ok(Err(String::from_utf8(output.stderr)?))
}

/// The replacement of a literal search is written as it is.
/// With `regex = true`, it refers to capture groups as in Python, and a mistake stops the bump.
#[test]
fn test_special_characters_in_replace() -> eyre::Result<()> {
    let text = "$key = \"1.2.3\"\n";
    let bump = |settings: &str| bump_file(settings, text);

    let literal = indoc! {r#"
        search = '$key = "{current_version}"'
        replace = '$key = \g<0>\n "{new_version}"'
    "#};
    assert_eq!(bump(literal)?, Ok("$key = \\g<0>\\n \"1.2.4\"\n".into()));

    let regex = |replace: &str| {
        bump(&formatdoc! {r#"
            regex = true
            search = '(?P<name>\$\w+) (=) "{{current_version}}"'
            replace = '{replace}'
        "#})
    };
    for (replace, after) in [
        (r"\1 \2 {new_version}", "$key = 1.2.4\n"),
        (r"\g<name> \g<2> {new_version}", "$key = 1.2.4\n"),
        (r"\g<1>{new_version}", "$key1.2.4\n"),
        (r"$1 ${{name}} {new_version}", "$1 ${name} 1.2.4\n"),
        (r"a\tb\\c\.\$1 {new_version}", "a\tb\\c\\.\\$1 1.2.4\n"),
    ] {
        assert_eq!(regex(replace)?, Ok(after.into()), "{replace}");
    }
    for (replace, error) in [
        (r"\3", r#"the search has no capture group "3""#),
        // The version continues the number of the group.
        (
            r"\1{new_version}",
            r#"the search has no capture group "11""#,
        ),
        (r"\g<other>", r#"the search has no capture group "other""#),
        (r"\q", r"invalid escape `\q`"),
        (r"\0", r"invalid escape `\0`"),
        (r"{new_version}\", r"invalid escape `\`"),
    ] {
        let stderr = regex(replace)?.err().unwrap_or_default();
        assert!(stderr.contains(error), "{replace}: {stderr}");
    }
    Ok(())
}

/// A search can span lines, whichever way they end, and the file keeps its line endings.
#[test]
fn test_searches_across_lines() -> eyre::Result<()> {
    let literal = indoc! {r#"
        search = """
        name = widget
        version = {current_version}
        """
        replace = """
        name = widget
        version = {new_version}
        """
    "#};
    let regex = indoc! {r"
        regex = true
        search = '^(name = widget$.*?^version = ){current_version}$'
        replace = '\g<1>{new_version}'
    "};
    let text = |widget: &str| {
        formatdoc! {"
            version = 1.2.3
            name = widget
            version = {widget}
            name = other
            version = 1.2.3
        "}
    };
    let (before, after) = (text("1.2.3"), text("1.2.4"));
    for settings in [literal, regex] {
        assert_eq!(bump_file(settings, &before)?, Ok(after.clone()));
        let windows = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(
            bump_file(&windows(settings), &windows(&before))?,
            Ok(windows(&after))
        );
    }
    // A file that mixes line endings keeps every one of them.
    for (line_ending, other) in [("\r\n", "\n"), ("\r\n", "\r")] {
        let mixed = |version: &str| format!("a{line_ending}{version}{other}b{line_ending}");
        assert_eq!(bump_file("", &mixed("1.2.3"))?, Ok(mixed("1.2.4")));
    }
    // A line ending in the replacement is not written twice.
    let entry = r#"replace = "{new_version}\r\nnew""#;
    assert_eq!(
        bump_file(entry, "1.2.3\r\n")?,
        Ok(["1.2.4", "new", ""].join("\r\n"))
    );
    Ok(())
}

/// `--regex` and `--no-regex` decide how the `search` in the config is read.
#[test]
fn test_regex_flags_apply_to_the_configured_search() -> eyre::Result<()> {
    for (regex, flag, before) in [(false, "--regex", "1.2.3"), (true, "--no-regex", "^1.2.3$")] {
        let config = formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            search = "^{{current_version}}$"
            regex = {regex}

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#};
        let temp = repo_with(".bumpversion.toml", &config)?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), before)?;
        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["patch", "--allow-dirty", flag])
            .assert()
            .success();
        assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.4", "{flag}");
    }
    Ok(())
}

/// A file entry inherits `search` and `regex` independently of each other.
#[test]
fn test_file_entry_overrides_regex_alone() -> eyre::Result<()> {
    let toml = |global: bool, entry: bool| {
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            search = "^{{current_version}}$"
            regex = {global}

            [[tool.bumpversion.files]]
            filename = "VERSION"
            regex = {entry}
        "#}
    };
    let ini = |global: bool, entry: bool| {
        formatdoc! {"
            [bumpversion:file:VERSION]
            regex = {entry}

            [bumpversion]
            current_version = 1.2.3
            search = ^{{current_version}}$
            regex = {global}
        "}
    };
    for (global, entry, before, after) in [
        (false, true, "1.2.3", "1.2.4"),
        (true, false, "^1.2.3$", "1.2.4"),
    ] {
        for (name, config) in [
            (".bumpversion.toml", toml(global, entry)),
            (".bumpversion.cfg", ini(global, entry)),
        ] {
            let temp = repo_with(name, &config)?;
            let dir = temp.path();
            fs::write(dir.join("VERSION"), before)?;
            Command::new(env!("CARGO_BIN_EXE_bumpversion"))
                .current_dir(dir)
                .args(["patch", "--allow-dirty"])
                .assert()
                .success();
            assert_eq!(fs::read_to_string(dir.join("VERSION"))?, after, "{name}");
        }
    }
    Ok(())
}

/// A config that is one of its own version files is bumped once, also when the new version contains
/// the old one, and without a warning.
#[test]
fn test_config_that_is_its_own_version_file_is_bumped_once() -> eyre::Result<()> {
    let toml = |version: &str| {
        formatdoc! {r#"
            [project]
            version = "{version}"

            [tool.bumpversion]
            current_version = "{version}"
            parse = '(?P<major>\d+)\.(?P<minor>\d+)(\.(?P<patch>\d+))?'
            serialize = ["{{major}}.{{minor}}.{{patch}}", "{{major}}.{{minor}}"]

            [[tool.bumpversion.files]]
            filename = "pyproject.toml"
        "#}
    };
    let ini = |version: &str| {
        formatdoc! {r"
            [metadata]
            version = {version}

            [bumpversion]
            current_version = {version}
            parse = (?P<major>\d+)\.(?P<minor>\d+)(\.(?P<patch>\d+))?
            serialize =
                {{major}}.{{minor}}.{{patch}}
                {{major}}.{{minor}}

            [bumpversion:file:setup.cfg]
        "}
    };
    for (name, before, after) in [
        ("pyproject.toml", toml("1.2"), toml("1.2.1")),
        ("setup.cfg", ini("1.2"), ini("1.2.1")),
    ] {
        let temp = repo_with(name, &before)?;
        let dir = temp.path();
        let bump = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["patch", "--allow-dirty"])
            .assert()
            .success();
        let stderr = String::from_utf8_lossy(&bump.get_output().stderr);
        assert!(!stderr.contains("WARN"), "{stderr}");
        assert_eq!(fs::read_to_string(dir.join(name))?, after);
    }
    Ok(())
}

/// The version of the Python project follows the one of a config in the same `pyproject.toml`.
/// It is left alone if it is another version, or if the config is in another file.
#[test]
fn test_static_project_version_is_bumped() -> eyre::Result<()> {
    let pyproject = |project: &str, current: &str, entry: &str| {
        formatdoc! {r#"
            [project]
            name = "widget"
            version = '{project}'  # shown on the package index
            dependencies = ["gadget==1.2.3"]

            [tool.bumpversion]
            current_version = "{current}"
            {entry}
        "#}
    };
    let own_entry = indoc! {r#"
        [[tool.bumpversion.files]]
        filename = "pyproject.toml"
        search = "version = '{current_version}'"
        replace = "version = '{new_version}'"
    "#};
    let bump = |dir: &Path| -> eyre::Result<String> {
        let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["patch", "--allow-dirty"])
            .output()?;
        let stderr = String::from_utf8(output.stderr)?;
        assert!(output.status.success(), "{stderr}");
        Ok(stderr)
    };

    for (entry, before, after, has_warning) in [
        ("", "1.2.3", "1.2.4", false),
        (own_entry, "1.2.3", "1.2.4", false),
        ("", "0.9.0", "0.9.0", true),
    ] {
        let temp = repo_with("pyproject.toml", &pyproject(before, "1.2.3", entry))?;
        let stderr = bump(temp.path())?;
        let bumped = fs::read_to_string(temp.path().join("pyproject.toml"))?.replace('"', "'");
        assert_eq!(bumped, pyproject(after, "1.2.4", entry).replace('"', "'"));
        assert_eq!(
            stderr.contains("project.version stays"),
            has_warning,
            "{stderr}"
        );
    }

    let project = indoc! {r#"
        [project]
        version = "1.2.3"
    "#};
    let temp = repo_with("pyproject.toml", project)?;
    let config = indoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"
    "#};
    fs::write(temp.path().join(".bumpversion.toml"), config)?;
    assert_eq!(bump(temp.path())?, "");
    let after = fs::read_to_string(temp.path().join("pyproject.toml"))?;
    assert_eq!(after, project);
    Ok(())
}

/// The global `search` and `replace` are for the version files.
/// The config's own `current_version` becomes the new version whatever they say, and nothing else in
/// the config changes, such as its line endings.
#[test]
fn test_global_search_does_not_apply_to_the_config() -> eyre::Result<()> {
    let toml = |version: &str| {
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "{version}"  # the released version
            search = "version: {{current_version}}"
            replace = "version: {{new_version}}"

            [[tool.bumpversion.files]]
            filename = "VERSION"
        "#}
        .replace('\n', "\r\n")
    };
    let ini = |version: &str| {
        formatdoc! {"
            [bumpversion]
            current_version = {version}
            search = version: {{current_version}}
            replace = version: {{new_version}}

            [bumpversion:file:VERSION]
        "}
        .replace('\n', "\r\n")
    };
    for (name, before, after) in [
        (".bumpversion.toml", toml("1.2.3"), toml("1.2.4")),
        (".bumpversion.cfg", ini("1.2.3"), ini("1.2.4")),
    ] {
        let temp = repo_with(name, &before)?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), "version: 1.2.3\n")?;

        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["patch", "--allow-dirty"])
            .assert()
            .success();
        assert_eq!(fs::read_to_string(dir.join(name))?, after);
        assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "version: 1.2.4\n");
    }
    Ok(())
}

/// `include_bumps` and `exclude_bumps` limit an entry to the bumps of some components.
/// A bump to a given version has no component, so it changes every file.
#[test]
fn test_entries_are_limited_to_some_components() -> eyre::Result<()> {
    let toml = indoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"
        commit = true

        [[tool.bumpversion.files]]
        filename = "ALL"

        [[tool.bumpversion.files]]
        filename = "INCLUDE"
        include_bumps = ["major", "minor"]

        [[tool.bumpversion.files]]
        filename = "EXCLUDE"
        include_bumps = ["minor", "patch"]
        exclude_bumps = ["patch"]
    "#};
    let ini = indoc! {"
        [bumpversion]
        current_version = 1.2.3
        commit = True

        [bumpversion:file:ALL]

        [bumpversion:file:INCLUDE]
        include_bumps =
            major
            minor

        [bumpversion:file:EXCLUDE]
        include_bumps = minor,patch
        exclude_bumps = patch
    "};
    for (config_name, config) in [(".bumpversion.toml", toml), (".bumpversion.cfg", ini)] {
        for (args, changed) in [
            (&["patch"][..], &["ALL"][..]),
            (&["minor"], &["ALL", "EXCLUDE", "INCLUDE"]),
            (&["major"], &["ALL", "INCLUDE"]),
            (&["--new-version", "1.2.4"], &["ALL", "EXCLUDE", "INCLUDE"]),
        ] {
            let temp = repo_with(config_name, config)?;
            let dir = temp.path();
            for file in ["ALL", "INCLUDE", "EXCLUDE"] {
                fs::write(dir.join(file), "1.2.3")?;
            }
            git_commit_all(dir)?;

            Command::new(env!("CARGO_BIN_EXE_bumpversion"))
                .current_dir(dir)
                .args(args)
                .assert()
                .success();
            assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
            let diff = git_stdout(dir, &["diff", "--name-only", "HEAD~1", "HEAD"])?;
            let diff: Vec<&str> = diff.lines().filter(|file| *file != config_name).collect();
            assert_eq!(diff, changed, "{config_name} {args:?}");
        }
    }
    Ok(())
}

/// A TOML and an INI config with one key each in the global table, a file entry and a component.
fn configs_with_keys([global, file, part]: [&str; 3]) -> [(&'static str, String); 2] {
    let toml = formatdoc! {r#"
        [tool.bumpversion]
        current_version = "1.2.3"
        {global} = true

        [[tool.bumpversion.files]]
        filename = "VERSION"
        {file} = "{{new_version}}"

        [tool.bumpversion.parts.patch]
        {part} = "0"
    "#};
    let ini = formatdoc! {"
        [DEFAULT]
        replaces = an option for other tools

        [bumpversion]
        current_version = 1.2.3
        {global} = True

        [bumpversion:file:VERSION]
        {file} = {{new_version}}

        [bumpversion:part:patch]
        {part} = 0
    "};
    [(".bumpversion.toml", toml), (".bumpversion.cfg", ini)]
}

/// Run `show current_version` with a config and return whether it succeeds and what it prints.
fn show_current_version(name: &str, config: &str) -> eyre::Result<(bool, String, String)> {
    let temp = repo_with(name, config)?;
    let output = Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(temp.path())
        .args(["--color", "never", "show", "current_version"])
        .output()?;
    Ok((
        output.status.success(),
        String::from_utf8(output.stdout)?,
        String::from_utf8(output.stderr)?,
    ))
}

/// A misspelled key stops every command and is shown where it is, with the closest known key.
#[test]
fn test_misspelled_keys_are_errors() -> eyre::Result<()> {
    for (keys, key, expected) in [
        (["commits", "replace", "first_value"], "commits", "commit"),
        (
            ["allow-dirt", "replace", "first_value"],
            "allow-dirt",
            "allow_dirty",
        ),
        // Not `sign_tag`, which is a key as well
        (
            ["sign-tags", "replace", "first_value"],
            "sign-tags",
            "sign_tags",
        ),
        (["commit", "replaces", "first_value"], "replaces", "replace"),
        (
            ["commit", "replace", "first-value"],
            "first-value",
            "first_value",
        ),
    ] {
        for (name, config) in configs_with_keys(keys) {
            let (success, _, stderr) = show_current_version(name, &config)?;
            assert!(!success, "{name} {key}");
            assert!(
                stderr.contains(&format!("unknown config key `{key}`"))
                    && stderr.contains(&format!("│ {key} = "))
                    && stderr.contains(&format!("did you mean `{expected}`?")),
                "{name} {key}: {stderr}"
            );
        }
    }
    Ok(())
}

/// A key that is not close to a known one can be of a newer bump-my-version, so it is a warning.
#[test]
fn test_unsupported_keys_are_warnings() -> eyre::Result<()> {
    for (keys, unsupported) in [
        (["commit", "replace", "first_value"], &[][..]),
        (
            ["allow_shell_hooks", "key_path", "source"],
            &["allow_shell_hooks", "key_path", "source"],
        ),
    ] {
        for (name, config) in configs_with_keys(keys) {
            let (success, stdout, stderr) = show_current_version(name, &config)?;
            assert_eq!((success, &*stdout), (true, "1.2.3\n"), "{name}: {stderr}");
            let mut warnings: Vec<&str> = stderr
                .lines()
                .filter_map(|line| line.strip_prefix("warning: unknown config key `"))
                .filter_map(|line| line.strip_suffix('`'))
                .collect();
            warnings.sort_unstable();
            assert_eq!(warnings, unsupported, "{name}");
        }
    }
    Ok(())
}

/// `excluded_paths` leaves out a file and a path on the command line selects it, whichever paths
/// lead to it.
#[cfg(unix)]
#[test]
fn test_files_are_selected_by_the_file_that_a_path_leads_to() -> eyre::Result<()> {
    for (excluded, args, version) in [
        ("link", vec!["patch"], "1.2.3\n"),
        ("VERSION", vec!["patch"], "1.2.3\n"),
        ("VERSION", vec!["patch", "link"], "1.2.4\n"),
        ("OTHER", vec!["patch"], "1.2.4\n"),
        ("OTHER", vec!["--no-configured-files", "patch"], "1.2.3\n"),
        // Named files do not change what happens to the others
        ("OTHER", vec!["patch", "OTHER"], "1.2.4\n"),
        ("link", vec!["patch", "OTHER"], "1.2.3\n"),
        (
            "OTHER",
            vec!["--no-configured-files", "patch", "VERSION"],
            "1.2.4\n",
        ),
    ] {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), "1.2.3\n")?;
        fs::write(dir.join("OTHER"), "1.2.3\n")?;
        std::os::unix::fs::symlink("VERSION", dir.join("link"))?;
        fs::write(
            dir.join(".bumpversion.toml"),
            formatdoc! {r#"
                [tool.bumpversion]
                current_version = "1.2.3"
                excluded_paths = ["{excluded}"]

                [[tool.bumpversion.files]]
                filename = "{link}"
            "#,
                link = dir.join("link").display(),
            },
        )?;
        git_init(dir)?;

        report(dir, &args)?;

        assert_eq!(fs::read_to_string(dir.join("VERSION"))?, version);
        let config = fs::read_to_string(dir.join(".bumpversion.toml"))?;
        assert!(config.contains(r#"current_version = "1.2.4""#));
    }
    Ok(())
}

/// An absolute path to a symlink rewrites the target, so the target is part of the release commit.
/// The link is too, if a hook deletes it.
#[cfg(unix)]
#[test]
fn test_target_of_a_symlinked_version_file_reaches_the_commit() -> eyre::Result<()> {
    for (hook, changes) in [
        ("true", vec!["M\t.bumpversion.toml", "M\tVERSION"]),
        (
            "rm link",
            vec!["M\t.bumpversion.toml", "M\tVERSION", "D\tlink"],
        ),
    ] {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        fs::write(dir.join("VERSION"), "1.2.3\n")?;
        std::os::unix::fs::symlink("VERSION", dir.join("link"))?;
        fs::write(
            dir.join(".bumpversion.toml"),
            formatdoc! {r#"
                [tool.bumpversion]
                current_version = "1.2.3"
                commit = true
                pre_commit_hooks = ["{hook}"]

                [[tool.bumpversion.files]]
                filename = "{link}"
            "#, link = dir.join("link").display()},
        )?;
        git_init(dir)?;
        git_commit_all(dir)?;

        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .arg("patch")
            .assert()
            .success();

        assert_eq!(release_commit_changes(dir)?, changes);
        assert_eq!(git_stdout(dir, &["show", "HEAD:VERSION"])?, "1.2.4");
        assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    }
    Ok(())
}

/// The target of a symlink has to be tracked like any other version file.
#[cfg(unix)]
#[test]
fn test_untracked_target_of_a_symlink_stops_the_bump_before_it_writes() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    std::os::unix::fs::symlink("VERSION", dir.join("link"))?;
    fs::write(
        dir.join(".bumpversion.toml"),
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            commit = true

            [[tool.bumpversion.files]]
            filename = "{link}"
        "#, link = dir.join("link").display()},
    )?;
    git_init(dir)?;
    git_commit_all(dir)?;
    fs::write(dir.join("VERSION"), "1.2.3\n")?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .failure()
        .stderr(predicate::str::contains("VERSION' did not match"));
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.3\n");
    Ok(())
}

/// A setup hook can repoint a symlink on the way to a version file.
/// The bump rewrites the file that the path leads to after the hook.
#[cfg(unix)]
#[test]
fn test_version_file_is_resolved_after_the_setup_hooks() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    for release in ["old", "new"] {
        fs::create_dir(dir.join(release))?;
        fs::write(dir.join(release).join("VERSION"), "1.2.3\n")?;
    }
    std::os::unix::fs::symlink("old", dir.join("current"))?;
    fs::write(
        dir.join(".bumpversion.toml"),
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            setup_hooks = ["ln -sfn new current"]

            [[tool.bumpversion.files]]
            filename = "{file}"
        "#, file = dir.join("current/VERSION").display()},
    )?;
    git_init(dir)?;

    bump_patch_allow_dirty(dir);

    assert_eq!(fs::read_to_string(dir.join("old/VERSION"))?, "1.2.3\n");
    assert_eq!(fs::read_to_string(dir.join("new/VERSION"))?, "1.2.4\n");
    Ok(())
}

/// A missing version file stops the bump before it writes, unless `ignore_missing_files` allows it.
/// A directory in its place is not taken for a missing file.
#[test]
fn test_missing_version_file_stops_the_bump_before_it_writes() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let other = dir.join("OTHER");
    fs::write(
        dir.join(".bumpversion.toml"),
        formatdoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [[tool.bumpversion.files]]
            filename = "VERSION"

            [[tool.bumpversion.files]]
            filename = '{other}'
        "#, other = other.display()},
    )?;
    fs::write(dir.join("VERSION"), "1.2.3\n")?;
    git_init(dir)?;
    let bump = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(["patch", "--allow-dirty"])
            .args(args)
            .assert()
    };

    bump(&[])
        .failure()
        .stderr(predicate::str::contains("OTHER does not exist"));
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.3\n");

    fs::create_dir(&other)?;
    bump(&["--ignore-missing-files"])
        .failure()
        .stderr(predicate::str::contains("OTHER is not a regular file"));
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.3\n");
    fs::remove_dir(&other)?;

    bump(&["--ignore-missing-files"]).success();
    assert_eq!(fs::read_to_string(dir.join("VERSION"))?, "1.2.4\n");
    Ok(())
}

/// A missing file is treated the same whether its path is relative or absolute.
/// With `ignore_missing_files`, the release is made without it, although git does not know it.
#[test]
fn test_ignored_missing_file_is_left_out_of_the_release() -> eyre::Result<()> {
    for is_absolute in [false, true] {
        let temp = armed_repo()?;
        let dir = temp.path();
        let path = if is_absolute {
            dir.join("MISSING")
        } else {
            "MISSING".into()
        };
        let mut config = fs::read_to_string(dir.join(".bumpversion.toml"))?;
        config += &formatdoc! {"

            [[tool.bumpversion.files]]
            filename = '{path}'
        ", path = path.display()};
        fs::write(dir.join(".bumpversion.toml"), config)?;
        git_commit_all(dir)?;
        let bump = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_bumpversion"))
                .current_dir(dir)
                .args(args)
                .arg("patch")
                .assert()
        };

        for args in [&[][..], &["--dry-run"]] {
            bump(args)
                .failure()
                .stderr(predicate::str::contains("MISSING does not exist"));
        }
        assert_untouched(dir)?;

        bump(&["--ignore-missing-files"]).success();
        assert_eq!(git_stdout(dir, &["show", "HEAD:VERSION"])?, "1.2.4");
        assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    }
    Ok(())
}

/// A file that cannot be written stops the bump before it writes the ones before it.
#[test]
fn test_read_only_file_stops_the_bump_before_it_writes() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"
            files = [{ filename = "A" }, { filename = "B" }]
        "#},
    )?;
    let dir = temp.path();
    fs::write(dir.join("A"), "1.2.3\n")?;
    fs::write(dir.join("B"), "1.2.3\n")?;
    let mut permissions = fs::metadata(dir.join("B"))?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(dir.join("B"), permissions)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["patch", "--allow-dirty"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("io error for"));
    assert_eq!(fs::read_to_string(dir.join("A"))?, "1.2.3\n");
    Ok(())
}

/// A glob can match a named pipe, and opening one would wait for a writer forever.
#[cfg(unix)]
#[test]
fn test_named_pipe_is_an_error_and_is_not_opened() -> eyre::Result<()> {
    let temp = repo_with(
        ".bumpversion.toml",
        indoc! {r#"
            [tool.bumpversion]
            current_version = "1.2.3"

            [[tool.bumpversion.files]]
            glob = "versions/*"
        "#},
    )?;
    let dir = temp.path();
    fs::create_dir(dir.join("versions"))?;
    fs::write(dir.join("versions/a"), "1.2.3\n")?;
    let mkfifo = std::process::Command::new("mkfifo")
        .arg(dir.join("versions/pipe"))
        .status()?;
    assert!(mkfifo.success());

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["patch", "--allow-dirty"])
        .timeout(Duration::from_secs(30))
        .assert()
        .failure()
        .stderr(predicate::str::contains("pipe is not a regular file"));
    assert_eq!(fs::read_to_string(dir.join("versions/a"))?, "1.2.3\n");
    Ok(())
}

/// A report that cannot be printed does not stop the bump, but the command fails and says so.
#[cfg(target_os = "linux")]
#[test]
fn test_output_that_cannot_be_written_is_an_error() -> eyre::Result<()> {
    let temp = armed_repo()?;
    let dir = temp.path();
    git_commit_all(dir)?;
    let full = || fs::OpenOptions::new().write(true).open("/dev/full");

    for args in [
        vec!["--help"],
        vec!["--version"],
        vec!["show", "current_version"],
        vec!["-v", "patch"],
    ] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(&args)
            .stdout(full()?)
            .output()?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(
            stderr.contains("could not write to standard output"),
            "{args:?}: {stderr}"
        );
    }
    assert_eq!(git_stdout(dir, &["show", "v1.2.4:VERSION"])?, "1.2.4");
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");

    // The exit code still reports an error that cannot be printed either.
    fs::write(dir.join(".bumpversion.toml"), "[tool.bumpversion")?;
    for (args, code) in [
        (vec!["show", "current_version"], 1),
        (vec!["--unknown-flag"], 2),
    ] {
        let status = std::process::Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .args(&args)
            .stderr(full()?)
            .status()?;
        assert_eq!(status.code(), Some(code), "{args:?}");
    }
    Ok(())
}

/// The version of an INI config is read and rewritten where the parser finds it, and `show` prints
/// nothing but the value.
#[test]
fn test_ini_config_is_read_and_rewritten_alike() -> eyre::Result<()> {
    // The indented line in brackets is text of the message rather than a section, and a non-breaking
    // space precedes the version.
    let config = |version: &str| {
        formatdoc! {"
            [bumpversion]
            commit = True
            message = Release {{new_version}}

              [skip ci]
            current_version ={no_break_space}{version}
            # 1.2.3 is the first release
        ", no_break_space = '\u{a0}'}
    };
    let temp = repo_with(".bumpversion.cfg", &config("1.2.3"))?;
    let dir = temp.path();
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .args(["show", "current_version"])
        .assert()
        .success()
        .stdout("1.2.3\n");
    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(dir.join(".bumpversion.cfg"))?,
        config("1.2.4")
    );
    assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
    assert_eq!(
        git_stdout(dir, &["log", "-1", "--format=%s|%b"])?,
        "Release 1.2.4|[skip ci]"
    );
    Ok(())
}

/// A misspelled section stops a bump and a read-only command before anything changes, and the error
/// points at the section.
#[test]
fn test_misspelled_ini_section_stops_the_bump() -> eyre::Result<()> {
    for (config_file, section) in [
        (".bumpversion.cfg", "bumpversion:path:OTHER"),
        ("setup.cfg", "bumpverison:file:OTHER"),
        ("release.ini", "bumpversion:OTHER"),
    ] {
        let temp = ini_repo(config_file, section)?;
        let dir = temp.path();
        let head = git_stdout(dir, &["rev-parse", "HEAD"])?;

        for command in [&["patch"][..], &["show", "current_version"]] {
            Command::new(env!("CARGO_BIN_EXE_bumpversion"))
                .current_dir(dir)
                .args(["--color", "never", "--config-file", config_file])
                .args(command)
                .assert()
                .code(1)
                .stderr(predicate::str::contains(format!("{config_file}:8:2")))
                .stderr(predicate::str::contains(format!(
                    "unknown config section `{section}`"
                )));
        }
        assert_eq!(git_stdout(dir, &["status", "--short"])?, "");
        assert_eq!(git_stdout(dir, &["rev-parse", "HEAD"])?, head);
        assert_eq!(git_stdout(dir, &["tag"])?, "");
    }
    Ok(())
}

/// The sections of other tools do not stop the bump, and a labeled section of bumpversion takes
/// effect.
#[test]
fn test_other_ini_sections_do_not_stop_the_bump() -> eyre::Result<()> {
    for (config_file, section, other) in [
        (
            ".bumpversion.cfg",
            "bumpversion:file (label):OTHER",
            "1.2.4",
        ),
        (".bumpversion.cfg", "tool:pytest", "1.2.3"),
        ("setup.cfg", "tox:files:lint", "1.2.3"),
    ] {
        let temp = ini_repo(config_file, section)?;
        let dir = temp.path();

        Command::new(env!("CARGO_BIN_EXE_bumpversion"))
            .current_dir(dir)
            .arg("patch")
            .assert()
            .success();
        assert_eq!(git_stdout(dir, &["show", "v1.2.4:VERSION"])?, "1.2.4");
        assert_eq!(git_stdout(dir, &["show", "v1.2.4:OTHER"])?, other);
    }
    Ok(())
}

/// An INI file that holds only sections of other tools is no config, so the next file is read.
#[test]
fn test_ini_file_of_other_tools_is_no_config() -> eyre::Result<()> {
    let temp = ini_repo("setup.cfg", "tool:pytest")?;
    let dir = temp.path();
    fs::write(
        dir.join(".bumpversion.cfg"),
        indoc! {"
            [tool:pytest]
            testpaths = tests

            [bumpversion-release]
            deps = twine
        "},
    )?;
    git_commit_all(dir)?;

    Command::new(env!("CARGO_BIN_EXE_bumpversion"))
        .current_dir(dir)
        .arg("patch")
        .assert()
        .success();
    assert_eq!(git_stdout(dir, &["show", "v1.2.4:VERSION"])?, "1.2.4");
    Ok(())
}

/// A repository at `1.2.3` that releases `VERSION`, with `section` in its INI config as well.
fn ini_repo(config_file: &str, section: &str) -> eyre::Result<tempfile::TempDir> {
    let temp = repo_with(
        config_file,
        &formatdoc! {"
            [bumpversion]
            current_version = 1.2.3
            commit = True
            tag = True

            [bumpversion:file:VERSION]

            [{section}]
        "},
    )?;
    fs::write(temp.path().join("VERSION"), "1.2.3\n")?;
    fs::write(temp.path().join("OTHER"), "1.2.3\n")?;
    git_commit_all(temp.path())?;
    Ok(temp)
}
