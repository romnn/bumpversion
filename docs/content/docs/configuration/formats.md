---
title: Config file formats
description: Which config file bumpversion reads and in what order, how --config-file picks a format, and how the TOML and INI layouts differ.
weight: 1
---

# Config file formats

`bumpversion` reads its configuration from the directory it runs in, or from the directory given
with `--dir`. It tries four file names, in this order:

| # | File | Section |
| --- | --- | --- |
| 1 | `.bumpversion.toml` | `[tool.bumpversion]` |
| 2 | `.bumpversion.cfg` | `[bumpversion]` |
| 3 | `pyproject.toml` | `[tool.bumpversion]` |
| 4 | `setup.cfg` | `[bumpversion]` |

The first file with a usable section wins, and only that file is read. Settings are never merged
across files. Two kinds of file change the search:

- **A file that does not parse** stops the search with its error, even when a file after it is
  valid.
- **A `pyproject.toml` with no `[tool.bumpversion]` table**, or with an empty one, and an INI file
  that holds only sections of other tools are skipped, and the search goes on.

If no file has a usable section, the run fails with `no bumpversion configuration found in <dir>`.

`Cargo.toml` is not read yet, so a `[package.metadata.bumpversion]` table has no effect.

## Choosing a file

- **New project:** `.bumpversion.toml`. It is found first, and it keeps release settings out of the
  package manifest.
- **Python project:** `[tool.bumpversion]` in `pyproject.toml`, next to the rest of its tooling.
- **Existing `bump2version` project:** leave `setup.cfg` or `.bumpversion.cfg` where it is. It is
  read as it is.

## Using another file name

`--config-file <path>` reads one file instead of searching. A relative path starts at
the directory you run the command in, also with `--dir`. The format follows the file name:

- a `.cfg` or `.ini` name is read as INI;
- `pyproject.toml` and `setup.cfg` are read in their own layouts;
- any other name is read as TOML, with a `[tool.bumpversion]` table.

The file is rewritten and committed like a config that was found by searching. A symlink stands for the
file it points to. A file outside the Git repository only supplies settings: a warning says so, and its
`current_version` stays as it is.

Two mistakes fail the run:

- **A path that does not exist** fails with `config file <path> does not exist`.
- **A file with no `bumpversion` section** fails with
  `no bumpversion configuration found in <path>`.

## TOML

The native format, laid out in three parts:

- **`[tool.bumpversion]`** holds everything.
- **Each file** is an entry in an array of tables.
- **Each component's settings** sit under `parts`.

This `pyproject.toml` keeps the version in two places, and `__init__.py` in a third one:

```toml {title="pyproject.toml"}
[project]
name = "widget"
version = "0.3.1"

[tool.bumpversion]
current_version = "0.3.1"
commit = true
tag = true
tag_name = "v{new_version}"
message = "chore(release): {current_version} → {new_version}"

[[tool.bumpversion.files]]
filename = "src/widget/__init__.py"
```

A bump sets `current_version` and `version` under `[project]`, so `pyproject.toml` needs no entry of
its own. A `version` that is not the current version stays, with a warning.

### Regexes in TOML

The `parse` key is a regex, and regexes are full of backslashes. Use a TOML literal string (single
quotes), which takes them as written:

```toml
parse = '(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)'
```

In a basic string (double quotes), every backslash has to be doubled:

```toml
parse = "(?P<major>\\d+)\\.(?P<minor>\\d+)\\.(?P<patch>\\d+)"
```

## INI

`.bumpversion.cfg` and `setup.cfg` use the INI layout that `bump2version` used, so an existing
project keeps working. A `setup.cfg` for a package whose version is in `setup.cfg` and in
`widget/__init__.py`, with one glob of documentation files:

```ini {title="setup.cfg"}
[metadata]
name = widget
version = 4.2.0

[bumpversion]
current_version = 4.2.0
commit = True
tag = True
tag_name = release-{new_version}
serialize =
    {major}.{minor}.{patch}

[bumpversion:file:setup.cfg]

[bumpversion:file:widget/__init__.py]

[bumpversion:glob:docs/*.rst]
```

The differences from TOML:

- Global keys go in `[bumpversion]`.
- Each file entry is its own section, named `[bumpversion:file:<path>]`.
- A glob entry is `[bumpversion:glob:<pattern>]`, and a component entry is
  `[bumpversion:part:<name>]`.
- A label can follow `file`, `glob` or `part`, as in `[bumpversion:file (heading):CHANGELOG.md]`, so
  that two sections can name the same file.
- Every section inherits the options under `[DEFAULT]` that it does not set itself. Options before
  the first section header count as defaults too, although bump-my-version rejects such a file.
- A misspelled section, such as `[bumpversion:path:VERSION]` or `[bumpverison:file:VERSION]`, is an
  error. A section counts as one if the part before the first colon is `bumpversion`, in any case
  and with up to one typing mistake, but the name is none of the four above. The sections of other
  tools are skipped.
- Values are not quoted. Booleans accept `True` and `False` as well as `true` and `false`.
- A list is written one item per line, indented, or separated by commas without
  spaces on one line.
- A line that is indented farther than the option above it continues the value, also when it is in
  brackets, such as `[skip ci]` in a `message`. Section headers belong at the start of the line.
- The literal value `None` means unset.
- `glob_exclude` is not supported in INI. Use TOML for that.

## Existing bump-my-version and bump2version projects

The TOML and INI layouts are the ones bump-my-version and bump2version use, so an existing config file
is read in place. [Moving from bump-my-version]({{< ref "/docs/migrating.md" >}}) lists what is not
supported yet.
