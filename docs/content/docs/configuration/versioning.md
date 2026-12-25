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

```toml {title=".bumpversion.toml"}
parse = '(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)'
serialize = ["{major}.{minor}.{patch}"]
```

A long `parse` can be spread over several lines. Whitespace in it is ignored, and so is everything from
a `#` to the end of its line. Write a space or a `#` that belongs to the version as `\ ` or `\#`.

```toml {title=".bumpversion.toml"}
parse = '''
  (?P<major>\d+)\.   # breaking changes
  (?P<minor>\d+)\.
  (?P<patch>\d+)
'''
```

Because `parse` defines the components, changing it changes what you can bump. There is no fixed list
of component names. A group called `release` in `parse` makes `bumpversion bump release` work.

## Bumping resets the components below

A bump increments one component and resets every component below it, where "below" means later in the
`parse` pattern. That is why a major bump takes `1.4.2` to `2.0.0`, not to `2.4.2`:

```console
$ bumpversion show-bump major
old_version=1.4.2
new_version=2.0.0
```

## Optional components and pre-release ladders

A component is optional when it has an `optional_value`. A `serialize` pattern that names the
component is skipped while the component holds that value, so the next pattern writes the version.
That is how a pre-release ladder collapses back into a plain release.

This config walks a version through `alpha`, `beta`, `rc` and `final`:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "1.2.0-alpha.1"

parse = '(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)(\-(?P<pre_label>[a-z]+)\.(?P<pre_n>\d+))?'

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

The labelled pattern writes `1.2.0-alpha.1`. Once `pre_label` reaches `final`, its `optional_value`, the labelled pattern no longer applies, and the version serializes as `1.2.0`.

Each bump below moves the ladder in a different way:

```console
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
- `patch` on `1.2.0-alpha.1` gives `1.2.1-alpha.0`, which reopens a pre-release nobody asked for.
  [Resetting to something other than the first value](#resetting-to-something-other-than-the-first-value)
  fixes that.

A reset sends `pre_n` to `0`, which is why `beta` starts at `beta.0`. To start each stage at `1`,
give `pre_n` a `first_value`:

```toml {title=".bumpversion.toml"}
[tool.bumpversion.parts.pre_n]
first_value = "1"
```

`bumpversion show-bump pre_label` on `1.2.0-alpha.1` then gives `1.2.0-beta.1`.

### Cutting the release

The last stage is `rc`. Bumping `pre_label` once more moves it to `final`, its optional value, so
the labelled pattern no longer applies and the release is a plain version:

```console
$ bumpversion show-bump pre_label
old_version=1.2.0-rc.2
new_version=1.2.0
```

`bumpversion bump pre_label` makes that release, with the commit and tag a bump makes.

## Component settings

`[tool.bumpversion.parts.<name>]` configures one component. The name must match a capture group in
`parse`, and the [key reference]({{< ref "/docs/configuration/reference.md#per-component-keys" >}})
lists every key.

A component moves in one of two ways:

- **A component with `values`** moves to the next entry in the list. Bumping past the last entry
  fails with `the component has already the maximum value among [...] and cannot be bumped`.
- **A numeric component** is incremented, and a reset sends it to `0`.

Use `independent = true` for a counter that should survive unrelated bumps, and
`always_increment = true` for one that every bump moves on, such as a build number that only counts up.

### Resetting to something other than the first value

By default, a reset goes to the first entry of `values`, or to `0` for a numeric component. `first_value`
changes that. It is what makes a pre-release ladder collapse properly: pointing it at the optional
value makes a `patch` bump on `1.2.0-alpha.1` give a plain release.

```toml {title=".bumpversion.toml"}
[tool.bumpversion.parts.pre_label]
values = ["alpha", "beta", "rc", "final"]
optional_value = "final"
first_value = "final"
```

With that setting, the same patch bump gives `1.2.1`:

```console
$ bumpversion show-bump patch
old_version=1.2.0-alpha.1
new_version=1.2.1
```

The cost is that no bump enters a pre-release any more: `pre_label` already holds its last value, so
`bumpversion bump pre_label` on `1.2.1` fails with
`the component has already the maximum value among [...] and cannot be bumped`. Start the next
pre-release by giving the version itself, then let `pre_n` and `pre_label` walk the ladder again:

```sh
bumpversion --new-version 1.3.0-alpha.1
```

## Dates in a version

A component with a `calver_format` is a date, as in [CalVer](https://calver.org). Every bump sets it to the
current day, and a new date resets the components behind it:

```toml {title=".bumpversion.toml"}
[tool.bumpversion]
current_version = "2026.11.3"
parse = '(?P<release>\d{4}\.\d{1,2}\.\d{1,2})(\.(?P<patch>\d+))?'
serialize = ["{release}.{patch}", "{release}"]

[tool.bumpversion.parts.release]
calver_format = "{YYYY}.{MM}.{DD}"
```

On 24 December 2026, `bumpversion patch` takes `2026.11.3` to `2026.12.24`, and once more on the same day
to `2026.12.24.1`. With `always_increment = false`, only `bumpversion bump release` changes the date.

| Placeholder | Date | Example |
| --- | --- | --- |
| `{YYYY}`, `{YY}`, `{0Y}` | Year, in full, short, and short with a leading zero | `2026`, `26`, `26` |
| `{MM}`, `{0M}`, `{MMM}` | Month | `3`, `03`, `Mar` |
| `{DD}`, `{0D}` | Day of the month | `7`, `07` |
| `{JJJ}`, `{00J}` | Day of the year | `66`, `066` |
| `{Q}` | Quarter | `1` |
| `{WW}`, `{0W}` | Week of the year, which starts on Monday | `9`, `09` |
| `{UU}`, `{0U}` | Week of the year, which starts on Sunday | `9`, `09` |
| `{VV}`, `{0V}` | ISO week | `10`, `10` |
| `{GGGG}`, `{GG}`, `{0G}` | Year of the ISO week | `2026`, `26`, `26` |

Do not write a date into `serialize` with a placeholder such as `{now:%Y%m%d}`. It is filled in with the day
the command runs, so a release made on a later day cannot find the version an earlier day wrote.

## Overriding the version directly

Two flags set a version by hand:

- **`--new-version`** sets the new version, for a release that does not follow from a component
  bump, as [Bumping]({{< ref "/docs/commands/bump.md#selecting-a-component" >}}) shows.
- **`--current-version`** sets the version to start from, for a config file that has drifted from
  the repository.

## Per-file schemes

`parse` and `serialize` can also be set in a `[[files]]` entry, for a file that spells the version
differently, such as a header that holds only `major.minor`:

```toml {title=".bumpversion.toml"}
[[tool.bumpversion.files]]
filename = "docs/conf.py"
serialize = ["{major}.{minor}"]
```

Inside that entry, `{current_version}` and `{new_version}` are rendered with that file's `serialize`
patterns, so the search and the replacement match what the file contains.
