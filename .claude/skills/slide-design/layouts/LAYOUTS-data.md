# Data, image and embed layouts

Pyramids and funnels, statistics and charts, images and embeds for the 1280x720 slide canvas.
Each layout has four variants that change composition or emphasis; every colour comes from tokens, so any look applies.

Files in this folder:

| File | Role |
|---|---|
| `data.css` | All rules for the layouts below, plus a zero-specificity copy of the looks and the canvas contract |
| `charts.js` | Dependency-free helper that draws chart SVGs from the table inside each chart figure |
| `gallery-data.html` | Every layout in all four variants, forest/maroon and light/dark toggles, fallbacks at the end |

Load order: `layouts.css` (if used), then `data.css`, then `charts.js` at the end of `<body>`.
`data.css` wraps its tokens and canvas rules in `:where()`, so a theme file or `layouts.css` always wins over them
whatever the order; on its own it is enough to render a deck. Looks are switched on `<html>`:
`data-deck-theme="maroon"` (absent = forest) and `data-theme="dark"` (screen only; print always uses light).

## Grounding rule

Every number on a data slide must be stated in the source content, exactly as the source states it.
Never compute a percentage, a change, a total or a rank the source does not give, never round to look nicer,
never invent a figure to fill a slot. A chart's tick labels are the only numbers the layout adds (they are scale, not claims).
If the source has two figures, use a 2-figure layout; if it has none, use a text layout instead.
Units and context travel with the number (`86%` with "of graduates in the exit survey").
Bar length, ring fill and slice size come from the same stated value (`--v`, `--p`, the table cell).

## Choosing a layout

| The content is… | Use |
|---|---|
| a hierarchy that rests on a foundation | `pyramid` (stepped), `pyramid-outline`, `pyramid-left` (skill or maturity ladder) |
| stages where each is a subset of the one before | `funnel` |
| 2–4 headline figures | `big-numbers` |
| one measure across 3–6 named items, ranked | `bar-stats` (few items, text-led) or `chart-bar` (axis-led) |
| 2–4 percentages, each of its own whole | `circle-stats` |
| shares of one whole, 5 parts or fewer | `chart-donut` (total worth stating) or `chart-pie` |
| values across ordered categories (months, cohorts), ≤3 series | `chart-column` |
| a trend over time, 1–4 series | `chart-line` |
| three options compared on a few attributes | `table-3row` |
| categories × attributes, up to 4×5 | `table` |
| 2, 3 or 4 pictures of equal weight | `images-2`, `images-3`, `images-4` |
| one idea carried by a picture | `image-text` |
| 3–6 pictures shown together | `gallery` |
| people | `team` |
| a clip or a live page | `video`, `webpage` |

Do not use a chart for one number (use `big-numbers`), a pie for close values (use `bar-stats`),
or a pie with more than five parts (fold the tail into "Other" or use `chart-bar`).

## Shared conventions

- Slide: `<section class="slide layout-NAME variant-N">` with head, `<h2>`, `<div class="slide-content">`, foot.
  Content box is 1136x~477px with a one-line title, ~424px with two lines. Titles: one line preferred, two at most.
- `dense` / `denser` on the section shrink `--text` (27 → 23 → 20px). Every limit below is for the default size;
  dense allows about 20% more text, denser about 35%. Body text never goes below 20px.
- `.is-key` marks the one item that carries the point (a level, bar, row, slice). Variants that emphasise use it;
  others ignore it, so it is safe to leave in place when switching variants.
- Fills use `--feature` (with `--on-feature` text) and `--tint`; level ramps are `--feature` mixed into `--surface`
  at 12–34%, always with `--ink` text. Marks use `--data-1…5` in fixed order. Text never wears a data colour.
- Derived tokens set per slide: `--mark-muted` (de-emphasised marks), `--track` (meter tracks), `--leader`
  (leader lines), `--chart-bg`, `--on-data`.
- Build steps: add `build-pending` to the elements listed per layout. They stay in place at opacity 0, so revealing
  never moves anything; print shows them all.
