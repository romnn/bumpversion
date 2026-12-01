---
title: Configuration
description: The config file at the root of a repository, the files it rewrites, the version scheme, commits and tags, hooks, and every key.
weight: 2
collapsed: true
---

# Configuration

Everything `bumpversion` does comes from one config file. The smallest one names the current
version and the files that hold it:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "1.4.2"

[[tool.bumpversion.files]]
filename = "Cargo.toml"
```

The pages in this section cover one part of the file each:

- **[Config file formats]({{< ref "/docs/configuration/formats.md" >}})** — which file is read, in what order, and how the TOML and INI layouts differ.
- **[Files to rewrite]({{< ref "/docs/configuration/files.md" >}})** — the file entries, globs, and the extra files a release commit stages.
- **[Version scheme]({{< ref "/docs/configuration/versioning.md" >}})** — the `parse` and `serialize` keys, and optional components for pre-release ladders.
- **[Commits and tags]({{< ref "/docs/configuration/vcs.md" >}})** — the clean-tree check, what gets committed, and the message and tag templates.
- **[Hooks]({{< ref "/docs/configuration/hooks.md" >}})** — commands that run before, during and after a bump.
- **[Key reference]({{< ref "/docs/configuration/reference.md" >}})** — every key with its type and default, and every placeholder a template accepts.

A command-line flag overrides the config for one run. Boolean keys such as `tag` have a matching
`--tag` and `--no-tag` flag. The [CLI reference]({{< ref "/docs/commands/cli-reference.md" >}}) lists
every flag.
