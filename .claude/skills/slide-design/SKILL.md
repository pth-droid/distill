---
name: slide-design
description: >
  Design system for presented slide decks (HTML, 1280x720): pick or build a look (colour tokens, light and dark,
  checked for contrast and colour blindness), choose layouts from a library of 46 named layouts with four variants
  each (columns, bullets, accent panels, timelines, arrows, text boxes, icons, title, section, quote, toggles,
  pyramids, funnels, big numbers, bar and circle stats, tables, charts, images, embeds), rotate variants so no
  frame repeats, and add motion distilled from Emil Kowalski's animation skills. Use when building or restyling a
  deck, a lecture or a pitch, when someone asks for slide layouts, a slide theme or look, slide animation or
  transitions, or "make the slides less repetitive". Works with any HTML deck, including /slideshow (HyperFrames)
  decks, which own navigation while this skill owns how each slide looks.
---

# Slide design

Three parts, used in this order. Each folder has its own guide, reference CSS and a gallery to open in a browser.

| Step | Folder | Read | Ships |
|---|---|---|---|
| 1. Pick the look | `looks/` | `LOOKS.md` | `presets.css` (7 looks, light and dark), `check_look.mjs`, `swatches.html` |
| 2. Lay out each slide | `layouts/` | `LAYOUTS.md` (structure), `LAYOUTS-data.md` (data, hierarchy, images) | `layouts.css`, `data.css`, `charts.js`, `gallery.html`, `gallery-data.html` |
| 3. Add motion | `motion/` | `MOTION.md` | `motion.css`, `demo.html` |

## The shared contract

Every part reads the same canvas, markup and tokens, so any look works with any layout and any motion.

- **Canvas.** A slide is `<section class="slide layout-NAME variant-N">` at exactly 1280x720, scaled by the deck,
  never resized. Padding 44px 72px 34px. Inside, in order: `header.slide-head` (`p.eyebrow`, `span.count`), `h2`
  (covers use `h1`), `div.slide-content`, `footer.slide-foot`. Sizes `--h1:68px --h2:50px --text:27px --small:15px
  --eyebrow:15px`; `.dense` and `.denser` shrink to 23px and 20px body. Body text never goes below 20px.
- **Tokens.** Colour only through `--paper --surface --ink --muted --line --accent --on-accent --tint --feature
  --on-feature --warning --warning-bg --inference --focus` and data colours `--data-1..5`; type through `--display
  --sans --mono`. `--accent` is for text and borders, `--feature` for filled surfaces: never assume they are equal
  (in a dark look the accent is often light while the fill stays deep).
- **Apply a look** with `<html data-look="NAME">` after linking `looks/presets.css`; add `data-theme="dark"` for the
  dark version. Dark tokens live inside `@media screen`, so print is always the light version. (The two layout
  galleries carry their own forest and maroon tokens under `data-deck-theme` so they open standalone.)
- **Build steps.** An element with `build-pending` is invisible but keeps its space; the deck swaps it to
  `build-shown` on each advance. Layouts never depend on script; print shows every step.
- **Motion hooks.** `motion.css` reads `.slide.is-current`, `[data-arrival=forward|back|instant]` and
  `[data-part="0".."6"]` for the arrival stagger. See `MOTION.md`, "Contract".

## Workflow

1. **Look.** Choose from the room, the audience and any brand (`LOOKS.md`, "How to pick"). For a brand colour, build a
   new look with the step-by-step recipe, then run `node looks/check_look.mjs looks/presets.css NAME` until it
   passes. The checker tests WCAG contrast, a washed-out-projector case and colour-blind separation of the data colours.
2. **Plan slides by the shape of their content**, not by habit: parallel blocks → columns; ordered moments with
   labels → timeline; a handed-over process → arrows; one claim to remember → accent or big bullets; levels on a
   foundation → pyramid; narrowing stages → funnel; 2–4 stated figures → big numbers; shares of a whole → circle stats;
   options × attributes → table. The two choosing tables are `LAYOUTS.md` §2 and `LAYOUTS-data.md` "Choosing a
   layout". Respect each layout's character limits; over the limit, split the slide or add `.dense` before cutting words.
3. **Rotate variants** (`LAYOUTS.md` §3): never the same layout and variant on consecutive slides, never the same
   layout three times running, no two full-surface fills back to back, accent panels alternate sides. Use emphasis
   variants (a key item, a recommended option) only when the content really has one.
4. **Numbers are grounded.** Every figure on a data slide is a value the source states, written as the source
   writes it (`LAYOUTS-data.md`, "Grounding rule"). Never round, convert or decorate numbers the content does not give.
5. **Motion last.** Link `motion.css` and follow `MOTION.md`: arrival parts 300 ms with a 50 ms stagger, builds
   200 ms, going back one 120 ms fade, input within 400 ms lands with no motion, entrances finish before each step,
   reduced motion keeps short fades only. Run the review checklist (§12).
6. **Verify by looking.** Open the deck at 1280x720, check that no slide scrolls and nothing leaves its box, step
   through every build, print to PDF (one page per slide, light), and look at screenshots of every slide in each
   look and mode you ship. The galleries are the reference for how each variant should look.

## Using it with other decks

- **Plain HTML deck:** link `looks/presets.css`, `layouts/layouts.css`, `layouts/data.css` (and `charts.js` for
  charts), then `motion/motion.css`; give `<html>` a `data-look`.
- **HyperFrames `/slideshow`:** the slideshow skill owns scenes, navigation, fragments and presenter mode. Use this
  skill for each slide's composition and look: put the slide markup inside the scene and map its fragments to build steps.
- **An app that renders decks from data** (Distill does): keep the model to content only. It chooses the content
  shape; the renderer picks the layout and variant by rotation and checks the limits.

## Sources and licences

- Layout compositions adapt ideas from zarazhangrui/beautiful-html-templates and frontend-slides (MIT) and layout
  names from Slidev and the Gamma/Pitch layout pickers. The CSS here is original.
- `motion/` distils github.com/emilkowalski/skills (MIT, Copyright (c) 2026 Emil Kowalski); its notice is kept in
  `MOTION.md` and `motion.css`.
- Navigation mechanics referenced in `MOTION.md` (wheel rest, build steps, back navigation) follow Marp CLI,
  reveal.js and Slidev (all MIT).
