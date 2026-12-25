---
title: Key reference
description: Every configuration key with its type and default, the templates and the placeholders each one accepts, and which keys have no effect yet.
weight: 6
---

# Key reference

Every configuration key, with its type and default. Keys are written as they appear in a TOML file.
The INI layout uses the same names, with different sections; see
[Config file formats]({{< ref "/docs/configuration/formats.md#ini" >}}). Most global
settings also have a command-line flag, listed in the [CLI reference]({{< ref "/docs/commands/cli-reference.md" >}}).

A key with a typing mistake, such as `commits` or `commit-args`, is an error. Any other key that is not
on this page is ignored with a warning.

## Global keys

These live in `[tool.bumpversion]` (TOML) or `[bumpversion]` (INI).

### Version

| Key | Type | Default |
| --- | --- | --- |
| `current_version` | string | None. The run fails with `missing current version` when it is not set. |
| `parse` | regex | `(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)` |
| `serialize` | string or list | `["{major}.{minor}.{patch}"]` |

### Search and replace

| Key | Type | Default |
| --- | --- | --- |
| `search` | template | `{current_version}` |
| `replace` | template | `{new_version}` |
| `regex` | bool | `false`. `true` treats `search` as a regex, and `replace` as its replacement. |
| `ignore_missing_files` | bool | `false`. `true` lets a bump go on when a configured file does not exist. |
| `ignore_missing_version` | bool | `false`. `true` lets a bump go on when a file does not contain the version. |
| `no_configured_files` | bool | `false`. Has no effect in the config file; use `--no-configured-files` on the command line. |

### Paths

| Key | Type | Default |
| --- | --- | --- |
| `included_paths` | list of paths | None |
| `excluded_paths` | list of paths | None |
| `additional_files` | list of paths or glob patterns | None |

The keys take different paths:

- **`excluded_paths`** leaves out files that the entries name, and **`included_paths`** keeps a file
  that is also excluded. Neither takes a glob pattern.
- **`additional_files`** lists files to stage with the release commit without rewriting them; see
  [Files to rewrite]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}}).

### Version control

| Key | Type | Default |
| --- | --- | --- |
| `commit` | bool | `false` |
| `commit_all` | bool | `false` |
| `tag` | bool | `false` |
| `sign_tags` (alias `sign_tag`) | bool | `false` |
| `push_tag` | bool | `false` |
| `moveable_tags` | list of templates | `[]` |
| `allow_dirty` | bool | The value of `commit_all` |
| `allow_dirty_files` | list of glob patterns | `[]` |
| `dry_run` | bool | `false` |
| `message` (alias `commit_message`) | template | `Bump version: {current_version} → {new_version}` |
| `tag_name` | template | `v{new_version}` |
| `tag_message` | template | `Bump version: {current_version} → {new_version}` |
| `commit_args` | string | None |

### Hooks

| Key | Type | Default |
| --- | --- | --- |
| `setup_hooks` | list of strings | `[]` |
| `pre_commit_hooks` | list of strings | `[]` |
| `post_commit_hooks` | list of strings | `[]` |

## Per-file keys

These go in a `[[tool.bumpversion.files]]` entry. Exactly one of `filename` and `glob` is required.

| Key | Type | Notes |
| --- | --- | --- |
| `filename` | string | A path, relative to the directory `bumpversion` runs in or `--dir` names. |
| `glob` | string | A glob pattern. Wildcards match regardless of case. |
| `glob_exclude` | string or list | Paths to drop from a glob's matches. TOML only. |
| `include_bumps` | string or list | The components whose bumps change the file. The default is all of them. |
| `exclude_bumps` | string or list | The components whose bumps leave the file as it is, even if `include_bumps` names them. |
| `parse` | regex | Overrides the global value for this file. |
| `serialize` | string or list | Overrides the global value for this file. |
| `search` | template | Overrides the global value for this file. |
| `replace` | template | Overrides the global value for this file. |
| `regex` | bool | Overrides the global value for this file. |
| `ignore_missing_files` (alias `ignore_missing_file`) | bool | Overrides the global value for this file. |
| `ignore_missing_version` | bool | Overrides the global value for this file. |

Only these keys are per file. `tag`, `commit`, the hooks and the message templates are global.

## Per-component keys

These go in `[tool.bumpversion.parts.<name>]`, where `<name>` is a named capture group of `parse`.

| Key | Type | Notes |
| --- | --- | --- |
| `values` | list of strings | The allowed values, in order. Without it the component is numeric. |
| `optional_value` | string | The value that may be left out of the serialized version. |
| `independent` | bool | The component does not reset when a higher component is bumped. |
| `first_value` | string | The value a reset goes to. Defaults to the first entry of `values`, or to `0`. |
| `always_increment` | bool | Increments the component on every bump. The default is `true` for a component with a `calver_format`. |
| `depends_on` | string | The component this one depends on. |
| `calver_format` | string | Makes the component the [date]({{< ref "/docs/configuration/versioning.md#dates-in-a-version" >}}) of the bump, such as `{YYYY}.{MM}`. |

## Placeholders

Templates fill in placeholders written in braces, such as `{new_version}`. Each template accepts a
different set:

| Template | Accepts |
| --- | --- |
| `search`, `replace`, `message`, `tag_name`, `tag_message` | Every placeholder below, except the bare component names such as `{major}`. |
| `serialize` | The bare component names, such as `{major}`, and `{now}` or `{utcnow}` with a format. |

### Versions

| Placeholder | Value |
| --- | --- |
| `{current_version}` | The version before the bump. |
| `{new_version}` | The version after the bump. |
| `{current_<part>}` | One per component, such as `{current_major}`. |
| `{new_<part>}` | One per component, such as `{new_minor}`. |

Inside a `serialize` pattern, the bare component names are available too: `{major}`, `{minor}`,
`{patch}`, and any other capture group of `parse`.

### Repository

| Placeholder | Value |
| --- | --- |
| `{tool}` | Always `git`. |
| `{commit_sha}` | The current commit. |
| `{short_commit_sha}` | The first seven characters of the current commit. |
| `{distance_to_latest_tag}` | The number of commits since the most recent tag. |
| `{current_tag}` | The most recent tag. |
| `{branch_name}` | The current branch. |
| `{short_branch_name}` | The branch name, shortened. |
| `{repository_root}` | The absolute path of the repository root. |
| `{dirty}` | `true` or `false`. |

### Time and environment

| Placeholder | Value |
| --- | --- |
| `{now}` | The local time, in RFC 3339. |
| `{utcnow}` | The UTC time, in RFC 3339. |
| `{$VAR}` | The value of the environment variable `VAR`, such as `{$CI_PIPELINE_ID}`. |

`{now}` and `{utcnow}` take a [chrono](https://docs.rs/chrono/latest/chrono/format/strftime/index.html)
format after a colon:

```toml
message = "chore(release): {new_version} on {utcnow:%Y-%m-%d}"
```

### Numbers

`{name:02d}` pads a number with zeros, here to two digits, in every template. With
`serialize = ["{year}.{month:02d}"]`, a bump of `month` takes `2026.04` to `2026.05`.

### Escapes

| Placeholder | Value |
| --- | --- |
| `{#}` | A literal `#`. |
| `{;}` | A literal `;`. |

These exist because `#` and `;` start a comment in INI files. Write `{{` and `}}` for literal braces.

A placeholder that the template does not accept fails the run, with `failed to template <template>`
and `missing argument "<name>"`. It does not become an empty string, so a typo cannot produce a wrong
tag quietly.
