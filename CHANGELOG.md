# Changelog

## Unreleased

- **Log lines go to stderr instead of stdout.** `VERSION=$(bumpversion show current_version)` no longer captures warnings.
- **`--color` controls the colors of the whole report.** The diffs used to follow the terminal and `CLICOLOR_FORCE` instead.
- **`--config-file` accepts a relative path.** The config's own `current_version` used to stay behind while the files were bumped.
- **Globs in the config are relative to the directory `--dir` names.** They used to be matched in the directory the command runs in, where they usually found nothing. A glob without a match now prints a warning.
- **The verbose report leaves out hook stages without hooks.**
- **A bump that commits stops before it rewrites anything when git does not track one of the files.** A first bump with a new `.bumpversion.toml` used to rewrite every file and then fail.
- **`-a`, `--commit-all` commits every modified tracked file with the bump.** The config key is `commit_all`, and it implies `--allow-dirty`.
- **A `--no-` flag overrides the environment variable that enables the setting.** `--no-tag` used to lose against `BUMPVERSION_TAG=true`. `BUMPVERSION_TAG=false` now also overrides `tag = true` in the config, and so do the other variables that have a `--no-` counterpart.
- **The config file is rewritten and committed by one rule.** A bump with a config outside the repository used to fail when it staged the file, and one with a symlinked config committed the link and left its target changed. A config anywhere in the repository is now updated, also with `--dir`, and whatever its extension is.
