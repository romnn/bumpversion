---
title: Inspecting values
description: Read the next version, the resolved current version and the files a bump would touch, without changing anything.
weight: 2
---

# Inspecting values

Two commands report without changing anything. Both skip the
[clean-tree check]({{< ref "/docs/configuration/vcs.md#the-clean-tree-check" >}}), so they work in a
repository with uncommitted work.

## show-bump

Prints the version that a bump of a component would produce:

```console
$ bumpversion show-bump patch
old_version=1.4.2
new_version=1.4.3
```

The output is two `name=value` lines. Read a value from them with `sed`:

```bash
set -o pipefail
new_version=$(bumpversion show-bump minor | sed -n 's/^new_version=//p')
echo "releasing $new_version"
```

It answers "what would this bump produce" without the report. It is the quickest way to check a
[pre-release ladder]({{< ref "/docs/configuration/versioning.md#optional-components-and-pre-release-ladders" >}}).

## show

Prints values from the resolved configuration and the repository:

```console
$ bumpversion show current_version
1.4.2
```

- With **one variable**, the output is the bare value, so a script can read it with
  `version=$(bumpversion show current_version)`. Warnings, such as a configured version that differs
  from the last tag, go to stderr. With an INI config, keep only the last line, because
  [the INI reader prints to stdout too]({{< ref "/docs/configuration/formats.md#ini" >}}):
  `version=$(bumpversion show current_version | tail -n 1)`.
- With **two or more**, the output is one `name=value` line per variable:

```console
$ bumpversion show current_version current_tag branch_name
current_version=1.4.2
current_tag=v1.4.2
branch_name=main
```

Most [placeholders]({{< ref "/docs/configuration/reference.md#placeholders" >}}) can be shown:
`current_version`, `current_tag`, `branch_name`, `commit_sha`, `distance_to_latest_tag`, `dirty`,
`repository_root`, `now`, `utcnow`, and the per-component values such as `current_major`. The
`new_version` variable is empty during a `show`, because no bump is in progress. Use `show-bump` for the
next version.

`show files` lists the files that the configuration resolves to, one path per line. It is the quickest
way to check that a `glob` matches what you expected. The paths are absolute:

```console
$ bumpversion show files
/tmp/monorepo/packages/cli/package.json
/tmp/monorepo/packages/core/package.json
```

A name that is not a variable is a warning, not an error. The command still exits with `0`, so a typo
does not fail a script. `show` prints values from its context, not configuration keys, so it finds
no `tag_name`, which is a template you configure:

{{< terminal "show-unknown" >}}

## Debugging a configuration

When a bump does not do what you expect, check these in order:

1. `bumpversion show current_version`. Is the version read from the file you think?
2. `bumpversion show files`. Does the file set match what you intended, especially with globs?
3. `bumpversion show-bump <component>`. Does the arithmetic give the number you expected?
4. `bumpversion --dry-run -vv <component>`. Does each file's `search` template render to a string that
   the file contains?

Step 4 catches most problems. The report prints each rendered template beside its concrete value, so a
`search` that matched nothing stands out at once.
