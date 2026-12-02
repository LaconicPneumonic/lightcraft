# GIF export

A group of photos as one animated GIF: you choose the **order**, how long **each photo** stays on screen and how many
times the whole thing **plays**. Photos are exported with their edits. This is a feature of this fork
([docs/fork/README.md](fork/README.md)); upstream LightCraft has no GIF export.

| Part | Command | Code |
|---|---|---|
| The sequence (order, seconds per photo, plays), colour reduction, the encoder | — | `crates/gif` (`lightcraft-gif`: no UI, no catalog, no files) |
| The export job: group, render jobs, output file, progress, cancel | `gif.export`, `gif.exportStatus` | `crates/engine/src/gif_export.rs`, `crates/engine/src/cmd/gif.rs` |
| The dialog | `dialog.gifExport`, `app.gifExport` | `crates/ui-egui/src/dialogs/gif_export.rs` |

## Using it

**In the app.** Select the photos, then **File ▸ Export as GIF…**. The dialog lists one frame per selected photo, in
the order the view shows them. For each frame choose the photo and its seconds; the arrows move a frame earlier or
later, ✕ removes it, **Add Frame** appends one (a photo may appear several times). **Every frame** sets all the times
at once. **Plays** is Forever or a count; **Size** is the long side. **Export…** asks where to save and runs in the
background: progress and ✕ are in the activity stack, and a toast says how it ended.

**From the command line.** `gif.export` is an engine command, so `lightcraft-cli run`, the control channel
(`engine.execute`) and MCP all reach it. `wait=true` makes a script wait for the file:

```sh
lightcraft-cli run --import ~/Pictures/trip library.selectAll gif.export path=trip.gif 'sequence=1:2 3:1 2:5 x3' wait=true
```

## The sequence

Photos are numbered from 1 by their position in the group: the photos `ids` names, or without it the selected photos
in view order. The text form is steps `<photo>:<seconds>` separated by spaces or commas, then optionally the plays.

| Text | Means |
|---|---|
| `1:2 3:1 2:5 x3` | photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s; three plays in all, then it stops on the last frame |
| `1:0.5 2:0.5 1:0.5 3:2 forever` | a photo may be shown more than once; `forever` loops without end |
| `2:1.5s, 1:1.5s` | commas and an `s` after the seconds are accepted; with no plays given it loops forever |

## `gif.export` parameters

| Key | Value | Default |
|---|---|---|
| `path` | the `.gif` file to write | required |
| `sequence` | the text form above | — |
| `frames`, `plays` | the same, structured: `[{photo, seconds}]` and a count (1–65535) or `"forever"` | `plays`: forever |
| `seconds` | with neither `sequence` nor `frames`: every photo once, in order, for this long | 1 |
| `size` | the long side in pixels, 16–4096 | 800 |
| `ids` | the group, as photo ids | the selected photos, in view order |
| `wait` | run in the call and reply with the result | false |

Give `sequence`, or `frames` (with `plays`), or neither: combinations that would say the same thing twice are refused,
as are unknown keys and out-of-range numbers. A step lasts 0.02–600 s; a sequence has at most 2,000 steps.

In the background it replies `{taskId, background, format, path, frames, seconds, plays, total, width, height,
warnings}` at once; `gif.exportStatus` reads the run (`{running, done, total, cancelled, result | error}`) and
`activity.cancel {id: taskId}` stops it. The result is `{format, path, width, height, frames, skipped, plays, seconds,
bytes, warnings}`; `seconds` is one play.

## What the file is

- **Shape and size.** The GIF takes the shape of the first photo shown (after its crop and rotation), with `size` as
  its long side. A photo of another shape is fitted inside and centred on black.
- **Colour.** A GIF frame holds 256 colours. Each frame gets a palette fitted to it (NeuQuant) and Floyd–Steinberg
  error diffusion, so gradients turn into fine noise rather than bands. Measured on the demo photos at 800 px, an
  8 × 8 block's average colour is off by about half a level, and reducing a frame takes about 65 ms. A frame that
  already has no more than 256 colours keeps them exactly. Photos are rendered in sRGB; a GIF carries no colour profile.
- **Time.** A GIF times frames in hundredths of a second, so seconds are rounded to that.
- **Plays.** A count includes the first play: 3 means three plays. One play writes no loop block at all; forever writes
  loop count 0; `n` plays write `n − 1`, which is how browsers read it. A viewer is free to ignore the count and loop
  anyway; if a finite count seems not to work, check the file in a browser.
- **File size.** Diffusion noise compresses poorly: the demo photos take about 150 KB per 800-pixel frame, and photos
  with fine detail take more. A photo shown in several steps is stored once per step (a GIF has no way to refer back
  to a frame).

## Guarantees

| Guarantee | Delivered by | Checked by |
|---|---|---|
| Frames appear in sequence order with their times and the plays asked for | `Sequence`, `GifWriter` | `crates/gif` tests; `the_sequence_sets_the_order_the_time_per_photo_and_the_plays` |
| A bad parameter is an error, never a panic or a guess | `Request::parse`, `Sequence::new`, `Canvas::new` | `every_parameter_is_checked`, `what_cannot_be_played_is_refused_with_the_reason` |
| An original or sidecar is never written over | `check_write_target` before, `OriginalGuard` at the rename | `an_original_or_a_folder_is_never_written_over` |
| A cancelled or failed export leaves no file | written as `<file>.part`, renamed when complete | `cancel_leaves_no_file_behind` |
| A photo that can't be rendered is skipped and named once; the rest still export | `assemble`'s skipped list | `a_photo_that_cannot_render_is_skipped_with_a_warning` |
| Each photo is rendered once, and its frame is dropped after its last step | `assemble` | `a_photo_shown_several_times_is_rendered_once` |
| The export shows in the activity stack and can be stopped there | the `TaskGuard` held by the worker | `background_export_has_an_activity_row_and_reports_its_result` |

One GIF export runs at a time. Photos are rendered one after another: nothing measured so far says that needs to be parallel.

## Not built, and what would change that

| Left out | Would be worth adding when |
|---|---|
| A background colour other than black | groups of mixed shapes are exported for pages that aren't dark |
| Crop-to-fill instead of fitting inside | the black bars around mixed shapes get in the way |
| Turning diffusion off, or one palette for all frames | file size matters more than gradients |
| Transitions between frames, text, watermark | asked for; the slideshow's video export already has fades and overlays |
| Thumbnails in the dialog's rows; drag to reorder | groups grow past what file names can tell apart |
| The dialog's strings in the locale catalogs | the feature is offered upstream; until then they show in English |
