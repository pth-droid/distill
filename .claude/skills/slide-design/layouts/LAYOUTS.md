# Slide layouts

24 named layouts, each with 4 variants, for a fixed 1280x720 slide. Every layout has one markup; the
`variant-N` class alone changes composition or emphasis, so a deck can rotate variants without touching
content. All layouts work text-only; the five accent layouts also take an image.

Files in this folder (this document covers the first three):

| File | What it is |
|---|---|
| `layouts.css` | All 24 layouts x 4 variants. No colour values: colour comes from the look tokens. |
| `gallery.html` | Every layout in all 4 variants (accent layouts also in statement and image form), realistic Vietnamese and English text, toggles for forest/maroon, light/dark and build steps. Links `layouts.css` next to it; no network resources. |
| `LAYOUTS.md` | This file. |
| `data.css`, `LAYOUTS-data.md`, `gallery-data.html`, `charts.js` | Charts, pyramids, images: a separate library with the same contract. |

## 1. Contract

```html
<section class="slide layout-NAME variant-N">           <!-- add .dense or .denser to shrink -->
  <header class="slide-head"><p class="eyebrow">LABEL</p><span class="count">03 / 18</span></header>
  <h2>Title</h2>                                         <!-- covers use <h1> -->
  <div class="slide-content"> ... layout markup ... </div>
  <footer class="slide-foot"><span>source</span><span>deck name</span></footer>
</section>
```

- Canvas: exactly 1280x720, padding 44px 72px 34px, `overflow:hidden`. The deck scales it; never resize it.
- Sizes: `--h1:68px --h2:50px --text:27px --small:15px --eyebrow:15px`, plus `--label:18px` for mono labels inside content.
  `.dense` sets `--h2:42px --text:23px`; `.denser` sets `--h2:36px --text:20px`. Every reduced body size is
  floored at 20px (`max(20px, ...)`), so body text never drops below 20px in any mode.
- Type: `--display` serif 600 with negative tracking for titles, figures and numerals; `--mono` uppercase,
  tracked, for eyebrows, ordinals, dates and labels; `--sans` for body. Font tokens default on `:where(:root)`,
  so a look can override them.
- Colour: only `--paper --surface --ink --muted --line --accent --on-accent --tint --feature --on-feature --focus`.
  Slides sit on `--surface` (title v2 uses `--paper`). In maroon dark `--accent` is light sand for text and
  `--feature` is filled maroon: the CSS never assumes they are equal.
- Context tokens: components draw with `--c-ink --c-accent --c-muted --c-rule --c-bg --c-on-accent`. Filled
  and tinted regions redefine them, so ordinals, rules and labels inside a filled tile turn `--on-feature`
  automatically. Use them in any custom addition.
- Treatments: one table at the end of `layouts.css` assigns outlined (2px `--accent` border on `--surface`),
  tinted (`--tint`) or filled (`--feature` / `--on-feature`). Utility classes `.is-filled`, `.is-tinted`,
  `.is-outlined` do the same for one-off elements. A slide carries at most two surface colours: its own plus
  one fill (tint or feature).
- Flat: 2px hairlines, radius 6–10px, no shadows, no decorative gradients (the image placeholder hatch is
  the only pattern).
- Build steps: give an element `class="build-pending"` to hide it (opacity 0, space kept); the deck swaps
  it to `build-shown` on each click. No layout reads JS and nothing moves on reveal (checked). Print shows
  every step.
- Current item: mark one item with `aria-current="step"` (timelines, arrows) or `aria-current="true"`
  (section parts). Variants that emphasise "now" use it; without it they show all items equally.
- Print: `@page` is 1280x720 and each `.slide` breaks to its own page. Define dark tokens inside
  `@media screen` (as `gallery.html` does) so dark never prints.
- Looks: `gallery.html` switches looks with `data-deck-theme="maroon"` and `data-theme="dark"` on `<html>`,
  the same attributes the house deck and `data.css` use.

## 2. Choosing a layout

Pick the layout from the shape of the content, then the variant from the rotation rules (section 3).

