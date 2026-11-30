---
title: Bumping
description: How a bump runs, how to preview one with --dry-run, how to read the verbose report, and how to override the config for one run.
weight: 1
---

# Bumping

## How a bump runs

A bump does these things, in order:

1. Reads the config file. Flags given on the command line override the values in it.
2. Reads the current version with `parse`, into its components.
3. Runs the setup hooks. A failing hook stops the bump before anything is written.
4. Works out the new version from the component you named.
5. Rewrites every configured file, then the config file.
6. Runs the pre-commit hooks, makes the commit, creates the tag, and runs the post-commit hooks. Each
   step runs only when it is enabled.

Before it changes anything, a bump also checks that no tracked file has uncommitted changes. See
[Commits and tags]({{< ref "/docs/configuration/vcs.md#the-clean-tree-check" >}}).

Nothing is written until step 5. That is why `--dry-run` can show the complete result, with every
diff, the commit message and the tag, and no side effects.

## Selecting a component

```bash
bumpversion patch                       # shorthand for the standard components
bumpversion bump patch                  # explicit; works for any component
bumpversion bump pre_label              # a component you defined in `parse`
bumpversion --new-version 2.0.0    # set the version directly
```

`major`, `minor` and `patch` are commands of their own because most projects use them. Any other
component, which is a named capture group in your
[`parse` pattern]({{< ref "/docs/configuration/versioning.md" >}}), goes through `bump <component>`.

`--new-version` skips the arithmetic and writes the version you give it, through the version scheme. With the default scheme a pre-release label is dropped, so `2.0.0-rc.1` writes `2.0.0`. Use it for a release that
does not come from incrementing a component.

## Preview first

`--dry-run` (or `-n`) writes nothing: no file is touched, no commit is made, and no hook runs. With
`--verbose` it prints the whole result:

```bash
bumpversion --dry-run --verbose patch
```

The [getting started guide]({{< ref "/docs/getting-started.md#5-preview-the-bump" >}}) shows the full
report for a small project.

## The verbose report

Verbosity sets how much of the report is printed:

- `-v` prints the report: the versions, one block per file, the hooks, the commit and the tag.
- `-vv` adds the components under each version. It is the fastest way to see why a bump produced the
  number it did.
- `-vvv` prints the same as `-vv`.

```text
$ bumpversion --dry-run -vv patch
 [DRY-RUN] [current version]
 [DRY-RUN] 	1.4.2
 [DRY-RUN] 	major=1  minor=4  patch=2
 [DRY-RUN] [setup]
 [DRY-RUN] 	no setup hooks defined
 [DRY-RUN] [new version]
 [DRY-RUN] 	1.4.3
 [DRY-RUN] 	major=1  minor=4  patch=3
```

The report is made of these blocks, in order:

- **`[current version]`** and **`[new version]`**: the version before and after the bump.
- **One block per file**, headed by the file's path. It shows each replacement, as the template and
  the value it rendered to, and then a diff. A file that did not change says `no changes`. The config
  file is listed too, even though it is not in `[[tool.bumpversion.files]]`, because its
  `current_version` is always updated.
- **`[setup]`**, **`[pre-commit]`** and **`[post-commit]`**: the hooks that would run, or
  `no ... hooks defined`.
- **`[commit]`**: every file that would be staged, then the commit message.
- **`[tag]`**: the tag name, its message, and whether it would be signed.

Under `--dry-run`, every line starts with `[DRY-RUN]`, so a preview is never mistaken for a record of
a change.

> [!WARNING]
> Without `-v`, a successful bump prints nothing. Errors are still printed. See
> [Verbosity]({{< ref "/docs/commands/cli-reference.md#verbosity" >}}).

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

`--current-version` and `--new-version` override the versions. `--parse` and `--serialize` override the
scheme. `--search` and `--replace` override the templates. `--tag-name`, `--tag-message` and `--message`
override the commit and tag templates.

## Safety

- **A bump stops on uncommitted changes to tracked files.** The release commit then holds only the
  version change. See [Commits and tags]({{< ref "/docs/configuration/vcs.md" >}}).
- **A missing configured file fails the run.** A file that no longer contains the version is left
  unchanged, and its block says `no changes`. Read the report before you commit. See
  [Files to rewrite]({{< ref "/docs/configuration/files.md#missing-files-and-missing-versions" >}}).
- **A failed hook aborts the bump.** A failed post-commit hook runs after the commit and the tag, so it
  cannot undo them. See [Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}).
