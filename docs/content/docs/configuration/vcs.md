---
title: Commits and tags
description: The clean-tree check, what a bump commits, the commit and tag templates and which placeholders each accepts, signing, and the environment git receives.
weight: 4
---

# Commits and tags

A bump can finish by committing the rewritten files and tagging the commit. Both are off by default,
so a bare `bumpversion patch` only edits files:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
commit = true
tag = true
```

`--commit` and `--no-commit`, and `--tag` and `--no-tag`, override the config for one run.

## The clean-tree check

Before it changes anything, a bump refuses to run while a tracked file has uncommitted changes:

{{< terminal "dirty" >}}

The list names the changed files. Untracked files do not count. The check keeps the release commit
to the version change. Set `allow_dirty = true`, or pass `--allow-dirty`, to bump anyway. The
read-only commands, [`show` and `show-bump`]({{< ref "/docs/commands/show.md" >}}), skip the check.

`allow_dirty_files` lists files that can always have changes, as glob patterns relative to the root of
the Git repository:

```toml {title=".bumpversion.toml"}
allow_dirty_files = ["CHANGELOG.md", "docs/*"]
```

A `*` matches any characters, a `/` included, so `docs/*` stands for everything below `docs`. The
changes stay out of the release commit, unless the bump rewrites the file or
[`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}}) lists it.

## What gets committed

The commit holds every file the run rewrote, the config file if it is in the repository, and the files listed in
[`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}}). The
[verbose report]({{< ref "/docs/commands/bump.md" >}}) lists them before the commit message. Anything else already staged goes into the commit too, so keep the index empty before a bump.

## Committing other changes too

A release often includes edits that the bump does not make, such as a changelog entry. `--commit-all`,
or `-a`, commits every modified tracked file along with the version change, like `git commit --all`:

```sh
bumpversion minor --commit --commit-all
```

- It covers the whole Git repository, also when `--dir` names a directory inside it.
- Changes that a `pre_commit_hooks` entry makes to tracked files are included.
- Untracked files are left out, except those that `additional_files` lists. `git add` a file first to
  include it.
- It allows uncommitted changes, unless `--no-allow-dirty` is passed too.
- It does not turn the commit on. `--commit` is not needed when the config sets `commit = true`.

`commit_all = true` does the same for every bump, and `--no-commit-all` overrides it for one run.

## Messages and tag names

Three templates control the text of the commit and the tag:

| Key | Default |
| --- | --- |
| `message` (alias `commit_message`) | `Bump version: {current_version} → {new_version}` |
| `tag_name` | `v{new_version}` |
| `tag_message` | `Bump version: {current_version} → {new_version}` |

The templates accept the placeholders listed in the
[key reference]({{< ref "/docs/configuration/reference.md#placeholders" >}}), except the bare
component names such as `{major}`, which exist only inside `serialize`.

`tag_name` is also used to find the latest release: the closest tag in the history of the current
commit that the template can make. An environment variable in it, such as `{$PACKAGE}`, stands for its
current value, and any other placeholder matches anything. The text in place of `{new_version}` is the
version of that release, and a tag where `parse` finds none there, such as `v1` or `vnext`, is passed
over.

A commit subject in the Conventional Commits style is a one-line change:

```toml {title=".bumpversion.toml"}
message  = "chore(release): {current_version} → {new_version}"
tag_name = "release/{new_version}"
```

A project that tags without the `v` prefix sets `tag_name = "{new_version}"`.

If the tag already exists, the bump stops before it changes anything. Delete the tag if it is left from
a release that was undone, or pass `--no-tag`.

## Tags that move with every release

`moveable_tags` lists tags that always point at the newest release, such as the `v1` that users of a
GitHub Action refer to:

```toml {title=".bumpversion.toml"}
tag = true
push_tag = true
moveable_tags = ["v{new_major}"]
```

After the release tag, the bump creates or moves each of them to the release commit, and pushes them to
the remote `origin`, where they replace the tags of the same name.

`push_tag = true` pushes the release tag to `origin` as well. A bump never pushes the branch. Without a
remote called `origin`, nothing is pushed and a warning says so. Both keys need `tag = true`.

## Signing

`sign_tags = true` (alias `sign_tag`) creates a signed tag, with the signing key that Git is
configured to use. The `[tag]` block of the report shows `sign = true` or `sign = false` for every run.

## Extra commit arguments

`commit_args` is appended to the `git commit` command, split like a shell command line:

```toml {title=".bumpversion.toml"}
commit_args = "--no-verify"
```

That skips the repository's own `pre-commit` Git hooks for the release commit. It helps when a
formatter hook would fight the bump.

## Environment passed to git

`git commit` receives `BUMPVERSION_CURRENT_VERSION` and `BUMPVERSION_NEW_VERSION`. A `commit-msg` or
`prepare-commit-msg` hook in Git can use them to tell a release commit from any other commit. These
are separate from the `BVHOOK_*` variables that `bumpversion`'s own [hooks]({{< ref "/docs/configuration/hooks.md" >}})
receive.

If a bump stops after the files were rewritten, see
[Recovering from a failed bump]({{< ref "/docs/recovering.md" >}}).
