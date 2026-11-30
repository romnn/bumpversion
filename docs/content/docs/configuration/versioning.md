---
title: Version scheme
description: How parse and serialize define a version, how a bump resets the components below it, and how optional components make a pre-release ladder.
weight: 3
---

# Version scheme

Two keys define what a version is:

- `parse` is a regex. Its named capture groups become the version's components.
- `serialize` is one or more patterns that turn the components back into a string.

The defaults describe a SemVer version:

```toml
parse = '(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)'
serialize = ["{major}.{minor}.{patch}"]
```

Because `parse` defines the components, changing it changes what you can bump. There is no fixed list
of component names. A group called `release` in `parse` makes `bumpversion bump release` work.

## Bumping resets the components below

A bump increments one component and resets every component below it, where "below" means later in the
`parse` pattern. That is why a major bump takes `1.4.2` to `2.0.0`, not to `2.4.2`:

```text
$ bumpversion show-bump major
old_version=1.4.2
new_version=2.0.0
```

## Optional components and pre-release ladders

A component is optional when it has an `optional_value`. When it holds that value, a `serialize`
pattern that mentions it is skipped, and the next pattern is tried. That is how a pre-release ladder
collapses back into a plain release.

This config walks a version through `alpha`, `beta`, `rc` and `final`:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "1.2.0-alpha.1"

# TOML literal strings (single quotes) keep regex backslashes as written —
# no doubling, unlike the basic "..." strings.
parse = '(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)(\-(?P<pre_label>[a-z]+)\.(?P<pre_n>\d+))?'

# Tried in order; the first pattern whose optional components are all present
# wins, so a released version serializes without the pre-release suffix.
serialize = [
  "{major}.{minor}.{patch}-{pre_label}.{pre_n}",
  "{major}.{minor}.{patch}",
]

[tool.bumpversion.parts.pre_label]
values = ["alpha", "beta", "rc", "final"]
optional_value = "final"

[[tool.bumpversion.files]]
filename = "VERSION"
```

`serialize` patterns are tried in order, and the first one whose components are all present wins.
So the pattern with the most components goes first. With the pre-release components present,
`1.2.0-alpha.1` uses the first pattern. Once `pre_label` reaches `final`, its `optional_value`, the
first pattern no longer applies, and the version serializes as `1.2.0`.

Each bump below moves the ladder in a different way:

```text
$ bumpversion show-bump pre_n
old_version=1.2.0-alpha.1
new_version=1.2.0-alpha.2

$ bumpversion show-bump pre_label
old_version=1.2.0-alpha.1
new_version=1.2.0-beta.0

$ bumpversion show-bump minor
old_version=1.2.0-alpha.1
new_version=1.3.0-alpha.0

$ bumpversion show-bump patch
old_version=1.2.0-alpha.1
new_version=1.2.1-alpha.0
```

- `pre_n` advances the number within a stage: `alpha.1` becomes `alpha.2`.
- `pre_label` advances the stage and resets the number below it: `alpha.1` becomes `beta.0`.
- `minor` bumps a component above the pre-release group, so everything below it resets. `pre_label`
  returns to the first of its `values`.
- `patch` on `1.2.0-alpha.1` gives `1.2.1-alpha.0`, which reopens a pre-release nobody asked for. The
  next section fixes that.

## Component settings

`[tool.bumpversion.parts.<name>]` configures one component. The name must match a capture group in
`parse`:

| Key | Type | Meaning |
| --- | --- | --- |
| `values` | list of strings | The allowed values, in order. Without it the component is numeric. |
| `optional_value` | string | The value that may be left out of the serialized version. |
| `independent` | bool | The component does not reset when a higher component is bumped. |
| `first_value` | string | The value a reset goes to. |
| `always_increment` | bool | Increment the component on every bump. |
| `depends_on` | string | The component this one depends on. |

```toml
[tool.bumpversion.parts.pre_label]
values = ["alpha", "beta", "rc", "final"]
optional_value = "final"
```

A component with `values` moves to the next entry in the list. Bumping past the last entry fails with
`the component has already the maximum value among [...] and cannot be bumped`. A numeric component
is incremented, and a reset sends it to `0`.

Use `independent = true` for a counter that should survive unrelated bumps, such as a build number
that only counts up.

### Resetting to something other than the first value

By default, a reset goes to the first entry of `values`, or to `0` for a numeric component. `first_value`
changes that. It is what makes a pre-release ladder collapse properly: pointing it at the optional
value makes a `patch` bump on `1.2.0-alpha.1` give a plain release.

```toml
[tool.bumpversion.parts.pre_label]
values = ["alpha", "beta", "rc", "final"]
optional_value = "final"
first_value = "final"
```

With that setting, the same patch bump gives `1.2.1`, and you step back onto the ladder on purpose by
bumping `pre_label`:

```text
$ bumpversion show-bump patch
old_version=1.2.0-alpha.1
new_version=1.2.1
```

## Dates in a version

`calver_format` is accepted, but CalVer formatting is not implemented. For a date-stamped version, put
a date placeholder in a `serialize` pattern. It is filled in with the day the command runs:

```toml
serialize = ["{major}.{minor}.{patch}.{now:%Y%m%d}"]
```

## Overriding the version directly

Some releases do not follow from a component bump. `--new-version` sets the target and skips component
selection:

```bash
bumpversion --new-version 2.0.0-rc.1
```

`--current-version` sets the version to start from, for a config file that has drifted from the
repository.

## Per-file schemes

`parse` and `serialize` can also be set in a `[[files]]` entry, for a file that spells the version
differently, such as a header that holds only `major.minor`:

```toml
[[tool.bumpversion.files]]
filename = "docs/conf.py"
serialize = ["{major}.{minor}"]
```

Inside that entry, `{current_version}` and `{new_version}` are rendered with that file's `serialize`
patterns, so the search and the replacement match what the file contains.
