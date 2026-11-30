---
title: Recovering from a failed bump
description: What a failed hook or git step leaves in the working tree, and how to finish the release with finalize or undo the rewrites.
weight: 5
---

# Recovering from a failed bump

A bump runs in stages, and where it fails decides what is left behind:

- **A setup hook fails:** nothing is rewritten. Fix the cause and bump again.
- **A pre-commit hook or the commit fails:** the rewritten files stay in the working tree. Finish
  the release with `finalize`, or undo the rewrites.
- **A post-commit hook fails:** the commit and tag stay. Run the failed step by hand.
- **The bump worked, but was the wrong one:** remove the tag and the commit, as long as neither is
  pushed.

The examples on this page come from a repository at `/tmp/widget`.

## A setup hook fails: no version change is written

Setup hooks run before any file changes, so a failing one leaves no version change behind. A hook
that writes files itself leaves those files. The error names the command and shows its output:

```text
$ bumpversion patch
error: setup hook failed with exit code 1
  cd /tmp/widget && sh -c 'echo boom >&2; false'

stderr:
  boom
```

Fix the precondition that the hook checks, and run the bump again.

## A pre-commit hook fails: the changes stay in the working tree

Pre-commit hooks run after the files are rewritten and before the commit. When one fails, nothing is
committed, and the rewritten files stay in the working tree:

```text
$ bumpversion patch
error: pre-commit hook failed with exit code 1
  cd /tmp/widget && sh -c false

The version changes are still in your working tree. Either revert them and start over, or fix the issue and run:

  bumpversion finalize --allow-dirty
```

`git status --short` then lists the rewritten files as modified:

```text
$ git status --short
 M .bumpversion.toml
 M Cargo.toml
 M README.md
```

Fix the hook, then [finish the release](#finishing-the-release-with-finalize) or
[undo the rewrites](#undoing-the-rewrites).

## The commit fails: the changes are staged

`git commit` itself can fail, for example when Git has no author configured, when a signing key is
missing, or when the repository's own `pre-commit` Git hook rejects the commit. The error shows git's
command and its output:

```text
$ bumpversion patch
error: failed to create the release commit with exit code 1
  cd /tmp/widget && git commit -F /tmp/.tmpsakfMl/commit-message.txt

stderr:
  lint failed

The version changes are still in your working tree. Either revert them and start over, or fix the issue and run:

  bumpversion finalize --allow-dirty
```

Here the rewritten files are already staged, so `git status --short` shows `M` in the first column.
Fix the cause, then [finish the release](#finishing-the-release-with-finalize) or
[undo the rewrites](#undoing-the-rewrites).

## A post-commit hook fails: nothing is rolled back

Post-commit hooks run after the commit and tag steps. A failure there aborts the run, and nothing is
rolled back: a commit or tag this run made stays.

```text
$ bumpversion patch
error: post-commit hook failed with exit code 2
  cd /tmp/widget && sh -c 'sh scripts/notify.sh'

stderr:
  sh: 0: cannot open scripts/notify.sh: No such file

The release commit and tag were already created. Only the hook failed.
```

Fix the hook and run the failed step by hand. Do not bump again, which would make a second release.

## Finishing the release with finalize

{{< command "bumpversion finalize --allow-dirty" >}}

`finalize` needs a tag for the previous release. It takes the previous version from the latest tag,
and the configured `current_version` as the new one. Then it:

- runs the pre-commit hooks again;
- commits the configured files and the
  [`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}});
- creates the tag, and runs the post-commit hooks.

It does not rewrite the files again, and it does not run the setup hooks. It honors the configured
`commit` and `tag` settings.

`--allow-dirty` is needed because the rewritten files are not committed yet. While the config is ahead
of the last tag, bumpversion warns about the mismatch, and the warning is expected here:

```text
 WARN bumpversion::common: version 1.4.3 from config does not match last tagged version (1.4.2)
```

## Undoing the rewrites

To abandon the bump, put back each file the report lists:

- **Not staged**, as after a pre-commit hook failure: `git restore <file>`.
- **Staged**, as after a failure at the commit step:
  `git restore --source=HEAD --staged --worktree <file>`, which also unstages it.

Put back the files a hook wrote too, such as a regenerated `CHANGELOG.md` or `Cargo.lock`. Name the
files one by one: a file that holds other unsaved edits loses them too.

## Finalize refuses to run

`finalize` stops in two cases. When the release is already tagged, there is nothing to finalize:

```text
$ bumpversion finalize --allow-dirty
error: version 1.4.3 is already tagged
```

When the repository has no tag for the previous release, `finalize` cannot tell which version it
follows:

```text
$ bumpversion finalize
error: cannot finalize without a previous tagged version

finalize takes the previous version from the latest tag, and the repository has none.
```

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

Once the tag is pushed, others may have fetched it or a publish workflow may have run on it. Release
the next version instead of rewriting the history.
