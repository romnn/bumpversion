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
- **A bump updates the config file wherever it is in the repository, and only there.** A symlinked config used to stay at the old version in the release commit, as did one above the directory `--dir` names. A config outside the repository no longer fails a bump that commits.
- **A new file that is named in both `[[files]]` and `additional_files` is committed.** The bump used to refuse it.
- **An environment variable that is not valid UTF-8 no longer crashes every command.**
- **An invalid date format in a template and output that cannot be printed are reported as errors.** They used to panic or to be ignored. A bump finishes before it reports that its output is incomplete.
- **A template that cannot be rendered stops the bump before it rewrites a file.** That covers `message`, `tag_name`, `tag_message` and the `search` and `replace` of every file. A `commit_args` with an unclosed quote does the same and is no longer ignored.
