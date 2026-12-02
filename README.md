<h1 align="center">bumpversion</h1>

<p align="center">Bump your project's version in every file, commit and tag it.</p>

<p align="center">
    <a href="https://romnn.github.io/bumpversion/">Documentation</a> ·
    <a href="#installation">Installation</a> · <a href="#cli-usage">CLI usage</a>
</p>

<p align="center">
    <a href="https://github.com/romnn/bumpversion/actions/workflows/build.yaml"
        ><img
            alt="build status"
            src="https://img.shields.io/github/actions/workflow/status/romnn/bumpversion/build.yaml?branch=main&label=build"
    /></a>
    <a href="https://github.com/romnn/bumpversion/actions/workflows/test.yaml"
        ><img
            alt="test status"
            src="https://img.shields.io/github/actions/workflow/status/romnn/bumpversion/test.yaml?branch=main&label=test"
    /></a>
    <a href="https://deps.rs/repo/github/romnn/bumpversion"
        ><img alt="dependency status" src="https://deps.rs/repo/github/romnn/bumpversion/status.svg"
    /></a>
    <a href="https://docs.rs/bumpversion"
        ><img alt="docs.rs" src="https://img.shields.io/docsrs/bumpversion/latest?label=docs.rs"
    /></a>
    <a href="https://crates.io/crates/bumpversion"
        ><img alt="crates.io" src="https://img.shields.io/crates/v/bumpversion"
    /></a>
</p>

This is an improved version of the popular [callowayproject/bump-my-version](https://github.com/callowayproject/bump-my-version) (formerly [peritus/bumpversion](https://github.com/peritus/bumpversion) and [c4urself/bump2version](https://github.com/c4urself/bump2version)) written in Rust.

#### Features

- No more global `pip` installs! Easy to install via `brew`, `cargo`, or precompiled static binary.
- Fully compatible with your existing configuration:
    - `pyproject.toml`
    - `.bumpversion.toml`
    - `.bumpversion.cfg`
    - `setup.cfg`
    - `Cargo.toml` (planned)

### Installation

Pick one:

```bash
# With Homebrew, as `bumpversion`
brew install --cask romnn/tap/bumpversion

# With Homebrew, as the `cargo bumpversion` subcommand
brew install --cask romnn/tap/cargo-bumpversion

# From source, which compiles both binaries and takes a few minutes
cargo install --locked bumpversion-cli
```

The [getting started guide](https://romnn.github.io/bumpversion/docs/getting-started/) takes a
project through its first bump.

### CLI usage

You can use this as a drop-in replacement for the Python `bumpversion`, `bump2version`, or `bump-my-version`.

```bash
# Show every change a patch release would make, without making it
bumpversion --dry-run --verbose patch

# Do it: rewrite the files, commit, tag
bumpversion patch

# Resume commit and tag after fixing a failed pre-commit hook
bumpversion finalize --allow-dirty
```

Every flag is listed in the [CLI reference](https://romnn.github.io/bumpversion/docs/commands/cli-reference/).

### Rust projects

Bumping the version in `Cargo.toml` leaves `Cargo.lock` stale. Two keys keep it in the release:

- **`pre_commit_hooks`** runs a hook that refreshes it.
- **`additional_files`** carries it into the same release commit.

```toml
[tool.bumpversion]
current_version = "1.4.2"
commit = true
tag = true

pre_commit_hooks = ["cargo metadata --offline --format-version 1 >/dev/null"]
additional_files = ["Cargo.lock"]

[[tool.bumpversion.files]]
filename = "Cargo.toml"
```

The [Rust projects guide][lockfile] explains the hook and covers workspaces.

[lockfile]: https://romnn.github.io/bumpversion/docs/rust/#keeping-cargolock-in-the-release-commit

The [documentation](https://romnn.github.io/bumpversion/) has the rest, such as:

- **[Configuration reference](https://romnn.github.io/bumpversion/docs/configuration/reference/)**,
  which lists every key.
- **[Version scheme](https://romnn.github.io/bumpversion/docs/configuration/versioning/)**, which
  covers pre-release ladders.

#### Development

```bash
cargo run -- --dir ../dir/to/a/repo/with/.bumpversion.toml --verbose --dry-run patch
```
