---
title: Hooks
description: The commands that run before, during and after a bump, the BVHOOK_* variables they receive, and how to keep a Cargo.lock in the release commit.
weight: 5
---

# Hooks

Hooks run shell commands at three points in a bump. Each is a list of command strings:

| Key | Runs |
| --- | --- |
| `setup_hooks` | Before any file is written. |
| `pre_commit_hooks` | After the files are rewritten, before the release commit. |
| `post_commit_hooks` | After the commit and the tag. |

Each command runs with `sh -c` in the directory `bumpversion` runs in, or in the one `--dir` names. A
non-zero exit aborts the bump. Under `--dry-run` no hook runs, and the report lists the commands it
would run.

This config refuses to release from any branch but `main`, rewrites a changelog during the bump, and
reports the release afterwards:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "0.5.0"
commit = true
tag = true

setup_hooks = [
  'test "$BVHOOK_BRANCH_NAME" = main',
]
pre_commit_hooks = [
  "sh scripts/changelog.sh $BVHOOK_NEW_VERSION",
]
post_commit_hooks = [
  "echo released $BVHOOK_NEW_VERSION",
]

additional_files = ["CHANGELOG.md"]

[[tool.bumpversion.files]]
filename = "src/version.rs"
```

The dry run shows every hook it would run, in order:

{{< terminal "hooks" >}}

## What each hook is for

**`setup_hooks`** are preconditions. They run before any file is written, so a failure costs nothing.
The example refuses to release from any branch but `main`. A check that the tree is clean is not
needed, since `bumpversion` makes that one itself.

**`pre_commit_hooks`** regenerate files from the new version so that they land in the same commit,
such as a changelog heading, or a [`Cargo.lock`]({{< ref "/docs/rust.md#keeping-cargolock-in-the-release-commit" >}})
whose package version has just changed.

A file that a pre-commit hook writes, and that no `[[files]]` entry produced, must also be listed in
[`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}}). Otherwise it
is not staged, unless git tracks it and `commit_all` is on.

**`post_commit_hooks`** run after the commit and tag steps, even when both are off, for work such as publishing, notifying, or
starting a build. A failure aborts the run, but it cannot undo the commit and the tag. See
[Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}).

## Placeholders

`bumpversion` fills these placeholders into a hook command:

| Placeholder | Value |
| --- | --- |
| `{current_version}`, `{current_<part>}` | The version before the bump and its components, such as `{current_major}`. |
| `{current_tag}` | The most recent tag before the bump. |
| `{new_version}`, `{new_<part>}` | The new version and its components. Not in setup hooks, which run before the new version is computed. |

Any other braces are left to the command, as in `awk '{print $1}'` or `${VAR}`. If a value has a
character with a meaning in the shell, such as a space or a quote, the bump stops before it writes
anything. Use one of the variables below then, as in `"$BVHOOK_NEW_VERSION"`.

## Environment

Hooks inherit the environment of `bumpversion`, plus these `BVHOOK_*` variables:

| Variable | Value |
| --- | --- |
| `BVHOOK_NOW` | The local time, in RFC 3339. |
| `BVHOOK_UTCNOW` | The UTC time, in RFC 3339. |
| `BVHOOK_COMMIT_SHA` | The commit `HEAD` pointed to before the bump, not the release commit. Empty before the first commit. |
| `BVHOOK_SHORT_COMMIT_SHA` | The first seven characters of `BVHOOK_COMMIT_SHA`. |
| `BVHOOK_DISTANCE_TO_LATEST_TAG` | The number of commits since the most recent tag. |
| `BVHOOK_IS_DIRTY` | `true` or `false`. |
| `BVHOOK_CURRENT_VERSION` | The version in the latest release tag before the bump, which can differ from the config's `current_version`. Empty when there is no release tag, or when `tag_name` does not contain `{new_version}`. |
| `BVHOOK_CURRENT_TAG` | The most recent tag. |
| `BVHOOK_BRANCH_NAME` | The current branch. |
| `BVHOOK_SHORT_BRANCH_NAME` | The branch name, shortened. |
| `BVHOOK_CURRENT_<PART>` | One per component, such as `BVHOOK_CURRENT_MAJOR` and `BVHOOK_CURRENT_MINOR`. |

`pre_commit_hooks` and `post_commit_hooks` also get:

| Variable | Value |
| --- | --- |
| `BVHOOK_NEW_VERSION` | The new version. |
| `BVHOOK_NEW_<PART>` | One per component, such as `BVHOOK_NEW_MAJOR`. |
| `BVHOOK_NEW_TAG` | The tag the bump creates, rendered from `tag_name`. Empty when `tag` is off. |
| `BVHOOK_NEW_VERSION_TAG` | The same as `BVHOOK_NEW_TAG`. |

Setup hooks do not get the `NEW_*` variables, because the new version is not computed yet.

## Writing a hook

A hook is one string for `sh -c`. Anything longer than one command reads better as a script file. The
example keeps its changelog rewrite in a script and passes the version as an argument:

```sh {title="scripts/changelog.sh"}
#!/usr/bin/env sh
# Turn the "Unreleased" heading into a released one.
# It runs as a pre-commit hook, so CHANGELOG.md is listed in
# `additional_files` to reach the release commit.
set -eu
sed -i.bak "s/^## Unreleased$/## $1/" CHANGELOG.md
rm -f CHANGELOG.md.bak
```

Keep hooks idempotent where you can. A bump that fails partway leaves the effects of the hooks that
ran in place, so the fix is usually to [finish the release]({{< ref "/docs/recovering.md" >}}) rather
than to start the bump again.