- Text-only fallback for every image layout: add `text-only` to the section (pictures and placeholders disappear,
  captions become ruled text columns).

## Pyramids and funnels

All four share one engine: `<ol class="levels">` with 3–5 `<li>` (2 and 6 render, but are not designed for).
List items run top to bottom. Ordinals drawn by the layout count from the foundation up (base = 01).
With five levels, notes drop to ~20.5px with tighter leading so two-line notes still fit under a two-line title.
Inside each `<li>`, in any order: `.level-value` (optional), `.level-label`, `.level-note` (optional).

```html
<ol class="levels">
  <li><span class="level-value">12 400</span><span class="level-label">Visitors</span><span class="level-note">From ads and referrals</span></li>
  <li class="is-key">…</li>
</ol>
```

Build steps: each `.levels > li`.

### Funnel with text — `.layout-funnel`

Narrowing stages (visitors → sign-ups → payers → graduates). The last stage is filled as the outcome.

| Variant | Composition |
|---|---|
| 1 Funnel + notes | Funnel on the left 55%, value and stage inside each band, the note beside it on hairlines |
| 2 Value-led | Full-width funnel, the value set large then the stage, note under it, centred in the band |
| 3 Sideways | Stages run left to right, the band narrows in height; value inside, label and note below |
| 4 Proportional | Each bar's width is its stated value: set `style="--v:3180"` on each `li` and `style="--max:12400"` on the `ol` |

Limits: value ≤ 7 characters; label ≤ 18 characters (it must fit the narrowest band); note ≤ 60 (v1), ≤ 45 (v2), ≤ 50 (v3, 5 stages), ≤ 40 (v4).
Variants 1–3 narrow by equal steps and do not encode the values; use v4 when the ratio between stages matters.

### Stepped pyramid — `.layout-pyramid`

Centred steps, narrow apex, wide foundation (grading tiers, levels of evidence, needs).

| Variant | Composition |
|---|---|
| 1 Foundation | Centred steps with label and note inside; the base is filled |
| 2 Annotated | Pyramid on the left with ordinals, labels in a column on the right joined by leader lines; the apex is filled |
| 3 Outlined, key level | Mirrored: labels on the left, outlined steps on the right, the `.is-key` level filled |
| 4 Wide tiers | A shallow pyramid; ordinal, label and note on one line inside each tier; `.is-key` filled, others tint |

Limits: label ≤ 20 characters; note ≤ 36 (v1, inside the top step), ≤ 50 (v2, v3), ≤ 40 (v4, inline).

### Pyramid with outline — `.layout-pyramid-outline`

A triangle drawn as a 2px line and split by 2px dividers; quieter than filled steps.

| Variant | Composition |
|---|---|
| 1 Labels right | Triangle on the left, labels and notes on the right with leaders from the edge |
| 2 Flat top, labels inside | A truncated pyramid wide enough to hold every label inside its band; `.is-key` band filled |
| 3 Alternating | Centred triangle, labels alternate right and left |
| 4 Goal at the apex | Labels on the left, triangle on the right, apex filled (or the `.is-key` band) |

Limits: label ≤ 24 characters; note ≤ 50 (v1, v4), ≤ 40 (v2, v3).

### Left-stepped pyramid — `.layout-pyramid-left`

A staircase on a straight left edge: skill or maturity levels climbed in order. List the top level first.

| Variant | Composition |
|---|---|
| 1 Staircase | Label inside each step, the note starts where the step ends; the base is filled |
| 2 Ordinals + column | Ordinals on the steps, labels in one straight column, leaders show the stair; `.is-key` filled |
| 3 Climbing steps | Columns rise left to right (foundation left, apex right, filled); label and note ride on each step |
| 4 Wide outlined steps | Wide outlined steps holding all their text; `.is-key` filled |

Limits: label ≤ 18 characters (v1), ≤ 26 (v2–v4); note ≤ 56 (v1), ≤ 50 (v2), ≤ 50 with 4 levels and ≤ 40 with 5 (v3), ≤ 60 (v4).

## Statistics

