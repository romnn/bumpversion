# Changelog

## Unreleased

## v0.1.0

- **Log lines go to stderr instead of stdout.** `VERSION=$(bumpversion show current_version)` no longer captures warnings.
- **`--color` controls the colors of the whole report.** The diffs used to follow the terminal and `CLICOLOR_FORCE` instead.
- **`--config-file` accepts a relative path.** The config's own `current_version` used to stay behind while the files were bumped.
- **Globs in the config are relative to the directory `--dir` names.** They used to be matched in the directory the command runs in, where they usually found nothing. A glob without a match now prints a warning.
- **The verbose report leaves out hook stages without hooks.**
- **A bump that commits stops before it rewrites anything when git does not track one of the files.** A first bump with a new `.bumpversion.toml` used to rewrite every file and then fail. A dry run reports it as well.
- **`ignore_missing_files` and `--ignore-missing-files` work for relative paths.** Such a file used to fail every command, `show` included.
- **`-a`, `--commit-all` commits every modified tracked file with the bump.** The config key is `commit_all`, and it implies `--allow-dirty`.
- **A `--no-` flag overrides the environment variable that enables the setting.** `--no-tag` used to lose against `BUMPVERSION_TAG=true`. `BUMPVERSION_TAG=false` now also overrides `tag = true` in the config, and so do the other variables that have a `--no-` counterpart.
- **A bump updates the config file wherever it is in the repository, and only there.** A symlinked config used to stay at the old version in the release commit, as did one above the directory `--dir` names. A config outside the repository no longer fails a bump that commits.
- **A new file that is named in both `[[files]]` and `additional_files` is committed.** The bump used to refuse it.
- **Every command works when no release tag is in the history of the current commit.** They used to fail when the tags are on another branch or missing from a shallow clone, and without any tag when Git speaks another language than English.
- **`tag_name` accepts the same placeholders as `message`.** One besides `{new_version}`, such as in `v{new_major}.{new_minor}`, used to stop every command.
- **The version of the last release is what its tag has in place of `{new_version}`.** With a `parse` that starts with `^` or `(?x)`, it used to include the rest of the tag.
- **A tag without a version, such as a `v1` that moves along with the releases, no longer counts as the last release.**
- **`{commit_sha}` and `BVHOOK_COMMIT_SHA` are the commit alone.** On a clean tree, a line break used to follow it. They are now also set before the first release.
- **An environment variable that is not valid UTF-8 no longer crashes every command.**
- **An invalid date format in a template and output that cannot be printed are reported as errors.** They used to panic or to be ignored. A bump finishes before it reports that its output is incomplete.
- **More mistakes in the config stop the bump before it rewrites a file.** These are a template that cannot be rendered, an invalid pattern in `additional_files` and a `tag_name` with a leading dash or with characters that git refs do not allow, such as a space.
- **`{current_version}`, `{new_version}` and their components, such as `{new_major}`, are filled into hook commands**, as in bump-my-version. A hook used to get the braces. Other braces, such as `${VAR}`, stay.
- **Hooks also get `BVHOOK_NEW_TAG` and `BVHOOK_SHORT_COMMIT_SHA`, and templates accept `{short_commit_sha}`.**
- **A hook with an apostrophe in a comment runs.** It used to be refused as an unclosed quote.
- **A `commit_args` with an unclosed quote is an error.** It used to be ignored.
- **When an absolute `filename` is a symlink, the file it leads to is part of the release commit.** Only the link was staged, so the commit left the change out.
- **Reading an INI config prints nothing to stdout.** `VERSION=$(bumpversion show current_version)` used to capture lines such as `=> section: bumpversion` as well.
- **A non-breaking space before a value in an INI config no longer crashes every command.**
- **Breaking: A line in an INI config that is indented farther than the option above it continues the value, also when it is in brackets.** An indented `[skip ci]` in a multi-line `message` used to start a section. Section headers belong at the start of the line.
- **A bump rewrites the `current_version` of an INI config where it reads it.** With a key in upper case, a line ending in a carriage return alone or a second `[bumpversion]` section, the config used to stay at the old version or another line changed.
- **Breaking: A misspelled bumpversion section in an INI config stops the bump.** With one such as `[bumpversion:path:VERSION]` or `[bumpverison:file:VERSION]`, the release could go ahead without that file.
- **Breaking: A misspelled key in the config stops every command.** With `commits = true`, a bump used to go ahead without a commit. Any other unknown key prints a warning.
- **Breaking: The options under `[DEFAULT]` in an INI config apply to every section that does not set them**, as in bump-my-version. They used to be ignored, and so did options before the first section, which now count as defaults too.
- **Breaking: `regex = True` in `[bumpversion]` of an INI config applies to the file sections before it as well.** Their `search` used to be taken literally. Set `regex = False` in a file section whose `search` is literal text.
- **Breaking: `search` and `regex` are inherited separately.** A file entry that sets only `regex` applies it to the global `search`, and `--regex` applies to a `search` from the config.
- **Breaking: With `regex = true`, `replace` refers to capture groups as Python does.** Write `\1` or `\g<name>` instead of `$1` or `${name}`. An unknown group is an error.
- **Breaking: A `.` in a regex `search` also matches a line break**, as in bump-my-version. Write `[^\n]*` instead of `.*` to stay on the line.
- **A `search` with several lines matches in a file with Windows line endings**, which the file keeps.
- **Breaking: When an INI section sets an option under both of its names, the one that bump-my-version knows wins.** These are `message` before `commit_message` and `sign_tags` before `sign_tag`.
- **A date in `pyproject.toml` no longer stops every command.** The file used to be unreadable with one in any table.
- **Breaking: Whitespace and `#` comments in `parse` are ignored**, as in bump-my-version, so a long pattern can be spread over lines. Write a literal space as `\ ` and a literal `#` as `\#`.
- **A version that does not match `parse` is named in the error, together with the pattern.** The error used to be `version is empty`.
- **The whitespace around a value and around each item of a list in an INI config is not part of it.** `values = alpha, final` used to give a component ` final`, and a `replace` that starts on the line below its key used to add an empty line.
- **An empty item in a list of an INI config is no item.** An empty `additional_files`, or one with a comma at its end, used to commit every change in the repository.
- **`parse = None` and `values = None` in an INI config mean unset**, as for every other option.
- **Breaking: A bump stops before it rewrites anything when a configured file does not contain the searched text**, as in bump-my-version. The release used to go ahead without that file. Set `ignore_missing_version = true` or pass `--ignore-missing-version` to allow it.
- **`moveable_tags`, `push_tag` and `allow_dirty_files` work as in bump-my-version.** They used to be ignored with a warning, so a tag such as `v1` stayed on an old release.
- **A placeholder can pad a number with zeros, as in `{month:02d}`.** A version such as `2026.04` could not be bumped.
- **A component with a `calver_format` gets the date of the bump**, as in bump-my-version. Its first number used to go up, so a release in `2026.11.3` became `2027.11.3`.
- **A bump no longer resets a component with `always_increment`.** A patch bump of `1.2.3+45` used to give `1.2.4+0` instead of `1.2.4+46`.
- **A bump resets the components behind an `independent` one.** They used to keep their values.
- **A file that holds the version as the config spells it is bumped.** With `current_version = "1.2"` and a `serialize` that writes `1.2.0`, a file with `1.2` used to stay as it was. With `current_version = "1.2.0"` and a `serialize` that writes `1.2`, a file with `1.2.0` used to become `1.2.1.0`.
- **Files named on the command line are bumped**, as in `bumpversion bump patch VERSION`. They used to be ignored. `major`, `minor` and `patch` accept files as well.
- **Breaking: `included_paths` and `excluded_paths` work with relative paths**, and with any path that leads to the file. A relative one used to have no effect.
- **Breaking: A wildcard in a glob skips hidden files and directories**, as in bump-my-version. Spell out the dot to match them, as in `.github/*.yaml`.
- **Breaking: `glob_exclude` patterns are matched against the files that `glob` found.** One such as `vendor/**` used to exclude nothing.
- **Breaking: A bump whose tag already exists stops before it rewrites anything.** It used to commit without the tag. Pass `--no-tag` for that.
- **Breaking: A `$` in `replace` is a literal dollar sign.** `$version = "{new_version}"` used to lose `$version`. Write `$` instead of `$$`.
- **A config file that is one of its own version files is updated once.** A bump from `1.2` to `1.2.1` used to leave `current_version = 1.2.1.1` in it.
- **Breaking: The config's `current_version` always becomes the new version.** The global `search` and `replace` used to be applied to it, so a `search` such as `version: {current_version}` left it at the old version.
- **Breaking: A bump with the config in `pyproject.toml` also sets the static `version` under `[project]`**, as in bump-my-version, if it is the current version. It used to need a file entry.
- **A bump keeps the line endings of a TOML config, and a comment behind its `current_version`.**
- **Breaking: `include_bumps` and `exclude_bumps` limit a file entry to the bumps of some components**, as in bump-my-version. They used to be ignored, so every bump changed the file.

