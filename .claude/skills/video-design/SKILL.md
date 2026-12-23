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
- `node .claude/skills/video-design/check.mjs` checks everything, about four minutes for all looks. While you work, use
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
  figure of the look), `.video-field` (a large area of the opposite ground). The stage adds the chips ("Suy luận", "Nguồn 12:34") at the bottom of the safe area and keeps
  `.video-safe` above them; a box of your own ends at `calc(var(--safe-bottom) + var(--foot))`.
- **Colour and type.** Only `var(--token)` of the looks, `currentColor` and `transparent`. For a lighter tone use `opacity` on
  a shape. Do not name a token for a ground: use the names of the ground (next chapter).
- **Character of a look.** `--shape`, `--turn`, `--weight`, `--tight`, `--lead` and `--rule` in `stage.css` give each look its
  figure, its title weight and its line. Use them in place of fixed values, so a template feels different in each look.
- **More compositions.** `<style data-turns="4">` says that the kind has four compositions. The stage gives its scenes
  `data-turn` 0, 1, 2, 3 in turn; write one block of rules for each. For a kind that comes often, such as `idea`.
- **Titles by line.** `data-lines` on a title makes it come in line by line.
- No script, no `url()`, no picture, no inline event.

## Grounds

The stage gives each scene a ground by its place in the film: deep, tone, deep, sand, and again. So dark and light take
turns and two neighbours are never the same. A template must work on all of them.

- **Names.** `--on` is text on the ground, `--mark` a strong shape on it, `--on-mark` text on that shape, `--spot` the second
  colour of the look (lines and the heart of the figure, never behind text). Text on a field uses `--on-field`.
- **Never white.** No ground and no field is `--surface`. At most 10% of a picture may be white or nearly white.
- **No empty block of colour.** The stage puts a quiet design under each scene and in each field, made from the shape
  of the look, tone on tone. There are two: an *echo* on dark (three shapes, one inside the next, from one side) and
  *planes* on light (two shapes, one paler, from opposite sides). Do not draw your own and do not add a third.
- **Where it starts.** Set `.video-ground{--gx:100%;--gy:0%}` to a corner away from your figure, for each format.
  `--floor` (0% or 100%) is the same for the looks that stand on a floor. `--span` makes the design larger or
  smaller, when a field covers a part of the scene.
- **When to leave it out.** A small field gets `data-plain`. If the figure itself fills the ground, hide the design:
  `.video-ground{display:none}`.
- **Clean.** Shapes with edges only: no gradient, no blur, no texture, no small pattern behind words. The check
  measures how strong the design is and how much of a large area is one flat colour.

## The figure

`.video-figure` is the character of the film: the shape of the look, three layers and a heart. It is in each scene and
plays a part there: it opens the film, hangs in, climbs, walks the steps, holds the quotation mark, comes to rest. Give it
a width, a place and `--grow`. `--sink` is 0 for a look whose figure stands on a floor: multiply a negative `bottom` by it.
No chip may lie on the heart.

## Time and motion

The same frame number always gives the same picture. No clock, no random number, no CSS animation or transition.

- **Entrance.** `data-part` on each part that comes in; the order in the file is the order in time. The map names the
  motion: `rise`, `stagger` or `fade`. All parts stand still within 30% of the scene and 1.2 seconds.
- **During the scene.** `--p` goes from 0 to 1 over the whole scene. Use it with `calc()` in `transform` or a background
  size: a line that grows, a way that fills, a figure that opens. Something must move until the last frame; a scene
  with a still picture fails the job.
- **Text does not move after its entrance.** Move the figure, not the words.
- **One movement for each scene, with a meaning**: steps fill in their order; the line follows the reader in a quote. The
  figure and the ground move with it, each at its own slow speed.
- A new motion is one line in `MOTIONS` of `stage.js`: start, gap, length in seconds and the distance. The curves are the
  ones of `slide-design` (`motion/MOTION.md`, with their notice).
- The next scene opens over the last one in 0.6 seconds, in the shape of the look, from the place where its figure
  stands. The stage does this; a template does nothing for it.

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
   Set where the design of the ground starts, for each format. Look at it on a dark and on a light ground.
3. **Samples.** Add its texts to `samples.json`: under `limit` exactly at the limit, with long real Vietnamese words; under
   `usual` a normal text. Without this step the gallery makes the texts from the `passage`.
4. **Check.** Run `check.mjs`, then look at the gallery in every look. The check does not judge if it is beautiful.
5. **Tests.** The engine test in `map.rs` that lists the kinds needs the new name. Then run `cargo test video::` in
   `engine`.

To try a kind before it goes into the repository, keep both files elsewhere:
`node check.mjs --map MY_MAP.json --templates MY_FOLDER --sheets OUT`.

A new look needs no change here: it gets the first line of characters in `stage.css`. Add a line for it to give it its own.
If its shape stands on a floor, add its name to the rules `On a floor` too.
