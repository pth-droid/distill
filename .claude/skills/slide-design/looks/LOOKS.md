# Pick the look

A look is the deck's colour tokens (light and dark) and its three type stacks. Layout CSS reads only
the tokens, so you can change the look without touching a layout. This folder holds:

| File | What it is |
|---|---|
| `presets.css` | Seven ready looks, each with light and dark |
| `check_look.mjs` | The checker: contrast, data colours under colour-vision deficiency (CVD), and the token contract. Run it before any look is used |
| `swatches.html` | Opens from disk. Shows every look in light and dark, and can simulate a washed-out projector, deuteranopia, protanopia, tritanopia or a greyscale print |

Apply a look by loading `presets.css` (or pasting the look's two blocks into the deck's CSS) and setting
it on the root element: `<html data-look="slate">`. Add `data-theme="dark"` for dark mode. Dark tokens
sit inside `@media screen`, so a printed deck always uses the light version.

## The token contract

Every look defines all of these, in light and in dark.

| Token | Role |
|---|---|
| `--paper` | Around and behind slides (page, letterbox, overview grid) |
| `--surface` | The slide canvas |
| `--ink` | Body text. All running text uses this token |
| `--muted` | Secondary text: sources, captions, counters |
| `--line` | 2px hairlines and tile borders |
| `--accent` / `--on-accent` | Short text accents, links, ordinals, borders / text on an accent fill |
| `--tint` | Soft fill for a highlighted tile or a question slide. Carries ink and muted text |
| `--feature` / `--on-feature` | Large filled surfaces (cover, section dividers, filled tiles) / the text on them |
| `--warning` / `--warning-bg` | Status chip text and border / chip fill |
| `--inference` | Label colour that marks a claim as inferred rather than sourced |
| `--focus` | Keyboard focus ring |
| `--data-1` … `--data-5` | Categorical series, always in this order |
| `--display` / `--sans` / `--mono` | Titles, big numbers and quotes / body / chrome (eyebrows, counters, labels, code) |

## Choosing a look

Work through these in order. The first one that rules looks out matters most.

### 1. Room light and the screen

Light from the room adds to every pixel the projector draws. The screen's black becomes grey, and
every contrast ratio drops. With the lights on in a typical classroom the black can reach 15% of the
white. The checker's `lit room` column shows each pair under exactly that condition:

- forest light: ink on surface goes from 14.4:1 to 4.8:1, and muted text from 5.9:1 to 3.4:1.
- contrast light: ink keeps 5.2:1 and muted text 4.5:1. That is why that look exists.
- Most dark modes drop muted text to about 2.6–3.0:1 (contrast dark keeps 3.8:1). A dark slide is
  mostly raised black, so it turns murky grey.

| Situation | Use |
|---|---|
| Lit room, old or dim projector, daylight you cannot block, back rows far away | `contrast`, light |
| Normal meeting room or lecture hall with the lights dimmed | Any look, light |
| Dark room: auditorium, evening event, cinema screen | Any look, dark (a big white slide glares in the dark) |
| LED wall or large TV (true black, high brightness) | Either mode. Dark is easier on the eyes |
| Screen share, recording, livestream | Light. Video compression smears dark gradients and thin light text |
| Deck sent to read on people's own screens | Either mode. Let the viewer's theme decide |
| Printed handout | Light only (automatic). Tints may not print at all, so never put meaning in a tint alone |

If you are unsure about the room, pick light. A light look in a dark room is uncomfortable but still
readable. A dark look in a bright room can be unreadable.

### 2. Audience and tone

| Look | Light / dark | Use for | Avoid for | Type |
|---|---|---|---|---|
| `forest` | teal on warm white / mint on deep green | Default teaching and explainer decks; science, health, learning | Brand-led corporate decks | Sitka serif display, system sans, Cascadia Mono |
| `maroon` | maroon on beige / beige and brass on deep maroon | Humanities, history, law, ceremonies, award talks | Data-heavy technical reviews, bright rooms | Same as forest; the beige makes it warm |
| `navy` | navy on ivory / ivory and brass on navy | Corporate reviews, client pitches, board and investor updates | Playful workshops | Aptos if installed, else Segoe UI Variable / Helvetica |
| `contrast` | near-black on white, cobalt accent / white and yellow on black | Bright rooms, weak projectors, large halls, low-vision audiences | Brand showcases; it is deliberately plain | Segoe UI / system sans for display and body |
| `editorial` | ink and vermilion on cream / cream and coral on warm black | Essays, journalism, book and culture talks, keynotes built on quotes | Data-dense decks; `slate` shows charts more neutrally | Palatino Linotype / Iowan Old Style display, humanist sans |
| `slate` | petrol on cool white / sky on graphite | Engineering reviews, architecture, data, code walkthroughs | Emotional or ceremonial talks | Bahnschrift / DIN display, system sans, Cascadia Code |
| `workshop` | one vivid violet on quiet neutrals / same violet on near-black | Workshops, trainings, hackathons, kick-offs | Formal reporting; the violet is loud on purpose | Candara / Avenir Next display, Segoe UI body |