| Content | Layout |
|---|---|
| 2 / 3 / 4 parallel blocks of prose | `two-col` / `three-col` / `four-col` |
| 2 or 3 named groups or options, each with a heading | `two-col-head` / `three-col-head` |
| Before and after, A against B | `two-col-head` v3 (versus) or `two-col` v2 |
| 3–6 short points under one title | `bullets` |
| 2–4 statements the room must remember | `big-bullets` |
| One number, claim or picture plus its explanation | `accent-left` / `accent-right` (bold), `accent-*-fit` (calmer), `accent-top` (figure as a banner) |
| 3–5 self-contained notes (title + sentence) | `text-boxes` |
| Ordered events with dates, read left to right | `timeline` |
| Timestamps, a schedule, a log, longer titles | `timeline-v` |
| A process with direction, each step handing over | `arrows` |
| 3–4 ideas that each deserve a symbol | `icons` |
| 4–8 one-liners: a kit list, rules, features | `small-icons` |
| Opening slide | `title` |
| Start of a part of the talk | `section` |
| A passage to read aloud | `quote` |
| Questions shown first, answers on click | `toggles` |
| A procedure whose steps have sub-steps | `nested` |
| Closing or hand-off with 1–3 actions | `buttons` |

Over the limit? Split the slide, or add `.dense` (about 20% more room) before cutting words.

## 3. Rotation: never the same frame twice in a row

Each variant has a frame weight, shown under every slide in `gallery.html`:
**open** (type and hairlines only), **tinted** (a `--tint` field), **outlined** (2px tiles),
**filled** (a `--feature` block), **paper** (the `--paper` canvas), **bleed** (a panel to the slide edge).

1. Never repeat the same layout and variant on consecutive slides; avoid the same layout three times running.
2. Never put two slides of the same weight next to each other when the layout is also the same; never more
   than two filled or bleed slides in a row of any layout.
3. Full-surface fills (`title` v1, `section` v1 and v3, `quote` v2, `buttons` v2) never sit back to back;
   follow one with an open slide.
4. Accent slides alternate side (left, then right, then top) and alternate bleed with fit.
5. In a run of column slides, cycle variants 1 → 3 → 2 → 4: in the column family v1 is always ruled,
   v2 enclosed tiles, v3 divided, v4 an emphasis, so the cycle alternates open and enclosed frames.
6. Emphasis variants need matching content; use them only when it is true:
   `two-col` v4 and `three-col` v4 (first column is the claim), `three-col-head` v3 (middle option is the
   recommendation), `big-bullets` v4 (first item is the takeaway), `nested` v4 (step one is the focus),
   `section` v4 (needs `ol.parts`), `title` v3 (needs `dl.meta`), `timeline` v3/v4 and `arrows` v3
   (meaningful with `aria-current`).

A workable default for a 15-slide lecture: title v1 → bullets v1 → accent-left v1 → three-col v3 →
section v2 → timeline v1 → text-boxes v1 → quote v1 → arrows v1 → accent-right-fit v3 → two-col-head v3 →
big-bullets v2 → section v4 → toggles v1 → buttons v3.

## 4. Shared parts

| Part | Markup | Notes |
|---|---|---|
| Dash list | a plain `<ul>` (no class) inside content | accent dash marker |
| Lede | `<p class="lede">` | display serif at 1.1–1.2x body |
| Label | `<p class="label">` | mono, uppercase, accent |
| Glyph | `<span class="glyph" aria-hidden="true"><svg viewBox="0 0 24 24">…</svg></span>` or `<span class="glyph">A1</span>` | inline SVG drawn with `stroke`, `fill:none`, 2px, `currentColor`; or 1–3 mono characters. No icon fonts, no downloads. |
| Image | `<img src alt>` as the only child of `.accent` | covers the panel (`object-fit:cover`) |
| Image placeholder | `<div class="placeholder"><span>Ảnh · 4:5</span></div>` | hatched tint box for drafts |

