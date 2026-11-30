---
title: Recovering from a failed bump
description: What a failed hook or git step leaves in the working tree, and how to finish the release with finalize or undo the rewrites.
weight: 4
---

# Recovering from a failed bump

A bump runs in stages, and where it fails decides what is left behind. Two cases come up most: a
setup hook that fails, which leaves no version change, and a pre-commit hook that fails, which leaves the
rewritten files in the working tree.

## A setup hook fails: no version change is written

Setup hooks run before any file changes, so a failing one leaves no version change behind. A hook that writes files itself leaves those files. The error names
the command and shows its output:

```text
error: setup hook failed with exit code 1
  cd . && sh -c 'echo boom >&2; false'

stderr:
  boom
```

Fix the precondition that the hook checks, and run the bump again.

## A pre-commit hook fails: the changes stay in the working tree

Pre-commit hooks run after the files are rewritten and before the commit. When one fails, nothing is
committed, and the rewritten files stay in the working tree:

```text
error: pre-commit hook failed with exit code 1
  cd . && sh -c false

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

To finish the release once the hook is fixed, run `finalize`. It needs the previous release tagged, as the refusal below explains:

```bash
bumpversion finalize --allow-dirty
```

`finalize` takes the previous version from the latest tag, and the configured `current_version` as the
new one. It runs the pre-commit hooks again, commits the configured files and the
[`additional_files`]({{< ref "/docs/configuration/files.md#extra-files-in-the-commit" >}}), creates the
tag, and runs the post-commit hooks. It does not rewrite the files again, and it does not run the setup
hooks. It honors the configured `commit` and `tag` settings.

`--allow-dirty` is needed because the rewritten files are not committed yet. While the config is ahead
of the last tag, bumpversion warns about the mismatch, and the warning is expected here:

```text
 WARN bumpversion::common: version 1.4.3 from config does not match last tagged version (1.4.2)
```

To abandon the bump instead, put back each file the report lists. A file that is not staged, as after a pre-commit hook failure, comes back with `git restore <file>`. A file that is staged, as after a failure at the commit step, needs `git restore --source=HEAD --staged --worktree <file>`, which also unstages it. Name the files one by one: a file that holds other unsaved edits loses them too.

## Finalize refuses to run

`finalize` stops in two cases:

```text
$ bumpversion finalize --allow-dirty
error: version 1.4.3 is already tagged
```

The release is complete, so there is nothing to finalize.

```text
$ bumpversion finalize
error: cannot finalize without a previous tagged version

finalize takes the previous version from the latest tag, and the repository has none.
```

The repository has no tag for the previous release. Create that tag on the commit that holds the
previous release, then run `finalize` again.

## A post-commit hook fails: the commit stays

Post-commit hooks run after the commit and tag steps. A failure there aborts the run, but the commit stays, and so does the tag when tagging is on. With tagging on, `finalize` cannot run the hooks again, because the version is already tagged. Run the failed step by hand.
