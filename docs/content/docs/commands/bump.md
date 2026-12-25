---
title: Bumping
description: How a bump runs, how to preview one with --dry-run, how to read the verbose report, and how to override the config for one run.
weight: 1
---

# Bumping

A bump rewrites the version in every configured file, then commits and tags the change. This page
covers what it does step by step, how to preview it, and how to change one run.

## How a bump runs

A bump does these things, in order:

1. Reads the config file. Flags given on the command line override the values in it.
2. Reads the current version with `parse`, into its components.
3. Runs the setup hooks. A failing hook stops the bump before anything is written.
4. Works out the new version from the component you named.
5. Rewrites every configured file, then the config file if it is in the repository.
6. Runs the pre-commit hooks, makes the commit, creates the tag, and runs the post-commit hooks. Each
   step runs only when it is enabled.

Before it changes anything, a bump also checks that no tracked file has uncommitted changes. See
[Commits and tags]({{< ref "/docs/configuration/vcs.md#the-clean-tree-check" >}}).

Nothing is written until step 5. That is why `--dry-run` can show the complete result, with every
diff, the commit message and the tag, and no side effects.

## Selecting a component

```bash
# Shorthand for the standard components
bumpversion patch

# Explicit, and works for any component
bumpversion bump patch

# A component you defined in `parse`
bumpversion bump pre_label

# Set the version directly
bumpversion --new-version 2.0.0
```

`major`, `minor` and `patch` are commands of their own because most projects use them. Any other
component, which is a named capture group in your
[`parse` pattern]({{< ref "/docs/configuration/versioning.md" >}}), goes through `bump <component>`.

`--new-version` skips the arithmetic and writes the version you give it, through the version scheme. With the default scheme a pre-release label is dropped, so `2.0.0-rc.1` writes `2.0.0`. Use it for a release that
does not come from incrementing a component.

## Naming files

The arguments after the component are files to rewrite besides the configured ones:

```bash
bumpversion patch VERSION docs/install.md
```

Such a file is searched and replaced as the global settings say, or as its own entry does if the config
has one. A file in `excluded_paths` is rewritten when you name it. With `--no-configured-files`, only the
named files and the config file change.

## Previewing and the verbose report

`--dry-run` (or `-n`) writes nothing: no file is touched, no commit is made, and no hook runs. The
[getting started guide]({{< ref "/docs/getting-started.md#5-preview-the-bump" >}}) shows the
report of a dry run for a small project.

`-v` prints the report, and `-vv` adds the components under each version. That is the fastest way
to see why a bump produced the number it did. The report begins:

{{< terminal "components" >}}

The report is made of these blocks, in order:

- **`[current version]`** and **`[new version]`**: the version before and after the bump.
- **One block per file**, headed by the file's path. It shows each replacement, as the template and
  the value it rendered to, and then a diff. A file that did not change says `no changes`. The config
  file is listed too, even though it is not in `[[tool.bumpversion.files]]`, because its
  `current_version` is updated as well. A config outside the repository is not.
- **`[setup]`**, **`[pre-commit]`** and **`[post-commit]`**: the hooks that would run. A stage without
  hooks has no block.
- **`[commit]`**: every file that would be staged, then the commit message.
- **`[tag]`**: the tag name, its message, and whether it would be signed.

Under `--dry-run`, every line starts with `[DRY-RUN]`, so a preview is never mistaken for a record of
a change.

Without `-v`, a successful bump prints nothing. See
[Verbosity]({{< ref "/docs/commands/cli-reference.md#verbosity" >}}).

## Overriding config for one run

Any setting with a command-line flag can be overridden for one run. These pairs are the useful ones:

```bash
# Rewrite the files, but do not commit or tag
bumpversion patch --no-commit --no-tag

# Commit and tag even though the config does not
bumpversion patch --commit --tag

# Proceed despite uncommitted changes to tracked files
bumpversion patch --allow-dirty
```

Other flags override one part of the config each:

| Flags | Override |
| --- | --- |
| `--current-version`, `--new-version` | The versions. |
| `--parse`, `--serialize` | The version scheme. |
| `--search`, `--replace` | The search and replace templates. |
| `--message`, `--tag-name`, `--tag-message` | The commit and tag templates. |