Character limits below count visible characters including spaces. They were verified with every field
filled to the limit at the maximum item count, a two-line title, in all four looks (and at the minimum
count). Defaults: **eyebrow ≤ 40** (one line; longer is cut with an ellipsis), **footer spans ≤ 40**,
**h2 ≤ 60** (two lines) unless a layout says otherwise.

---

## Basic

### Two columns — `.layout-two-col`
Two parallel blocks of body text with no column headings.
Limits: exactly 2 columns; each holds one `<p>` ≤ 200 chars or a `<ul>` of ≤ 4 items ≤ 60.
```html
<div class="cols">
  <div class="col"><p>…</p></div>
  <div class="col"><ul><li>…</li><li>…</li></ul></div>
</div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Ruled | open | accent rule and mono ordinal over each column, centred vertically |
| 2 | Panels | filled | first column a filled panel, second outlined, both full height |
| 3 | Divided | open | big serif numerals 01/02, a vertical hairline between |
| 4 | Lede | open | 5:6 split; first column set as a serif lede with a 6px accent bar (it is the claim) |

Build steps: each `.col`.

### Two columns with heading — `.layout-two-col-head`
Two named groups compared side by side.
Limits: 2 columns; `h3` ≤ 32; body `<ul>` ≤ 4 × 56 or `<p>` ≤ 200.
```html
<div class="cols">
  <div class="col"><h3>Trước: phân loại bằng mắt</h3><ul><li>…</li></ul></div>
  <div class="col"><h3>Sau: tỷ trọng và đèn UV</h3><ul><li>…</li></ul></div>
</div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Ruled | open | ordinal, heading and list under an accent rule |
| 2 | Heading strips | filled | outlined boxes, each heading on a filled strip |
| 3 | Versus | filled | filled box against outlined box, a mono "vs" disc between (A against B) |
| 4 | Big heads | open | headings at 1.5x in accent, columns split by a hairline |

Build steps: each `.col` (or each `li` for a point-by-point comparison).

### Three columns — `.layout-three-col`
Three parallel points of short prose.
Limits: 3 columns; one `<p>` ≤ 140 each.
```html
<div class="cols"><div class="col"><p>…</p></div><div class="col"><p>…</p></div><div class="col"><p>…</p></div></div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Ruled | open | accent rules and ordinals |
| 2 | Tiles | filled | first tile filled, the others outlined |
| 3 | Divided | open | serif numerals, hairlines between columns |
| 4 | Lead column | tinted | first column wider, on tint, set as a lede; the other two ruled |

Build steps: each `.col`.

### Three columns with heading — `.layout-three-col-head`
Three named options, methods or categories.
Limits: 3 columns; `h3` ≤ 28; `<p>` ≤ 120.
```html
<div class="cols"><div class="col"><h3>Pour-over</h3><p>…</p></div> … ×3 </div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Ruled | open | ordinal, heading, text under accent rules |
| 2 | Tinted cards | tinted | full-height cards, ordinal on top, heading and text on a shared baseline low in the card (subgrid) |
| 3 | Feature middle | filled | middle card filled and taller, sides outlined (the recommended option) |
| 4 | Big heads | open | headings at 1.3x in accent, hairline dividers |

Build steps: each `.col`.

### Four columns — `.layout-four-col`
Four short parallel items; the heading is optional.
Limits: 4 columns; `h3` ≤ 20 (optional); `<p>` ≤ 90.
```html
<div class="cols"><div class="col"><h3>Sấy khô</h3><p>…</p></div> … ×4 </div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Ruled | open | accent rules and ordinals |
| 2 | Alternating tiles | filled | filled and outlined tiles in turn |
| 3 | Divided | open | serif numerals, hairlines |
| 4 | Band | filled | one filled band holding all four, split by on-feature hairlines |

Build steps: each `.col`.

### Title with bullets — `.layout-bullets`
Limits: 3–6 items, each ≤ 64; `ul` or `ol` with class `bullets`.
```html
<ul class="bullets"><li>…</li><li class="build-pending">…</li></ul>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Rows | open | hairline rows with mono ordinals; up to 4 items set 8% larger |
| 2 | Side title | open | the h2 moves to a left column (5/12), points on the right behind an accent rule |
| 3 | Panel | tinted | one tinted panel, square markers, two columns from 4 items |
| 4 | Cells | open | ruled cells with ordinals, 3 across (2 across for exactly 4) |

