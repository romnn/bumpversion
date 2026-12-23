# 5. Read bump-my-version's configuration files unchanged, but stop at a misspelled section

**Status:** accepted · **Date:** 2026-12-24 · **Supersedes:** [ADR 1](0001-read-bump-my-version-configuration-unchanged.md)

## Context

[ADR 1](0001-read-bump-my-version-configuration-unchanged.md) makes bumpversion a drop-in replacement by treating every configuration that `bump-my-version` accepts as valid.
`bump-my-version` ignores an INI section it does not know, also when it is a misspelled one of its own, such as `[bumpversion:path:VERSION]` instead of `[bumpversion:file:VERSION]`.
A typo can then leave a version file unchanged while the release goes ahead.
Printing an error and going on, as bumpversion did, does not prevent that.

INI files also hold sections of other tools, in `setup.cfg` and in configurations that were copied from it, so an unknown section alone is no mistake.

## Decision

bumpversion reads the same files, with the same keys and the same Python format-string templates, as `bump-my-version`.
Without `--config-file`, it looks in the project directory for `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` and `setup.cfg`, in that order, and uses the first file that holds a bumpversion configuration.
Values given on the command line override the ones from that file.
Parse errors are reported at their location in the file.

A configuration that `bump-my-version` accepts and bumpversion rejects or reads differently is a bug, with one exception.
A misspelled bumpversion section in an INI file is an error and stops every command.
A section counts as one if either is true:

- Its name starts with `bumpversion:`, but it is no file, glob or part section.
- Its name has the form `<name>:file:<path>`, `<name>:glob:<pattern>` or `<name>:part:<name>`, but does not start with `bumpversion`.

Any other section belongs to another tool and is skipped.

## Consequences

Switching from the Python tool needs no configuration change, unless an INI file has such a section.
A misspelling that leaves neither `bumpversion:` nor a known kind, such as `[bumpverison:path:VERSION]`, still goes unnoticed.
Every configuration key in every supported file is a surface that a patch release keeps ([ADR 3](0003-the-cli-is-the-stable-surface.md)).
New behavior has to fit the existing key set or extend it compatibly, rather than introduce a format of its own.

## References

- `Config::from_ini_value` in `crates/bumpversion/src/config/ini.rs`
- `crates/bumpversion/src/config/` and `config_file_locations` in `config/mod.rs`
- `crates/bumpversion/test-data/bump-my-version.pyproject.toml`, a configuration taken from `bump-my-version`
- `find_config` in `crates/bumpversion/src/lib.rs`
