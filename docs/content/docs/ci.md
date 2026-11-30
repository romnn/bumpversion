---
title: Releasing from CI
description: Run a bump from GitHub Actions so the release commit and tag come from the repository, check the release config on pull requests, and read the version in later jobs.
weight: 5
---

# Releasing from CI

Running the bump in CI makes the release commit and tag reproducible. It also keeps release rights in
the repository rather than on one person's machine.

## Manual release workflow

A `workflow_dispatch` job takes the component to bump, does the bump, and pushes the commit and tag. Its config must set `commit = true` and `tag = true`, because both default to `false`:

```yaml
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
          # bumpversion reads tag state, and the release commit is pushed back.
          fetch-depth: 0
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

Two details matter:

- **`fetch-depth: 0`.** A shallow clone has no tags. Without them, bumpversion cannot see the last
  release: `current_tag` comes out empty, `distance_to_latest_tag` comes out as `0`, and the warning
  about a config that disagrees with the last tag never appears.
- **A Git author must be configured.** A fresh runner has none, and the commit step fails without one.

The preview step is optional. It writes the full report to the job log, so the diff of a release can be
read later without checking out the commit.

To pin bumpversion with the rest of the toolchain, add it to `mise.toml`:

```toml
[tools]
"github:romnn/bumpversion" = { version = "latest", asset_pattern = "bumpversion_*_linux_amd64.tar.gz" }
```

The pattern selects the Linux x86_64 `bumpversion` archive. Each release also ships `cargo-bumpversion` archives, and a plain name match would take them too.

## Publishing on the tag

Keep the bump and the publish in separate workflows. The bump workflow pushes a tag, and a second
workflow runs on it:

```yaml
name: publish
on:
  push:
    tags: ["v*"]
```

Separate workflows mean that a failed publish can run again against the same tag, without bumping the
version a second time.

A push that uses the built-in `GITHUB_TOKEN` does not start other workflows. Either push with a personal
access token or a GitHub App token, or dispatch the publish workflow explicitly.

## Checking the config on pull requests

A dry run in a pull request checks that the config still matches the repository:

```yaml
- name: Verify the release config still applies
  run: bumpversion --dry-run --verbose --allow-dirty patch
```

`--allow-dirty` keeps the check from depending on a clean tree, and `--dry-run` writes nothing either
way. The job fails when a configured `filename` is missing. A `glob` that matches nothing passes. A file that no longer contains the version does
not fail the job, because bumpversion leaves it unchanged. Its block in the log says `no changes`, so
compare the log with the files you expect to change.

## Version from the release commit

A build that needs the version it is producing can read it from the config, without parsing files:

```yaml
- id: version
  env:
    # Keeps the info lines out of stdout, so the last line is the value.
    RUST_LOG: warn
  run: |
    set -o pipefail
    # The last line is the value: a warning about a tag mismatch can print before it.
    version=$(bumpversion show current_version | tail -n 1)
    echo "version=$version" >> "$GITHUB_OUTPUT"
```

Downstream steps then use `${{ steps.version.outputs.version }}`.

> [!WARNING]
> In a `setup.cfg` or `.bumpversion.cfg` project, the INI reader prints debug lines to stdout before the value. The step keeps only the last line, so they stay out of the output. See
> [Config file formats]({{< ref "/docs/configuration/formats.md#ini" >}}).
