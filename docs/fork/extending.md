# Extending LightCraft

LightCraft has **no plug-in framework**: nothing is loaded at run time, and there is no SDK like Lightroom's
(export, publish and metadata plug-ins). Upstream lists that as an open gap needing an owner decision
([../gaps.md](../gaps.md) row 19, [../target-app-parity.md](../target-app-parity.md)). What it has instead is one
seam that every front end goes through, and three ways to reach it from outside.

## The seams

| Seam | What it is | Runs | Reach |
|---|---|---|---|
| **Engine command** | An entry in the command registry: id, label, menu path, shortcut, params, `enabled`, `run` (`crates/engine/src/cmd.rs`) | in the app's process, compiled in | the whole session: catalog, edits, render jobs, activity stack |
| CLI | `lightcraft-cli run CMD key=value…` runs any chain of commands headless, on a library, or against the running app | a process per call | whatever commands exist |
| Control channel | JSON lines on a loopback port (`lightcraft --control PORT`): `engine.execute` plus `ui.*` input and screenshots ([../control-protocol.md](../control-protocol.md)) | another process, driving the running app | commands, and the UI as a user sees it |
| MCP server | `lightcraft-cli mcp`: one tool per command plus a curated set ([../mcp.md](../mcp.md)) | another process (an agent) | commands |

The last three only *call* commands. So there are two ways to add behaviour:

- **Outside the app**: a script or program that calls existing commands through the CLI, the control channel or MCP.
  Nothing in this repository changes. It can't add a menu item or a dialog, and it can only do what commands allow.
- **Inside the app**: a new engine command. It appears in `engine.commands`, and the CLI, the control channel and
  MCP can call it at once, with no work per front end. A dialog and a menu item are optional extras on top.

This fork adds features the second way. A plug-in framework would be a third: it would mean designing a stable API
across a process or library boundary for plug-ins nobody has written yet, so it waits until a second or third feature
shows what such an API has to carry.

## Adding a feature as a command

The GIF and video export ([../animation-export.md](../animation-export.md)) is the worked example; each step names
its file.

1. **Domain logic in a crate of its own**, with no UI, catalog or files (`crates/animation`). Give it the crate-root
   attributes every production crate has (`#![forbid(unsafe_code)]` and the `deny` list), `workspace = true` under
   `[lints]`, and a line in the layer table (`xtask/src/layers.rs`). Unit tests sit next to the code.
2. **The session's side** in an engine module (`crates/engine/src/animation_export.rs`): parse and check the params,
   read what the job needs from the session (`prepare`), and do the work on any thread (`Prepared::run`) with a
   progress callback and a cancel flag. Write files as `<file>.part` and rename when complete; check
   `check_write_target` first so an original is never replaced.
3. **The command** (`crates/engine/src/cmd/animation.rs`): a `specs()` function returning `cmd!(…)` entries. The params
   string is the documentation agents read, so say every key, range, default and the reply. Work that can take more
   than a moment starts a row in the activity stack and runs on a worker thread
   ([../background-tasks.md](../background-tasks.md)); `wait: true` runs it in the call for scripts and tests.
4. **Engine tests** (`crates/engine/src/tests/animation_export.rs`): every refused parameter, the result, the activity
   row, cancel leaving nothing behind, a photo that can't be rendered.
5. **A dialog, if the feature needs one** (`crates/ui-egui/src/dialogs/animation_export.rs`): its state is a `Dialog`
   variant, `dialog.<name>` opens it, `app.<name>` asks for a path and runs the engine command, and a `poll`
   function toasts how a background job ended.
6. **One page in `docs/`** and a row in [README.md](README.md#what-the-fork-adds).
7. `cargo xtask ci --quick` while working, `cargo xtask ci` before merging.

**When the feature grows a second variant**, put what the variants share behind one interface and leave the rest of
the feature alone. The export began as GIF only; video was added as a second `AnimationWriter` beside the GIF one
(`crates/animation/src/writer.rs`), chosen by a `Format`, and the sequence, the command, the dialog and the job
stayed one of each. That interface was written when the second format arrived, not before.

## Edits to upstream files

A feature's own files never conflict with upstream. These are the lines the GIF and video export had to add to files upstream
also changes; a new feature adds its own lines next to them. When a merge of a new upstream release conflicts, it is here.

| File | What is added |
|---|---|
| `Cargo.toml` | the crate under `[workspace.dependencies]`, and any new third-party dependency |
| `xtask/src/layers.rs` | the crate's layer |
| `crates/engine/Cargo.toml` | the dependency on the crate |
| `crates/engine/src/lib.rs` | `pub mod`, the re-export, and the `Session` field holding the running job |
| `crates/engine/src/cmd.rs` | `mod` and `v.extend(…::specs())` |
| `crates/engine/src/tests.rs` | `mod` for the tests |
| `crates/engine/src/slideshow_export.rs` | `PartFile` made `pub(crate)` so other exports write the same way |
| `crates/ui-egui/src/state/dialog.rs` | the `Dialog` variant |
| `crates/ui-egui/src/dialogs.rs` | `mod`, title, confirm label, body, and "stay open on error" |
| `crates/ui-egui/src/dialogs/confirm.rs` | what confirming runs |
| `crates/ui-egui/src/menus/ui_commands.rs` | the `dialog.*` and `app.*` entries (the menu path places the item) |
| `crates/ui-egui/src/menus.rs`, `menus/run.rs` | when they are enabled, and what they run |
| `crates/ui-egui/src/lib.rs`, `app.rs`, `app/frame.rs` | the "result already told" flag and the per-frame `poll` |
