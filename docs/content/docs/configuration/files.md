---
title: Files to rewrite
description: Which files bumpversion edits, what it replaces in each, how globs match, and which extra files a release commit stages.
weight: 2
---

# Files to rewrite

Each `[[tool.bumpversion.files]]` entry names one file or one glob:

```toml
[[tool.bumpversion.files]]
filename = "Cargo.toml"

[[tool.bumpversion.files]]
glob = "packages/*/package.json"
```

An entry names exactly one of `filename` or `glob`. Naming both, or neither, is a configuration error,
and the run fails. The config file is always rewritten and committed, so it is never listed.

## What gets replaced

Every entry has a `search` template and a `replace` template. They default to:

```toml
search  = "{current_version}"
replace = "{new_version}"
```

So every occurrence of the current version string in the file becomes the new one. `search` matches
the text literally, so a version such as `1.4.2` cannot have its dots act as regex wildcards.

> [!WARNING]
> `replace` is a regex replacement, where `$1` refers to a capture group. Write `$$` for a literal
> dollar sign.

## Narrowing the match

A bare `{current_version}` is too broad when the same string appears somewhere it should not change,
such as a pinned dependency with the same version number. Give the entry enough context to match only
what it should:

```toml
[[tool.bumpversion.files]]
filename = "package.json"
search   = '"version": "{current_version}"'
replace  = '"version": "{new_version}"'
```

Now only the manifest's own `version` key matches. `search` and `replace` are per-file overrides of
the global keys.

## Globs

A `glob` entry expands to every matching file, so a monorepo needs one entry rather than one per
package. Matched files are processed in sorted order, and adding a package needs no config change.

`glob_exclude` removes matches. It is TOML only:

```toml
[[tool.bumpversion.files]]
glob = "packages/*/package.json"
glob_exclude = ["packages/internal/package.json"]
```

Wildcards match regardless of case. A `*` matches within one directory level, so `packages/*/package.json` does not reach `packages/x/y/package.json`, while `**` matches at any depth. A broad pattern can still take in files you did not mean, so use `glob_exclude` for those. A glob resolves from the directory bumpversion runs in, and `--dir` does not change that. A glob that matches nothing is not an error: a literal `filename` is what fails when its file is missing. A name with no wildcard has to
be spelled as the file is spelled on a file system that distinguishes case.

The same file can be named by more than one entry. Each entry's changes are applied in config order.

## Missing files and missing versions

A configured file that does not exist fails the run:

```text
error: io error for ./README.md

Caused by:
  No such file or directory (os error 2)
```

A configured file that no longer contains the current version is left as it is. Its block in the
[verbose report]({{< ref "/docs/commands/bump.md" >}}) says `no changes`, and the run goes on. The commit then holds the files that changed and anything else already staged, so check the report when a release touches fewer files than you expected.

The `ignore_missing_files` and `ignore_missing_version` keys, and their command-line flags, do not
change either result yet.

## Extra files in the commit

`additional_files` lists paths that are staged with the release commit but are not rewritten. Use it
for a file that a [hook]({{< ref "/docs/configuration/hooks.md" >}}) regenerates, such as a lockfile or
a changelog:

```toml
additional_files = ["Cargo.lock", "CHANGELOG.md"]
```

- An entry can be a glob pattern. Patterns resolve against the repository root, and a pattern that
  matches nothing is skipped with a warning.
- A matched directory is staged with everything under it, so a stray untracked file in it is
  committed too. List a narrower path or a glob to avoid that.
- Each entry is staged with `git add`, so modified, deleted, new and renamed files under it are all
  committed. bumpversion stages nothing outside the listed paths, and ignored files are skipped. A file that is already staged goes into the commit too.
- Changes to the files from `[[files]]` entries and to the config file are staged only for files git
  already tracks.

For a Rust project, the [Cargo.lock example]({{< ref "/docs/configuration/hooks.md#rust-keeping-cargolock-in-the-release-commit" >}})
shows the whole pattern: a hook that refreshes the lockfile, and the entry that stages it.
