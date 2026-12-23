# Changelog

## Unreleased

- **Log lines go to stderr instead of stdout.** `VERSION=$(bumpversion show current_version)` no longer captures warnings.
- **`--color` controls the colors of the whole report.** The diffs used to follow the terminal and `CLICOLOR_FORCE` instead.
- **`--config-file` accepts a relative path.** The config's own `current_version` used to stay behind while the files were bumped.
- **Globs in the config are relative to the directory `--dir` names.** They used to match nothing there, and a glob without a match is now a warning.