Build steps: each `li` after the first.

### Large bullet list — `.layout-big-bullets`
Limits: 2–4 items, each ≤ 56; `ol.big-list`. Two items set larger automatically.
```html
<ol class="big-list"><li>…</li><li class="build-pending">…</li></ol>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Stacked | open | big serif rows with mono ordinals |
| 2 | Numerals | open | grid (2 across, 3 for three items) under large serif numerals |
| 3 | Bands | tinted | full-width bands, tint on odd rows, ordinal at the right |
| 4 | Lead | filled | first item filled and largest, the rest in columns beneath (item 1 is the takeaway) |

Build steps: each `li` after the first.

---

## Accent layouts

All five share the markup. The accent holds either the **text form** or the **image form**; the body holds a
lede and/or a dash list.

Limits (all five): **h2 ≤ 40**. Accent text form, choose one:
`.accent-label` ≤ 24 + `.accent-figure` ≤ 5 (e.g. `62%`, `29M`, `80+`, `2026`) + `.accent-caption` ≤ 64, or
`.accent-label` ≤ 24 + `.accent-statement` ≤ 56. Body: `.lede` ≤ 110 (≤ 100 on accent-top) and a `<ul>` of
≤ 3 items ≤ 56 (≤ 60 on accent-top, where they become columns).

```html
<!-- text form: figure -->
<div class="accent">
  <p class="accent-label">Năm 2024</p>
  <div><p class="accent-figure">62%</p><p class="accent-caption">nông hộ đã thử ít nhất một mẻ honey</p></div>
</div>
<!-- text form: statement -->
<div class="accent"><p class="accent-label">Nguyên tắc</p><p class="accent-statement">Nước tốt là một nửa của tách cà phê ngon</p></div>
<!-- image form -->
<figure class="accent"><img src="…" alt="…"></figure>     <!-- or <div class="placeholder"><span>Ảnh · 4:5</span></div> -->

<div class="body">
  <p class="lede">…</p>
  <ul><li>…</li><li>…</li><li>…</li></ul>
</div>
```
In `accent-left/right` and the fit layouts, wrap figure + caption in one `<div>` (as above) so the label sits
at the top and the figure at the foot. In `accent-top` put label, figure and caption directly in `.accent`
(no wrapper): the band lays them out on its own grid.

Body lists by variant (all accent layouts except accent-top): v1/v3 dashes, v2 hairline rows, v4 numbered rows.
Build steps: each body `li`; the accent never builds.

### Accent left — `.layout-accent-left` · Accent right — `.layout-accent-right`
A full-bleed panel down one side; the bar, title, body and foot share the other side. Mirror images:
alternate them.
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Panel | filled · bleed | 456px filled panel; label at top, figure at the foot |
| 2 | Narrow band | filled · bleed | 300px band, smaller figure; widest body (use for the longest body text) |
| 3 | Wide tint | tinted · bleed | 560px tinted half, figure in accent, centred |
| 4 | Framed | filled · bleed | hairline mat inset 26px, content centred; an image sits matted inside it |

### Accent top — `.layout-accent-top`
A full-bleed band across the top; the bar sits on it. The body list lays out as columns with accent rules.
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Masthead | filled · bleed | 236px band, figure left with label and caption beside it |
| 2 | Title on band | filled · bleed | 318px band carrying the h2; figure (or image) in the right third |
| 3 | Tint strip | tinted · bleed | 212px tinted band, figure or statement in accent |
| 4 | Centred | filled · bleed | 272px band, everything centred |

The image form keeps the bar on a filled strip and shows the picture below it (v2: in the right third),
so header text never sits on a photograph.

### Accent left (fit) — `.layout-accent-left-fit` · Accent right (fit) — `.layout-accent-right-fit`
The panel is a rounded card inside the margins; calmer than the bleed layouts. Mirror images.
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Card | filled | 42% card beside the title and body |
| 2 | Tall card | filled | 32% card from the top bar to the foot line; bar and foot move to the other column |
| 3 | Tinted card | tinted | 46% tinted card, content centred, figure in accent |
| 4 | Outlined card | outlined | 38% card with a 2px accent border, figure in accent |

---

## Collections and sequences

### Text boxes — `.layout-text-boxes`
Limits: 3–5 boxes; `h3` ≤ 22; `<p>` ≤ 64. Three sit in one row, four in 2×2, five as 3 + 2.
```html
<ul class="boxes"><li><h3>Hương khô</h3><p>…</p></li> … </ul>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Tinted grid | tinted | all boxes tinted, ordinal, title, text |
| 2 | Bento | filled | first box large and filled, spanning two rows; the rest outlined beside it |
| 3 | Anchored low | outlined | outlined boxes, ordinal at top, title and text on the floor |
| 4 | Alternating | filled | filled and outlined in turn, larger titles |

