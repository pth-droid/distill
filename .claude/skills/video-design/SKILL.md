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
- **Ready parts.** `.video-safe` (the place for text), `.video-title`, `.video-text`, `.video-card`, `.video-field` (a large
  area of the opposite ground), `.video-figure`, `.video-sign`, `.video-row`. The chapters below explain them.
- **Page frame and chips.** The stage puts the page frame at the top of each scene: the title of the piece, "02 / 09" and a
  line. A title that does not fit on one line is left out there. The stage puts the chips ("Suy luận", "Nguồn 12:34") at the
  bottom of the safe area. `.video-safe` lies between the two; a box of your own starts at `var(--top)` and ends at
  `calc(var(--safe-bottom) + var(--foot))`.
- **Colour and type.** Only `var(--token)` of the looks, `currentColor`, `transparent`, and `color-mix(in srgb, …)` of two
  tokens. For a lighter tone use `opacity` on a shape. Do not name a token for a ground: use the names of the ground (next chapter).
- **Character of a look.** The first lines of `stage.css` give each look its shape, its second colour, its material, its
  title weight and its corners. Use these names in place of fixed values, so a template feels different in each look.
- **More compositions.** `<style data-turns="4">` says that the kind has four compositions. The stage gives its scenes
  `data-turn` 0, 1, 2, 3 in turn; write one block of rules for each. For a kind that comes often, such as `idea`.
- **Titles by line.** `data-lines` on a title makes it come in line by line.
- No script, no `url()`, no picture, no inline event.

## Words are the picture

Titles are very large and fill their width. The largest sizes stand in the map; a title gets smaller only when its text
needs it, or when a smaller size gives better lines. Then come one solid figure, a giant number, or a row of shapes. No
large pale shape lies behind words.

## Grounds

The stage gives each scene a ground by its place in the film: deep, tone, deep, sand, and again. A template must work on
all of them. `<style data-ground="pop">` asks for the strong second colour as the ground. Only the takeaway has it.

- **Names.** `--on` is text on the ground, `--mark` a figure or a number on it, `--on-mark` text on that. Text on a field
  uses `--on-field`.
- **Cards.** `data-fill` gives a `.video-card` its fill: `other` (the opposite ground), `light`, `pop` or `lift` (dark, a little
  lighter). `data-fills="other light pop lift"` on a repeated card gives one after the other. Keep text away from the edge.
- **Never white.** No ground and no field is `--surface`. At most 10% of a picture may be white or nearly white.
- **Material.** Each look has one quiet material: dots, lines, a grid, small signs. The stage puts it on each ground and each
  field. It is tone on tone, has sharp edges and stands still. Do not draw your own. Small text that is hard to read on
  it goes on a card.
- **No empty block of colour.** A figure must show its outline. The check measures the largest plain area (30% of the
  picture at most) and plain bands from edge to edge (20% at most).
- **The second colour** comes from the tokens. The stage makes it darker or lighter and chooses the text on it, by measured
  contrast. So it is also readable when a deck changes its colours.

## Figure, numbers and rows

- **Figure.** `.video-figure` is one solid shape of the look, at most one in a scene. Give it a width, a place and `--grow`.
  `--broad` and `--stands` say how wide it may be at the foot and where it stands. No text lies on it, except a number.
- **Giant sign.** `.video-sign` with `data-glyph` fills its box with one number or mark. `data-glyph` without a text shows
  the number of the scene among its kind, or of the list item it stands in. `--at-x` (0 to 1) places it in the box.
- **A number means something.** When one idea shows its number, all of them do.
- **Row.** `.video-row.video-fill` with `<i data-each="idea">` has one shape for each idea of the film: full up to this one, pale
  after it. The scene has `data-of`, the number of ideas. A row must look good with 1, 4, 5 and 8.

## Time and motion

The same frame number always gives the same picture. No clock, no random number, no CSS animation or transition.

- **Entrance.** `data-part` on each part that comes in; the order in the file is the order in time. The map names the
  motion: `rise`, `stagger` or `fade`. All parts stand still within 30% of the scene and 1.2 seconds.
- **During the scene.** `--p` goes from 0 to 1 over the whole scene. Use it with `calc()` in `transform` or a background
  size: a number that rises, shapes that fill, a figure that grows. Something must move until the last frame; a scene
  with a still picture fails the job.
- **Text does not move after its entrance.** Move the figure, not the words.
- **One movement for each scene, with a meaning**: the shapes of the steps fill in their order; the number of an idea
  rises. The material does not move.
- A new motion is one line in `MOTIONS` of `stage.js`: start, gap, length in seconds and the distance. The curves are the
  ones of `slide-design` (`motion/MOTION.md`, with their notice).
- The next scene opens over the last one in 0.6 seconds, in the shape of the look, from the place where its figure
  stands. The stage does this; a template does nothing for it.

## Safe areas

In stage pixels, from the map. Upright 1080x1920: left 90, top 150, right 90, bottom 484, because phone apps put their
buttons and captions there. Wide 1920x1080: left 140, top 90, right 140, bottom 110. Letters stay inside; colour and
figures go to the edge. In upright, the low quarter has a figure, a giant number or a row, and no text.

## Recipe: add a template

1. **Map.** Add the kind to `kinds` in `video_map.json`: place, count, units, grounds, `use_when`, `avoid_when`,
   `use_instead`, slots with limits, `say`, `template`, `motion`, and `sizes` (`[largest, smallest]`) for each slot in each
   format. Say clearly when to use it: the AI chooses from these words. The smallest size is 28 or more.
2. **Template.** Write `engine/assets/video/templates/KIND.html` after the contract above. Give it a form that a viewer
   knows at a glance and that no other kind has.
   Make the wide form a composition of its own. Look at it on a dark and on a light ground.
3. **Samples.** Add its texts to `samples.json`: under `limit` exactly at the limit, with long real Vietnamese words; under
   `usual` a normal text. Without this step the gallery makes the texts from the `passage`.
4. **Check.** Run `check.mjs`, then look at the gallery in every look. The check does not judge if it is beautiful.
5. **Tests.** The engine test in `map.rs` that lists the kinds needs the new name. Then run `cargo test video::` in
   `engine`.

To try a kind before it goes into the repository, keep both files elsewhere:
`node check.mjs --map MY_MAP.json --templates MY_FOLDER --sheets OUT`.

A new look needs no change here: it gets the first line of characters in `stage.css`. Add a line for it to give it its own. Its material must have a sign in each square of 100 pixels.
