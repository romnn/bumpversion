---
title: CLI reference
description: Every flag, the verbosity levels, the exit codes, and the errors bumpversion prints most often.
weight: 3
---

# CLI reference

Every flag below is global, except `-V, --version`: it is accepted at the top level and on every subcommand. Most flags also
read an environment variable named `BUMPVERSION_` plus the flag name in upper snake case, so
`--tag-name` reads `BUMPVERSION_TAG_NAME`. The exceptions are `-v`, `-q`, `-h` and `-V`, which read no
variable, and `--log`, which reads `BUMPVERSION_LOG_LEVEL`.

## General

| Flag | Environment variable | Meaning |
| --- | --- | --- |
| `--dir <path>` | `BUMPVERSION_DIR` | The repository directory to run in. Defaults to the current directory. |
| `--config-file <path>` | `BUMPVERSION_CONFIG_FILE` | Read this file instead of searching. See [Config file formats]({{< ref "/docs/configuration/formats.md#using-another-file-name" >}}). |
| `--color <choice>` | `BUMPVERSION_COLOR` | `auto`, `always`, `always-ansi` or `never`. `auto` colors the output only when stdout is a terminal. |
| `-v`, `--verbose` | | Print more of the report. Repeat it for more detail. See [Verbosity](#verbosity). |
| `-q`, `--quiet` | | Print no report, which is the default. Cannot be combined with `-v`. |
| `--log <level>` | `BUMPVERSION_LOG_LEVEL` | The level of diagnostics, such as warnings. Defaults to `WARN`. `RUST_LOG` overrides it when set. |
| `-h`, `--help` | | Print the help. |
| `-V`, `--version` | | Print the version. |

## Version

| Flag | Environment variable | Meaning |
| --- | --- | --- |
| `--current-version <version>` | `BUMPVERSION_CURRENT_VERSION` | The version to bump from, overriding the config. |
| `--new-version <version>` | `BUMPVERSION_NEW_VERSION` | The version to write, skipping component selection. |
| `--parse <regex>` | `BUMPVERSION_PARSE` | The regex that parses the version string. |
| `--serialize <pattern>` | `BUMPVERSION_SERIALIZE` | How to format the components back into a version. Repeat the flag for several patterns. |

## Files

| Flag | Environment variable | Meaning |
| --- | --- | --- |
| `--search <template>` | `BUMPVERSION_SEARCH` | The string to search for. |
| `--replace <template>` | `BUMPVERSION_REPLACE` | The string to replace it with. |
| `--regex`, `--no-regex` | `BUMPVERSION_REGEX`, `BUMPVERSION_NO_REGEX` | Treat `--search` as a regex, or do not. Without a search from `--search` or `BUMPVERSION_SEARCH`, they have no effect. |
| `--no-configured-files` | `BUMPVERSION_NO_CONFIGURED_FILES` | Skip the files named in the config. Only the config file is rewritten. |
| `--ignore-missing-files`, `--no-ignore-missing-files` | `BUMPVERSION_IGNORE_MISSING_FILES`, `BUMPVERSION_NO_IGNORE_MISSING_FILES` | Have no effect yet. See [Files to rewrite]({{< ref "/docs/configuration/files.md#missing-files-and-missing-versions" >}}). |
| `--ignore-missing-version`, `--no-ignore-missing-version` | `BUMPVERSION_IGNORE_MISSING_VERSION`, `BUMPVERSION_NO_IGNORE_MISSING_VERSION` | Have no effect yet. |

## Version control

| Flag | Environment variable | Meaning |
| --- | --- | --- |
| `-n`, `--dry-run` | `BUMPVERSION_DRY_RUN` | Write nothing; only report. |
| `--allow-dirty`, `--no-allow-dirty` | `BUMPVERSION_ALLOW_DIRTY`, `BUMPVERSION_NO_ALLOW_DIRTY` | Proceed on a tree with uncommitted changes, or refuse to. |
| `--commit`, `--no-commit` | `BUMPVERSION_COMMIT`, `BUMPVERSION_NO_COMMIT` | Commit the release, or do not. |
| `--tag`, `--no-tag` | `BUMPVERSION_TAG`, `BUMPVERSION_NO_TAG` | Create the tag, or do not. |
| `--sign-tags`, `--no-sign-tags` | `BUMPVERSION_SIGN_TAGS`, `BUMPVERSION_NO_SIGN_TAGS` | Sign the tag, or do not. |
| `--tag-name <template>` | `BUMPVERSION_TAG_NAME` | The tag name. Accepts `{new_version}` only. |
| `--tag-message <template>` | `BUMPVERSION_TAG_MESSAGE` | The tag message. |
| `-m`, `--message <template>` | `BUMPVERSION_MESSAGE` | The commit message. |
| `--commit-args <args>` | `BUMPVERSION_COMMIT_ARGS` | Extra arguments for `git commit`. |

Each `--x` and `--no-x` pair overrides the matching config key for one run. Without either flag, the
config value stands.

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

| Message | Cause |
| --- | --- |
| `no bumpversion configuration found in <dir>` | None of the four config files has a usable section. |
| `working directory is not clean` | A tracked file has uncommitted changes. Commit them, or pass `--allow-dirty`. |
| `missing version component to bump` | No component was named and no `--new-version` was given. |
| `"<name>" is not a version component; expected one of [...]` | The first argument is not a component of `parse`. |
| `missing current version` | No `current_version` in the config or on the command line. |
| `could not parse current version "<version>"` | `current_version` does not match `parse`. |
| `config file <path> does not exist` | `--config-file` names a file that is not there. |
| `git command failed with exit code 128` | The command ran outside a Git repository. |

## Requirements

bumpversion runs `git` for every command, `show` included, so every command must run inside a Git
repository. Outside one, the run stops with `git command failed with exit code 128`, followed by git's
own message.
