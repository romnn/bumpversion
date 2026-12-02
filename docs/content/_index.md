---
title: bumpversion
description: Update all version strings in a project, then commit and tag the change. A Rust drop-in for bump-my-version that reads its config files.
toc: false
intro:
    lead: "Update all version strings, then commit and tag the release."
    note: "Reads your bump-my-version or bump2version config as it is. One binary, no Python, [prebuilt](https://github.com/romnn/bumpversion/releases) for Linux, macOS and Windows."
    install:
        - via: Homebrew
          command: brew install --cask romnn/tap/bumpversion
        - via: Cargo
          command: cargo install --locked bumpversion-cli
---

{{< terminal "release" >}}

## How it works

1. You name the part to bump. From 1.4.2, `patch` makes 1.4.3, `minor` 1.5.0 and `major` 2.0.0.
2. The config lists the files to rewrite. Any text file works, such as a `pyproject.toml`, a
   `package.json` or a README.
3. Hooks you configure can run before the files change, before the commit and after the tag.

## Your first release

The session above used this config. Save one like it as `.bumpversion.toml` at the root of your
repository, with your version and your files:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "1.4.2"
commit = true
tag = true

[[tool.bumpversion.files]]
filename = "Cargo.toml"
```

Commit it, tag the current version as `v1.4.2`, then preview the release. The preview
writes nothing:

```sh
bumpversion --dry-run --verbose patch
```

When the preview looks right, run `bumpversion patch`. Then read on:

- **[Getting started]({{< ref "/docs/getting-started.md" >}})**: the same release step by step, and
  how to read the preview.
- **[Rust projects]({{< ref "/docs/rust.md" >}})**: keep `Cargo.lock` and a workspace's crates in the
  release commit.
- **[Moving from bump-my-version]({{< ref "/docs/migrating.md" >}})**: keep the config you have.
