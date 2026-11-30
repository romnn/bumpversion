---
title: bumpversion
description: An improved, Rust version of bump-my-version that rewrites every version string in a project, then commits and tags the change.
toc: false
intro:
    lead: "This is an improved version of the popular bump-my-version written in Rust, so no Python is needed. It reads your existing config and rewrites **every version string**, then commits and tags the change."
    install:
        - via: Homebrew
          command: brew install --cask romnn/tap/bumpversion
        - via: Cargo
          command: cargo install --locked bumpversion-cli
---

The whole config, for a version in `Cargo.toml` and `README.md`:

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

## How it works

1. List the files that hold the version in `.bumpversion.toml`, once each.
2. Preview every change first. Nothing is written.
3. Make the bump. The files are rewritten, then committed and tagged.

## Get started

In a Git repository with that config, preview the bump and then make it:

{{< command "bumpversion --dry-run --verbose patch" "Preview" >}}
{{< command "bumpversion patch" "Bump" >}}

Then look at what it made:

```text
$ git show --format=%s -- Cargo.toml
Bump version: 1.4.2 → 1.4.3

diff --git a/Cargo.toml b/Cargo.toml
index fa0cca8..4d393be 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -1,4 +1,4 @@
 [package]
 name = "widget"
-version = "1.4.2"
+version = "1.4.3"
 edition = "2024"

$ git tag --points-at HEAD
v1.4.3
```

The [getting started guide]({{< ref "/docs/getting-started.md" >}}) walks through the first
release, and the [configuration]({{< ref "/docs/configuration/_index.md" >}}) section covers the
other keys.
