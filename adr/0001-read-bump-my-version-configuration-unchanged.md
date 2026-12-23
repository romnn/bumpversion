# 1. Read bump-my-version's configuration files unchanged, so bumpversion is a drop-in replacement

**Status:** superseded by [ADR 5](0005-read-bump-my-version-configuration-but-stop-at-a-misspelled-section.md) · **Date:** 2026-12-01

## Context

Projects that already version with the Python `bump-my-version` (formerly `bumpversion` and `bump2version`) keep their configuration in `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` or `setup.cfg`.
A tool that asked them to rewrite it in a new format would have to win them over first, and would leave two configurations to keep in step during a migration.

## Decision

bumpversion reads the same files, with the same keys and the same Python format-string templates, as `bump-my-version`.
Without `--config-file`, it looks in the project directory for `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` and `setup.cfg`, in that order, and uses the first file that holds a bumpversion configuration.
Values given on the command line override the ones from that file.
`Cargo.toml` is in the search list but is not read yet.
Parse errors are reported at their location in the file, which is why the TOML and INI parsers keep spans.

A configuration that `bump-my-version` accepts and bumpversion rejects or reads differently is a bug.

## Consequences

Switching from the Python tool needs no configuration change, and a project can run either tool during a migration.
Every configuration key in every supported file is a surface that a patch release keeps ([ADR 3](0003-the-cli-is-the-stable-surface.md)).
New behavior has to fit the existing key set or extend it compatibly, rather than introduce a format of its own.

## References

- `crates/bumpversion/src/config/` and `config_file_locations` in `config/mod.rs`
- `crates/bumpversion/test-data/bump-my-version.pyproject.toml`, a configuration taken from `bump-my-version`
- `find_config` in `crates/bumpversion/src/lib.rs`
