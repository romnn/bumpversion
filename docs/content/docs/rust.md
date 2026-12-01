---
title: Rust projects
description: Release a Rust crate or workspace with bumpversion, keep Cargo.lock in the release commit, and run it as cargo bumpversion.
weight: 4
---

# Rust projects

A Rust release has two things a plain version bump misses: `Cargo.lock`, which records each crate's
version too, and in a workspace, the version requirements between sibling crates. This page sets up
both. `Cargo.toml` is not read as a config file yet, so the settings live in `.bumpversion.toml`.

## Run it as `cargo bumpversion`

The `cargo-bumpversion` binary makes bumpversion a Cargo subcommand. `cargo install --locked
bumpversion-cli` installs it next to `bumpversion`, and Homebrew has it as its own cask:

{{< command "brew install --cask romnn/tap/cargo-bumpversion" >}}

`cargo bumpversion` takes the same commands and flags, so `cargo bumpversion --dry-run --verbose
patch` is the same as `bumpversion --dry-run --verbose patch`.

## A workspace

In a workspace, the version usually lives once, under `[workspace.package]`, and every crate inherits
it with `version.workspace = true`. A sibling that other crates depend on also appears under
`[workspace.dependencies]` with the same version, and `cargo publish` needs that requirement to move
with the release. The root `Cargo.toml` of a workspace with two crates:

```toml {title="Cargo.toml"}
[workspace]
members = ["widget", "macros"]
resolver = "3"

[workspace.package]
version = "1.4.2"
edition = "2024"

[workspace.dependencies]
widget-macros = { version = "1.4.2", path = "macros" }
```

One entry for the root manifest covers both places, and the hook keeps `Cargo.lock` in step:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "1.4.2"
commit = true
tag = true

pre_commit_hooks = ["cargo metadata --offline --format-version 1 >/dev/null"]
additional_files = ["Cargo.lock"]

[[tool.bumpversion.files]]
filename = "Cargo.toml"
```

The dry run shows both lines changing in the root manifest. Its `Cargo.toml` block:

```console
$ bumpversion --dry-run --verbose patch
...
 [DRY-RUN] [/tmp/widget/Cargo.toml]
 [DRY-RUN] 	replacing `{current_version}` (1.4.2) with `{new_version}` (1.4.3)
 [DRY-RUN] 
 [DRY-RUN] 	Differences (-before|+after):
 [DRY-RUN] 	 members = ["widget", "macros"]
 [DRY-RUN] 	 resolver = "3"
 [DRY-RUN] 	 
 [DRY-RUN] 	 [workspace.package]
 [DRY-RUN] 	-version = "1.4.2"
 [DRY-RUN] 	+version = "1.4.3"
 [DRY-RUN] 	 edition = "2024"
 [DRY-RUN] 	 
 [DRY-RUN] 	 [workspace.dependencies]
 [DRY-RUN] 	-widget-macros = { version = "1.4.2", path = "macros" }
 [DRY-RUN] 	+widget-macros = { version = "1.4.3", path = "macros" }
...
```

After `bumpversion patch`, the release commit holds the manifest, the lockfile and the config:

```console
$ git show --stat HEAD
 .bumpversion.toml | 2 +-
 Cargo.lock        | 4 ++--
 Cargo.toml        | 4 ++--
 3 files changed, 5 insertions(+), 5 deletions(-)
```

The default search replaces every `1.4.2` in the file, so an external dependency that happens to
have the same version would change too. [Narrow the match]({{< ref "/docs/configuration/files.md#narrowing-the-match" >}})
when the manifest has one.

A crate that sets its own `version` instead of inheriting it needs its own `Cargo.toml` entry, or a
`glob` such as `crates/*/Cargo.toml`.

## Keeping Cargo.lock in the release commit

Bumping the version in `Cargo.toml` leaves `Cargo.lock` stale: it still records the workspace crates
at the old version. The two lines of the workspace config above keep both in one commit:

- `pre_commit_hooks` runs `cargo metadata`, which resolves the workspace and writes the refreshed
  lockfile. `--format-version 1` silences cargo's warning about the unversioned output format, and
  `--offline` keeps the hook off the network. Drop `--offline` if the bump may run where the
  dependency cache is cold.
- `additional_files` stages the lockfile, which no `[[files]]` entry rewrites.

> [!WARNING]
> Do not reach for `cargo update` here. It re-resolves **every** dependency to the newest version your
> requirements allow, so a release bump quietly becomes a dependency upgrade. That defeats a pinning or
> cooldown policy meant to slow supply-chain attacks.
>
> It can also fail outright. Re-resolving an unpinned git dependency looks at the cached checkout's
> branch tip, which may no longer contain the package the lockfile pins. The bump then aborts after the
> files were rewritten, which leaves the new version in the tree with no commit.
>
> `cargo update --workspace --offline` is the narrow form, and it restricts itself to the workspace
> crates. It is still an update command. `cargo metadata` cannot move a dependency, even by accident.
