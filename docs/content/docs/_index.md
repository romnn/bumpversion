---
title: Documentation
description: The guides for bumpversion, from the first bump to configuration, commands, failed bumps and releases from CI.
---

# Documentation

The README has the install commands and one example. Start with
[Getting started]({{< ref "/docs/getting-started.md" >}}) for a first release, or with
[Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}) if a bump just failed.

- **[Getting started]({{< ref "/docs/getting-started.md" >}})** — from installing to the first release.
- **[Configuration]({{< ref "/docs/configuration/_index.md" >}})** — the config file, one part per page:
  - **[Config file formats]({{< ref "/docs/configuration/formats.md" >}})** — which file is read, TOML and INI.
  - **[Files to rewrite]({{< ref "/docs/configuration/files.md" >}})** — file entries, globs, narrower matches.
  - **[Version scheme]({{< ref "/docs/configuration/versioning.md" >}})** — `parse`, `serialize`, pre-releases.
  - **[Commits and tags]({{< ref "/docs/configuration/vcs.md" >}})** — the clean-tree check, messages, signing.
  - **[Hooks]({{< ref "/docs/configuration/hooks.md" >}})** — commands around a bump, and `Cargo.lock`.
  - **[Key reference]({{< ref "/docs/configuration/reference.md" >}})** — every key and placeholder.
- **[Commands]({{< ref "/docs/commands/_index.md" >}})** — what each command does:
  - **[Bumping]({{< ref "/docs/commands/bump.md" >}})** — a bump, `--dry-run`, and the report.
  - **[Inspecting values]({{< ref "/docs/commands/show.md" >}})** — `show`, `show-bump`, debugging a config.
  - **[CLI reference]({{< ref "/docs/commands/cli-reference.md" >}})** — flags, exit codes, common errors.
- **[Rust projects]({{< ref "/docs/rust.md" >}})** — workspaces, `Cargo.lock`, `cargo bumpversion`.
- **[Recovering from a failed bump]({{< ref "/docs/recovering.md" >}})** — finishing or undoing a failed release.
- **[Releasing from CI]({{< ref "/docs/ci.md" >}})** — a release workflow for GitHub Actions.
- **[Moving from bump-my-version]({{< ref "/docs/migrating.md" >}})** — what works as before, and what does not yet.
