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
| Gallery, checks and tests | `gallery.mjs`, `check.mjs`, `film.mjs`, `samples.json`, `test.mjs` in this folder |

`engine/build.rs` compiles the templates in. The build stops when a kind has no file or a file has no kind.

## Commands

On Windows start them from PowerShell: Edge does not start well from Git Bash. They need `playwright-core` in
`node_modules` or in `NODE_PATH`.

- `node .claude/skills/video-design/gallery.mjs OUT.html` writes a page with every kind, format and look. It needs no
  server; Play or the slider moves the time. `--texts usual` shows texts of a normal length.
- `node .claude/skills/video-design/check.mjs` checks every scene, about three minutes for all looks. While you work, use
  `--look forest --format upright --kind idea`. `--sheets DIR` also writes the contact sheets.
- `node .claude/skills/video-design/film.mjs --look slate --format wide` draws a film of 90 seconds with the encoder and the
  bit rate of the app, and measures still pictures and bands, for each scene. With `--file pictures.h264` it measures a film
  that exists.
- `node --test .claude/skills/video-design/test.mjs` tests the stage, the recipe below, and that the checks can fail:
  about two minutes.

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
- **Title and text.** A `.video-title` keeps 0.6 of its size free above a `.video-text` below it, also when that one stands
  in another box. The title gets smaller until it does; without that room at the smallest size the job fails.
- **Long words.** `data-break` lets a text break inside a word, only when no size fits. For names from outside.
- **Ready parts.** `.video-safe` (the place for text), `.video-title`, `.video-text`, `.video-sign`, `.video-chips`.
- **Body and far body.** `data-body` and `data-far` on empty elements say where they stand (see below).
- **Head and chips.** The stage puts the head at the top: the title of the piece and a line that shows how far the film is.
  The hook and the end card have none. A title that does not fit on one line is left out there. The chips ("Suy luận",
  "Nguồn 12:34") stand at the bottom of the safe area; a template can move `.video-chips`. `.video-safe` lies between the
  two; a box of your own starts at `var(--top)` or lower.
- **Colour and type.** Only `var(--token)` of the looks, `currentColor`, `transparent`, and a colour made from them: `color-mix(in oklab, …)`
  of two, or `oklch(from var(--token) …)`. In a template use the names of the ground (see below), not a token for a ground.
- **Character of a look.** The first lines of `stage.css` give each look its shape, its two colours, its title
  weight and its corners. The stage uses them for the body, the far body and the light.
- **More compositions.** `<style data-turns="4">` says that the kind has four compositions. The stage gives its scenes
  `data-turn` 0, 1, 2, 3 in turn; write one block of rules for each. For a kind that comes often, such as `idea`.
- **A better break.** A title with its text in another box gets up to 16% smaller when it then has no short line between
  two longer ones.
- **Short texts on one line.** `data-lines="1"` on the text of a list: the stage makes it up to 16% smaller when each text
  then stands on one line.
- No script, no `url()`, no picture, no inline event.

## The picture: light, one body, words

A film is one room with soft light. One **body**, a round solid shape of the look, lives in it from the first picture to
the last. It never disappears between two scenes: it goes from place to place, gets large or small, and comes apart. The
words are large and stand on the ground itself. There are no cards, no panels and no patterns.

## The body and the far body

A template does not draw them. It has empty elements, and the stage takes left, top and width from them.

- **`data-body`**: the body of the scene. One, or one in each item of a list: then the body comes apart into as many parts,
  and each part beats when its words come. Without it the body is a horizon below the text.
- **`data-far`**: a large dark shape far away, at the foot or in a corner. Without it there is none, and the light alone fills
  the foot. The hook has none.
- **Movement of a scene.** `--rise:40` moves the shape 40 pixels up until the scene ends, `--grow:.06` makes it 6% larger, and
  `--ring:1` puts a ring with a small moon round the body. The breathing and the way to the next scene come from the stage.
- **Give each composition its own far body**: another side, size and steepness. A small steep one in a corner and a broad
  horizon are different; two hills at one height are not. The check compares them.
- **No word on an edge.** Text stands wholly on the ground or wholly on a body. The far body has another outline in each
  look (a circle, an arch, a tilted square, a diamond), so look at all of them.
- **Number.** `.video-sign` with `data-glyph` inside `data-body` shows the number of the scene among its kind, or of the list
  item. When one idea shows its number, all of them do. `--at-x` and `--at-y` (0 to 1) place a sign in its box.