### Big numbers — `.layout-big-numbers`

2–4 headline figures. The number is the hero: display serif 104–150px, unit at half size in ink.

```html
<ul class="kpis">
  <li class="kpi"><p class="kpi-tag">Would recommend</p><p class="kpi-value">86<span class="unit">%</span></p>
    <p class="kpi-note">of graduates in the exit survey, up from 79% last spring.</p></li>
</ul>
```

| Variant | Composition |
|---|---|
| 1 KPI row | Equal columns under one accent rule; tag, figure, note |
| 2 Bento | First figure giant on a filled tile, the others on tint tiles (4 figures: 1 + 2 + 1 wide) |
| 3 Findings | One row per figure split by hairlines, figure left and text right; 4 figures fall into 2×2 |
| 4 Lead sentence + strip | The first figure reads as a sentence with its note in display serif; the rest in a strip below a rule |

Limits: value ≤ 5 characters plus a unit ≤ 4 (4 figures: value ≤ 4); tag ≤ 24; note ≤ 80 (v1), ≤ 60 (v2 small tiles, v4 strip), ≤ 70 (v3, v4 lead).
Write values as the source does (`1 284`, `3,4`, `−18`). Build steps: each `.kpi`.

### Bar stats — `.layout-bar-stats`

3–6 labelled horizontal bars of one measure, value printed beside each.

```html
<ul class="bars" style="--max:100">
  <li style="--v:72" class="is-key"><span class="bar-label">Reading the roast curve</span><span class="bar-value">72%</span></li>
</ul>
```

`--v` (number) draws the bar; `.bar-value` (text) is what the room reads — keep them the same figure.
`--max` is the true maximum (100 for percentages) or the largest stated value.

| Variant | Composition |
|---|---|
| 1 Meters | Label and value above a full-length track (use when there is a true 100%) |
| 2 Value-led | Value in large serif on the left, label and bar on the right, rows on hairlines |
| 3 Ranked, key bar | Labels in a right-aligned column, values at the tips; `.is-key` bar coloured, others muted |
| 4 Tiles | Each figure on its own tile with a meter at its foot (2–3 columns) |

Limits: label ≤ 32 characters (v1, v2), ≤ 26 (v3), ≤ 40 (v4); value ≤ 6. Sort descending unless order is meaningful.
Build steps: each `li`.

### Circle stats — `.layout-circle-stats`

2–4 percentages, each a share of its own whole. Ring fill from `--p` (0–100).

```html
<ul class="rings">
  <li style="--p:86"><span class="ring-value">86%</span><span class="ring-label">Would recommend</span><span class="ring-note">Exit survey of 412 graduates</span></li>
</ul>
```

| Variant | Composition |
|---|---|
| 1 Ring row | Rings in a row, value inside, label and note below |
| 2 Ring list | Small ring left, label and note right; 4 items in 2×2 |
| 3 Hero ring | First ring large with the headline value, the others small beside it |
| 4 Half gauges | Semicircle gauges with the value sitting in the arc |

Limits: value ≤ 4 characters; label ≤ 20; note ≤ 50. Only for percentages; for counts use `big-numbers`.
Build steps: each `li`.

### 3-row table — `.layout-table-3row`

Exactly three options or tiers in three tall rows, 2–4 columns including the row header.

```html
<table class="data-table">
  <thead><tr><th>Method</th><th>Prep time</th><th class="num">Cost per cup</th></tr></thead>
  <tbody><tr class="is-key"><th scope="row">Pour-over</th><td>4 minutes<small>one cup at a time</small></td><td class="num">$0.38</td></tr>…</tbody>
</table>
```

| Variant | Composition |
|---|---|
| 1 Ruled | Hairline rows, row headers in display serif |
| 2 Row tabs | Row headers become filled tabs, cells on hairlines |
| 3 Key row | The `.is-key` row raised on tint with an accent edge |
| 4 Row cards | Each row a separate tinted card, columns split by surface gaps; `.is-key` row filled |

