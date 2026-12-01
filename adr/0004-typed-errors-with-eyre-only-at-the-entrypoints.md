# 4. Typed errors everywhere, with color-eyre only at the binaries' entrypoints and in tests

**Status:** accepted · **Date:** 2026-12-01

## Context

bumpversion's expected failures, such as a configuration that does not parse, a dirty working tree or a failing hook, each need their own rendering and recovery guidance.
An opaque error type such as `eyre::Report` erases the variant the CLI needs to choose that rendering, and leaks into the library's API.

## Decision

The library and the CLI's helper modules return typed errors defined with `thiserror`, with their sources and context kept.
The CLI renders every expected failure from its typed error and exits with a failure code.
`color-eyre` is a regular dependency of the CLI crate only, where `main` installs it as the panic handler, and a dev-dependency of the library for tests.
Tests return `eyre::Result` and import the module as `use color_eyre::eyre;`.

## Consequences

Every new failure mode adds a variant, which keeps its rendering and recovery guidance next to it.
The library has no dependency on an error-reporting crate.

## References

- `AGENTS.md`, "Rust error handling in tests"
- `crates/bumpversion-cli/src/error.rs` and `report_result` in `common.rs`
- The error enums in `crates/bumpversion/src/`