### 3. Brand colours

- If the brand has one dark primary colour that carries white text at 4.5:1 or better, build a look
  from it (next section). It becomes `--accent` and `--feature`.
- If the brand colour is light or bright (yellow, orange, lime, cyan), it cannot carry white text and
  cannot be used for text on white. Use it as `--feature` with dark `--on-feature` text, and use a
  darker shade of the same hue for `--accent`.
- If there is no real brand, or the brand only appears in the logo, pick a preset. Do not tint a
  whole deck to match a logo.

### 4. How much colour the content needs

- **Text and quotes**: `editorial`, `maroon` or `forest`. Colour is limited to accents and statement
  slides.
- **Charts with three or more series**: `slate` or `contrast`. Their data colours are the deepest and
  the most widely separated. Label series directly. Do not rely on a colour legend.
- **Diagrams with their own colour coding**: keep the look quiet (`forest`, `slate`, `navy`) and draw
  the diagram with `--data-n`. Do not mix in extra hues.
- **More than five categories**: no palette survives that. Group the categories, use small
  multiples, or show the extras in `--muted` grey with labels.

### 5. Presenting, reading, printing

The tokens are the same in all three cases. What changes is how much margin you need:

- **Presenting**: aim above the AA minimum (see the rules). Body text needs headroom for the room.
- **Reading**: AA is enough, and dark mode is fine.
- **Printing**: light mode is forced. Tints and `--paper` usually print as white, data colours stay
  at 3:1 or better, and greyscale printers remove hue. Use the swatches' greyscale view to see which
  series need direct labels.

## Building a new look from one or two brand colours

Write the new look as two blocks in the same form as `presets.css`, then run the checker. In OKLCH,
L is lightness from 0 to 1, C is chroma (colourfulness) and h is the hue angle. The steps work in
OKLCH because changing L there keeps the hue intact. The checker reads hex, `rgb()`, `hsl()`,
`oklch()`, `oklab()`, `var()` and `color-mix(in srgb | srgb-linear | oklab, ...)`.

1. **Measure the brand colour** against white with the checker (or any WCAG contrast tool).
   - 4.5:1 or more: it can be `--accent` and `--feature` as it is, with `--on-accent` and
     `--on-feature` set to the surface or white.
   - Under 4.5:1: keep its hue and lower its lightness until it passes. That shade is `--accent`
     (`oklch(0.45 C h)` usually works). The original colour can still be `--feature` if dark text
     reads on it: set `--on-feature` to the ink colour and check it reaches 4.5:1.
2. **Make the neutrals from the brand hue at very low chroma.** Brand-tinted greys feel related
   without looking coloured.
   - `--surface`: `oklch(0.985 0.005 h)`, or white.
   - `--paper`: `oklch(0.94 0.012 h)`. It sits behind the slide, so make it slightly darker than the surface.
   - `--ink`: `oklch(0.22 0.025 h)`.
   - `--muted`: `oklch(0.45 0.025 h)`. Check it on both surface and tint.
   - `--line`: `oklch(0.88 0.012 h)`.
   - `--tint`: `color-mix(in oklab, var(--accent) 9%, var(--surface))`. Ink and muted text must still
     pass on it.
3. **Keep text in the ink tokens.** Paragraphs, bullets and table cells use `--ink` or `--muted`.
   `--accent` is for a few words at a time: eyebrows, ordinals, links and key terms. Brand colour on
   long text is the most common mistake.
4. **A second brand colour** becomes `--data-1` or `--data-2`, or the focus ring. It must not become
   `--warning`. If it is bright, darken it to 3:1 against the surface before you use it as data.
5. **Status and labels.** `--warning` is an amber-brown family on a pale amber `--warning-bg`. If the
   brand itself is orange or amber, shift the warning towards red-brown so a chip never reads as an
   accent. `--inference` is violet (`#5b3fa8` light, `#c7b1ff` dark) unless the accent is violet; in
   that case use teal, as `workshop` does.