Limits: row header ≤ 22 characters; cell ≤ 40 plus an optional `<small>` ≤ 40. Build steps: each `tbody tr`.

### Small table — `.layout-table`

Categories × attributes: 2–4 columns × 2–5 rows. Mark numeric columns `.num` on both `th` and `td` (right-aligned, tabular).

| Variant | Composition |
|---|---|
| 1 Editorial | Hairlines only, mono header over an ink rule |
| 2 Key column | Add `key-col-N` (N = 2–5) to the table: that column on tint with a filled head |
| 3 Matrix | Every cell boxed by 2px rules, row heads on tint, values centred (marks like ✓ and —) |
| 4 Figures | Numeric cells in large display serif, row heads in mono; `.is-key` row's figures in accent |

Limits: cell ≤ 28 characters; header ≤ 20. More than 5 rows or 4 columns: split the table or use `dense`.
Build steps: each `tbody tr`.

## Charts

Five layouts share one figure. The table is the data, the fallback and the source the script reads.

```html
<figure class="chart" data-chart="column" data-unit="%">
  <table class="chart-data">
    <thead><tr><th>Quarter</th><th>2025</th><th class="is-key">2026</th></tr></thead>
    <tbody>
      <tr><th scope="row">Q1</th><td>182</td><td>214</td></tr>
      <tr class="is-key"><th scope="row">Q4</th><td data-value="268">268</td><td>362</td></tr>
    </tbody>
  </table>
  <figcaption class="chart-caption">New learners per quarter</figcaption>
</figure>
<aside class="chart-insight"><p class="insight-tag">Q4 2026</p><p class="insight-value">362</p><p class="insight-text">new learners, the best quarter so far.</p></aside>
```

- First column: categories (x for column and line, rows for bar, slices for pie and donut). Other columns: series, named in `<thead>`.
- Printed values are the cell text as written. Geometry uses `data-value` when present, else the number parsed from the text
  (`1,234.5`, `1.234,5`, `12,5 %`, `3 180`). Use `data-value` whenever the text is ambiguous.
- Figure options: `data-unit` (tick suffix), `data-min` / `data-max` (axis domain; line charts start at 0 unless `data-min` is set).
- Tick labels follow the nearest `lang` attribute (`lang="vi"` gives `1.000`).
- `.chart-insight` is shown only in variant 2; `.chart-center` (donut) holds a stated total: `<p class="chart-center"><b>3 180</b><span>học viên</span></p>`.
- The script adds `.chart-plot` with the SVG, a legend for ≥2 series, a callout in variant 3, and `.is-drawn`
  (which visually hides the table where a legend or the plot replaces it). Without script the table shows in the plot area.
- After adding slides dynamically call `SlideCharts.draw(root)`. Charts redraw on size and look changes.

Rules the helper enforces: one y-axis; 2px lines; columns ≤44px (one series) or ≤30px (grouped), bars ≤32px or ≤24px,
2px gap between grouped marks; 4px rounded data ends square at the baseline; recessive 1px grid;
value labels only where they fit (grouped columns get 17px labels only if each fits over its own bar, otherwise the axis
carries the values); legend for ≥2 series plus direct end labels on lines;
values and labels in text tokens; labels inside a filled segment take whichever of `--on-data`, `--ink`, `--surface`
reads best on it; series colours `--data-1…5` in table order, never cycled (a sixth series is dropped — fold it into "Other").

Shared variants:

| Variant | Composition |
|---|---|
| 1 | The chart at full width |
| 2 With insight | Chart plus a right-hand aside with one stated figure and a sentence (`.chart-insight`) |
| 3 Key | `tr.is-key` (category) or `th.is-key` (line series) in colour, the rest muted, plus a large callout of that value |
| 4 | Type-specific, below |

Build steps: the whole `figure.chart` is one step and `.chart-insight` another; never put `build-pending` inside the SVG.

### Column chart — `.layout-chart-column`

Values across ≤8 categories, ≤3 series. Variant 4: chart with the table kept visible beside it (exact values for handouts).
Limits: category label ≤ 14 characters (wraps to two lines); with one series every bar is labelled, grouped bars are labelled only up to 8 bars.

