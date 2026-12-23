# 5. Read bump-my-version's configuration files unchanged, but stop at an unknown section

**Status:** accepted · **Date:** 2026-12-24 · **Supersedes:** [ADR 1](0001-read-bump-my-version-configuration-unchanged.md)

## Context

[ADR 1](0001-read-bump-my-version-configuration-unchanged.md) makes bumpversion a drop-in replacement by treating every configuration that `bump-my-version` accepts as valid.
`bump-my-version` ignores an INI section it does not know.
A misspelled one, such as `[bumpversion:path:VERSION]` instead of `[bumpversion:file:VERSION]`, therefore releases a version that the file does not have, and nothing tells the user.
Printing an error and going on, as bumpversion did, is no better: the release is made by the time someone reads it.

## Decision

bumpversion reads the same files, with the same keys and the same Python format-string templates, as `bump-my-version`.
Without `--config-file`, it looks in the project directory for `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` and `setup.cfg`, in that order, and uses the first file that holds a bumpversion configuration.
Values given on the command line override the ones from that file.
`Cargo.toml` is in the search list but is not read yet.
Parse errors are reported at their location in the file, which is why the TOML and INI parsers keep spans.

A configuration that `bump-my-version` accepts and bumpversion rejects or reads differently is a bug, with one exception.
An INI section that bumpversion does not know is an error and stops every command:

- In `.bumpversion.cfg`, or another INI file that `--config-file` names, that is every section other than `[bumpversion]`, `[bumpversion:file:…]`, `[bumpversion:glob:…]` and `[bumpversion:part:…]`, because the file belongs to bumpversion alone.
- In `setup.cfg`, wherever it is, that is only a section whose name starts with `bumpversion:`, because the others belong to other tools.

## Consequences

Switching from the Python tool needs no configuration change, unless an INI file has a section that never had an effect.
A project can run either tool during a migration.
A section name that is misspelled before the first colon in `setup.cfg` still goes unnoticed, because it looks like the section of another tool.
Every configuration key in every supported file is a surface that a patch release keeps ([ADR 3](0003-the-cli-is-the-stable-surface.md)).
New behavior has to fit the existing key set or extend it compatibly, rather than introduce a format of its own.

## References

- `Config::from_ini_value` in `crates/bumpversion/src/config/ini.rs`
- `crates/bumpversion/src/config/` and `config_file_locations` in `config/mod.rs`
- `crates/bumpversion/test-data/bump-my-version.pyproject.toml`, a configuration taken from `bump-my-version`
- `find_config` in `crates/bumpversion/src/lib.rs`
