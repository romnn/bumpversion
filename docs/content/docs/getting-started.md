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

This takes a project from an installed binary to its first bump: a config file, a preview of every
change, and the bump itself, which commits and tags the result. It assumes a Git repository in
which the version appears in a few files.

## 1. Install bumpversion

Install it as the [README's installation section](https://github.com/romnn/bumpversion#installation)
shows. Homebrew installs a prebuilt binary, the quickest option. Cargo compiles from source, so it
takes longer. Prebuilt archives for Linux, macOS and Windows are attached to each
[GitHub release](https://github.com/romnn/bumpversion/releases).

Check that the binary runs:

{{< command "bumpversion --version" >}}

## 2. Start in a Git repository

bumpversion runs `git` for every command, so run it inside a repository. Outside one, even `show`
fails with a git error. A bump also refuses to run while a tracked file has uncommitted changes, so
commit your work first. Untracked files do not block the check, but the config file has to be committed before the first bump (step 3). [Commits and tags]({{< ref "/docs/configuration/vcs.md#the-clean-tree-check" >}})
covers the check.

## 3. Write `.bumpversion.toml`

Create `.bumpversion.toml` at the repository root. This example is for a project whose version is
in `Cargo.toml` and `README.md`:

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
  that file is replaced.
- `commit = true` commits the changed files, and `tag = true` tags the commit. Both default to
  `false`, so a bump without them only edits files.

The config file is updated and committed with the release too, so it is never listed. These are the two files that already hold the version:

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

The config has to be committed before the first bump. bumpversion stages it with the release, and a file that git does not track makes that step fail. Commit it with your other files, and tag the current version, so that the repository has a release to bump from:

```bash
git add .bumpversion.toml
git commit -m "Add the bumpversion config"
git tag v1.4.2    # skip this if v1.4.2 is already tagged
```

## 4. See the next version

`show-bump` prints the version a bump would produce. It writes nothing:

```text
$ bumpversion show-bump patch
old_version=1.4.2
new_version=1.4.3
```

## 5. Preview the bump

`--dry-run` writes nothing, and `--verbose` prints every change the bump would make:

```text
$ bumpversion --dry-run --verbose patch
 [DRY-RUN] [current version]
 [DRY-RUN] 	1.4.2
 [DRY-RUN] [setup]
 [DRY-RUN] 	no setup hooks defined
 [DRY-RUN] [new version]
 [DRY-RUN] 	1.4.3
 [DRY-RUN] 
 [DRY-RUN] [./Cargo.toml]
 [DRY-RUN] 	replacing `{current_version}` (1.4.2) with `{new_version}` (1.4.3)
 [DRY-RUN] 
 [DRY-RUN] 	Differences (-before|+after):
 [DRY-RUN] 	 [package]
 [DRY-RUN] 	 name = "widget"
 [DRY-RUN] 	-version = "1.4.2"
 [DRY-RUN] 	+version = "1.4.3"
 [DRY-RUN] 	 edition = "2024"
 [DRY-RUN] 
 [DRY-RUN] [./README.md]
 [DRY-RUN] 	replacing `{current_version}` (1.4.2) with `{new_version}` (1.4.3)
 [DRY-RUN] 
 [DRY-RUN] 	Differences (-before|+after):
 [DRY-RUN] 	-# widget 1.4.2
 [DRY-RUN] 	+# widget 1.4.3
 [DRY-RUN] 	 
 [DRY-RUN] 	-Install with `cargo add widget@1.4.2`.
 [DRY-RUN] 	+Install with `cargo add widget@1.4.3`.
 [DRY-RUN] 
 [DRY-RUN] [./.bumpversion.toml]
 [DRY-RUN] 	replacing `{current_version}` (1.4.2) with `{new_version}` (1.4.3)
 [DRY-RUN] 
 [DRY-RUN] 	Differences (-before|+after):
 [DRY-RUN] 	 [tool.bumpversion]
 [DRY-RUN] 	-current_version = "1.4.2"
 [DRY-RUN] 	+current_version = "1.4.3"
 [DRY-RUN] 	 commit = true
 [DRY-RUN] 	 tag = true
 [DRY-RUN] 	 
 [DRY-RUN] 	 [[tool.bumpversion.files]]
 [DRY-RUN] [pre-commit]
 [DRY-RUN] 	no pre-commit hooks defined
 [DRY-RUN] [commit]
 [DRY-RUN] 	   add ./Cargo.toml
 [DRY-RUN] 	   add ./README.md
 [DRY-RUN] 	   add ./.bumpversion.toml
 [DRY-RUN] 	commit Bump version: 1.4.2 → 1.4.3
 [DRY-RUN] [tag]
 [DRY-RUN] 	tag = v1.4.3
 [DRY-RUN] 	message = Bump version: 1.4.2 → 1.4.3
 [DRY-RUN] 	sign = false
 [DRY-RUN] [post-commit]
 [DRY-RUN] 	no post-commit hooks defined
```

Read the report from top to bottom. Each file gets a block with its replacement and a diff. The
commit lists the files it stages with its message, and the tag block shows the tag name. Every line
carries the `[DRY-RUN]` prefix, so a preview is never mistaken for a record of a change.

Without `--verbose`, a successful bump prints nothing at all. [CLI reference]({{< ref "/docs/commands/cli-reference.md#verbosity" >}})
explains the levels.

## 6. Make the bump

{{< command "bumpversion patch" >}}

A successful bump prints nothing. The files are rewritten, then committed and tagged:

```text
$ git log -1 --format=%s
Bump version: 1.4.2 → 1.4.3
$ git tag --list
v1.4.2
v1.4.3
```

`show` reads the new version back from the config file:

```text
$ bumpversion show current_version
1.4.3
```

## Where to go next

- [Configuration]({{< ref "/docs/configuration/_index.md" >}}) covers the other keys: which files to rewrite, the version
  scheme, the commit and tag messages, and hooks.
- [Bumping]({{< ref "/docs/commands/bump.md" >}}) explains the report line by line.
- [Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}) says what a failed hook leaves behind.
- [Releasing from CI]({{< ref "/docs/ci.md" >}}) runs the bump from GitHub Actions.
