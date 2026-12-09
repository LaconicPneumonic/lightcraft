# This fork

A personal fork of [storytold/lightcraft](https://github.com/storytold/lightcraft): the source the installed app and
CLI are built from, plus features upstream doesn't have. Everything upstream documents still applies; the pages here
cover only what differs.

| Page | What it answers |
|---|---|
| This page | Which branch is what, how to take a new upstream release, how to build and install |
| [extending.md](extending.md) | How LightCraft is extended (it has no plug-in framework) and the steps for adding a feature |
| [../animation-export.md](../animation-export.md) | The GIF and video export: reference |
| [../animation-export-tutorial.md](../animation-export-tutorial.md) | How to make a GIF or a Story video, step by step, in the app and from the command line |

## What the fork adds

| Feature | Commands | Lives in | Since |
|---|---|---|---|
| GIF and video export: photos in a chosen order, each for its own time, played a chosen number of times, as an animated GIF or an Instagram Story video | `animation.export`, `animation.exportStatus`; File ▸ Export as GIF or Video… | `crates/animation`, `crates/engine/src/animation_export.rs`, `crates/ui-egui/src/dialogs/animation_export.rs` | 0.21.1 |

## Upstream fixes taken early

Fixes cherry-picked from upstream's `main` (with `git cherry-pick -x`) because the release this build is based on
doesn't have them. When a build moves to a release that contains one, its row goes and the merge keeps upstream's side.

| Fix | Upstream | Lives in | Taken into |
|---|---|---|---|
| Clipping warnings (J) start off at each launch: a settings file that had them on painted every photo red and blue | pull request 3909 (issue 3888), merged after 0.22.0 | `crates/ui-egui/src/state.rs` | 0.21.1 |

## Remotes and branches

| Name | What it is | Rule |
|---|---|---|
| `upstream` | storytold/lightcraft | fetch only; never pushed to |
| `origin` | the fork | where every branch below is pushed |
| `main` | a mirror of `upstream/main` | fast-forward only; no fork commits |
| `build-vX.Y.Z` | the release tag `vX.Y.Z` plus the fork's features: what gets installed | changes arrive by merging a feature branch |
| `feature/<name>` | one feature, branched from the current `build-*` | merged into `build-*` when its tests pass |

Builds come from a release tag, not from `main`: opening a library with a newer LightCraft upgrades it one way, and
`main` can be ahead of the newest release.

## Taking a new upstream release

1. Back up the libraries (a newer version upgrades them one way).
2. `git fetch upstream --tags`, then `git checkout -b build-vNEW vNEW`.
3. `git merge build-vOLD`. Conflicts can only be in the files listed under
   [Edits to upstream files](extending.md#edits-to-upstream-files): the fork's features otherwise live in files of
   their own.
4. `cargo xtask ci`, then build and install as below, then `git push -u origin build-vNEW`.

## Building and installing

```sh
packaging/macos/package.sh --arch aarch64
```

writes `dist/release/lightcraft-<version>-macos-aarch64.dmg` (LightCraft.app) and
`dist/release/lightcraft-cli-<version>-macos-aarch64.zip` (the CLI), ad-hoc signed for this Mac. Quit the running app
before replacing it with the one in the DMG.

## Conventions for fork work

- Upstream's rules hold here too ([AGENTS.md](../../AGENTS.md)): never crash, pure Rust, everything is a command,
  long work shows in the activity stack, `cargo xtask ci` before merging.
- A feature goes in files of its own; an upstream file gets the one-line hook that registers it, and no more. That
  keeps the merge in step 3 above small.
- Each feature has one page in `docs/`, a row in the table above, and tests that would fail without it.
- **New dependencies are the exception, not the habit.** A third-party package the fork adds must be all of:
  approved by the fork's owner before it is added, from a well-starred GitHub repository, and a release at least
  7 days old (a fresh release has had no time for a compromise to be noticed). When asking for approval, give the
  package, its version and release date, its repository and star count, and its licence. A package upstream already
  has in `Cargo.lock` needs no new approval at that version. Prefer writing a small piece here over adding a small
  dependency.
- Nothing is sent upstream from here without deciding to: upstream's contribution rules (issue first, CI, credits)
  apply to that, not to this fork's branches.
