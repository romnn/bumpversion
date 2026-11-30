---
title: Commands
description: The commands that bump a version, show values, and finish a bump whose files are already rewritten.
weight: 3
collapsed: true
---

# Commands

bumpversion has commands for bumping and for finishing a release, and two that only report.

| Command | Effect |
| --- | --- |
| `bumpversion major` / `minor` / `patch` | Bumps that component. |
| `bumpversion bump <component>` | Bumps any component, including one you defined in `parse`. |
| `bumpversion finalize` | Commits and tags a bump whose files are already rewritten. |
| `bumpversion show [<variable>...]` | Prints values from the resolved config and the repository. |
| `bumpversion show-bump <component>` | Prints the version a bump would produce. |

- **[Bumping]({{< ref "/docs/commands/bump.md" >}})** — how a bump runs, `--dry-run`, and how to read the report.
- **[Inspecting values]({{< ref "/docs/commands/show.md" >}})** — `show` and `show-bump`, and how to debug a configuration.
- **[CLI reference]({{< ref "/docs/commands/cli-reference.md" >}})** — every flag, the verbosity levels, the exit codes and the common errors.

Every flag is global. It is accepted before the command and after it, so `bumpversion --dry-run patch`
and `bumpversion patch --dry-run` are the same command.