Build steps: each `li`.

### Timeline (horizontal) — `.layout-timeline`
Limits: 3–5 items; `time` ≤ 9 (`1857`, `Q3 2024`, `Th3/2025`); `h3` ≤ 24; `<p>` ≤ 64 (optional).
```html
<ol class="timeline">
  <li><time>1857</time><h3>Cây giống đầu tiên</h3><p>…</p></li>
  <li aria-current="step"><time>2000</time><h3>…</h3><p>…</p></li>
</ol>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Rail | open | dates above a rail, dots on it (current dot filled), text below |
| 2 | Zigzag | open | entries alternate above and below a centre rail; each entry is twice as wide |
| 3 | Tiles | outlined | one outlined tile per period, date in serif; the current tile filled |
| 4 | Progress | open | big serif dates over a segmented bar; segments up to `aria-current` in accent, later ones grey with muted dates |

Build steps: each `li` after the first.

### Timeline (vertical) — `.layout-timeline-v`
Same markup as the horizontal timeline, read top to bottom.
Limits: 3–5 items; `time` ≤ 12; `h3` ≤ 32; `<p>` ≤ 50 (optional).
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Rail | open | right-aligned mono times, a vertical rail with dots, text on the right |
| 2 | Ledger | open | serif times in a 240px column, hairline rows; the current row tinted |
| 3 | Centre spine | open | spine down the middle, entries alternate left and right and overlap in height |
| 4 | Date band | filled | times stacked in one filled column; current row's title in accent with a tick under its time |

Build steps: each `li` after the first.

### Arrows (chevron process) — `.layout-arrows`
Limits: 3–5 steps; `h3` ≤ 18; `<p>` ≤ 60.
```html
<ol class="arrows"><li><h3>Thu hái</h3><p>…</p></li><li aria-current="step"><h3>…</h3><p>…</p></li> … </ol>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Chevron band | filled | interlocking filled chevrons hold ordinal and title; detail below each |
| 2 | Down arrows | filled | a vertical run of down-pointing chevron badges with the ordinal; title and detail in columns beside |
| 3 | Outlined chevrons | outlined | full-height 2px outlined chevrons with all text inside; the `aria-current` step filled |
| 4 | Line arrows | open | serif numerals joined by drawn hairline arrows, title under an accent rule |

Build steps: each `li` after the first. Chevrons are `clip-path` shapes; the outline in v3 is two clipped
layers behind the text.

