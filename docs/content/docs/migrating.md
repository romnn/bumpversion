---
title: Moving from bump-my-version
description: Switch a project from bump-my-version or bump2version to bumpversion, check the result before the first release, and see what is not supported yet.
weight: 7
---

# Moving from bump-my-version

`bumpversion` reads the config files that bump-my-version and bump2version use, in place, so most
projects switch by installing it and running the same commands. This page shows how to check a
project before its first release, and lists the settings that do not work yet.

## Check the project before the first release

Run these in the repository, in order. None of them writes anything:

1. `bumpversion show current_version` prints the version. Check that it comes from the file you
   expect.
2. `bumpversion show files` lists every file a bump rewrites, with globs expanded.
3. `bumpversion --dry-run --verbose patch` prints each file's diff, the commit and the tag.

The config is read from the first of `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` and
`setup.cfg` that has a `bumpversion` section, and only from that one. A project that kept settings
in two of them sees only the first.
[Config file formats]({{< ref "/docs/configuration/formats.md" >}}) has the order and both layouts.

## Commands

The bump-my-version commands carry over like this:

- **`bump-my-version bump patch`** becomes `bumpversion bump patch`, or the shorthand
  `bumpversion patch`.
- **`show` and `show-bump`** work as before.
- **`replace` and `sample-config`** do not exist: use `--dry-run` to preview, and write the config
  by hand from [Getting started]({{< ref "/docs/getting-started.md#2-write-bumpversiontoml" >}}).

## What is not supported yet

| Setting | What happens |
| --- | --- |
| `calver_format` and CalVer versions | Accepted, but not formatted. See [Dates in a version]({{< ref "/docs/configuration/versioning.md#dates-in-a-version" >}}). |
| `ignore_missing_files`, `ignore_missing_version` | No effect: a missing file fails the run, and a file without the version is left as it is. See [Files to rewrite]({{< ref "/docs/configuration/files.md#missing-files-and-missing-versions" >}}). |
| `no_configured_files` in the config | No effect. The `--no-configured-files` flag works. |
| `glob_exclude` in an INI file | Not read. Move the config to TOML to use it. |
| `tag_name` with placeholders other than `{new_version}` | Every command fails, `show` included. See [Messages and tag names]({{< ref "/docs/configuration/vcs.md#messages-and-tag-names" >}}). |
| Settings in `Cargo.toml` | Not read. Use `.bumpversion.toml`, as [Rust projects]({{< ref "/docs/rust.md" >}}) shows. |

A misspelled INI section, such as `[bumpversion:path:VERSION]` or `[bumpverison:file:VERSION]`
instead of `[bumpversion:file:VERSION]`, is an error. bump-my-version ignores it, so the file may be
left unchanged. [INI]({{< ref "/docs/configuration/formats.md#ini" >}}) says which sections count as
misspelled.

An INI config, `setup.cfg` or `.bumpversion.cfg`, also makes the reader print lines that start with
`=>` to stdout, before the output of `bumpversion show`. [Inspecting values]({{< ref "/docs/commands/show.md#show" >}})
shows how a script keeps only the value.

A bump prints no report unless you pass `-v`; see
[Verbosity]({{< ref "/docs/commands/cli-reference.md#verbosity" >}}).
