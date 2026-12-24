#!/usr/bin/env bash
# Capture bumpversion's colored output for the documentation site.
#
# Each capture runs commands with the binary built from this checkout in a throwaway repository made
# from one of the example projects in docs/examples/, and writes the session to
# docs/assets/terminals/<name>.ansi.
# A page shows it with {{< terminal "<name>" >}}.
#
# Regenerating changes nothing until bumpversion's output does:
#   * the repository is always at /tmp/widget in the output, whatever mktemp picked;
#   * the random name of the temporary commit message file is replaced with a fixed one;
#   * a commit hash is replaced with a fixed one, and no capture shows a date or a duration.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
examples="$repo/docs/examples"
out="$repo/docs/assets/terminals"

cargo build --quiet -p bumpversion-cli --bin bumpversion --manifest-path "$repo/Cargo.toml"
export PATH="$repo/target/debug:$PATH"

# `pwd -P` resolves a symlinked temporary directory, as on macOS, because bumpversion prints
# canonical paths.
scratch="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$scratch"' EXIT
work="$scratch/widget"

# bumpversion writes the commit message to a file in the temporary directory.
export TMPDIR="$scratch"
# Nothing in the caller's environment changes a capture: no log filter, no BUMPVERSION_* flag and no
# translated message.
unset RUST_LOG "${!BUMPVERSION_@}"
export LC_ALL=C
export BUMPVERSION_COLOR=always

# Git takes the author from the caller's own config, so that config stays.
# The settings known to change what the captured git commands print are fixed here instead, above
# any config file: git's default colors, `git log` without branch and tag names, tags one per line
# in name order, plain `git grep` lines, no hook templates, the repository's own hooks and no
# signing.
# A setting missing from this list can still leak in from the caller's config.
# Git variables that point at another repository, as when the script runs from a git hook, are
# cleared first.
while read -r variable; do
  unset "$variable"
done < <(git rev-parse --local-env-vars)
git_settings=(
  color.ui=always color.diff=always color.grep=always color.diff.commit=yellow
  color.grep.filename=magenta color.grep.separator=cyan "color.grep.match=bold red"
  color.grep.lineNumber=green
  log.decorate=no log.showSignature=false tag.sort=refname column.ui=never column.tag=never
  grep.lineNumber=false grep.column=false
  init.templateDir= core.hooksPath=.git/hooks
  commit.gpgSign=false tag.gpgSign=false tag.forceSignAnnotated=false
)
export GIT_CONFIG_COUNT=${#git_settings[@]}
for i in "${!git_settings[@]}"; do
  export "GIT_CONFIG_KEY_$i=${git_settings[i]%%=*}" "GIT_CONFIG_VALUE_$i=${git_settings[i]#*=}"
done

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
  git -C "$work" tag "v$(cd "$work" && bumpversion show current_version)"
}

# `git log --oneline` starts each line with the commit's hash in yellow.
# The hash depends on the author and the time, so the capture pins it.
esc=$'\e'

# Run each command in $work and write the commands and their output to $out/<name>.ansi, with a
# blank line between one command's output and the next command.
# Some captures show a failing bump, so a non-zero exit is part of the session.
capture() {
  local name="$1"
  shift
  local command separator=""
  for command in "$@"; do
    printf '%s$ %s\n' "$separator" "$command"
    separator=$'\n'
    (cd "$work" && bash -c "$command" 2>&1) || true
  done | sed -e "s|$work|/tmp/widget|g" -e "s|$scratch/\.tmp[[:alnum:]]*/|/tmp/.tmpXXXXXX/|g" \
    -e "s|^${esc}\[33m[0-9a-f]\{7,\}|${esc}[33m4f1c2ab|" >"$out/$name.ansi"
  echo "wrote $out/$name.ansi"
}

# Cut a capture down to the part its page explains: replace its lines from the first one containing
# <from> up to, but not including, the next one containing <to> with "...".
# Without <to>, the cut runs to the end.
# It fails when a marker is missing, so a changed report cannot reach a page cut wrongly.
elide() {
  local file="$out/$1.ansi"
  if ! awk -v from="$2" -v to="${3:-}" '
    !cut && !done && index($0, from) { cut = 1; print "..."; next }
    cut && to != "" && index($0, to) { cut = 0; done = 1 }
    !cut { print }
    END { if (!done && !(cut && to == "")) exit 1 }
  ' "$file" >"$file.new"; then
    rm -f "$file.new"
    echo "elide $1: no line contains \"$2\"${3:+ followed by one containing \"$3\"}" >&2
    return 1
  fi
  mv "$file.new" "$file"
}

mkdir -p "$out"

# The landing page: a release, then the version strings it rewrote and the commit and tag it made.
setup landing
capture release "bumpversion patch" "git grep 1.4.3" "git log --oneline -1" "git tag"

# The getting started guide's preview of its first release, without the config file's block, which
# looks the same as the manifest's.
setup simple
capture dry-run "bumpversion --dry-run --verbose patch"
elide dry-run "[/tmp/widget/.bumpversion.toml]" "[commit]"

# Bumping: the start of the report with the components under each version.
setup simple
capture components "bumpversion --dry-run -vv patch"
elide components "[/tmp/widget/Cargo.toml]"

# Rust projects: the root manifest's block of a workspace's preview.
setup workspace
capture workspace "bumpversion --dry-run --verbose patch"
elide workspace "[current version]" "[/tmp/widget/Cargo.toml]"
elide workspace "[/tmp/widget/.bumpversion.toml]"

# Hooks: the hooks example's preview, which lists every hook it would run, without the file blocks
# between them.
setup hooks
capture hooks "bumpversion --dry-run --verbose bump minor"
elide hooks "[/tmp/widget/src/version.rs]" "[pre-commit]"

# The clean-tree check refuses a bump while a tracked file has uncommitted changes.
setup simple
echo "# Changed but not committed." >>"$work/Cargo.toml"
capture dirty "bumpversion patch"

# A configured file that does not exist.
setup simple
rm "$work/Cargo.toml"
git -C "$work" commit -qam "Remove the manifest"
capture missing-file "bumpversion patch"

setup simple
sed -i.bak 's/^version = .*/version = "0.9.0"/' "$work/Cargo.toml" && rm "$work/Cargo.toml.bak"
git -C "$work" commit -qam "Change the manifest"
capture missing-version "bumpversion patch"

# Recovering from a failed bump: a failure at each stage.
setup simple 'setup_hooks = ["echo boom >&2; false"]'
capture setup-hook-failed "bumpversion patch"

setup simple 'pre_commit_hooks = ["false"]'
capture pre-commit-hook-failed "bumpversion patch"

setup simple
mkdir -p "$work/.git/hooks"
printf '#!/bin/sh\necho lint failed >&2\nexit 1\n' >"$work/.git/hooks/pre-commit"
chmod +x "$work/.git/hooks/pre-commit"
capture commit-failed "bumpversion patch"

setup simple 'post_commit_hooks = ["echo cannot reach the release webhook >&2; exit 1"]'
capture post-commit-hook-failed "bumpversion patch"

# Finishing the release with finalize, after the files were rewritten but not committed, then
# finalizing again once the release is tagged.
setup simple
(cd "$work" && bumpversion patch --no-commit --no-tag)
capture finalize "bumpversion finalize --allow-dirty"
capture finalize-tagged "bumpversion finalize --allow-dirty"

# Finalize needs a tag for the previous release.
setup simple
git -C "$work" tag -d v1.4.2 >/dev/null
capture finalize-untagged "bumpversion finalize"

# `show` warns about a variable it does not know.
setup simple
capture show-unknown "bumpversion show tag_name"
