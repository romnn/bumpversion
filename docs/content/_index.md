---
title: bumpversion
description: Update all version strings in a project, then commit and tag the change. A Rust drop-in for bump-my-version that reads its config files.
toc: false
intro:
    lead: "Update **all version strings** in your project, then commit and tag the change."
    note: "One binary that reads your bump-my-version or bump2version config as it is, no Python needed."
    install:
        - via: Homebrew
          command: brew install --cask romnn/tap/bumpversion
        - via: Cargo
          command: cargo install --locked bumpversion-cli
    run:
        config: |
            [tool.bumpversion]
            current_version = "1.4.2"
            commit = true
            tag = true

            [[tool.bumpversion.files]]
            filename = "Cargo.toml"

            [[tool.bumpversion.files]]
            filename = "README.md"
        output: |
            $ bumpversion patch
            $ git log -1 --format=%s
            Bump version: 1.4.2 → 1.4.3
            $ git tag --points-at HEAD
            v1.4.3
            $ git grep -l 1.4.3
            .bumpversion.toml
            Cargo.toml
            README.md
---

## How it works

1. The part you name sets the new version: `patch` takes `1.4.2` to `1.4.3`, `minor` to `1.5.0`,
   `major` to `2.0.0`.
2. Each listed file and the config get the new version, in one commit with a tag.
3. Hooks you configure run before the files change, before the commit and after the tag.

## Get started

Save a config like the one above at the root of a Git repository and commit it. Before the first
release, preview every change it would make. The preview writes nothing:

{{< command "bumpversion --dry-run --verbose patch" >}}

The [getting started guide]({{< ref "/docs/getting-started.md" >}}) walks through the first
release, and [Configuration]({{< ref "/docs/configuration/_index.md" >}}) covers globs, custom
version schemes, hooks and every key.
