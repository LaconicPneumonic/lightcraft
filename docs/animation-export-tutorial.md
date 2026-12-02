# Tutorial: make an animated GIF or a Story video from your photos

This walks through the export from start to finish: a GIF in the app, the same photos as a video for an Instagram
Story, then both from the command line. By the end you will have made this: three photos, the first for 2 seconds,
the third for 1 second, the second for 5 seconds, played three times.

![Three landscape photos shown one after another as an animated GIF](images/animation-export-example.gif)

The export is a feature of this fork ([fork/README.md](fork/README.md)). For every parameter and the technical detail
of the files, see the reference: [animation-export.md](animation-export.md).

| Part | What you learn | Time |
|---|---|---|
| [1. A GIF, in the app](#1-a-gif-in-the-app) | Select photos, set order, times and plays in the dialog, export | 5 min |
| [2. A Story video](#2-a-story-video) | The same sequence as a video, and how to post it | 5 min |
| [3. Recipes](#3-recipes) | Common animations and what to set for each | 2 min |
| [4. From the command line](#4-from-the-command-line) | The same exports as one command, for scripts | 5 min |
| [5. When something goes wrong](#5-when-something-goes-wrong) | What each message means and what to do | as needed |

## The three things you control

| Control | Meaning | In the dialog | On the command line |
|---|---|---|---|
| **Order** | Which photo shows when. A photo may show more than once. | one row per frame, top to bottom | the order of the steps |
| **Time** | How long each frame stays on screen, 0.02 to 600 seconds. | the seconds box on each row | the number after the colon |
| **Plays** | How many times the whole sequence runs. A count includes the first play. | Forever, or Times and a number | `x3` or `forever` at the end |

Photos are numbered from 1. In the app the number is the photo's position among the selected photos, in the order the
view shows them. The dialog prints each number next to the file name, so you never have to work it out.

## 1. A GIF, in the app

### Step 1: select the photos

Select the photos you want in the GIF: click the first, then Cmd-click the others (or Shift-click for a run). Any view
works: grid, filmstrip or detail. The photos are exported with their edits, so finish editing first.

### Step 2: open the dialog

Choose **File ▸ Export as GIF or Video…**. The item is greyed out when no photo is active or while another export
of this kind is running.

The dialog opens set to a GIF, with one frame per selected photo, each for 1 second, playing forever:

![The Export as GIF or Video dialog with three frames of one second each](images/animation-export-dialog.jpg)

The line at the top is a running summary: how many photos, how many frames, and how long one play lasts.

### Step 3: set the order

Each row is one frame. Rows play from top to bottom.

| To | Do this |
|---|---|
| Show a frame earlier or later | click the up or down arrow on its row |
| Change which photo a frame shows | pick another photo from the row's menu |
| Show a photo again | click **Add Frame**, then pick the photo in the new row |
| Drop a frame | click ✕ on its row (the last remaining frame cannot be removed) |

For the example, click the down arrow on row 2. Photo 2 moves to the bottom and the order becomes 1, 3, 2.

### Step 4: set the times

Double-click a row's seconds box, type the number and press Return. You can also drag the box left or right.
**Every frame** sets all rows to the same time in one go.

For the example, set the rows to 2, 1 and 5 seconds.

### Step 5: set the plays and the size

- **Plays.** **Forever** loops without end. **Times** plays the number you enter and then stops on the last frame.
  For the example, click **Times** and leave the count at 3.
- **Size.** The length of the GIF's long side: 480, 800 or 1200 pixels. Larger means a sharper picture and a much
  larger file.

The dialog now reads "one play lasts 8 s":

![The dialog set to photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s, three plays](images/animation-export-dialog-example.jpg)

### Step 6: export

Click **Export…**, choose where to save, and confirm. The export runs in the background:

- a row named **Exporting GIF** appears in the activity stack, with progress and a ✕ that cancels it;
- a toast says "GIF exported: 3 frames" when it finishes;
- a cancelled or failed export leaves no file behind.

Open the file in a browser to check it. Browsers honour the play count; some image viewers loop forever regardless.

## 2. A Story video

Instagram converts a GIF into a video itself, and a GIF's 256 colours and fine noise tend to come out of that badly.
For a Story, export a video: full colour, already the size of the Story frame, with every photo stored without loss.

### Step 1: choose the format

Set up the frames as in part 1, then click **Story video** in the **Format** row:

![The dialog set to Story video: plays is a count, and the size is fixed at 1080 × 1920](images/animation-export-dialog-video.jpg)

Three things change:

- **Plays** is only a count. A video cannot loop itself, so each play is written into the file: 3 plays of an
  8-second sequence make a 24-second video. The summary line shows the whole length.
- **Size** is fixed: 1080 × 1920 at 30 frames a second, the Story frame.
- **Times** are rounded to whole frames (a thirtieth of a second).

### Step 2: mind the shape and the length

- **Shape.** A photo is fitted inside the upright frame and centred on black. A landscape photo gets black above and
  below; to fill the frame, crop the photos to 9:16 in LightCraft first.
- **Length.** Instagram shows at most 60 seconds of one Story clip. A longer video is still exported, so keep an eye
  on the whole length in the summary line (on the command line, the result carries a warning).
- **File size.** About 3 MB for every frame row, in every play: the example is 28 MB.

### Step 3: export and post

1. Click **Export…** and save the `.mp4`. The activity stack shows **Exporting video**; the toast says
   "Video exported: 24 s".
2. Open it in QuickTime Player to check it.
3. Send it to your phone (AirDrop saves it to Photos).
4. In Instagram's settings, under media quality, turn on **Upload at highest quality** and turn Data Saver off.
5. Add a Story from the gallery and pick the video.

Instagram re-encodes every upload, so nothing reaches your followers untouched. What this gives it is a clean,
full-colour picture already at the size it wants, so its own encoding has the least to do.

## 3. Recipes

Each recipe gives the dialog settings and the same thing in the command line's notation (explained in part 4).

| You want | In the dialog | Sequence |
|---|---|---|
| A slideshow that loops | one row per photo, **Every frame** 2 s, **Forever** | `1:2 2:2 3:2` |
| A quick flipbook | **Every frame** 0.15 s, **Forever** | `1:0.15 2:0.15 3:0.15` |
| Back and forth | **Add Frame** to repeat the middle photos in reverse: 1, 2, 3, 2 | `1:0.5 2:0.5 3:0.5 2:0.5` |
| Hold on the last photo | give the last row a long time | `1:1 2:1 3:6` |
| Play once and stop | **Times**, count 1 | `1:2 2:2 3:2 x1` |
| Before and after | the original and the edit as two photos, 1.5 s each | `1:1.5 2:1.5` |

In a video, where a recipe says **Forever**, set the count of plays you want in the file.

**Photos of different shapes.** A GIF takes the shape of the first frame's photo. A photo of another shape is fitted
inside and centred on black. Put the photo whose shape you want first, or crop the photos to one shape before
exporting. A video is always the upright Story frame.

## 4. From the command line

`lightcraft-cli` runs the same export without opening the app. One command line can import photos, select them and
export:

```sh
lightcraft-cli run --import ~/Pictures/trip library.sort key=fileName ascending=true library.selectAll animation.export path=trip.gif 'sequence=1:2 3:1 2:5 x3' wait=true
```

For the Story video, change the file name: a path ending in `.mp4` makes a video.

```sh
lightcraft-cli run --import ~/Pictures/trip library.sort key=fileName ascending=true library.selectAll animation.export path=story.mp4 'sequence=1:2 3:1 2:5 x3' wait=true
```

Reading it left to right:

| Piece | What it does |
|---|---|
| `--import ~/Pictures/trip` | loads every photo in the folder into a temporary session; your libraries are not touched |
| `library.sort key=fileName ascending=true` | sorts by file name, so photo 1 is the first name alphabetically |
| `library.selectAll` | selects them all; the selected photos are the group |
| `animation.export path=trip.gif` | writes the file here, as a GIF or a video by its ending; an existing file at that path is replaced |
| `'sequence=1:2 3:1 2:5 x3'` | the order, times and plays (quote it, because it contains spaces) |
| `wait=true` | waits for the file before the command ends |

**Always pass `wait=true` on the command line.** Without it the export starts in the background and the command exits
before anything is written.

It prints one line per command. The last one describes the file. For the GIF, and then for the video:

```json
{"command":"animation.export","ms":417.8,"ok":true,"result":{"bytes":555846,"format":"gif","frames":3,"height":533,"path":"trip.gif","plays":3,"seconds":8.0,"skipped":0,"warnings":[],"width":800}}
```

```json
{"command":"animation.export","ms":201.4,"ok":true,"result":{"bytes":28359341,"format":"mp4","frames":3,"height":1920,"path":"story.mp4","plays":3,"seconds":8.0,"skipped":0,"warnings":[],"width":1080}}
```

`frames` and `seconds` describe one play, `plays` is how many the file has, `bytes` is the file size, and `skipped`
the number of photos that could not be rendered. The video here lasts 3 × 8 = 24 seconds.

### The sequence notation

A sequence is a list of steps, `<photo>:<seconds>`, separated by spaces or commas, with the plays optionally at the end.

| Sequence | Means |
|---|---|
| `1:2 3:1 2:5 x3` | photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s; three plays in total |
| `1:0.5 2:0.5 forever` | half a second each, looping without end |
| `1:1.5s, 2:1.5s` | commas and an `s` are accepted; with no plays given it loops forever |

A video cannot loop forever: `forever`, or no plays at all, gives a video of one play, and the result's `warnings`
say so. Write `x3` to have three plays in the file.

### Choosing which photo is number 1

The numbers follow the group's order. Two ways to fix it:

- **Sort first**, as in the example: `library.sort key=fileName ascending=true` (other keys include `captureDate`
  and `rating`).
- **Name the photos yourself** with `ids`. Photo 1 is then the first id you list:

  ```sh
  lightcraft-cli run --import ~/Pictures/trip animation.export path=trip.gif 'ids=[3,1,2]' 'sequence=1:2 2:2 3:2' wait=true
  ```

### Other options

| Add | To |
|---|---|
| `size=480` | set a GIF's long side in pixels (16 to 4096; default 800); a video has one size and refuses this |
| `format=mp4` or `format=gif` | choose the format whatever the file is called |
| `seconds=1.5` in place of `sequence` | show every photo once, in order, for that long |
| `--library ~/Pictures/MyLibrary` in place of `--import` | use the photos and edits of an existing library |

A library can be open in one program at a time. Quit LightCraft before using `--library` on a library it has open, or
the command reports that the library is already open.

## 5. When something goes wrong

| You see | It means | Do this |
|---|---|---|
| **Export as GIF or Video…** is greyed out | no photo is active, or an export of this kind is still running | select a photo, or wait for the running export |
| The file has a single frame | one photo was selected, or none: with no selection the active photo is the group | select the photos first (`library.selectAll` on the command line) |
| `step 2 shows photo 9, but the photos are numbered 1–3` | a step names a photo that is not in the group | use a number within the range it gives |
| `step 1 lasts 0 s; a step lasts 0.02–600 s` | a time is out of range | use 0.02 to 600 seconds |
| `unknown key …` | a parameter name is misspelt; the message lists the known ones | fix the name |
| `… is the original of … in the library: LightCraft never writes over an original` | the output path is one of your photos | choose another file name |
| `This library is already open in LightCraft` | `--library` on a library the app has open | quit the app, or use `--import` |
| The command ends but there is no file | `wait=true` is missing | add `wait=true` |
| The GIF loops forever although you set a count | the viewer ignores play counts | open it in a browser |
| Black bars around some frames | those photos have a different shape from the first frame's | see "Photos of different shapes" above |
| The GIF is very large | GIF stores every frame in full, at 256 colours | choose a smaller **Size**, or use fewer frames |
| Skies or skin look grainy in a GIF | a GIF frame holds only 256 colours, so gradients become fine noise | expected; a larger **Size** makes the grain finer, and a video has none |
| `` `size` sets a GIF's long side; a video is always 1080 × 1920: leave it out `` | `size` was given for a video | remove `size` |
| `a video cannot loop forever: it holds one play …` (a warning) | the sequence had `forever` or no plays | add a count such as `x3`, or accept one play |
| `the video lasts 75 s: Instagram shows at most 60 s of a Story clip` (a warning) | the video is longer than one Story | shorten the steps or the plays, or let Instagram cut it |
| `the video would last … s and take about … MB; a video is at most 3600 s and 4000 MB` | too many steps or plays for one file: each step takes about 3 MB in every play | use fewer steps or plays |
| The video is very large | every step stores its photo without loss, about 3 MB, in every play | use fewer steps or plays; the length of a step costs nothing |
| Black bars above and below in the video | the photo is not 9:16 | crop the photos to 9:16 before exporting |

## Where to go next

- [animation-export.md](animation-export.md): every parameter, the structured `frames` form for scripts, what each
  file contains, how the video is encoded, and what was deliberately left out.
- [control-protocol.md](control-protocol.md) and [mcp.md](mcp.md): driving the running app, including
  `animation.export`, from a script or an agent. This tutorial does not cover those.