6. **Data colours.** Start from a tested set and order: teal, orange, blue, ochre and violet (`forest`),
   or blue, orange, teal, ochre and violet (`slate`). Move the hue nearest the brand into `--data-1`,
   then let the checker judge the order. Set each colour's lightness so it reaches at least 3:1
   against the surface, and keep chroma high. Keep teal and pink/magenta apart: deuteranopes see them
   as the same colour. If a pair merges, swap the order before you change a hue.
7. **Dark mode is designed, not inverted.**
   - `--paper` and `--surface` are very dark versions of the brand hue (L about 0.14 and 0.19), with
     the surface lighter than the paper.
   - `--ink` is at L about 0.93, and `--muted` at about 0.78.
   - `--accent` is a pale version of the brand hue (L about 0.80). For a dark navy or maroon brand, a
     warm brass can be the accent instead (`navy`, `maroon`).
   - `--feature` is either a mid-dark brand fill with light text (`maroon`, `editorial`) or a pale
     fill with dark text (`forest`). For dark rooms, prefer the mid-dark fill, because a pale
     full-slide fill glares.
   - Raise each data colour's lightness until it reaches 3:1 on the dark surface, then check CVD
     separation again. It changes.
8. **Choose the type stacks** (see Type pairing below).
9. **Check** with `node check_look.mjs mylooks.css mylook`, and fix every FAIL. Add the look to
   `presets.css` and open `swatches.html?looks=mylook` to preview it. Look at it under the washed-out
   and deuteranopia views.

## The rules

The checker tests every rule marked [checked].

1. **Text contrast is WCAG AA, 4.5:1 or more** [checked]. The checked pairs are: ink on surface,
   paper and tint; muted on surface and tint; accent on surface and tint; on-accent on accent;
   on-feature on feature; warning on warning-bg and on surface; inference on surface. Large display
   text needs only 3:1 under WCAG, but these tokens also set small text, so they are held to 4.5:1.
2. **Focus rings and other non-text marks need 3:1** against what is next to them [checked for the
   focus ring on the surface]. A focus ring drawn on a `--feature` slide needs its own check.
3. **Projector headroom.** Body text should reach 7:1 or more (WCAG AAA) and muted text 5.5:1 or more
   [checked; a shortfall is a warning]. In a lit room, ratios near 15:1 fall to about 5:1 and pairs
   that only just pass AA fall to about 3:1 (the `lit room` column). Only a pair that starts high stays
   readable.
4. **At most two surface colours on a slide**: the surface plus one fill, either `--feature` or
   `--tint`. Chips, data marks and code blocks do not count. A third fill makes the hierarchy unclear,
   and on a projector it looks like a rendering fault. The swatch token sheet breaks this rule on
   purpose, to show every fill at once.
5. **`--feature` must carry `--on-feature` text at 4.5:1 or more** [checked]. Cover and divider text
   is often small (eyebrows, dates), so 3:1 is not enough.
6. **Status colours are never data series** [checked: an identical colour fails, and one closer than
   ΔE 6 warns]. A chart series in warning amber reads as an alert. `--inference` is a label, not a
   series either.
7. **Data colours stay in a fixed order and reach 3:1 or more against the surface** [checked]. The 3:1
   comes from WCAG 1.4.11, non-text contrast. `--data-1` always means the first series, so colour
   stays consistent across slides.
8. **Adjacent data colours stay apart under CVD** [checked]. The checker simulates deuteranopia,
   protanopia and tritanopia (Machado 2009, full severity), then measures the distance between each
   neighbouring pair as OKLab ΔE × 100. 8 or more passes, 6–8 warns, under 6 fails. With normal
   vision, neighbours need 15 or more. Five colours cannot all stay apart from one another, so the
   checker prints a `note` for non-adjacent pairs that merge. When both are on one chart, label the
   lines directly or separate them by position.
9. **Never use colour alone for meaning.** Add a label, a position, a shape or a pattern as well. This
   matters most in greyscale print and for the 1 in 12 men with a colour-vision deficiency.
10. **Dark tokens sit inside `@media screen`** [checked], so print always uses light.
11. **Colours are opaque** [checked]. A translucent token has no fixed contrast. Mix colours with
    `color-mix()` instead.
12. **Fonts are installed, never downloaded** [checked: `@import` and `@font-face url()` fail, and a
    stack without a generic family warns].

## Type pairing