## v0.0.14

- **New and renamed files under a path in `additional_files` are part of the release commit.** Only changes to files that git already tracked used to be staged. Every untracked file under a listed path is now committed.

## v0.0.13

- **`additional_files` accepts globs**, such as `docs/*/generated`. A matched directory is staged with the files in it, and a glob without a match prints a warning.
- **A mistake in the config is reported at its line and column.** Only the message used to be printed.
- **Expected failures are readable errors instead of a crash report.** With uncommitted changes in the repository, for example, the error lists the files and names `--allow-dirty`.
- **When git cannot stage or commit the release files, the error shows the git command, its output and how to resume.**

## v0.0.12

- **`bumpversion finalize` commits and tags a bump that was interrupted**, such as by a failed pre-commit hook. It does not rewrite the files again.
- **A failed pre-commit hook is reported with its exit code, its output and how to resume.**

## v0.0.11

- **A failed hook no longer prints the environment variables.** The error used to contain all of them, credentials included.

## v0.0.10

- **`cargo bumpversion` no longer drops its first argument.** `cargo bumpversion patch` used to fail, while `cargo bumpversion --dry-run patch` and `cargo bumpversion show-bump major` bumped the version for real.
- **A hook runs as the whole command it is.** Only its first word used to run, so `echo hi` printed an empty line.
- **`BVHOOK_NEW_VERSION_TAG` is the tag that the bump creates.** It used to be the tag of the last release.
- **`--config-file` is used.** It used to be ignored.
- **A bump updates `current_version` in an INI config.** It used to stay at the old version.
- **`first_value` and `depends_on` of a version component take effect.** They used to be ignored.
- **`--regex` and `--no-regex` control whether `search` is a regular expression, and take no value.** They used to have no effect, while `--allow-dirty` turned regular expressions on.
- **`--tag-message` sets the message of the tag.** It used to be ignored.
- **`RUST_LOG` sets the log filter.** Every value used to be refused as invalid.
- **Files are changed, reported and staged in the same order on every run.**
- **There are precompiled binaries for Windows on ARM, and the Linux binaries are statically linked.** The Linux binaries used to need glibc.
- **The documentation has [its own site](https://romnn.github.io/bumpversion/).**

## v0.0.9

- **The Homebrew casks declare support for Linux next to macOS.**

## v0.0.8

- **`bumpversion show` prints values such as `current_version`, and `bumpversion show-bump <component>` prints the version that a bump would lead to.** Neither changes a file.
- **`bumpversion bump <component>` is another way to write `bumpversion <component>`.**
- **Options are accepted after the component as well**, as in `bumpversion patch --dry-run`.
- **A component with a list of `values` can be bumped**, such as from `1.2.3-alpha` to `1.2.3-beta`. It used to crash.
- **A bump resets the components behind the bumped one to `0`, or to the first of their `values`.** They used to be left out, so a minor bump of `0.0.4` wrote `0.1.`.
- **A directory with a `Cargo.toml` and no bumpversion config no longer causes a crash.**

## v0.0.7

- **The Homebrew casks remove the quarantine flag only on macOS.** The step used to look for a macOS tool on Linux too.

## v0.0.6

- **The Homebrew formulas are now casks.** Install them with `brew install --cask romnn/tap/bumpversion` or `brew install --cask romnn/tap/cargo-bumpversion`.

## v0.0.5

- **There are precompiled binaries for Linux, macOS and Windows, and Homebrew formulas**, for both `bumpversion` and `cargo-bumpversion`.

## v0.0.4

- **The command line tools are on crates.io.** `cargo install bumpversion-cli` installs both `bumpversion` and `cargo-bumpversion`.

## v0.0.3

- **The `bumpversion` library is on crates.io.**

## v0.0.2

The first tagged version, which was not published: a Rust implementation of [bump-my-version](https://github.com/callowayproject/bump-my-version).

- **`bumpversion major`, `minor` and `patch` update the version in every configured file**, and can commit and tag the release.
- **The config is read from `.bumpversion.toml`, `pyproject.toml`, `.bumpversion.cfg` or `setup.cfg`.**
- **Hooks run before the bump, before the commit and after it.**
