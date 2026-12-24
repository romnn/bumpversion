# 3. The CLI and the configuration files are the stable surface; the library crate is internal

**Status:** accepted · **Date:** 2026-12-01

## Context

bumpversion publishes two crates: `bumpversion-cli` with the binaries, and the `bumpversion` library they are built on.
Promising the library's public API as well would make every internal refactor a breaking release, for a crate that exists to serve the CLI.

## Decision

Whether a release is a patch or a minor one is decided by what users of the CLI see.
A patch release keeps the commands and flags of `bumpversion` and `cargo-bumpversion` and the configuration keys of every supported file working as they were.
Anything that can break one of them, or a change in behavior users have to adapt to, such as a new default, needs a minor release with a **Breaking:** changelog entry.
The `bumpversion` library crate is the CLI's internal layer and makes no stability promise of its own: its API may change in any release.

## Consequences

The library can be restructured freely as long as the CLI and configuration behavior stay the same.
Anyone depending on the library directly has to pin an exact version.
If the library ever gains users of its own, this decision needs a superseding ADR before its API is promised.

## References

- `AGENTS.md`, "Changelog and versioning"
- `CHANGELOG.md`
- [ADR 5](0005-read-bump-my-version-configuration-but-stop-at-a-misspelled-section.md) and [ADR 2](0002-one-cli-crate-ships-bumpversion-and-cargo-bumpversion.md), which define the configuration and command-line surfaces
