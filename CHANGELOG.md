# Changelog

## Unreleased

- **Log lines go to stderr instead of stdout.** `VERSION=$(bumpversion show current_version)` no longer captures warnings.
- **`--color` controls the colors of the whole report.** The diffs used to follow the terminal and `CLICOLOR_FORCE` instead.
- **`--config-file` accepts a relative path.** The config's own `current_version` used to stay behind while the files were bumped.
- **Globs in the config are relative to the directory `--dir` names.** They used to be matched in the directory the command runs in, where they usually found nothing. A glob without a match now prints a warning.
- **The verbose report leaves out hook stages without hooks.**
- **A bump that commits stops before it rewrites anything when git does not track one of the files.** A first bump with a new `.bumpversion.toml` used to rewrite every file and then fail. A dry run reports it as well.
- **`ignore_missing_files` and `--ignore-missing-files` work for relative paths.** Such a file used to fail every command, `show` included.
- **`-a`, `--commit-all` commits every modified tracked file with the bump.** The config key is `commit_all`, and it implies `--allow-dirty`.
- **A `--no-` flag overrides the environment variable that enables the setting.** `--no-tag` used to lose against `BUMPVERSION_TAG=true`. `BUMPVERSION_TAG=false` now also overrides `tag = true` in the config, and so do the other variables that have a `--no-` counterpart.
- **A bump updates the config file wherever it is in the repository, and only there.** A symlinked config used to stay at the old version in the release commit, as did one above the directory `--dir` names. A config outside the repository no longer fails a bump that commits.
- **A new file that is named in both `[[files]]` and `additional_files` is committed.** The bump used to refuse it.
- **An environment variable that is not valid UTF-8 no longer crashes every command.**
- **An invalid date format in a template and output that cannot be printed are reported as errors.** They used to panic or to be ignored. A bump finishes before it reports that its output is incomplete.
- **More mistakes in the config stop the bump before it rewrites a file.** These are a template that cannot be rendered, an invalid pattern in `additional_files` and a `tag_name` with a leading dash or with characters that git refs do not allow, such as a space.
- **A hook with an apostrophe in a comment runs.** It used to be refused as an unclosed quote.
- **A `commit_args` with an unclosed quote is an error.** It used to be ignored.
- **When an absolute `filename` is a symlink, the file it leads to is part of the release commit.** Only the link was staged, so the commit left the change out.
- **Reading an INI config prints nothing to stdout.** `VERSION=$(bumpversion show current_version)` used to capture lines such as `=> section: bumpversion` as well.
- **A non-breaking space before a value in an INI config no longer crashes every command.**
- **Breaking: A line in an INI config that is indented farther than the option above it continues the value, also when it is in brackets.** An indented `[skip ci]` in a multi-line `message` used to start a section. Section headers belong at the start of the line.
- **A bump rewrites the `current_version` of an INI config where it reads it.** With a key in upper case, a line ending in a carriage return alone or a second `[bumpversion]` section, the config used to stay at the old version or another line changed.
- **Breaking: A misspelled bumpversion section in an INI config stops the bump.** With one such as `[bumpversion:path:VERSION]` or `[bumpverison:file:VERSION]`, the release could go ahead without that file.
- **Breaking: The options under `[DEFAULT]` in an INI config apply to every section that does not set them**, as in bump-my-version. They used to be ignored, and so did options before the first section, which now count as defaults too.
- **Breaking: `regex = True` in `[bumpversion]` of an INI config applies to the file sections before it as well.** Their `search` used to be taken literally. Set `regex = False` in a file section whose `search` is literal text.
- **Breaking: When an INI section sets an option under both of its names, the one that bump-my-version knows wins.** These are `message` before `commit_message` and `sign_tags` before `sign_tag`.
- **`parse = None` and `values = None` in an INI config mean unset**, as for every other option.
- **Breaking: A bump stops before it rewrites anything when a configured file does not contain the searched text**, as in bump-my-version. The release used to go ahead without that file. Set `ignore_missing_version = true` or pass `--ignore-missing-version` to allow it.
- **A file that holds the version as the config spells it is bumped.** With `current_version = "1.2"` and a `serialize` that writes `1.2.0`, a file with `1.2` used to stay as it was.
- **Breaking: A `$` in `replace` is a literal dollar sign unless `regex = true` is set.** `$version = "{new_version}"` used to lose `$version`. Write `$` instead of `$$`.
- **A config file that is one of its own version files is updated once.** A bump from `1.2` to `1.2.1` used to leave `current_version = 1.2.1.1` in it.
- **Breaking: The config's `current_version` always becomes the new version.** The global `search` and `replace` used to be applied to it, so a `search` such as `version: {current_version}` left it at the old version.
- **A bump keeps the line endings of a TOML config, and a comment behind its `current_version`.**
- **Breaking: `include_bumps` and `exclude_bumps` limit a file entry to the bumps of some components**, as in bump-my-version. They used to be ignored, so every bump changed the file.
