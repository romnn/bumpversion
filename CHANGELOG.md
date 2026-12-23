# Changelog

## Unreleased

- **Log lines go to stderr instead of stdout.** `VERSION=$(bumpversion show current_version)` no longer captures warnings.
- **`--color` controls the colors of the whole report.** The diffs used to follow the terminal and `CLICOLOR_FORCE` instead.
- **`--config-file` accepts a relative path.** The config's own `current_version` used to stay behind while the files were bumped.
- **Globs in the config are relative to the directory `--dir` names.** They used to be matched in the directory the command runs in, where they usually found nothing. A glob without a match now prints a warning.
- **The verbose report leaves out hook stages without hooks.**
- **A bump that commits stops before it rewrites anything when git does not track one of the files.** A first bump with a new `.bumpversion.toml` used to rewrite every file and then fail.
- **`-a`, `--commit-all` commits every modified tracked file with the bump.** The config key is `commit_all`, and it implies `--allow-dirty`.
- **A flag on the command line always overrides the environment.** `--no-tag` used to lose against `BUMPVERSION_TAG=true`, like every other `--no-` flag. A variable set to `false`, such as `BUMPVERSION_TAG=false`, now overrides the config.
