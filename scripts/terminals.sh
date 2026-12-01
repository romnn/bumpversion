#!/usr/bin/env bash
# Capture bumpversion's colored output for the documentation site.
#
# Each capture runs the binary built from this checkout in a throwaway repository made from one of
# the example projects in docs/examples/, and writes the session to docs/assets/terminals/<name>.ansi.
# A page shows it with {{< terminal "<name>" >}}.
#
# Regenerating changes nothing until bumpversion's output does:
#   * the repository is always at /tmp/widget in the output, whatever mktemp picked;
#   * the random name of the temporary commit message file is replaced with a fixed one;
#   * no capture shows a commit hash, a date or a duration.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
examples="$repo/docs/examples"
out="$repo/docs/assets/terminals"

cargo build --quiet -p bumpversion-cli --bin bumpversion --manifest-path "$repo/Cargo.toml"
bv="$repo/target/debug/bumpversion"

# `pwd -P` resolves a symlinked temporary directory, as on macOS, because bumpversion prints
# canonical paths.
scratch="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$scratch"' EXIT
work="$scratch/widget"

# bumpversion writes the commit message to a file in the temporary directory.
export TMPDIR="$scratch"
# `--color always` colors bumpversion's own output, and CLICOLOR_FORCE the diffs in its report.
export BUMPVERSION_COLOR=always CLICOLOR_FORCE=1

# Make $work a fresh repository from docs/examples/<example>, committed and tagged at its version.
# Any further arguments are lines added to the top of its [tool.bumpversion] table.
setup() {
  local example="$1"
  shift
  rm -rf "$work"
  cp -R "$examples/$example" "$work"
  if (($# > 0)); then
    local config="$work/.bumpversion.toml"
    { head -n 1 "$config"; printf '%s\n' "$@"; tail -n +2 "$config"; } >"$config.new"
    mv "$config.new" "$config"
  fi
  git -C "$work" init -q -b main
  git -C "$work" add -A
  git -C "$work" commit -qm "Initial commit"
  git -C "$work" tag "v$(cd "$work" && "$bv" show current_version)"
}

# Run `bumpversion <args>` in $work and write the command and its output to $out/<name>.ansi.
# Some captures show a failing bump, so a non-zero exit is part of the session.
capture() {
  local name="$1"
  shift
  {
    printf '$ bumpversion %s\n' "$*"
    (cd "$work" && "$bv" "$@" 2>&1) || true
  } | sed -e "s|$work|/tmp/widget|g" -e "s|$scratch/\.tmp[[:alnum:]]*/|/tmp/.tmpXXXXXX/|g" \
    >"$out/$name.ansi"
  echo "wrote $out/$name.ansi"
}

mkdir -p "$out"

# The landing page: a release beside the config that drives it.
setup landing
capture release --verbose patch

# The getting started guide's preview of its first release.
setup simple
capture dry-run --dry-run --verbose patch

# Hooks: the hooks example's preview, which lists every hook it would run.
setup hooks
capture hooks --dry-run --verbose bump minor

# The clean-tree check refuses a bump while a tracked file has uncommitted changes.
setup simple
echo "Changed but not committed." >>"$work/README.md"
capture dirty patch

# A configured file that does not exist.
setup simple
rm "$work/README.md"
git -C "$work" commit -qam "Remove the README"
capture missing-file patch

# Recovering from a failed bump: a failure at each stage.
setup simple 'setup_hooks = ["echo boom >&2; false"]'
capture setup-hook-failed patch

setup simple 'pre_commit_hooks = ["false"]'
capture pre-commit-hook-failed patch

setup simple
printf '#!/bin/sh\necho lint failed >&2\nexit 1\n' >"$work/.git/hooks/pre-commit"
chmod +x "$work/.git/hooks/pre-commit"
capture commit-failed patch

setup simple 'post_commit_hooks = ["sh scripts/notify.sh"]'
capture post-commit-hook-failed patch

# Finishing the release with finalize, after the files were rewritten but not committed, then
# finalizing again once the release is tagged.
setup simple
(cd "$work" && "$bv" patch --no-commit --no-tag)
capture finalize finalize --allow-dirty
capture finalize-tagged finalize --allow-dirty

# Finalize needs a tag for the previous release.
setup simple
git -C "$work" tag -d v1.4.2 >/dev/null
capture finalize-untagged finalize

# `show` warns about a variable it does not know.
setup simple
capture show-unknown show tag_name
