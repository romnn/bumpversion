# Changelog

## Unreleased

- **Log lines go to stderr, so stdout carries only a command's output.** `VERSION=$(bumpversion show current_version)` no longer captures warnings.
- **`--color` controls the colors of the whole report.** The diffs used to follow the terminal and `CLICOLOR_FORCE` instead.