### Bar chart — `.layout-chart-bar`

Named categories with long labels, ≤8 rows, ≤3 series; values at the bar tips, negatives grow left from a zero line.
Variant 4: stacked to 100% — each row's series split into segments (composition per category, ≤5 series, legend above).
Limits: category label ≤ 28 characters (wraps to two lines).

### Line chart — `.layout-chart-line`

A trend over 3–12 ordered points, 1–4 series, each ended by a dot with its name and last value (nudged apart with a leader when lines converge).
One series gets a 12% area wash. Variant 3 needs `th.is-key` on the series that matters (else the first).
Variant 4: small multiples — one panel per series (2–4) on a shared scale, the last value large in each panel.
Limits: x labels ≤ 8 characters (shown all up to 8 points, then thinned); series names ≤ 18 characters.

### Pie chart — `.layout-chart-pie`

Parts of one whole, 2–5 parts, starting at 12 o'clock in table order, slices split by 2px surface gaps.
The table itself becomes the legend (swatch, label, value). Variant 4: two wholes side by side from two value columns
(for example 2024 and 2026), the table with both columns as the legend.
Limits: part label ≤ 22 characters; values as stated shares (`34%`); the parts must be of one whole.

### Donut chart — `.layout-chart-donut`

Parts of one whole when the total is worth stating in the middle (`.chart-center`, only if the source states the total).
Variant 3 puts the key slice's own value and label in the centre automatically. Variant 4: a half donut, the total under the arc.
Limits as pie; centre value ≤ 6 characters, centre label ≤ 20.

## Images

`<img src alt>` fills its frame with `object-fit: cover` (crop-safe subjects; avoid text in photos).
No picture yet: `<span class="img-ph" role="img" aria-label="What the picture will show">What the picture will show</span>`
— a tinted, hatched frame with the description (for team photos, put the initials inside).

```html
<div class="media">
  <figure><img src="harvest.jpg" alt="Ripe cherries on the branch">
    <figcaption><b class="media-title">Harvest</b><span class="media-text">Only ripe cherries are picked, by hand.</span></figcaption></figure>
</div>
```

### 2, 3 and 4 image columns — `.layout-images-2`, `.layout-images-3`, `.layout-images-4`

Exactly 2, 3 or 4 figures. Pictures share one row height and captions one row (a long caption never shrinks its picture).

| Variant | Composition |
|---|---|
| 1 Equal | Equal columns, caption under each |
| 2 Zigzag | Every second column flips (caption above), with mono ordinals |
| 3 Lead wide | The first picture takes a column almost twice as wide, larger title |
| 4 Cards | Each picture and caption on a tinted card |

Limits: title ≤ 28 characters (images-4: ≤ 20); text ≤ 90 (2 columns), ≤ 70 (3), ≤ 60 (4). Build steps: each `figure`.

### Images with text — `.layout-image-text`

```html
<figure class="media-main"><img src alt><figcaption>Photo: drying beds, Lâm Đồng</figcaption></figure>
<div class="media-copy"><p class="media-lead">…</p><ul class="media-points"><li>…</li></ul></div>
```

| Variant | Composition |
|---|---|
| 1 Picture left | Picture left half, text right |
| 2 Bleed right | Text left with a larger lead, picture bleeding off the right edge |
| 3 Band on top | A wide picture band, the lead and points in two columns below |
| 4 Two pictures | One or two `.media-main` figures stacked on the left (captions hidden), text right |

Limits: lead ≤ 110 characters; 2–4 points ≤ 50 each; credit ≤ 40. Build steps: each `.media-points li`.

### Image gallery — `.layout-gallery`

3–6 figures with one-line captions (`<span class="media-title">` only).

| Variant | Composition |
|---|---|
| 1 Grid | Even grid (4 = 2×2, 5 = 3 + 2, 6 = 3×2) |
| 2 Mosaic | One large picture, the others smaller around it |
| 3 Filmstrip | One row of tall pictures with numbered captions (3–6) |
| 4 Two leads + thumbnails | Two large pictures above, the rest as a row of thumbnails (4–6) |

