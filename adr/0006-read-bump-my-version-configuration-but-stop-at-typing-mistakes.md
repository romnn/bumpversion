# 6. Read bump-my-version's configuration files unchanged, but stop at typing mistakes

**Status:** accepted · **Date:** 2026-12-24 · **Supersedes:** [ADR 5](0005-read-bump-my-version-configuration-but-stop-at-a-misspelled-section.md)

## Context

[ADR 5](0005-read-bump-my-version-configuration-but-stop-at-a-misspelled-section.md) treats every configuration that `bump-my-version` accepts as valid, except for one with a misspelled INI section.
A misspelled key does the same harm as a misspelled section.
`bump-my-version` ignores it, so `commits = true` makes a release without a commit, and `replaces` in a file entry leaves the default replacement in place.

A key can also be unknown because a newer `bump-my-version` added it, or because bumpversion does not support it.
Stopping there would break the promise that switching needs no configuration change.

There is a second difference that ADR 5 does not record.
`bump-my-version` applies the global `search` and `replace` to `current_version` in a TOML config.
When they are written for the version files, `current_version` stays at the old version, and the next bump starts from it.

## Decision

bumpversion reads the same files, with the same keys and the same Python format-string templates, as `bump-my-version`.
Without `--config-file`, it looks in the project directory for `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` and `setup.cfg`, in that order, and uses the first file that holds a bumpversion configuration.
Values given on the command line override the ones from that file.
Parse errors are reported at their location in the file.

A configuration that `bump-my-version` accepts and bumpversion rejects or reads differently is a bug, with these exceptions.

**A typing mistake stops every command.**
A typing mistake is a wrong, missing or extra character, or two neighboring characters swapped.

- A key is misspelled if it is one typing mistake away from a key that its table or section can have.
  The case and dashes in place of underscores do not count as mistakes, so `commit-args` is misspelled too.
  Any other unknown key is ignored with a warning.
  Options under `[DEFAULT]` in an INI file are not checked, because they can be meant for other tools.
- An INI section is meant for bumpversion if the part of its name before the first colon is `bumpversion`, in any case and also with one typing mistake.
  It then has to be `[bumpversion]`, `[bumpversion:file:<path>]`, `[bumpversion:glob:<pattern>]` or `[bumpversion:part:<name>]`, in lower case, where a label or suffix may follow the kind.
  Anything else is misspelled, also with an empty last part or with more than three parts.
  Any other section belongs to another tool and is skipped.

**A `current_version` that the config sets always becomes the new version**, whatever the global `search` and `replace` say.
It is the version of the next bump and has to be the one that this bump tagged.
The same holds for a static `project.version` next to it in `pyproject.toml`, if it was the current version.

A file that holds only sections of other tools is no bumpversion configuration, so the search goes on to the next file.

These alternatives lost:

- **Every unknown key is an error.**
  This rejects a configuration that uses a key bumpversion does not support yet, such as `moveable_tags`.
- **Every unknown key is a warning.**
  A release in CI goes ahead, and nobody reads the warning before it is published.
- **A list of the keys that `bump-my-version` has and bumpversion does not.**
  It would have to follow every release of another project.
- **Only the sections that start with `bumpversion` are bumpversion's**, which is how `bump-my-version` picks them.
  This claims a section such as `[bumpversion-release]`, which can be another tool's, and `[bumpverison:file:VERSION]` would still go unnoticed.
- **Two or more typing mistakes.**
  One mistake is what a reader can check at a glance, and it keeps the names of other tools far away: `bumpver`, which also has sections in `setup.cfg`, is four characters from `bumpversion`.

## Consequences

Switching from the Python tool needs no configuration change, unless the configuration has a typing mistake.
A key that is two mistakes away from every known one only gets a warning.
A section with two mistakes in the word, with a wrong separator as in `[bumpversion.file:VERSION]`, or under another name altogether still goes unnoticed in `setup.cfg`, and gets a warning in any other INI file.
Another tool's section cannot be called `bumpversion` or a word one character from it, such as `[bump2version]`.
A `current_version` with a decoration that `serialize` does not write, such as `v1.2.3`, loses it with the first bump.
Every configuration key in every supported file is a surface that a patch release keeps ([ADR 3](0003-the-cli-is-the-stable-surface.md)).
New behavior has to fit the existing key set or extend it compatibly, rather than introduce a format of its own.

## References

- `KnownKeys` in `crates/bumpversion/src/config/keys.rs`, which the parsers fill with the keys they read
- `Document::parse` in `crates/bumpversion/src/config/ini.rs`
- `crates/bumpversion/src/config/` and `config_file_locations` in `config/mod.rs`
- `crates/bumpversion/test-data/bump-my-version.pyproject.toml`, a configuration taken from `bump-my-version`
- `find_config` in `crates/bumpversion/src/lib.rs`
