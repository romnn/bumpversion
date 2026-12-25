---
title: Files to rewrite
description: Which files bumpversion edits, what it replaces in each, how globs match, and which extra files a release commit stages.
weight: 2
---

# Files to rewrite

Each `[[tool.bumpversion.files]]` entry names one file or one glob:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "Cargo.toml"

[[tool.bumpversion.files]]
glob = "packages/*/package.json"
```

An entry names exactly one of `filename` or `glob`. Naming both, or neither, is a configuration error,
and the run fails. The `current_version` in the config file is updated without an entry for it.

## What gets replaced

Every entry has a `search` template and a `replace` template. They default to:

```toml {title=".bumpversion.toml"}
search  = "{current_version}"
replace = "{new_version}"
```

So every occurrence of the current version string in the file becomes the new one. `search` matches
the text literally, so a version such as `1.4.2` cannot have its dots act as regex wildcards.

With `regex = true`, `search` is a regex. Its `^` and `$` match at every line, and `.` also matches a
line break, so write `[^\n]*` rather than `.*` for the rest of a line. `replace` refers to a capture
group as Python does, with `\1`, `\g<1>` or `\g<name>`:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "deploy.yaml"
regex   = true
search  = '(image: registry\.example\.com/widget:){current_version}'
replace = '\g<1>{new_version}'
```

Use `\g<1>` when a version follows, because the version would continue the number in `\1`. Write `\\`
for a backslash.

## Narrowing the match

A bare `{current_version}` is too broad when the same string appears somewhere it should not change,
such as a pinned dependency with the same version number. Give the entry enough context to match only
what it should:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "package.json"
search   = '"version": "{current_version}"'
replace  = '"version": "{new_version}"'
```

Now only the manifest's own `version` key matches. `search` and `replace` are per-file overrides of
the global keys.

The global `search` and `replace` do not affect the config's own `current_version`, which always
becomes the new version.

In a Rust crate, an external dependency can have the same version as the crate itself, and a bare
`{current_version}` would change it too. A multi-line search takes the package name as context:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "Cargo.toml"
search = '''
name = "widget"
version = "{current_version}"'''
replace = '''
name = "widget"
version = "{new_version}"'''
```

With that entry, `smallbitset = "1.4.2"` under `[dependencies]` keeps its version, and only the
`[package]` version changes.

## Globs

A `glob` entry expands to every matching file, so a monorepo needs one entry rather than one per
package. Matched files are processed in sorted order, and adding a package needs no config change.

`glob_exclude` removes matches. It is TOML only:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
glob = "packages/**/package.json"
glob_exclude = ["packages/vendor/**"]
```

How patterns match:

- Wildcards match regardless of case. A name with no wildcard has to be spelled as the file is
  spelled on a file system that distinguishes case.
- A `*` matches within one directory level, so `packages/*/package.json` does not reach
  `packages/x/y/package.json`. A `**` matches at any depth.
- A wildcard skips hidden files and directories, so `**/package.json` does not reach
  `.next/package.json`. Spell out the dot to match them, as in `.github/*.yaml`. `glob_exclude` does
  not need that.
- A glob is relative to the directory `bumpversion` runs in, or to the one `--dir` names.
- A glob that matches nothing is a warning, not an error. Only a literal `filename` fails when its file is
  missing.

A broad pattern can take in files you did not mean, so use `glob_exclude` for those.

The same file can be named by more than one entry. Each entry's changes are applied in config order.

## Files for some bumps only

`include_bumps` limits an entry to the bumps of the components it names, and `exclude_bumps` leaves
some out. A file that states which major version it is compatible with changes only with that one:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "COMPATIBILITY"
include_bumps = ["major"]
```

`--new-version` names no component, so it changes every file.

## Missing files and missing versions

A configured file that does not exist fails the run:

{{< terminal "missing-file" >}}

So does a configured file that does not contain what its entry searches for, such as a file that was
left at an older version:

{{< terminal "missing-version" >}}

Both stop the bump before it rewrites a file, also in a dry run.

A file that may lack the version can say so, and `ignore_missing_files` does the same for a file that
may not exist. The bump then goes on without it:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "docs/install.md"
ignore_missing_version = true
```

The global keys and the flags `--ignore-missing-version` and `--ignore-missing-files` apply to every
entry that does not set the key itself.

## Extra files in the commit

`additional_files` lists paths that are staged with the release commit. It does not rewrite them. Use it
for a file that a [hook]({{< ref "/docs/configuration/hooks.md" >}}) regenerates, such as a lockfile or
a changelog:

```toml {title=".bumpversion.toml"}
additional_files = ["Cargo.lock", "CHANGELOG.md"]
```

- An entry can be a glob pattern. A pattern that matches nothing is skipped with a warning.
- Paths and patterns are relative to the directory `bumpversion` runs in, or to the one `--dir` names,
  like those in `[[files]]`.
- A matched directory is staged with everything under it, so a stray untracked file in it is
  committed too. List a narrower path or a glob to avoid that.
- Each entry is staged with `git add`, so modified, deleted, new and renamed files under it are all
  committed. `bumpversion` stages nothing outside the listed paths, and ignored files are skipped. A file that is already staged goes into the commit too.
- The files from `[[files]]` entries and a config file in the repository are staged with `git add --update`, which
  needs files git already tracks. When one is untracked, a bump that commits stops before it
  rewrites anything. Commit such a file first, or list its path in `additional_files` too. A glob or a
  directory that covers it is not enough, and git must not ignore it.

For a Rust project, the [Cargo.lock example]({{< ref "/docs/rust.md#keeping-cargolock-in-the-release-commit" >}})
shows the whole pattern: a hook that refreshes the lockfile, and the entry that stages it.