Each look has three roles. `--display` sets titles, big numbers and quotes. `--sans` sets body text.
`--mono` sets chrome and code. Pairing guidelines:

- **Contrast in structure, not in mood.** A serif display with a neutral sans works, and so does one
  sans family used at two weights. Two expressive faces compete with each other.
- **Use at most three families, mono included.**
- **Look for open shapes and a large x-height.** A projector softens type, and thin hairline serifs
  break up first. That is why `contrast` uses a sans for its display.
- **Check the language.** If one glyph is missing, the browser takes it from a fallback font, and the
  word looks patched. These faces cover Vietnamese: Sitka, Cambria, Palatino Linotype, Segoe UI,
  Bahnschrift, Candara, Verdana and Cascadia. Georgia, Trebuchet MS and Book Antiqua miss some
  Vietnamese glyphs, so put them late in a stack or leave them out.
- **Use local fonts only.** Put a locally installed family first and finish with system fonts and a
  generic family, so the deck still works on the presenting laptop.
- **Check weights.** Layouts use 600 for headings. A family without a 600 weight renders its bold
  (700), which is fine. A family without any bold is synthesised and looks smeared.

| Look | Display | Body | Mono | Why |
|---|---|---|---|---|
| forest, maroon | Sitka Heading → Cambria → Iowan → Palatino | system-ui | Cascadia Mono | Sitka was drawn for reading on screen at display sizes; the serif gives a lecture voice |
| navy | Aptos Display → Segoe UI Variable → Helvetica | Aptos → Segoe UI | Cascadia Mono | The neutral grotesque business audiences expect; matches Office decks |
| contrast | Segoe UI Variable Display | Segoe UI | Cascadia Mono | Open, large x-height sans; no thin strokes to lose |
| editorial | Iowan Old Style → Palatino Linotype | Seravek → Gill Sans Nova → Segoe UI | SF Mono → Cascadia | A book serif for a magazine voice, with a humanist sans for body |
| slate | Bahnschrift → DIN Alternate | system-ui | Cascadia Code | DIN reads as engineering labels; Cascadia Code for code |
| workshop | Avenir Next → Candara | Avenir Next → Segoe UI | Cascadia Code | Friendly and rounded without looking childish |

## Running the checker

```
node check_look.mjs presets.css            # every look, light and dark
node check_look.mjs presets.css slate      # one look
node check_look.mjs presets.css --brief    # only the rows that warn or fail
node check_look.mjs mylooks.css --strict   # warnings fail too
```

The checker needs Node 18 or later and has no dependencies. Run it from this folder, or give it the
path to `check_look.mjs`. For each look and mode it prints:

- the text pairs, with ratio, minimum, projector target and lit-room ratio
- each data colour's contrast against the surface
- the four neighbouring data pairs under normal vision, deuteranopia, protanopia and tritanopia
- notes on non-adjacent pairs that merge

A summary follows. The exit status is 0 when everything passes (warnings allowed), 1 when a check
fails, and 2 for bad input.

Current presets: all 14 look/mode combinations pass. Two warnings remain, both in looks inherited
from the Distill app, whose colours were not changed:

- forest light: muted on tint is 5.1:1, below the 5.5 projector target.
- maroon dark: data-2 / data-3 reach only ΔE 6.1 under tritanopia.

## Sources

- **WCAG 2.2** (W3C, 2023): contrast minimum 1.4.3, contrast enhanced 1.4.6, non-text contrast
  1.4.11 and focus appearance 2.4.13. The relative-luminance and contrast-ratio formulas come from
  here.
- **G. M. Machado, M. M. Oliveira and L. A. F. Fernandes**, "A Physiologically-based Model for
  Simulation of Color Vision Deficiency", *IEEE TVCG* 15(6), 2009. The severity-1.0 matrices are
  used in the checker and in the swatch filters, applied in linear RGB. The model is weakest for
  tritanopia; Brettel, Viénot and Mollon (1997) is the reference there.
- **Björn Ottosson**, "A perceptual color space for image processing" (OKLab), 2020. Used for all
  colour distances and the OKLCH recipes.
- **M. Okabe and K. Ito**, *Color Universal Design* (2008). Source of the advice to separate series
  by lightness as well as hue, and to never rely on colour alone.
- **forest and maroon** come unchanged from the Distill app's lecture deck
  (`distill/reader_assets/lecture.css`). Its editorial slide system draws on the frontend-slides
  principles (MIT).
- The lit-room model (black raised to 15% of white) is a planning assumption, not a measurement.
  Measure the actual room if it matters.
