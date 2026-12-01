# 2. One CLI crate ships both `bumpversion` and `cargo-bumpversion`, with the same behavior

**Status:** accepted · **Date:** 2026-12-01

## Context

Rust users expect to run the tool as a Cargo subcommand, `cargo bumpversion`, while everyone else runs `bumpversion` directly.
Cargo runs an external subcommand as `cargo-<name> <name> <args…>`, so the subcommand binary receives its own name as an extra first argument.

## Decision

The `bumpversion-cli` crate builds two binaries, `bumpversion` and `cargo-bumpversion`, from the same options, setup and bump logic.
`cargo-bumpversion` differs only in removing the one argument Cargo injects, and only directly after the executable, so `cargo bumpversion <args…>` and `cargo-bumpversion <args…>` both behave exactly like `bumpversion <args…>`.
`cargo install bumpversion-cli` installs both binaries, and each has its own Homebrew cask and release archives.

## Consequences

The two binaries cannot drift apart, since neither has a flag or behavior of its own.
A change to the command line changes both, and both count as the CLI that a patch release keeps ([ADR 3](0003-the-cli-is-the-stable-surface.md)).
Each binary compiles the shared modules itself, which costs a little build time.

## References

- `crates/bumpversion-cli/src/bumpversion.rs` and `crates/bumpversion-cli/src/cargo_bumpversion.rs` (`normalize_args`)
- `crates/bumpversion-cli/src/common.rs` and `options.rs`
- `.goreleaser.yaml`, which builds, archives and publishes casks for both binaries
