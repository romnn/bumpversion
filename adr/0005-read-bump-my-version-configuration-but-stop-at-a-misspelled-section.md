# 5. Read bump-my-version's configuration files unchanged, but stop at a misspelled section

**Status:** accepted · **Date:** 2026-12-24 · **Supersedes:** [ADR 1](0001-read-bump-my-version-configuration-unchanged.md)

## Context

[ADR 1](0001-read-bump-my-version-configuration-unchanged.md) makes bumpversion a drop-in replacement by treating every configuration that `bump-my-version` accepts as valid.
`bump-my-version` ignores an INI section it does not know, also when it is a misspelled one of its own, such as `[bumpversion:path:VERSION]` instead of `[bumpversion:file:VERSION]`.
A typo can then leave a version file unchanged while the release goes ahead.
Printing an error and going on, as bumpversion did, does not prevent that.

INI files also hold sections of other tools, in `setup.cfg` and in configurations that were copied from it, so an unknown section alone is no mistake.
These sections must never stop a bump, whatever they are called.
Only the start of a name says whose section it is: `file`, `glob` and `part` are common words, and a section such as `[tox:files:lint]` has the form of a bumpversion section without being one.

## Decision

bumpversion reads the same files, with the same keys and the same Python format-string templates, as `bump-my-version`.
Without `--config-file`, it looks in the project directory for `.bumpversion.toml`, `.bumpversion.cfg`, `pyproject.toml` and `setup.cfg`, in that order, and uses the first file that holds a bumpversion configuration.
Values given on the command line override the ones from that file.
Parse errors are reported at their location in the file.

A configuration that `bump-my-version` accepts and bumpversion rejects or reads differently is a bug, with one exception.
A misspelled bumpversion section in an INI file is an error and stops every command.
Two questions are answered one after the other for the name of every section, in the same way in every INI file:

1. Whose section is it?
   It is meant for bumpversion if its name starts with `bumpversion`, in any case and also with one typing mistake in that word: a wrong, missing or extra character, or two neighboring characters swapped.
   Any other section belongs to another tool and is skipped.
2. Is a section that is meant for bumpversion spelled as one?
   It has to be `[bumpversion]`, `[bumpversion:file:<path>]`, `[bumpversion:glob:<pattern>]` or `[bumpversion:part:<name>]`, in lower case.
   As in `bump-my-version`, a label or suffix may follow the kind, such as `file (label)` or `file_with_dotted_version`, and a path or pattern may contain a colon.
   A part name may not, and none of the three may be empty.
   Anything else is misspelled.

A file that holds only sections of other tools is no bumpversion configuration, so the search goes on to the next file.

These alternatives lost:

- **Only the names that start with `bumpversion:` are bumpversion's**, which is how `bump-my-version` picks its sections.
  A mistake in the word itself, such as `[bumpverison:file:VERSION]` or `[bumpverison]`, would still go unnoticed.
- **A section with the form of a file, glob or part section is bumpversion's.**
  This stops at `[tox:files:lint]` and `[x:global:y]`, and it misses `[bumpverison:path:VERSION]`, where the word and the kind are both wrong.
  Every refinement of the form moved one of the two errors to other names.
- **Two or more typing mistakes.**
  One mistake is what a reader can check at a glance, and it keeps the names of other tools far away: `bumpver`, which also has sections in `setup.cfg`, is four characters from `bumpversion`.

## Consequences

Switching from the Python tool needs no configuration change, unless an INI file has such a section.
A section with two mistakes in the word, or under another name altogether, such as `[bump-my-version:file:VERSION]`, still goes unnoticed.
Only an INI file other than `setup.cfg` gets a warning for it, as for every section of another tool.
A tool whose sections start with `bumpversion` or with a word one character from it could not share an INI file with bumpversion.
None is known.
Every configuration key in every supported file is a surface that a patch release keeps ([ADR 3](0003-the-cli-is-the-stable-surface.md)).
New behavior has to fit the existing key set or extend it compatibly, rather than introduce a format of its own.

## References

- `Section::parse`, `starts_like_global_section` and `Config::from_ini_value` in `crates/bumpversion/src/config/ini.rs`
- `crates/bumpversion/src/config/` and `config_file_locations` in `config/mod.rs`
- `crates/bumpversion/test-data/bump-my-version.pyproject.toml`, a configuration taken from `bump-my-version`
- `find_config` in `crates/bumpversion/src/lib.rs`
