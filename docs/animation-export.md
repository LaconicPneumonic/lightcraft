# GIF and video export

A group of photos as one animated GIF or one video: you choose the **order**, how long **each photo** stays on screen
and how many times the whole thing **plays**. Photos are exported with their edits. This is a feature of this fork
([docs/fork/README.md](fork/README.md)); upstream LightCraft has neither. New to it? Start with the step-by-step
[tutorial](animation-export-tutorial.md); this page is the reference.

| Part | Command | Code |
|---|---|---|
| The sequence (order, seconds per photo, plays), the two file formats | — | `crates/animation` (`lightcraft-animation`: no UI, no catalog, no files) |
| The export job: group, render jobs, output file, progress, cancel | `animation.export`, `animation.exportStatus` | `crates/engine/src/animation_export.rs`, `crates/engine/src/cmd/animation.rs` |
| The dialog | `dialog.animationExport`, `app.animationExport` | `crates/ui-egui/src/dialogs/animation_export.rs` |

## The two formats

| | GIF (`gif`) | Video (`mp4`) |
|---|---|---|
| Made for | web pages, chat, anything that shows an image | Instagram Stories |
| Colour | 256 colours a frame, with fine noise to hide it | full colour; each photo stored without loss |
| Frame | the first photo's shape, long side `size` | 1080 × 1920, the Story frame |
| Time | hundredths of a second | whole frames, 30 a second |
| Plays | a count the viewer follows, or forever | written out: `x3` holds the steps three times; forever is one play |
| File | about 150 KB a step at 800 px | about 3 MB a step |
| Sound | none | none |

The format is the `format` parameter, or else what the file name ends in (`.gif`, `.mp4`), or else a GIF.

## Using it

**In the app.** Select the photos, then **File ▸ Export as GIF or Video…**. **Format** is GIF or Story video. The
dialog lists one frame per selected photo, in the order the view shows them. For each frame choose the photo and its
seconds; the arrows move a frame earlier or later, ✕ removes it, **Add Frame** appends one (a photo may appear several
times). **Every frame** sets all the times at once. **Plays** is Forever or a count for a GIF, and a count for a video.
**Size** is a GIF's long side; a video has one size. **Export…** asks where to save and runs in the background:
progress and ✕ are in the activity stack, and a toast says how it ended.

**From the command line.** `animation.export` is an engine command, so `lightcraft-cli run`, the control channel
(`engine.execute`) and MCP all reach it. `wait=true` makes a script wait for the file:

```sh
lightcraft-cli run --import ~/Pictures/trip library.selectAll animation.export path=trip.gif 'sequence=1:2 3:1 2:5 x3' wait=true
```

```sh
lightcraft-cli run --import ~/Pictures/trip library.selectAll animation.export path=story.mp4 'sequence=1:2 3:1 2:5 x3' wait=true
```

## The sequence

Photos are numbered from 1 by their position in the group: the photos `ids` names, or without it the selected photos
in view order. The text form is steps `<photo>:<seconds>` separated by spaces or commas, then optionally the plays.

| Text | Means |
|---|---|
| `1:2 3:1 2:5 x3` | photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s; three plays in all |
| `1:0.5 2:0.5 1:0.5 3:2 forever` | a photo may be shown more than once; `forever` loops a GIF without end |
| `2:1.5s, 1:1.5s` | commas and an `s` after the seconds are accepted; with no plays given it is `forever` |

After its last play a GIF stops on the last frame. A video cannot loop itself, so `forever` gives one play, with a
warning in the result.

## `animation.export` parameters

| Key | Value | Default |
|---|---|---|
| `path` | the file to write | required |
| `format` | `"gif"` or `"mp4"` | by the extension of `path`, else `gif` |
| `sequence` | the text form above | — |
| `frames`, `plays` | the same, structured: `[{photo, seconds}]` and a count (1–65535) or `"forever"` | `plays`: forever |
| `seconds` | with neither `sequence` nor `frames`: every photo once, in order, for this long | 1 |
| `size` | a GIF's long side in pixels, 16–4096; refused for a video | 800 |
| `ids` | the group, as photo ids | the selected photos, in view order |
| `wait` | run in the call and reply with the result | false |

Give `sequence`, or `frames` (with `plays`), or neither: combinations that would say the same thing twice are refused,
as are unknown keys and out-of-range numbers. A step lasts 0.02–600 s; a sequence has at most 2,000 steps. A video is
at most 3,600 s and 4 GB, and one that would be more is refused before anything is rendered.

In the background it replies `{taskId, background, format, path, frames, seconds, plays, total, width, height,
warnings}` at once; `animation.exportStatus` reads the run (`{running, done, total, cancelled, result | error}`) and
`activity.cancel {id: taskId}` stops it. The result is `{format, path, width, height, frames, skipped, plays, seconds,
bytes, warnings}`. `frames` and `seconds` describe one play; `plays` is how many the file has (for a video, how many
it holds), and `total` counts the steps written over all of them.

## What a GIF is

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

## What a video is

- **Frame.** 1080 × 1920, a phone held upright: what Instagram shows a Story at. A photo is fitted inside and centred
  on black, so a photo cropped to 9:16 fills the frame and a landscape photo has black above and below.
- **Format.** H.264 video (Baseline profile, level 4) in an MP4 file, at a constant 30 frames a second, without sound.
- **Picture.** Each step starts with a picture that stores the photo's samples as they are: no compression, so nothing
  is lost beyond the conversion every video makes (8 bits, colour at half resolution, as in a JPEG). The frames that
  hold a picture for its time say only "same as before" and take a few bytes each.