### Icons with text — `.layout-icons`
Limits: 3–4 items; `h3` ≤ 26; `<p>` ≤ 90; one `.glyph` each.
```html
<ul class="icons"><li><span class="glyph" aria-hidden="true"><svg viewBox="0 0 24 24">…</svg></span><h3>Ánh sáng</h3><p>…</p></li> … </ul>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Columns | open | 72px outlined discs, text left-aligned under them |
| 2 | Rows | open | 64px filled square badges with text beside; 2×2 (three items: one column) |
| 3 | Tinted tiles | tinted | a tinted tile per item, glyph on a surface disc |
| 4 | Connected | open | filled discs strung on one hairline, text centred |

Build steps: each `li`.

### Small icons with text — `.layout-small-icons`
Limits: 4–8 items; `<p>` ≤ 60 (may open with `<strong>`); one `.glyph` each.
```html
<ul class="small-icons"><li><span class="glyph" aria-hidden="true"><svg …/></span><p>Cân điện tử chính xác tới 0,1 g</p></li> … </ul>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Two-column list | open | 40px outlined discs, hairline rows, read down each column |
| 2 | Cells | tinted | tinted cells, glyph above text, 4 across (3 across for 5–6 items) |
| 3 | Checklist | open | one column, small filled square badges, hairline rows |
| 4 | Panel | filled | the whole list on one filled panel, two columns |

Build steps: each `li`.

---

## Statement layouts

### Title (cover) — `.layout-title`
Uses `<h1>`. Limits: `h1` ≤ 48; `.lead` ≤ 120; `dl.meta` 1–3 pairs, `dt` ≤ 14, `dd` ≤ 30.
```html
<h1>Sơ chế quyết định hương vị</h1>
<div class="slide-content">
  <p class="lead">…</p>
  <dl class="meta"><div><dt>Giảng viên</dt><dd>Nguyễn Thị Hồng Nhung</dd></div> … </dl>
</div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Filled | filled | filled canvas, large title low, lead, meta row over a rule |
| 2 | Paper | paper | `--paper` canvas, the largest title under the bar ruled off in accent, meta in three columns at the foot |
| 3 | Split | filled · bleed | `dl.meta` becomes a 480px filled panel on the left; title and lead right (without `.meta` it falls back to one column) |
| 4 | Centred | tinted | tint canvas, centred title between two accent rules, meta in one row |

Build steps: none.

### Section divider — `.layout-section`
Limits: h2 ≤ 40; `.part-num` ≤ 3 chars; `.lead` ≤ 110 (optional); `ol.parts` 3–6 items ≤ 28 (optional; v4 needs it).
```html
<h2>Sơ chế sau thu hoạch</h2>
<div class="slide-content">
  <p class="part-num">02</p>
  <p class="lead">…</p>
  <ol class="parts"><li>Thu hái và phân loại</li><li aria-current="true">Sơ chế sau thu hoạch</li> … </ol>
</div>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Filled numeral | filled | numeral, title and lead stacked low on a filled canvas; parts as a mono index row, current underlined |
| 2 | Side numeral | open | huge accent numeral in a ruled left column; title, lead and parts beside it |
| 3 | Band | filled · bleed | a 384px filled band with the title and a 245px numeral; lead and parts below |
| 4 | Agenda | open | every part as a serif row, the current one filled; small numeral and title on the left |

The numeral and parts are reordered with CSS (`display:contents` + grid/`order`); keep the markup order above.
Build steps: none.

### Quote / statement — `.layout-quote`
The h2 is the context ("why we cup blind"), set small and muted.
Limits: h2 ≤ 40; quote ≤ 160 (one `<p>`, optional `<mark>` on one phrase); `.who` ≤ 30; `.role` ≤ 50.
Omit `figcaption` for a plain statement.
```html
<figure class="quote">
  <blockquote><p>Khi không biết hạt đến từ đâu, ta buộc phải <mark>nếm thứ đang có trong tách</mark> …</p></blockquote>
  <figcaption><span class="who">Trần Minh Quân</span><span class="role">Q-grader, Lâm Đồng · 2025</span></figcaption>
</figure>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Classic | open | large accent quotation mark, passage at 1.6x, attribution on a rule |
| 2 | Filled | filled | filled canvas, centred passage, short rule over the attribution; `mark` inverts |
| 3 | Side attribution | open | speaker large on the left, aligned to the foot of the passage; passage behind a 6px accent bar |
| 4 | Statement | open | passage at poster size (2x), the marked phrase on tint |

Build steps: none (a quote is read whole).

---

## Progressive disclosure

### Toggles — `.layout-toggles`
Headings show first; each answer is a build step. In v1/v2 a mark reads "+" while the answer waits and
"−" once it shows (CSS `:has()`; no JS). In v2 a card turns from outlined to tinted when revealed.
Limits: 3–4 items; `h3` ≤ 40; answer `<p>` ≤ 80.
```html
<ul class="toggles">
  <li><h3>Decaf có hoàn toàn không có caffeine?</h3><p class="build-pending">Không. …</p></li> …