Limits: caption ≤ 32 characters. Build steps: each `figure`.

### Team photos — `.layout-team`

```html
<ul class="people">
  <li><img src alt="Portrait of Nguyễn Thu Hà"><p class="person-name">Nguyễn Thu Hà</p>
    <p class="person-role">Head roaster</p><p class="person-note">Ten years roasting for cafés in Saigon</p></li>
  <li><span class="img-ph" role="img" aria-label="Portrait of Phạm Quốc Huy">QH</span>…</li>
</ul>
```

| Variant | Composition |
|---|---|
| 1 Round row | Round portraits in a row, centred names (2–6) |
| 2 Portrait cards | Portrait photos filling the height, names below (2–5) |
| 3 Directory | Two columns of small portraits with name, role and a line of context (2–6) |
| 4 Lead + list | One lead person large with a line in their words (`.person-note`), the others listed beside (3–6; their notes are not shown) |

Limits: name ≤ 24 characters; role ≤ 26; note ≤ 60 (v4 lead quote ≤ 120). Build steps: each `li`.

## Embeds

```html
<figure class="embed">
  <div class="embed-frame" data-url="https://video.example.org/watch/drum-roaster">
    <iframe src="https://…/embed/…" title="How a drum roaster works" loading="lazy" allowfullscreen></iframe>
  </div>
  <figcaption><b class="embed-title">How a drum roaster works</b><span class="embed-text">Watch where the heat goes.</span>
    <a class="embed-link" href="https://video.example.org/watch/drum-roaster">video.example.org/watch/drum-roaster</a></figcaption>
</figure>
<ol class="embed-points"><li><time>04:35</time><span>Drying ends: beans turn yellow</span></li></ol>
```

The frame is always 16:9 (webpages add a 44px browser bar showing `data-url`) and sized from the content box.
`data-url` holds the full address: without an iframe the frame shows it under a play mark (video) or alone (webpage),
and in print every iframe is replaced by it. The link text is the short form for the room.

### Video — `.layout-video`

| Variant | Composition |
|---|---|
| 1 Side caption | The largest frame, caption in a column on the right |
| 2 Cinema | The frame centred, title / text / link stacked beneath |
| 3 Watch for | Frame left with its caption, `.embed-points` (timestamps) on the right |
| 4 Stage band | Frame and caption on a filled `--feature` band |

### Webpage — `.layout-webpage`

| Variant | Composition |
|---|---|
| 1 Browser + caption | Browser frame, caption in a right column |
| 2 Annotated | Frame left, numbered callouts (`.embed-points`, no `time`) right |
| 3 Compare two | Two `figure.embed` side by side |
| 4 Visit link | Smaller frame, the short address set large for the room to type |

Limits (both): title ≤ 40 characters; text ≤ 80; link text ≤ 40; 3–5 points ≤ 50 each.
Build steps: each `.embed-points li`.

## Verified

`gallery-data.html` was checked with Playwright in all four looks (forest/maroon × light/dark), 95 slides each,
once as built and once with every title forced onto two lines:
no slide or content box overflows, no element leaves the slide, no text spills its box or overlaps other text,
no two SVG labels collide, text contrast ≥ 4.5 (≥ 3 for large text) on its real background including level fills
and in-segment labels, adjacent data colours separated by ΔE ≥ 16.9 (OKLab ×100, including slot 5 against slot 1 for pies).
Print was checked with dark mode set: light tokens, no iframes, URLs shown, 1280x720 per page.

Known limits:
- `--data-3` and `--data-5` (blue and violet) are only ~9 ΔE apart: never put them side by side without labels;
  five-series line charts rely on the end labels and legend.
- In maroon dark the level ramp (maroon into maroon) is subtle; the filled key level still carries the emphasis.
- The limits above are measured for Latin and Vietnamese text in the gallery fonts; other scripts or fonts need a look.
- Charts are static pictures for presenting: no hover layer; the table holds every value.
