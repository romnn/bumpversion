---
title: Releasing from CI
description: Run a bump from GitHub Actions so the release commit and tag come from the repository, check the release config on pull requests, and read the version in later jobs.
weight: 6
---

# Releasing from CI

Running the bump in CI makes the release commit and tag reproducible. It also keeps release rights in
the repository rather than on one person's machine.

## Manual release workflow

The workflow installs `bumpversion` with [mise](https://mise.jdx.dev), from the repository's
`mise.toml`, next to the rest of the toolchain:

```toml {title="mise.toml"}
[tools."github:romnn/bumpversion"]
version = "latest"
asset_pattern = "bumpversion_*_linux_amd64.tar.gz"
```

`version` takes one of two forms:

- **`latest`** takes the newest release.
- **An exact version** such as `"0.0.14"` pins it.

The pattern selects the Linux x86_64 `bumpversion` archive. Each release also ships
`cargo-bumpversion` archives, and a plain name match would take them too.

A `workflow_dispatch` job takes the component to bump, does the bump, and pushes the commit and tag. Its config must set `commit = true` and `tag = true`, because both default to `false`:

```yaml {title=".github/workflows/release.yaml"}
name: release
on:
  workflow_dispatch:
    inputs:
      component:
        description: "version component to bump"
        type: choice
        options: [patch, minor, major]
        default: patch

permissions:
  contents: write

jobs:
  release:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v7
        with:
          # bumpversion reads the tags, and the release commit is pushed
          # back.
          fetch-depth: 0
          # A personal access token or GitHub App token that can push,
          # so the pushed tag starts the publish workflow.
          token: ${{ secrets.RELEASE_TOKEN }}
      - uses: jdx/mise-action@v5
      - name: Configure git author
        run: |
          git config user.name "github-actions[bot]"
          git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
      - name: Preview
        run: bumpversion --dry-run --verbose ${{ inputs.component }}
      - name: Bump
        run: bumpversion ${{ inputs.component }}
      - name: Push
        run: git push --follow-tags
```

Three details matter:

- **`fetch-depth: 0`.** A shallow clone has no tags. Without them, `bumpversion` cannot see the
  last release: `current_tag` comes out empty, `distance_to_latest_tag` comes out as `0`, and the
  warning about a config that disagrees with the last tag never appears.
- **A Git author must be configured.** A fresh runner has none, and the commit step fails without one.
- **The push uses a token of its own.** `actions/checkout` stores the `token` it is given for later
  `git push` calls. With the default `GITHUB_TOKEN`, the pushed tag would not start the
  [publish workflow](#publishing-on-the-tag).

The preview step is optional. It writes the full report to the job log, so the diff of a release can be
read later without checking out the commit.

## Publishing on the tag

Keep the bump and the publish in separate workflows. The bump workflow pushes a tag, and a second
workflow runs on it:

```yaml {title=".github/workflows/publish.yaml"}
name: publish
on:
  push:
    tags: ["v*"]
```

Separate workflows mean that a failed publish can run again against the same tag, without bumping the
version a second time.

## Checking the config on pull requests

A dry run in a pull request checks that the config still matches the repository:

```yaml
- name: Verify the release config still applies
  run: bumpversion --dry-run --verbose --allow-dirty patch
```

`--allow-dirty` keeps the check from depending on a clean tree, and `--dry-run` writes nothing either
way. What the job reports depends on what has drifted:

- **A configured `filename` that is missing** fails the job.
- **A `glob` that matches nothing** passes with a warning.
- **A file that no longer contains the version** does not fail the job, because `bumpversion` leaves
  it unchanged. Its block in the log says `no changes`, so compare the log with the files you expect
  to change.

## Version from the release commit

A build that needs the version it is producing can read it from the config, without parsing files:

```yaml
- id: version
  run: |
    version=$(bumpversion show current_version)
    echo "version=$version" >> "$GITHUB_OUTPUT"
```

Downstream steps then use `${{ steps.version.outputs.version }}`. A project with an INI config has to
start the script with `set -o pipefail` and pipe the output through `tail -n 1`, because
[the INI reader prints to stdout too]({{< ref "/docs/configuration/formats.md#ini" >}}).
