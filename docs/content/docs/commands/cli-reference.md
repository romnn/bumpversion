---
title: CLI reference
description: Every flag, the verbosity levels, the exit codes, and the errors bumpversion prints most often.
weight: 3
---

# CLI reference

Every flag is accepted before the command and after it, except `-V`, which works only before it.

A flag can also be set through an environment variable named `BUMPVERSION_` plus the flag name in
upper snake case: `--tag-name` reads `BUMPVERSION_TAG_NAME`, and `--no-commit` reads
`BUMPVERSION_NO_COMMIT`. There are two exceptions:

- **`-v`, `-q`, `-h` and `-V`** read none.
- **`--log`** reads `BUMPVERSION_LOG_LEVEL`.

## General

| Flag | Meaning |
| --- | --- |
| `--dir <path>` | The repository directory to run in. Defaults to the current directory. |
| `--config-file <path>` | Read this file instead of searching. See [Config file formats]({{< ref "/docs/configuration/formats.md#using-another-file-name" >}}). |
| `--color <choice>` | `auto`, `always`, `always-ansi` or `never`. `auto` colors the report only when stdout is a terminal, and log messages only when stderr is one. |
| `-v`, `--verbose` | Print more of the report. Repeat it for more detail. See [Verbosity](#verbosity). |
| `-q`, `--quiet` | Print no report, which is the default. Cannot be combined with `-v`. |
| `--log <level>` | The level of diagnostics, such as warnings, which go to stderr. Defaults to `WARN`. `RUST_LOG` overrides it when set. |
| `-h`, `--help` | Print the help. |
| `-V`, `--version` | Print the version. |

## Version

| Flag | Meaning |
| --- | --- |
| `--current-version <version>` | The version to bump from, overriding the config. |
| `--new-version <version>` | The version to write, skipping component selection. |
| `--parse <regex>` | The regex that parses the version string. |
| `--serialize <pattern>` | How to format the components back into a version. Repeat the flag for several patterns. |

## Files

The arguments after the component name files, as in `bumpversion patch VERSION`. See
[Naming files]({{< ref "/docs/commands/bump.md#naming-files" >}}).

| Flag | Meaning |
| --- | --- |
| `--search <template>` | The string to search for. |
| `--replace <template>` | The string to replace it with. |
| `--regex`, `--no-regex` | Treat the search as a regex, or do not. An entry that sets `regex` itself keeps its value. |
| `--no-configured-files` | Skip the files named in the config. Only the config file and the files named on the command line are rewritten. |
| `--ignore-missing-files`, `--no-ignore-missing-files` | Go on when a configured file does not exist, or do not. An entry that sets `ignore_missing_files` itself keeps its value. |
| `--ignore-missing-version`, `--no-ignore-missing-version` | Go on when a file does not contain the version, or do not. An entry that sets `ignore_missing_version` itself keeps its value. |

## Version control

| Flag | Meaning |
| --- | --- |
| `-n`, `--dry-run` | Write nothing; only report. |
| `--allow-dirty`, `--no-allow-dirty` | Proceed on a tree with uncommitted changes, or refuse to. |
| `--commit`, `--no-commit` | Commit the release, or do not. |
| `-a`, `--commit-all`, `--no-commit-all` | Commit every modified tracked file with the release, or only its own files. See [Committing other changes too]({{< ref "/docs/configuration/vcs.md#committing-other-changes-too" >}}). |
| `--tag`, `--no-tag` | Create the tag, or do not. |
| `--sign-tags`, `--no-sign-tags` | Sign the tag, or do not. |
| `--tag-name <template>` | The tag name. |
| `--tag-message <template>` | The tag message. |
| `-m`, `--message <template>` | The commit message. |
| `--commit-args <args>` | Extra arguments for `git commit`. |

Each `--x` and `--no-x` pair overrides the matching config key for one run. Either flag
also overrides the environment variables of the pair, and when both are given, `--x` wins. Of the
variables, `BUMPVERSION_X` counts whether it is `true` or `false`, and `BUMPVERSION_NO_X` counts only
when it is `true` and `BUMPVERSION_X` is not set. Without a flag or a variable, the config value stands.

## Verbosity

The report is off by default, and this is the most surprising thing about the tool:

| Flags | Output |
| --- | --- |
| *(none)* | Nothing on success. Errors are still printed. |
| `-q` | The same as none. |
| `-v` | The full report: versions, one block per file, hooks, commit and tag. |
| `-vv` | Adds the components under each version. |
| `-vvv` | The same as `-vv`. |

`-q` and `-v` cannot be combined. Doing so is a usage error, and it exits with `2`.

`--log` is separate from the report. It controls the diagnostics, such as warnings. It defaults to
`WARN`, which is why a configured version that differs from the last tag shows up even in a silent run:

```text
 WARN bumpversion::common: version 1.4.2 from config does not match last tagged version (1.4.3)
```

Set `RUST_LOG` to use a `tracing` filter instead, for example `RUST_LOG=bumpversion=debug`.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success. Also `--help`, `--version`, and a `show` that names an unknown variable. |
| `1` | The run failed. This covers a missing config file, a dirty tree, an unknown or missing component, a missing current version, and a hook that failed. |
| `2` | The command line could not be parsed: an unknown flag, an invalid `--color` value, or `-q` with `-v`. |

Only these three codes exist. A script that needs to tell a dirty tree from a missing config file has
to read the message.

## Common errors

Each entry starts with the message, so a search for it lands here.

### `no bumpversion configuration found in <dir>`

None of the four config files has a usable section. Run in the repository root, or pass `--dir` or `--config-file`.

### `working directory is not clean`

A tracked file has uncommitted changes. Commit them, or pass `--allow-dirty`.

### `failed to find every release file in git with exit code <code>`

The config file or a configured file is not tracked by git. No version was written yet. Commit the files that git's message names, then bump again.

### `missing version component to bump`

No component was named. Name one, such as `patch`, or pass `--new-version`.

### `"<name>" is not a version component; expected one of [...]`

The first argument is not a component of `parse`. Use one of the names the message lists.

### `missing current version`

No `current_version` in the config. Add it, or pass `--current-version`.

### ``version "<version>" does not match `parse`: <pattern>``

The current or the new version does not match `parse`. Fix the version, or the [`parse` pattern]({{< ref "/docs/configuration/versioning.md" >}}).

### `the component has already the maximum value among [...] and cannot be bumped`

The component is at the last of its `values`. Bump a component above it instead.

### `io error for <path>`

A configured `filename` does not exist. Fix the entry; see [Files to rewrite]({{< ref "/docs/configuration/files.md#missing-files-and-missing-versions" >}}).

### `failed to template <template>`

The template names a placeholder it does not accept. The [placeholders]({{< ref "/docs/configuration/reference.md#placeholders" >}}) list what each template takes.

### `<stage> hook failed with exit code <code>`

A setup, pre-commit or post-commit hook exited with an error. [Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}) says what each one leaves behind.

### `failed to create the release commit with exit code <code>`

`git commit` failed, and the rewritten files are staged. [Finish or undo the release]({{< ref "/docs/recovering.md#the-commit-fails-the-changes-are-staged" >}}).

### `version <version> is already tagged`

`finalize` found the release already tagged, so there is nothing to finish.

### `cannot finalize without a previous tagged version`

`finalize` needs a tag for the previous release. Tag the commit that holds it.

### `config file <path> does not exist`

`--config-file` names a file that is not there. Fix the path.

### `git command failed with exit code 128`

Every command runs `git`, `show` included, and this one ran outside a Git repository. Git's own message follows. Run it inside a repository, or pass `--dir`.