## Grounds and light

The stage gives each scene a ground by its place in the film: night, dawn, deep, mist, and again. So dark and light take
turns, and a template must work on all of them. `<style data-ground="strong">` asks for the strong colour of the look as the
ground: the body grows until it covers the picture. Only the takeaway has it.

- **A ground is never one plain colour.** It goes from one tone to another, and two or three soft lights move on it. The
  first light stands behind the body. `GROUNDS` in `stage.js` has the tones and places.
- **Names.** `--on` is text on the ground, `--mark` a sign on it.
- **Readable.** The stage reads the tokens, also those of a deck with its own colours. It moves a tone away from the text and
  makes a light weaker until the contrast is enough, also where two lights meet.
- **Never white.** At most 10% of a picture may be white or nearly white.

## Time and motion

The same frame number always gives the same picture. No clock, no random number, no CSS animation or transition.

- **Words come one by one**, in the order of the file. The map names the motion: `open`, `rise`, `stagger` or `fade`. All words
  stand after 45% of the scene, and after 2.4 seconds at the latest. They leave in the last 0.43 seconds; the last
  scene keeps them.
- **Words do not move while they are read.** The body, the far body and the light move, until the last frame.
- **The change of scene** takes 1.1 seconds: the body goes to its new place, and the new ground floods out from it. The
  stage does this; a template does nothing for it.
- `--p` goes from 0 to 1 over the whole scene, for a movement that only one template has.
- A new motion is one line in `MOTIONS` of `stage.js`: start, length in seconds and the distance.

## What the checks measure

| Rule | Limit | Tool |
|---|---|---|
| Contrast of text with the picture behind it, at five times or more | 4.5 | `check.mjs` |
| Contrast of a number in a body (large text) | 3 | `check.mjs` |
| Span of the tones of a ground (OKLab, x100) | 7 | `check.mjs` |
| Distance between two texts, one above the other | 20 px | `check.mjs` |
| Room between a title and the text below it, from the foot of its letters to the top of a capital | 0.6 of the title's size | `stage.js`, `check.mjs` |
| Distance between the ring, with its moon at any place on it, and a text | 12 px | `check.mjs` |
| White or nearly white | 10% of a picture | `check.mjs` |
| Same layout after each other, same far body twice, word on an edge, cut letters, safe area | none | `check.mjs` |
| Pictures that nearly stand still, after the encoder | 5% of a film, 10 in a row | `film.mjs` |
| Bands in the ground, after the encoder | 0.25% of the smooth places | `film.mjs` |

A quotation mark is decoration and has no limit in the check; the stage chooses a colour that a viewer can see.

## Safe areas

In stage pixels, from the map. Upright 1080x1920: left 90, top 150, right 90, bottom 484, because phone apps put their
buttons and captions there. Wide 1920x1080: left 140, top 90, right 140, bottom 110. Letters stay inside; the body,
the far body and the light go to the edge. In upright, the low quarter has a body, a far body or light, and no text.

## Recipe: add a template

1. **Map.** Add the kind to `kinds` in `video_map.json`: place, count, units, grounds, `use_when`, `avoid_when`,
   `use_instead`, slots with limits, `say`, `template`, `motion`, and `sizes` (`[largest, smallest]`) for each slot in each
   format. Say clearly when to use it: the AI chooses from these words. The smallest size is 28 or more.
2. **Template.** Write `engine/assets/video/templates/KIND.html` after the contract above. Give it a form that a viewer
   knows at a glance and that no other kind has.
   Make the wide form a composition of its own. Look at it on a dark and on a light ground.
3. **Samples.** Add its texts to `samples.json`: under `limit` exactly at the limit, with long real Vietnamese words; under
   `usual` a normal text. Under `full` put a short headline of two lines with a high capital: it gets so large that it
   fills its box, and a longer one does not show what then stands too near. Under `three` put a headline of three lines, when a text stands below it. Without this step the gallery makes the texts from the `passage`.
4. **Check.** Run `check.mjs`, then `film.mjs`, then look at the gallery in every look. The checks do not judge if it is
   beautiful.
5. **Tests.** Run `cargo test video::` in `engine`. No test and no other code needs the name of the new kind.

To try a kind before it goes into the repository, keep both files elsewhere:
`node check.mjs --map MY_MAP.json --templates MY_FOLDER --sheets OUT`.

A new look needs no change here: it gets the first line of characters in `stage.css`. Add a line for it to give
it its own shape and colours, then run both checks for it.