</ul>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Accordion | open | hairline rows, mark at the right, answer under the question |
| 2 | Cards | tinted | 2×2 cards (three items: 3 across), answer under a hairline |
| 3 | Q and A | open | table rows: Q1 label, question, answer side by side |
| 4 | Columns | open | one column per question under a serif numeral, answer under an accent rule |

Build steps: every answer `p`.

### Nested steps — `.layout-nested`
Limits: 2–4 steps; `h3` ≤ 28; ≤ 3 sub-steps per step and ≤ 8 in total; each sub-step ≤ 40.
Sub-steps number themselves 1.1, 1.2, …
```html
<ol class="nested">
  <li><h3>Đặt mốc ban đầu</h3><ol><li>…</li><li>…</li></ol></li>
  <li class="build-pending"><h3>Pha thử và đo</h3><ol><li>…</li></ol></li>
</ol>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Columns | open | a ruled column per step, sub-steps behind a rail |
| 2 | Rows | open | hairline rows: serif numeral, title, sub-steps |
| 3 | Tree | open | numbered nodes, sub-steps branching off a trunk with elbows, two columns |
| 4 | Focus first | filled | step one filled and open on the left; later steps listed right with sub-steps inline |

Build steps: each step `li` after the first; for finer control, each sub-step `li` instead.

---

## Calls to action

### Content with buttons — `.layout-buttons`
Limits: `.lede` ≤ 140; 1–3 actions; button label ≤ 24; `.hint` ≤ 40 (where to find it: a short URL,
a code, a duration). Mark the main action `primary`.
```html
<p class="lede">…</p>
<ul class="actions">
  <li><a class="btn primary" href="…">Mở bản tóm tắt</a><span class="hint">distill.app/s/ca-phe-3</span></li>
  <li><a class="btn" href="…">Tải phiếu cupping (PDF)</a><span class="hint">In khổ A4, hai mặt</span></li>
</ul>
```
| v | Name | Weight | Composition |
|---|---|---|---|
| 1 | Inline | open | large serif pitch, buttons in a row with hints under each |
| 2 | Filled | filled | filled canvas, centred pitch and buttons; the primary button inverts |
| 3 | Split menu | open | pitch left; actions right as full-width buttons in hairline rows |
| 4 | Option cards | tinted | one tinted card per action: the hint as the card text, the button at its foot |

Build steps: none (or each `li` in `.actions` when the actions are introduced one by one).

---

## 5. Verification

`gallery.html` (120 slides: 24 × 4, plus statement and image forms) was checked with Playwright at full
1280×720 scale in forest light, forest dark, maroon light and maroon dark, together with a stress page
(every field at its limit, maximum item counts, two-line titles) and a minimum-count page:
slide `scrollHeight`/`scrollWidth` within the canvas; every element inside the slide; every in-flow element
and every text line inside its parent box; no clipped content in `overflow:hidden` boxes; WCAG contrast
(4.5:1 body, 3:1 at 24px and up) against the actual background under each text run; build steps hidden vs
shown move nothing; all slides with `.denser` keep body text at 20px or more; print gives one 1280×720
page per slide and prints light even when dark is selected.

Known limits: the checks cover text, not pseudo-element decoration (dots, chevrons, the quote mark) or
image content; text over a photo is never placed by these layouts, so keep it that way. Character limits
assume ordinary prose; a single very long unbroken word (URLs in body text) can still overflow narrow
columns.
