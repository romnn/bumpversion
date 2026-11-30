---
title: Documentation
description: The guides for bumpversion, from the first bump to configuration, commands, failed bumps and releases from CI.
---

# Documentation

The README covers installing bumpversion and a first example; these pages cover everything else.

- **[Getting started]({{< ref "/docs/getting-started.md" >}})** — install, write a config file, and make a first bump in a Git repository.
- **[Configuration]({{< ref "/docs/configuration/_index.md" >}})** — the config file at the root of the repository, and what each part of it does.
- **[Config file formats]({{< ref "/docs/configuration/formats.md" >}})** — which file is read, in what order, and the TOML and INI layouts.
- **[Files to rewrite]({{< ref "/docs/configuration/files.md" >}})** — the file entries, globs, and the extra files a release commit stages.
- **[Version scheme]({{< ref "/docs/configuration/versioning.md" >}})** — how `parse` and `serialize` define a version, and how pre-release ladders work.
- **[Commits and tags]({{< ref "/docs/configuration/vcs.md" >}})** — the clean-tree check, commit and tag messages, and signing.
- **[Hooks]({{< ref "/docs/configuration/hooks.md" >}})** — commands that run before and after a bump, and the variables they receive.
- **[Key reference]({{< ref "/docs/configuration/reference.md" >}})** — every configuration key with its type and default, and every placeholder.
- **[Commands]({{< ref "/docs/commands/_index.md" >}})** — the bump, show and finalize commands.
- **[Bumping]({{< ref "/docs/commands/bump.md" >}})** — how a bump runs, `--dry-run`, and the verbose report.
- **[Inspecting values]({{< ref "/docs/commands/show.md" >}})** — `show` and `show-bump`, and how to debug a configuration.
- **[CLI reference]({{< ref "/docs/commands/cli-reference.md" >}})** — every flag, the verbosity levels, the exit codes and the common errors.
- **[Recovering from a failed bump]({{< ref "/docs/recovering.md" >}})** — what a failed hook leaves in the working tree, and how to finish the release.
- **[Releasing from CI]({{< ref "/docs/ci.md" >}})** — running a bump from GitHub Actions, and checking the config on pull requests.
