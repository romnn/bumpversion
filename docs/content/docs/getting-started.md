---
title: Getting started
description: Install bumpversion, write a config file for a project, and make a first version bump in a Git repository.
weight: 1
aliases:
  - /docs/introduction/
  - /docs/installation/
  - /docs/quick-start/
---

# Getting started

This takes a project from installing bumpversion to its first bump: a config file, a preview of
every change, and the bump itself, which commits and tags the result. It assumes a Git repository in
which the version appears in a few files.

## 1. Install bumpversion

Homebrew installs a prebuilt binary, the quickest option. Cargo compiles from source, so it takes
longer.

{{< tabs group="install" >}}
{{< tab name="brew" label="Homebrew" >}}
```bash
brew install --cask romnn/tap/bumpversion
```
{{< /tab >}}
{{< tab name="cargo" label="Cargo" >}}
```bash
cargo install --locked bumpversion-cli
```
{{< /tab >}}
{{< /tabs >}}

Prebuilt archives for Linux, macOS and Windows are also attached to each
[GitHub release](https://github.com/romnn/bumpversion/releases).

Check that the binary runs:

```bash
bumpversion --version
```

## 2. Start in a Git repository

bumpversion runs `git` for every command, so run it inside a repository. Outside one, even `show`
fails with a git error.

A bump also refuses to run while a tracked file has uncommitted changes, so commit your work first.
Untracked files do not count. [Commits and tags]({{< ref "/docs/configuration/vcs.md#the-clean-tree-check" >}})
covers the check.

## 3. Write .bumpversion.toml

Create `.bumpversion.toml` at the repository root. This example is for a project whose version is
in two files:

```toml {title="Cargo.toml"}
[package]
name = "widget"
version = "1.4.2"
edition = "2024"
```

```markdown {title="README.md"}
# widget 1.4.2

Install with `cargo add widget@1.4.2`.
```

The config names both:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "1.4.2"
commit = true
tag = true

[[tool.bumpversion.files]]
filename = "Cargo.toml"

[[tool.bumpversion.files]]
filename = "README.md"
```

Each part of it does one job:

- `current_version` is the version the repository has now.
- Each `[[tool.bumpversion.files]]` entry names one file. Every occurrence of the current version in
  that file is replaced, so both lines of `README.md` change.
- `commit = true` commits the changed files, and `tag = true` tags the commit. Both default to
  `false`, so a bump without them only edits files.

The config file is not listed because bumpversion always rewrites its `current_version` and commits
it with the release. That is also why it has to be committed before the first bump: git cannot
stage a file it does not track, and the bump fails at that step.

> [!TIP]
> In a Rust project, `Cargo.lock` also records the crate's version, and a workspace has version
> requirements between its crates. [Rust projects]({{< ref "/docs/rust.md" >}}) keeps both in the
> release commit.

Commit the config, and tag the current version so that the repository has a release to bump from:

```bash
git add .bumpversion.toml
git commit -m "Add the bumpversion config"
# Skip this if v1.4.2 is already tagged
git tag v1.4.2
```

## 4. See the next version

`show-bump` prints the version a bump would produce. It writes nothing:

```console
$ bumpversion show-bump patch
old_version=1.4.2
new_version=1.4.3
```

## 5. Preview the bump

`--dry-run` writes nothing, and `--verbose` prints every change the bump would make:

{{< terminal "dry-run" >}}

Read the report from top to bottom:

- Each file gets a block headed by its absolute path, here in a repository at `/tmp/widget`, with
  the replacement and a diff. The blocks for `README.md` and `.bumpversion.toml`, left out above,
  look the same.
- The commit block lists the files it stages, then the message.
- The tag block shows the tag name and message.

## 6. Make the bump

```bash
bumpversion patch
```

Without `--verbose`, a successful bump prints nothing. The
[CLI reference]({{< ref "/docs/commands/cli-reference.md#verbosity" >}}) explains the levels. The
files are rewritten, then committed and tagged:

```console
$ git log -1 --format=%s
Bump version: 1.4.2 → 1.4.3
$ git tag --list
v1.4.2
v1.4.3
```

`show` reads the new version back from the config file:

```console
$ bumpversion show current_version
1.4.3
```

## Where to go next

- [Configuration]({{< ref "/docs/configuration/_index.md" >}}) covers the other keys: which files to rewrite, the version
  scheme, the commit and tag messages, and hooks.
- [Bumping]({{< ref "/docs/commands/bump.md" >}}) explains the report line by line.
- [Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}) says what a failed hook leaves behind.
- [Releasing from CI]({{< ref "/docs/ci.md" >}}) runs the bump from GitHub Actions.
