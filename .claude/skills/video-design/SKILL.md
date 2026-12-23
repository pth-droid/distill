---
name: video-design
description: >
  Design system for the scenes of Distill's summary video (HTML, 1080x1920 and 1920x1080): the template contract, the
  motion that is a function of the frame, the safe areas, a gallery and a check in a real browser. Use when adding or
  changing a scene template of the summary video, its motion, its text sizes or safe areas, or when a new deck look
  must work in the video. Not for writing the script of a video (skills/summary-video) and not for slides (slide-design).
---

# Video design

A video is a list of scenes. The AI gives each scene a kind and short texts; the kit draws it. A new kind costs one map
entry and one template file.

| Part | File |
|---|---|
| The map: kinds, when to use each, slots, limits, text sizes, formats, safe areas | `engine/src/video/video_map.json` |
| One template for each kind, the only copy | `engine/assets/video/templates/*.html` |
| The stage: builds scenes, fits text, draws a frame | `engine/assets/video/stage.js`, `stage.css` |
| The looks (colour and type tokens, shared with the decks) | `engine/assets/reader/slide-looks.css` |
| Gallery and check | `gallery.mjs`, `check.mjs`, `samples.json`, `test.mjs` in this folder |

`engine/build.rs` compiles the templates in. The build stops when a kind has no file or a file has no kind.

## Commands

On Windows start them from PowerShell: Edge does not start well from Git Bash. They need `playwright-core` in
`node_modules` or in `NODE_PATH`.

- `node .claude/skills/video-design/gallery.mjs OUT.html` writes a page with every kind, format and look. It needs no
  server; Play or the slider moves the time. `--texts usual` shows texts of a normal length.
- `node .claude/skills/video-design/check.mjs` checks everything, about one minute. While you work, use
  `--look forest --format upright`. `--sheets DIR` also writes the contact sheets.
- `node --test .claude/skills/video-design/test.mjs` tests the stage, the recipe below, and that the check can fail.

## The template contract

One HTML fragment: one `<style>` block, then the markup. The same markup draws both formats.

- **Scope.** The style holds only inside scenes of its kind. `:scope` is the scene; `:scope[data-format=wide]` is the wide
  one. The rules without it are for upright.
- **Slots.** `data-slot="NAME"` on an empty element, one for each slot of the map. The stage puts the text in as text.
- **Lists.** `data-repeat="SLOT"` on the element that stands once for each text of a list. Each copy has `--i` (from 0);
  the scene has `--items` and `data-items`.
- **Optional text.** `data-optional` on the part that goes away when its text is empty. Without it an empty text is a fault.
- **Boxes.** Text stays inside the nearest `data-box`, or inside `.video-safe`. The texts of one box shrink together, from
  the largest size of the map to the smallest. A text that does not fit at the smallest size fails the job.
- **Long words.** `data-break` lets a text break inside a word, only when no size fits. For names from outside.
- **Ready parts.** `.video-safe` (the place for text), `.video-title`, `.video-text`, `.video-figure` with four `<i>` (the
  figure of the look). The stage adds the chips ("Suy luận", "Nguồn 12:34") at the bottom of the safe area and keeps
  `.video-safe` above them; a box of your own ends at `calc(var(--safe-bottom) + var(--foot))`.
- **Colour and type.** Only `var(--token)` of the looks, `currentColor` and `transparent`. For a lighter tone use `opacity` on
  a shape. Pair the tokens as the looks do: `--on-feature` on `--feature`, `--ink` on `--surface`, `--paper` or `--tint`.
- **Character of a look.** `--shape`, `--turn`, `--weight`, `--tight`, `--lead` and `--rule` in `stage.css` give each look its
  figure, its title weight and its line. Use them in place of fixed values, so a template feels different in each look.
- **Second scene of a kind.** `data-turn="1"` marks every other scene of the same kind, for a kind that comes often.
- No script, no `url()`, no picture, no inline event.

## Time and motion

The same frame number always gives the same picture. No clock, no random number, no CSS animation or transition.

- **Entrance.** `data-part` on each part that comes in; the order in the file is the order in time. The map names the
  motion: `rise`, `stagger` or `fade`. All parts stand still within 30% of the scene and 1.2 seconds.
- **During the scene.** `--p` goes from 0 to 1 over the whole scene. Use it with `calc()` in `transform` or a background
  size: a line that grows, a way that fills, a figure that opens. Something must move until the last frame; a scene
  with a still picture fails the job.
- **Text does not move after its entrance.** Move the figure, not the words.
- **One movement for each scene, with a meaning**: steps fill in their order; the marker follows the reader in a quote.
- A new motion is one line in `MOTIONS` of `stage.js`: start, gap, length in seconds and the distance. The curves are the
  ones of `slide-design` (`motion/MOTION.md`, with their notice).
- The next scene slides over the last one in 0.4 seconds: from below in upright, from the right in wide.

## Safe areas

In stage pixels, from the map. Upright 1080x1920: left 90, top 150, right 90, bottom 484, because phone apps put their
buttons and captions there. Wide 1920x1080: left 140, top 90, right 140, bottom 110. Letters stay inside; colour and
figures go to the edge. In upright, give the low quarter a figure or a field, or the scene looks unfinished.

## Recipe: add a template

1. **Map.** Add the kind to `kinds` in `video_map.json`: place, count, units, grounds, `use_when`, `avoid_when`,
   `use_instead`, slots with limits, `say`, `template`, `motion`, and `sizes` (`[largest, smallest]`) for each slot in each
   format. Say clearly when to use it: the AI chooses from these words. The smallest size is 28 or more.
2. **Template.** Write `engine/assets/video/templates/KIND.html` after the contract above. Give it a form that a viewer
   knows at a glance and that no other kind has.
3. **Samples.** Add its texts to `samples.json`: under `limit` exactly at the limit, with long real Vietnamese words; under
   `usual` a normal text. Without this step the gallery makes the texts from the `passage`.
4. **Check.** Run `check.mjs`, then look at the gallery in every look. The check does not judge if it is beautiful.
5. **Tests.** The engine test in `map.rs` that lists the kinds needs the new name. Then run `cargo test video::` in
   `engine`.

To try a kind before it goes into the repository, keep both files elsewhere:
`node check.mjs --map MY_MAP.json --templates MY_FOLDER --sheets OUT`.

A new look needs no change here: it gets the first line of characters in `stage.css`. Add a line for it to give it its own.
