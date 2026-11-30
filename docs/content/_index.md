---
title: bumpversion
description: Update all version strings in a project, then commit and tag the change. A Rust drop-in for bump-my-version that reads its config files.
toc: false
intro:
    lead: "Update **all version strings** in your project, then commit and tag the change. One binary that reads your bump-my-version or bump2version config as it is, no Python needed."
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
        command: bumpversion --verbose patch
---

## How it works

1. A bump refuses to start while a tracked file has uncommitted changes, so the release commit holds
   only the version change.
2. The part you name sets the new version: `patch` takes `1.4.2` to `1.4.3`, `minor` to `1.5.0`,
   `major` to `2.0.0`.
3. Your hooks run before any file is written, before the commit and after the tag. A hook that fails
   stops the bump.

## Get started

Save a config like the one above at the root of a Git repository and commit it. Then preview the
release, which writes nothing, and make it:

{{< command "bumpversion --dry-run --verbose patch" >}}
{{< command "bumpversion patch" >}}

The [getting started guide]({{< ref "/docs/getting-started.md" >}}) walks through the first
release, and [Configuration]({{< ref "/docs/configuration/_index.md" >}}) covers globs, custom
version schemes, hooks and every key.