- **Colour.** Photos are rendered in sRGB and the video says so: BT.709 primaries and matrix, limited range, with the
  sRGB tone curve. Read back with macOS's own decoder, a mid-grey of 127 comes back as 127. (Tagged with the BT.709
  curve, as most video is, Apple's players lighten the midtones: the same grey came back as 138.)
- **Time.** A step lasts its seconds to the nearest frame, and at least one frame.
- **Plays.** A video cannot tell its player to repeat, so every play is in the file: `x3` writes the steps three times.
- **File size.** About 3.1 MB a step, whatever the photo and however long the step lasts: the example of three steps
  played three times is 28 MB. A Story of 60 one-second steps is about 190 MB.
- **Length.** A Story clip is at most 60 s; a longer video is written, with a warning that Instagram will show only
  that much.

### Why it is written this way

The encoder is in this repository (`crates/animation/src/h264.rs`, `mp4.rs`), written from the published standards
(ITU-T H.264; ISO/IEC 14496-12 and 14496-15), with no new dependency.

- **Why H.264 and not AV1.** LightCraft's slideshow video is AV1, which it can encode in pure Rust. Guides to
  Instagram's upload requirements name H.264, and Apple's own players decode AV1 only on recent hardware, which
  matters for a file that is checked on a Mac and posted from a phone.
- **Why uncompressed pictures.** There is no pure-Rust H.264 encoder that compresses, and writing one is a large
  project. H.264 lets a picture carry raw samples, which takes a few hundred lines and loses nothing. Instagram
  re-encodes every upload anyway, so the aim is to hand it a clean picture at the size it wants; the cost is file size.
- **What that is not.** It is not a general video encoder: it cannot write motion, and its files are far larger than
  a compressing encoder's. Formally, a full-HD picture of raw samples is also larger than the standard's level 4
  allows a single picture to be; decoders don't enforce that limit, and macOS's did not.
- **Patents.** H.264 is covered by patent pools, which is one reason upstream chose AV1. This is a personal fork;
  anyone thinking of distributing it should look at that first.

## Guarantees

| Guarantee | Delivered by | Checked by |
|---|---|---|
| Frames appear in sequence order with their times and the plays asked for | `Sequence`, `GifWriter`, `VideoWriter` | `crates/animation` tests; `the_sequence_sets_the_order_the_time_per_photo_and_the_plays`; `a_video_holds_every_play_of_the_sequence_at_story_size` |
| A video's stream is what the standard says: parameter sets, raw pictures, skipped frames, no start code inside a unit | `h264::Stream` | `crates/animation/src/h264.rs` tests, which read the bits back |
| A video's index says where each frame is, how long it lasts and which are pictures | `mp4::Mp4Writer` | `crates/animation/src/mp4.rs` tests |
| A bad parameter is an error, never a panic or a guess | `Request::parse`, `Sequence::new`, `Canvas::new`, `check_video` | `every_parameter_is_checked`, `what_cannot_be_played_is_refused_with_the_reason` |
| An original or sidecar is never written over | `check_write_target` before, `OriginalGuard` at the rename | `an_original_or_a_folder_is_never_written_over` |
| A cancelled or failed export leaves no file | written as `<file>.part`, renamed when complete | `cancel_leaves_no_file_behind`, `a_cancelled_video_leaves_no_file_behind` |
| A photo that can't be rendered is skipped and named once; the rest still export | `assemble`'s skipped list | `a_photo_that_cannot_render_is_skipped_with_a_warning`, `a_video_leaves_out_a_photo_that_cannot_be_rendered_in_every_play` |
| Each photo is rendered once, and its picture is dropped after its last step | `assemble` | `a_photo_shown_several_times_is_rendered_once`, `a_video_holds_every_play_of_the_sequence` |
| What a video does differently from what was asked is said | `Prepared::video_warnings` | `a_video_says_what_it_does_differently_from_what_was_asked` |
| The export shows in the activity stack and can be stopped there | the `TaskGuard` held by the worker | `background_export_has_an_activity_row_and_reports_its_result` |

One export runs at a time. Photos are rendered one after another: nothing measured so far says that needs to be
parallel.

**Checked by hand, not by the tests:** that a real decoder plays the video. The tests read the file's structure back;
they have no H.264 decoder to play it with (adding one would be a new dependency). A video exported from three photos
was read with macOS's decoder: 1080 × 1920, H.264, 30 frames a second, 720 frames in 24 s, the photos in sequence
order in each play. Repeat that check after changing `h264.rs` or `mp4.rs`: open an exported video in QuickTime Player.

**Not checked at all:** posting to Instagram. The file follows the guides to its requirements, and no Story was posted
with it.
If Instagram refuses a video without sound, a silent sound track is the fix.

## Not built, and what would change that

| Left out | Would be worth adding when |
|---|---|
| Video in other shapes or sizes (a square or landscape post, a Reel cover) | a second destination is wanted; the encoder takes any even size up to about two million pixels |
| A compressing H.264 encoder | file size gets in the way: long flipbooks, slow uploads |
| A sound track | Instagram refuses silent video, or music is wanted (Instagram adds its own) |
| A background colour other than black | groups of mixed shapes are exported for pages that aren't dark |
| Crop-to-fill instead of fitting inside | the black bars around mixed shapes get in the way |
| Turning a GIF's diffusion off, or one palette for all frames | file size matters more than gradients |
| Transitions between frames, text, watermark | asked for; the slideshow's video export already has fades and overlays |
| Thumbnails in the dialog's rows; drag to reorder | groups grow past what file names can tell apart |
| The dialog's strings in the locale catalogs | the feature is offered upstream; until then they show in English |
