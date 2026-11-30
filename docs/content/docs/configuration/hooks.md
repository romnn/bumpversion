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

Each command runs with `sh -c` from the repository root. A non-zero exit aborts the bump. Under
`--dry-run` no hook runs, and the report lists the commands it would run.

This config refuses to release from any branch but `main`, rewrites a changelog during the bump, and
reports the release afterwards:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "0.5.0"
commit = true
tag = true

# Hooks run as `sh -c` from the repository root and abort the bump on a non-zero
# exit. Every BVHOOK_* variable is exported to them.
setup_hooks = [
  'test "$BVHOOK_BRANCH_NAME" = main',
]
pre_commit_hooks = [
  "sh scripts/changelog.sh $BVHOOK_NEW_VERSION",
]
post_commit_hooks = [
  "echo released $BVHOOK_NEW_VERSION",
]

# A pre-commit hook rewrites CHANGELOG.md, but no [[files]] entry produced it, so
# it must be listed here to end up in the release commit.
additional_files = ["CHANGELOG.md"]

[[tool.bumpversion.files]]
filename = "src/version.rs"
```

The dry run shows every hook it would run, in order:

```text
$ bumpversion --dry-run --verbose bump minor
 [DRY-RUN] [current version]
 [DRY-RUN] 	0.5.0
 [DRY-RUN] [setup]
 [DRY-RUN] 	running test "$BVHOOK_BRANCH_NAME" = main
 [DRY-RUN] [new version]
 [DRY-RUN] 	0.6.0
 [DRY-RUN] 
 [DRY-RUN] [/tmp/widget/src/version.rs]
 [DRY-RUN] 	replacing `{current_version}` (0.5.0) with `{new_version}` (0.6.0)
 [DRY-RUN] 
 [DRY-RUN] 	Differences (-before|+after):
 [DRY-RUN] 	-pub const VERSION: &str = "0.5.0";
 [DRY-RUN] 	+pub const VERSION: &str = "0.6.0";
 [DRY-RUN] 
 [DRY-RUN] [/tmp/widget/.bumpversion.toml]
 [DRY-RUN] 	replacing `{current_version}` (0.5.0) with `{new_version}` (0.6.0)
 [DRY-RUN] 
 [DRY-RUN] 	Differences (-before|+after):
 [DRY-RUN] 	 [tool.bumpversion]
 [DRY-RUN] 	-current_version = "0.5.0"
 [DRY-RUN] 	+current_version = "0.6.0"
 [DRY-RUN] 	 commit = true
 [DRY-RUN] 	 tag = true
 [DRY-RUN] 	 
 [DRY-RUN] 	 # Hooks run as `sh -c` from the repository root and abort the bump on a non-zero
 [DRY-RUN] [pre-commit]
 [DRY-RUN] 	running sh scripts/changelog.sh $BVHOOK_NEW_VERSION
 [DRY-RUN] [commit]
 [DRY-RUN] 	   add /tmp/widget/src/version.rs
 [DRY-RUN] 	   add /tmp/widget/.bumpversion.toml
 [DRY-RUN] 	   add /tmp/widget/CHANGELOG.md
 [DRY-RUN] 	commit Bump version: 0.5.0 → 0.6.0
 [DRY-RUN] [tag]
 [DRY-RUN] 	tag = v0.6.0
 [DRY-RUN] 	message = Bump version: 0.5.0 → 0.6.0
 [DRY-RUN] 	sign = false
 [DRY-RUN] [post-commit]
 [DRY-RUN] 	running echo released $BVHOOK_NEW_VERSION
```

## What each hook is for

**`setup_hooks`** are preconditions. They run before any file is written, so a failure costs nothing.
The example refuses to release from any branch but `main`. A check that the tree is clean is not
needed, since bumpversion makes that one itself.

**`pre_commit_hooks`** regenerate files from the new version so that they land in the same commit,
such as a changelog heading, or a [`Cargo.lock`]({{< ref "/docs/rust.md#keeping-cargolock-in-the-release-commit" >}})
whose package version has just changed.

A file that a pre-commit hook writes, and that no `[[files]]` entry produced, must also be listed in
[`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}}). Otherwise it
is not staged.

**`post_commit_hooks`** run after the commit and tag steps, even when both are off, for work such as publishing, notifying, or
starting a build. A failure aborts the run, but it cannot undo the commit and the tag. See
[Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}).

## Environment

Hooks inherit the environment of bumpversion, plus these `BVHOOK_*` variables:

| Variable | Value |
| --- | --- |
| `BVHOOK_NOW` | The local time, in RFC 3339. |
| `BVHOOK_UTCNOW` | The UTC time, in RFC 3339. |
| `BVHOOK_COMMIT_SHA` | The commit `HEAD` pointed to before the bump, not the release commit. Empty when the repository has no release tag. |
| `BVHOOK_DISTANCE_TO_LATEST_TAG` | The number of commits since the most recent tag. |
| `BVHOOK_IS_DIRTY` | `true` or `false`. |
| `BVHOOK_CURRENT_VERSION` | The version in the latest release tag before the bump, which can differ from the config's `current_version`. Empty when the repository has no release tag. |
| `BVHOOK_CURRENT_TAG` | The most recent tag. |
| `BVHOOK_BRANCH_NAME` | The current branch. |
| `BVHOOK_SHORT_BRANCH_NAME` | The branch name, shortened. |
| `BVHOOK_CURRENT_<PART>` | One per component, such as `BVHOOK_CURRENT_MAJOR` and `BVHOOK_CURRENT_MINOR`. |

`pre_commit_hooks` and `post_commit_hooks` also get:

| Variable | Value |
| --- | --- |
| `BVHOOK_NEW_VERSION` | The new version. |
| `BVHOOK_NEW_<PART>` | One per component, such as `BVHOOK_NEW_MAJOR`. |
| `BVHOOK_NEW_VERSION_TAG` | The tag the bump creates, rendered from `tag_name`. Empty when `tag` is off. |

Setup hooks do not get the `NEW_*` variables, because the new version is not computed yet.

## Writing a hook

A hook is one string for `sh -c`. Anything longer than one command reads better as a script file. The
example keeps its changelog rewrite in a script and passes the version as an argument:

```sh {title="scripts/changelog.sh"}
#!/usr/bin/env sh
# Turn the "Unreleased" heading into a released one. Invoked as a pre_commit_hook,
# so CHANGELOG.md is listed in `additional_files` to reach the release commit.
set -eu
sed -i.bak "s/^## Unreleased$/## $1/" CHANGELOG.md
rm -f CHANGELOG.md.bak
```

Keep hooks idempotent where you can. A bump that fails partway leaves the effects of the hooks that
ran in place, so the fix is usually to [finish the release]({{< ref "/docs/recovering.md" >}}) rather
than to start the bump again.
