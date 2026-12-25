---
title: Recovering from a failed bump
description: What a failed hook or git step leaves in the working tree, and how to finish the release with finalize or undo the rewrites.
weight: 5
---

# Recovering from a failed bump

A bump runs in stages, and where it fails decides what is left behind:

- **[A setup hook fails](#a-setup-hook-fails-no-version-change-is-written):** nothing is
  rewritten. Fix the cause and bump again.
- **[A pre-commit hook](#a-pre-commit-hook-fails-the-changes-stay-in-the-working-tree) or
  [the commit](#the-commit-fails-the-changes-are-staged) fails:** the rewritten files stay in the
  working tree. [Finish the release](#finishing-the-release-with-finalize) with `finalize`, or
  [undo the rewrites](#undoing-the-rewrites).
- **[Pushing a tag fails](#pushing-a-tag-fails-the-release-is-local):** the commit and every tag exist.
  Push the tags by hand.
- **[A post-commit hook fails](#a-post-commit-hook-fails-nothing-is-rolled-back):** the commit and
  tag stay. Run the failed step by hand.
- **[The bump worked, but was the wrong one](#undoing-a-bump-that-worked):** remove the tag and the
  commit, as long as neither is pushed.

The examples on this page come from a repository at `/tmp/widget`.

## A setup hook fails: no version change is written

Setup hooks run before any file changes, so a failing one leaves no version change behind. A hook
that writes files itself leaves those files. The error names the command and shows its output:

{{< terminal "setup-hook-failed" >}}

Fix the precondition that the hook checks, and run the bump again.

## A pre-commit hook fails: the changes stay in the working tree

Pre-commit hooks run after the files are rewritten and before the commit. When one fails, nothing is
committed, and the rewritten files stay in the working tree:

{{< terminal "pre-commit-hook-failed" >}}

`git status --short` then lists the rewritten files as modified:

```console
$ git status --short
 M .bumpversion.toml
 M Cargo.toml
```

Fix the hook, then [finish the release](#finishing-the-release-with-finalize) or
[undo the rewrites](#undoing-the-rewrites).

## The commit fails: the changes are staged

`git commit` itself can fail, for example when Git has no author configured, when a signing key is
missing, or when the repository's own `pre-commit` Git hook rejects the commit. The error shows git's
command and its output:

{{< terminal "commit-failed" >}}

Here the rewritten files are already staged, so `git status --short` shows `M` in the first column.
Fix the cause, then [finish the release](#finishing-the-release-with-finalize) or
[undo the rewrites](#undoing-the-rewrites).

## Pushing a tag fails: the release is local

With `push_tag` or `moveable_tags`, the tags are pushed after the commit and all tags are made. If git
cannot push one, the run stops before the post-commit hooks. The error shows the command and what git
said. Do not bump again. Fix the cause, run the `git push` for the tags that are missing on the remote,
and run the post-commit hooks by hand.

## A post-commit hook fails: nothing is rolled back

Post-commit hooks run after the commit and tag steps. A failure there aborts the run, and nothing is
rolled back: a commit or tag this run made stays.

{{< terminal "post-commit-hook-failed" >}}

Fix the hook and run the failed step by hand. Do not bump again, which would make a second release.

## Finishing the release with finalize

{{< terminal "finalize" >}}

`--allow-dirty` is needed because the rewritten files are not committed yet. The warning is expected:
the config is ahead of the last tag until `finalize` tags the release.

`finalize` needs a tag for the previous release. It takes the previous version from the latest tag,
which has it in place of `{new_version}` in `tag_name`, and the configured `current_version` as the new one. Then it:

- runs the pre-commit hooks again;
- commits the configured files and the
  [`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}});
- creates the tag, and runs the post-commit hooks.

Pass `finalize` the options you gave the bump, such as `--dir` or `--commit-all`. Leave out only
`--current-version` and `--new-version`, because `finalize` reads the new version from the config.

It does not rewrite the files again, and it does not run the setup hooks. It honors the configured
`commit` and `tag` settings.

## Undoing the rewrites

To abandon the bump, put back each file the report lists. The second form also unstages the file:

```bash
# Not staged, as after a pre-commit hook failure
git restore Cargo.toml

# Staged, as after a failure at the commit step
git restore --source=HEAD --staged --worktree Cargo.toml
```

Put back the files a hook wrote too, such as a regenerated `CHANGELOG.md` or `Cargo.lock`. Name the
files one by one: a file that holds other unsaved edits loses them too.

## Finalize refuses to run

`finalize` stops in two cases. When the release is already tagged, there is nothing to finalize:

{{< terminal "finalize-tagged" >}}

When the repository has no tag for the previous release, `finalize` cannot tell which version it
follows:

{{< terminal "finalize-untagged" >}}

Create that tag on the commit that holds the previous release, then run `finalize` again.

## Undoing a bump that worked

A bump of the wrong part, such as `minor` instead of `patch`, makes a commit and a tag like any
other. While neither is pushed, remove the tag, then the commit:

```bash
git tag -d v1.4.3
git reset --keep HEAD~1
```

`--keep` moves the branch back one commit and puts the files, the config included, back at the old
version. It refuses to run when that would overwrite uncommitted changes. Then bump again with the
right part.

A bump with `--commit-all` also committed your own edits, and `--keep` takes them out of the files.
Use `git reset HEAD~1` instead, which leaves every file as it is, and undo only the version changes.

Once the tag is pushed, others may have fetched it or a publish workflow may have run on it. Release
the next version instead of rewriting the history.
