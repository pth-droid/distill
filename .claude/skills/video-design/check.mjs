#!/usr/bin/env node
// check.mjs - checks the templates of the summary video in a real browser (headless Edge) and draws the sheets.
//
//   node check.mjs [--map FILE] [--templates DIR] [--kit DIR] [--look NAME] [--format NAME] [--sheets DIR]
//
//   --map        another selection map in place of engine/src/video/video_map.json
//   --templates  one more folder of templates; a file here wins over the kit's file of the same name
//   --kit        another copy of engine/assets/video (to try a change)
//   --look, --format  only this one (looks: one or more, with commas)
//   --sheets     also write the contact sheets (PNG) into this folder
//
// In the files: each kind has a template and each template a kind; no clock, no CSS animation or transition, no
// colour or typeface that is not a look token; the looks pass check_look.mjs; each sample text is at its limit.
// In the browser, for each kind, format and look, with each text at its limit: the stage reports no problem; every
// letter is inside its box and the safe area, none is cut or covered; one typeface draws all the letters of a
// text and stands out from what is really behind it (4.5:1); the same frame drawn twice is the same picture; the
// picture never stands still; no more than a tenth of it is white or nearly white; no large area is plain, and no
// plain band runs from edge to edge; the material of a ground is neither too weak nor too strong; no text lies on a
// figure or a giant number. With PLAIN=1 in the environment it lists the measured values for each scene.
// Exit status: 0 all pass, 1 a check failed, 2 bad input or no browser. Start it from PowerShell on Windows.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { cpus } from "node:os";
import { join, resolve } from "node:path";
import { LOOKS_CSS, REPO, kitHtml, lookTokens, readKit, rowsOf, scenesOf, sheetHtml, showOf, turnsOf, words } from "./gallery.mjs";

const options = {};
for (let i = 2; i < process.argv.length; i += 2) {
  const name = process.argv[i].replace(/^--/, "");
  if (!["map", "templates", "kit", "look", "format", "sheets"].includes(name) || !process.argv[i + 1]) stop(`unknown option or no value: ${process.argv[i]}`);
  options[name] = process.argv[i + 1];
}
function stop(message) { console.error(message); process.exit(2); }

let kit;
try { kit = readKit({ map: options.map, kit: options.kit, extra: options.templates }); } catch (error) { stop(error.message); }
const looks = lookTokens(kit.looks);
if (options.look?.split(",").some((name) => !looks[name])) stop(`no look "${options.look}"; there are: ${Object.keys(looks).join(", ")}`);
if (options.format && !kit.map.formats[options.format]) stop(`no format "${options.format}"`);
const lookNames = options.look ? options.look.split(",") : Object.keys(looks);
const formats = options.format ? [options.format] : Object.keys(kit.map.formats);

const faults = [];
const fail = (where, what) => { faults.push(`${where}: ${what}`); };

// ---------- the files ----------
const files = new Set(Object.values(kit.map.kinds).map((kind) => kind.template));
for (const [name, kind] of Object.entries(kit.map.kinds)) {
  if (!kit.templates[kind.template]) fail(name, `no template file "${kind.template}"`);
}
for (const name of Object.keys(kit.templates)) if (!files.has(name)) fail(name, "no kind in the map names this template");

const bare = (text) => text.replace(/\/\*[\s\S]*?\*\//g, " ").replace(/<!--[\s\S]*?-->/g, " ");
const NAMED = new RegExp(`(?<![\\w-])(${("aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood " +
  "cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki " +
  "darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet " +
  "deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow " +
  "grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow " +
  "lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime " +
  "limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen " +
  "mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid " +
  "palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue " +
  "saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle " +
  "tomato turquoise violet wheat white whitesmoke yellow yellowgreen").split(" ").join("|")})(?![\\w-])`, "i");

const MIX = /color-mix\(in srgb,\s*var\(--[\w-]+\)( \d+%)?,\s*var\(--[\w-]+\)( \d+%)?\)/g; // A mix of two tokens of the look.
function checkStyle(where, css) {
  css = css.replace(MIX, "currentColor");
  if (/(?<![\w-])(animation|transition|offset|view-transition)[\w-]*\s*:|@keyframes|@starting-style/i.test(css)) fail(where, "a CSS animation or transition");
  // Selectors and @-rules may hold a word such as [data-look=navy]; only the values can hold a colour.
  for (const [, property, value] of css.matchAll(/([\w-]+)\s*:\s*([^;{}]+)(?=[;}])/g)) {
    const found = /#[0-9a-f]{3,8}\b|\b(rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|color-mix|light-dark)\(/i.exec(value) || NAMED.exec(value);
    if (found) fail(where, `a colour that is not a token: "${property}: ${value.trim()}"`);
    if (property === "font-family" && !/^var\(--(display|sans|mono)\)$/.test(value.trim()) && !value.includes("Bricolage Grotesque")) fail(where, `a typeface that is not a token: "${value.trim()}"`);
    if (property === "font" && !/var\(--(display|sans|mono)\)\s*$/.test(value)) fail(where, `a typeface that is not a token: "${value.trim()}"`);
  }
}
const CLOCK = /\b(Date|performance|setTimeout|setInterval|requestAnimationFrame|requestIdleCallback|Animation|KeyframeEffect|getAnimations|timeline)\b|Math\.random|\.animate\(|\bcrypto\b/;
for (const [name, text] of Object.entries(kit.templates)) {
  const plain = bare(text);
  const styles = [...plain.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((match) => match[1]);
  const markup = plain.replace(/<style[\s\S]*?<\/style>/g, "");
  if (styles.length !== 1) fail(name, `${styles.length} style blocks; a template has one`);
  if (/<\s*(script|animate|set|video|audio|iframe|object|embed|link|img|image)\b|\son\w+\s*=|javascript:/i.test(markup)) fail(name, "a script, an SVG animation or an outside file");
  if (/url\(|@import/i.test(plain)) fail(name, "a template loads no file");
  if (/\s(fill|stroke|color|bgcolor|stop-color)\s*=\s*"(?!none|currentColor|var\()/i.test(markup)) fail(name, "a colour that is not a token in an attribute");
  for (const style of styles) checkStyle(name, style);
  for (const [, style] of markup.matchAll(/\sstyle\s*=\s*"([^"]*)"/g)) checkStyle(name, `x{${style};}`);
}
checkStyle("stage.css", bare(kit.css));
const script = bare(kit.js).replace(/^\s*\/\/.*$/gm, "");
const clock = CLOCK.exec(script);
if (clock) fail("stage.js", `a clock or a random number: "${clock[0]}"`);
if (/innerHTML|outerHTML|insertAdjacentHTML|document\.write/.test(script)) fail("stage.js", "text goes in with textContent only");
if (/["'`]#[0-9a-f]{3,8}["'`]|rgba?\(/i.test(script)) fail("stage.js", "a colour that is not a token");

for (const [kind, texts] of Object.entries(kit.samples.limit)) {
  for (const [slot, text] of Object.entries(texts)) {
    const limit = kit.map.kinds[kind]?.slots[slot];
    if (!limit) continue;
    for (const one of [text].flat()) if (words(one) !== limit.words) fail("samples.json", `${kind} ${slot} has ${words(one)} words, the limit is ${limit.words}`);
    if (limit.items && text.length !== limit.items[1]) fail("samples.json", `${kind} ${slot} has ${text.length} items, the limit is ${limit.items[1]}`);
  }
}
try {
  execFileSync(process.execPath, [join(REPO, ".claude/skills/slide-design/looks/check_look.mjs"), LOOKS_CSS, "--brief"], { stdio: "pipe" });
} catch (error) { fail("looks", `check_look.mjs: ${String(error.stdout).trim().split("\n").pop()}`); }
console.log(`files: ${Object.keys(kit.templates).length} templates, ${Object.keys(kit.map.kinds).length} kinds, ${faults.length} faults`);

// ---------- the browser ----------
// Share of the picture. Measured in forest and maroon: below 4% with the grounds of the stage; with --surface as
// the field of an idea 10% (a narrow band) to 53%.
const MOST_WHITE = 0.1;
// Share of a large area (a ground, or a field) in one flat colour. Without a design of the ground it was up to 99%;
// with it, 20% to 73%.
// Plain: a tile of 100px without any edge in it. The material of each look has a sign in each such tile.
// The largest plain area with one colour, as a share of the picture; and the highest plain band across the picture.
const MOST_PLAIN = 0.3;
const MOST_BAND = 0.2;
// The contrast between a ground and its material. Below the first a viewer does not see it on a phone; above the
// second it disturbs the reading of small text.
const MATERIAL = [1.06, 1.7];
function playwright() {
  for (const from of [process.env.NODE_PATH, REPO, ...(process.env.NODE_PATH || "").split(";")].filter(Boolean)) {
    for (const place of [join(from, "playwright-core"), "playwright-core"]) {
      try { return createRequire(join(resolve(from), "x.js"))(place); } catch { /* the next place */ }
    }
  }
  stop("playwright-core not found: run npm ci, or set NODE_PATH to a node_modules folder that has it");
}
let browser;
try {
  browser = await playwright().chromium.launch({ channel: "msedge", headless: true });
} catch (error) { stop(`Edge did not start (on Windows, use PowerShell): ${error.message.split("\n")[0]}`); }

// The ground of a scene follows from its place in the film, and its composition from how many of its kind came before.
// So the cases run once more, one place later, and each scene is seen on a dark and on a light ground.
const once = Object.keys(kit.map.kinds).filter((kind) => kit.templates[kit.map.kinds[kind].template])
  .flatMap((kind) => { const list = scenesOf(kit, kind, { all: true }); while (list.length % turnsOf(kit, kind)) list.push(list[0]); return list; });
const spare = scenesOf(kit, Object.keys(kit.map.kinds).find((kind) => turnsOf(kit, kind) === 1 && kit.templates[kit.map.kinds[kind].template]))[0];
// The first scene gives the page frame a title that fits; the titles at their limit are too long for it.
const titled = Object.keys(kit.map.kinds).filter((kind) => kind === "source").map((kind) => scenesOf(kit, kind, { set: "usual" })[0]);
const cases = [...titled, ...once, ...(once.length % 2 ? [] : [spare]), ...once];
const seen = { pictures: 0, scenes: 0, white: [], plain: [], band: [], material: [], contrast: [], fonts: new Map() };

/** How much of a picture is white or nearly white, 0 to 1, and the lowest contrast between each text and what is behind
    its letters (WCAG 2). `bare` is the picture without letters. */
const NEAR_WHITE = 236; // Each channel at or above this. The white tokens of the looks start at 238.
const ground = (page, bare, full, texts) => page.evaluate(async ([bare, full, texts, limit]) => {
  const pixels = async (data) => {
    const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
    const pen = new OffscreenCanvas(picture.width, picture.height).getContext("2d");
    pen.drawImage(picture, 0, 0);
    return pen.getImageData(0, 0, picture.width, picture.height);
  };
  const [one, two] = await Promise.all([pixels(bare), pixels(full)]);
  const { data, width, height } = one;
  let white = 0;
  for (let i = 0; i < data.length; i += 4) if (data[i] >= limit && data[i + 1] >= limit && data[i + 2] >= limit) white++;
  const part = (v) => { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const light = (r, g, b) => 0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b);
  const contrasts = texts.map(({ slot, colour, rects }) => {
    const own = light(...colour.match(/[\d.]+/g).slice(0, 3).map((value) => Number(value) * (colour.startsWith("color") ? 255 : 1)));
    const found = [];
    for (const rect of rects) {
      for (let y = Math.max(0, Math.floor(rect.top)); y < Math.min(height, rect.bottom); y += 2) {
        for (let x = Math.max(0, Math.floor(rect.left)); x < Math.min(width, rect.right); x += 2) {
          const i = (y * width + x) * 4;
          if (Math.abs(data[i] - two.data[i]) + Math.abs(data[i + 1] - two.data[i + 1]) + Math.abs(data[i + 2] - two.data[i + 2]) < 24) continue;
          const behind = light(data[i], data[i + 1], data[i + 2]);
          found.push((Math.max(own, behind) + 0.05) / (Math.min(own, behind) + 0.05));
        }
      }
    }
    // A line under the words or the edge of a layer may touch a few points of a letter.
    found.sort((a, b) => a - b);
    return { slot, contrast: found.length ? found[Math.floor(found.length * 0.03)] : 0 };
  });
  return { white: white / (data.length / 4), contrasts };
}, [bare, full, texts, NEAR_WHITE]);

/** Plain areas of a picture: `plain`, the largest group of touching plain tiles with one colour, and `band`, the
    highest group of rows (or columns) that are plain from edge to edge; both as a share of the picture. */
const plainAreas = (page, picture) => page.evaluate(async (data) => {
  const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
  const { width, height } = picture, tile = 100, step = 20;
  const pen = new OffscreenCanvas(width, height).getContext("2d");
  pen.drawImage(picture, 0, 0);
  const points = pen.getImageData(0, 0, width, height).data;
  const across = Math.floor((width - tile) / step) + 1, down = Math.floor((height - tile) / step) + 1;
  const plain = [];
  for (let row = 0; row < down; row++) for (let column = 0; column < across; column++) {
    const at = (x, y) => ((row * step + y) * width + column * step + x) * 4, first = at(0, 0);
    let same = true;
    for (let y = 0; y < tile && same; y += 1) for (let x = 0; x < tile && same; x += 2) {
      const i = at(x, y);
      same = Math.abs(points[i] - points[first]) + Math.abs(points[i + 1] - points[first + 1]) + Math.abs(points[i + 2] - points[first + 2]) <= 6;
    }
    plain.push(same ? (points[first] << 16) | (points[first + 1] << 8) | points[first + 2] : -1);
  }
  // The tiles overlap: the picture in cells of one step, each plain when a plain tile covers it.
  const columns = Math.ceil(width / step), rows = Math.ceil(height / step), cells = new Int32Array(columns * rows).fill(-1);
  plain.forEach((colour, i) => {
    if (colour < 0) return;
    const row = Math.floor(i / across), column = i % across;
    for (let y = row; y < row + tile / step; y++) for (let x = column; x < column + tile / step; x++) cells[y * columns + x] = colour;
  });
  const seen = new Uint8Array(cells.length);
  let largest = 0;
  for (let from = 0; from < cells.length; from++) {
    if (seen[from] || cells[from] < 0) continue;
    const todo = [from];
    let size = 0;
    seen[from] = 1;
    while (todo.length) {
      const cell = todo.pop(), x = cell % columns;
      size++;
      for (const next of [x > 0 ? cell - 1 : -1, x < columns - 1 ? cell + 1 : -1, cell - columns, cell + columns]) {
        if (next >= 0 && next < cells.length && !seen[next] && cells[next] === cells[from]) { seen[next] = 1; todo.push(next); }
      }
    }
    largest = Math.max(largest, size);
  }
  const longest = (count, whole) => { let most = 0, now = 0; for (let i = 0; i < count; i++) { now = whole(i) ? now + 1 : 0; most = Math.max(most, now); } return most / count; };
  const one = (list) => list[0] >= 0 && list.every((colour) => colour === list[0]);
  const band = Math.max(
    longest(rows, (row) => one([...cells.subarray(row * columns, row * columns + columns)])),
    longest(columns, (column) => one(Array.from({ length: rows }, (_, row) => cells[row * columns + column]))));
  return { plain: largest / cells.length, band };
}, picture);

/** How strong the material of each large area is: the contrast between its lightest and its darkest tone (WCAG 2),
    with only the grounds drawn. A tone counts from 0.8% of the area on, so the soft edge of a sign does not. */
const strength = (page, picture, areas) => page.evaluate(async ([data, areas]) => {
  const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
  const pen = new OffscreenCanvas(picture.width, picture.height).getContext("2d");
  pen.drawImage(picture, 0, 0);
  const { data: points, width, height } = pen.getImageData(0, 0, picture.width, picture.height);
  const part = (v) => { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const fields = areas.filter((area) => !area.scene);
  return areas.map((area) => {
    const tones = new Map();
    let all = 0;
    for (let y = Math.max(0, Math.ceil(area.top)); y < Math.min(height, area.bottom); y += 2) {
      for (let x = Math.max(0, Math.ceil(area.left)); x < Math.min(width, area.right); x += 1) {
        if (area.scene && fields.some((field) => x >= field.left - 1 && x <= field.right && y >= field.top - 1 && y <= field.bottom)) continue;
        const i = (y * width + x) * 4, key = `${points[i]},${points[i + 1]},${points[i + 2]}`;
        tones.set(key, (tones.get(key) || 0) + 1);
        all++;
      }
    }
    if (all * 2 < width * height * 0.1) return null;
    const lights = [...tones].filter(([, count]) => count > all * 0.008).map(([key]) => { const [r, g, b] = key.split(",").map(Number); return 0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b); });
    return (Math.max(...lights) + 0.05) / (Math.min(...lights) + 0.05);
  }).filter(Boolean);
}, [picture, areas]);

/** Which pixels change when the letters go: the box of the ink that a viewer can see. With `places`, also the box of
    the ink inside each place. */
const inkBox = (page, a, b, places = []) => page.evaluate(async ([a, b, places]) => {
  const pixels = async (data) => {
    const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
    const pen = new OffscreenCanvas(picture.width, picture.height).getContext("2d");
    pen.drawImage(picture, 0, 0);
    return pen.getImageData(0, 0, picture.width, picture.height);
  };
  const [one, two] = await Promise.all([pixels(a), pixels(b)]);
  const box = { left: 1e9, top: 1e9, right: -1, bottom: -1, pixels: 0, most: 0 };
  const x4 = new Uint32Array(one.data.buffer), y4 = new Uint32Array(two.data.buffer);
  for (let i = 0; i < x4.length; i++) {
    if (x4[i] === y4[i]) continue;
    const x = i % one.width, y = (i - x) / one.width;
    if (x < box.left) box.left = x;
    if (x >= box.right) box.right = x + 1;
    if (y < box.top) box.top = y;
    box.bottom = y + 1;
    box.pixels++;
    for (let part = 0; part < 4; part++) box.most = Math.max(box.most, Math.abs(one.data[i * 4 + part] - two.data[i * 4 + part]));
  }
  box.places = places.map((place) => {
    const own = { left: 1e9, top: 1e9, right: -1, bottom: -1 };
    for (let y = Math.max(0, Math.floor(place.top)); y < Math.min(one.height, place.bottom); y++) for (let x = Math.max(0, Math.floor(place.left)); x < Math.min(one.width, place.right); x++) {
      if (x4[y * one.width + x] === y4[y * one.width + x]) continue;
      own.left = Math.min(own.left, x); own.right = Math.max(own.right, x + 1); own.top = Math.min(own.top, y); own.bottom = Math.max(own.bottom, y + 1);
    }
    return own;
  });
  return box;
}, [a, b, places]);

async function checkShow(look, format) {
  const show = showOf(kit, format, look, cases);
  const context = await browser.newContext({ viewport: { width: show.width, height: show.height } });
  const page = await context.newPage();
  const place = `${look} ${format}`;
  page.on("pageerror", (error) => fail(place, `script error: ${error.message}`));
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8">${kitHtml(kit)}<style>body{margin:0}
.no-letters [data-slot],.no-letters [data-chip],.no-letters [data-frame]{color:transparent!important}
.only-grounds .video-scene>:not(.video-field),.only-grounds .video-field>*{visibility:hidden!important}</style></head><body><canvas id="film" content="drawable" width="${show.width}" height="${show.height}" style="display:block"><div id="stage" drawable></div></canvas></body></html>`);
  // The drawing page of the app draws the stage into a canvas; so does the check. One way of drawing for all frames.
  if (!(await page.evaluate(() => "drawElementImage" in CanvasRenderingContext2D.prototype))) stop("this Edge has no HTML-in-Canvas; version 157 or later has it");
  await page.evaluate(async (show) => {
    const film = document.getElementById("film"), pen = film.getContext("2d", { willReadFrequently: true });
    const stage = document.getElementById("stage");
    await VideoStage.build(show, stage);
    window.draw = (frame) => new Promise((done) => {
      VideoStage.seek(frame);
      film.onpaint = () => { film.onpaint = null; pen.reset(); pen.drawElementImage(stage, 0, 0); done(); };
      film.requestPaint();
    });
  }, show);
  const name = (id) => { const scene = show.scenes.find((scene) => scene.id === id); return `${place} ${scene.kind}${scene.note ? ` (${scene.note})` : ""}`; };
  for (const problem of await page.evaluate(() => VideoStage.problems())) fail(name(problem.scene), `${problem.slot || "scene"} ${problem.reason}`);

  const devtools = await context.newCDPSession(page);
  await devtools.send("DOM.enable");
  await devtools.send("CSS.enable");
  const draw = async (frame) => {
    await page.evaluate((frame) => window.draw(frame), frame);
    seen.pictures++;
    return (await devtools.send("Page.captureScreenshot", { format: "png", optimizeForSpeed: true })).data;
  };
  const tokens = Object.entries(looks[look]).filter(([key]) => !/--(display|sans|mono)$/.test(key)).map(([, value]) => value);

  for (const scene of show.scenes) {
    seen.scenes++;
    const at = (share) => scene.start + Math.round(share * (scene.frames - 1));
    const entering = scene.start + 11;
    // Each frame twice, with other frames in between.
    const first = { entering: await draw(entering), middle: await draw(at(0.5)) };
    const letters = await page.evaluate((id) => {
      const element = [...document.querySelectorAll(".video-scene")].find((scene) => scene.style.display !== "none");
      const lines = [];
      for (const slot of element.querySelectorAll("[data-slot], [data-chip], [data-frame]")) {
        const style = getComputedStyle(slot), size = parseFloat(style.fontSize);
        const box = (slot.closest("[data-box], .video-safe, .video-chips, .video-head") || element).getBoundingClientRect();
        // The letters alone: a range over the lines of a title would also give the boxes of the lines.
        const range = document.createRange(), walk = document.createTreeWalker(slot, NodeFilter.SHOW_TEXT), rects = [];
        while (walk.nextNode()) {
          range.selectNodeContents(walk.currentNode);
          rects.push(...[...range.getClientRects()].filter((rect) => rect.width));
        }
        const over = rects.some((rect) => rect.left < box.left - 1 || rect.right > box.right + 1 || rect.top + size * 0.3 < box.top || rect.bottom - size * 0.3 > box.bottom);
        lines.push({ slot: slot.dataset.slot || slot.dataset.chip || `frame ${slot.dataset.frame}`, colour: style.color, size, over, rects: rects.map(({ left, right, top, bottom }) => ({ left, right, top, bottom })) });
      }
      const tokens = new Set(id.tokens.map((value) => { const probe = document.createElement("i"); probe.style.color = value; document.body.append(probe); const read = getComputedStyle(probe).color; probe.remove(); return read; }));
      tokens.add("rgba(0, 0, 0, 0)");
      // The colours that the stage makes from the tokens. The files say that it makes them from nothing else.
      const probe = document.createElement("i");
      element.parentElement.append(probe);
      for (const made of ["--tone", "--sand", "--lift", "--pop", "--on-pop", "--pop-on-light"]) { probe.style.color = `var(${made})`; tokens.add(getComputedStyle(probe).color); }
      probe.remove();
      const strange = new Set();
      for (const node of [element, ...element.querySelectorAll("*")]) {
        for (const pseudo of [null, "::before", "::after"]) {
          const style = getComputedStyle(node, pseudo);
          if (pseudo && style.content === "none") continue;
          for (const property of ["color", "backgroundColor", "borderTopColor", "borderRightColor", "borderBottomColor", "borderLeftColor", "fill", "stroke"]) {
            if (property.startsWith("border") && parseFloat(style[property.replace("Color", "Width")]) === 0) continue;
            if (["fill", "stroke"].includes(property) && !(node instanceof SVGElement)) continue;
            if (style[property] !== "none" && !tokens.has(style[property])) strange.add(`${property} ${style[property]}`);
          }
        }
      }
      const areas = [...element.querySelectorAll(".video-field")].filter((field) => getComputedStyle(field).display !== "none").map((field) => {
        const { left, top, right, bottom } = field.getBoundingClientRect();
        return { left, top, right, bottom };
      });
      const { width, height } = element.getBoundingClientRect();
      const scene = { left: 0, top: 0, right: width, bottom: height, scene: true };
      // The solid things: figures, the shapes of a row, and the letters of giant numbers.
      const solid = [...element.querySelectorAll(".video-figure, .video-fill i, .video-sign")].filter((thing) => !thing.closest(".video-card")).map((thing) => thing.getBoundingClientRect()).filter((box) => box.width);
      const covered = lines.filter((line) => line.rects.some((a) => solid.some((b) => a.left < b.right && b.left < a.right && a.top + line.size * 0.3 < b.bottom && b.top < a.bottom - line.size * 0.3))).map((line) => line.slot);
      // Text on a card keeps clear of its edge.
      const cards = [...element.querySelectorAll(".video-card")].map((card) => card.getBoundingClientRect()).filter((box) => box.width);
      const tight = lines.filter((line) => line.rects.some((a) => cards.some((b) => {
        const x = (a.left + a.right) / 2, y = (a.top + a.bottom) / 2;
        return x > b.left && x < b.right && y > b.top && y < b.bottom && (a.left < b.left + 24 || a.right > b.right - 24 || a.top < b.top + 8 || a.bottom > b.bottom - 8);
      }))).map((line) => line.slot);
      return { lines, areas, scene, covered, tight, strange: [...strange], moving: document.getAnimations().length };
    }, { tokens });
    for (const colour of letters.strange) fail(name(scene.id), `a colour that is not a token: ${colour}`);
    if (letters.moving) fail(name(scene.id), `${letters.moving} running CSS animations or transitions`);
    for (const slot of letters.tight) fail(name(scene.id), `${slot} is too near the edge of its card`);
    for (const slot of letters.covered) fail(name(scene.id), `${slot} lies on a figure or a giant number`);
    for (const line of letters.lines) if (line.over) fail(name(scene.id), `${line.slot} leaves its box`);

    // The visible ink against the safe area, and against where the letters should be.
    await page.evaluate(() => document.body.classList.add("no-letters"));
    const without = await draw(at(0.5));
    await page.evaluate(() => document.body.classList.remove("no-letters"));
    await page.evaluate(() => document.body.classList.add("only-grounds"));
    const strengths = await strength(page, await draw(at(0.5)), [letters.scene, ...letters.areas]);
    await page.evaluate(() => document.body.classList.remove("only-grounds"));
    for (const ratio of strengths) {
      seen.material.push([ratio, name(scene.id)]);
      if (ratio < MATERIAL[0] || ratio > MATERIAL[1]) fail(name(scene.id), `the material of a ground has a contrast of ${ratio.toFixed(2)}; it must be ${MATERIAL[0]} to ${MATERIAL[1]}`);
    }
    const places = letters.lines.map(({ slot, size, rects }) => ({ slot, size, left: Math.min(...rects.map((rect) => rect.left)), top: Math.min(...rects.map((rect) => rect.top)), right: Math.max(...rects.map((rect) => rect.right)), bottom: Math.max(...rects.map((rect) => rect.bottom)) }));
    const ink = await inkBox(page, first.middle, without, places);
    const { safe } = show;
    if (ink.left < safe.left - 1 || ink.top < safe.top - 1 || ink.right > show.width - safe.right + 1 || ink.bottom > show.height - safe.bottom + 1) {
      fail(name(scene.id), `letters outside the safe area: ${JSON.stringify(ink)}`);
    }
    const { white, contrasts } = await ground(page, without, first.middle, letters.lines);
    seen.white.push([white, name(scene.id)]);
    if (white > MOST_WHITE) fail(name(scene.id), `${Math.round(white * 100)}% of the picture is white or nearly white; the limit is ${MOST_WHITE * 100}%`);
    for (const { slot, contrast } of contrasts) {
      seen.contrast.push([contrast, `${name(scene.id)} ${slot}`]);
      if (contrast < 4.5) fail(name(scene.id), `${slot} has a contrast of ${contrast.toFixed(2)} with what is behind it; 4.5 is the least`);
    }
    places.forEach((place, i) => {
      const own = ink.places[i], room = { left: 0.3, top: 0.75, right: 0.3, bottom: 0.75 }; // Empty room of a letter, in its size.
      const cut = Object.keys(room).filter((side) => Math.abs(own[side] - place[side]) > place.size * room[side]);
      if (cut.length) fail(name(scene.id), `${place.slot}: letters are cut or covered at the ${cut.join(", ")}`);
    });

    for (const [when, frame] of [["entering", entering], ["middle", at(0.5)]]) {
      const again = await draw(frame);
      if (again !== first[when]) fail(name(scene.id), `the same frame (${when}) drawn twice gives two pictures: ${JSON.stringify(await inkBox(page, first[when], again))}`);
    }
    const later = [first.middle, await draw(at(0.6)), await draw(at(0.8)), await draw(at(0.9)), await draw(at(1))];
    if (new Set(later).size !== later.length) fail(name(scene.id), "the picture stands still");
    // At the last frame, when the figures have their full size.
    const { plain, band } = await plainAreas(page, later.at(-1));
    seen.plain.push([plain, name(scene.id)]);
    seen.band.push([band, name(scene.id)]);
    if (plain > MOST_PLAIN) fail(name(scene.id), `a plain area covers ${Math.round(plain * 100)}% of the picture; the limit is ${MOST_PLAIN * 100}%`);
    if (band > MOST_BAND) fail(name(scene.id), `a plain band from edge to edge covers ${Math.round(band * 100)}% of the picture; the limit is ${MOST_BAND * 100}%`);
  }

  // One typeface for all the letters of a text, marks included.
  const { root } = await devtools.send("DOM.getDocument");
  await page.addStyleTag({ content: ".video-scene{display:block!important}" });
  const { nodeIds } = await devtools.send("DOM.querySelectorAll", { nodeId: root.nodeId, selector: ".video-stage [data-slot]:not(:has(.video-line)), .video-stage .video-line > span, .video-stage [data-frame]" });
  for (const nodeId of nodeIds) {
    const { fonts } = await devtools.send("CSS.getPlatformFontsForNode", { nodeId });
    const used = [...new Set(fonts.map((font) => font.familyName))];
    if (used.length !== 1) fail(place, `a text needs ${used.length} typefaces: ${used.join(", ")}`);
    seen.fonts.set(look, new Set([...(seen.fonts.get(look) || []), ...used]));
  }
  await context.close();
}

const work = lookNames.flatMap((look) => formats.map((format) => [look, format]));
await Promise.all(Array.from({ length: Math.min(work.length, Math.max(2, Math.floor(cpus().length / 4))) }, async () => {
  while (work.length) await checkShow(...work.shift());
}));
console.log(`browser: Edge ${browser.version()}, ${seen.scenes} scenes, ${seen.pictures} pictures`);
for (const [look, fonts] of seen.fonts) console.log(`  ${look}: ${[...fonts].join(", ")}`);

const [most] = seen.white.sort((a, b) => b[0] - a[0]), [least] = seen.contrast.sort((a, b) => a[0] - b[0]);
if (process.env.PLAIN) for (const what of ["plain", "band", "material"]) for (const [value, place] of seen[what].sort((a, b) => b[0] - a[0])) console.log(`${what} ${value.toFixed(3)} ${place}`);
if (most) console.log(`  most white: ${(most[0] * 100).toFixed(1)}% (${most[1]}); lowest contrast: ${least[0].toFixed(2)} (${least[1]})`);

// ---------- the sheets ----------
if (options.sheets) {
  if (!existsSync(options.sheets)) mkdirSync(options.sheets, { recursive: true });
  const about = { limit: "every text at its limit", usual: "texts of a usual length" };
  for (const format of formats) {
    const wide = format === "wide";
    const sheets = Object.keys(about).flatMap((set) => [
      { file: `${format}-kinds-${set}`, title: `${format}: the kinds in the look ${lookNames[0]}, ${about[set]}`, rows: rowsOf(kit, [format], lookNames.slice(0, 1), set), scale: wide ? 0.4 : 0.42, columns: wide ? 3 : 5 },
      { file: `${format}-looks-${set}`, title: `${format}: all looks, ${about[set]}`, rows: rowsOf(kit, [format], lookNames, set), scale: wide ? 0.3 : 0.32, columns: rowsOf(kit, [format], lookNames.slice(0, 1), set)[0].cells.length },
    ]);
    for (const { file, ...sheet } of sheets) {
      const page = await browser.newPage({ viewport: { width: 1200, height: 900 } });
      await page.setContent(sheetHtml(kit, sheet));
      await page.waitForFunction(() => window.sheetReady);
      for (const problem of await page.evaluate(() => window.sheetProblems)) fail(file, `${problem.slot} ${problem.reason}`);
      const size = await page.evaluate(() => ({ width: Math.ceil(document.body.getBoundingClientRect().width), height: Math.ceil(document.body.getBoundingClientRect().height) }));
      await page.setViewportSize(size);
      writeFileSync(join(options.sheets, `${file}.png`), await page.screenshot());
      await page.close();
      console.log(`sheet: ${resolve(options.sheets, `${file}.png`)}`);
    }
  }
}
await browser.close();

for (const fault of [...new Set(faults)]) console.log(`FAIL ${fault}`);
console.log(faults.length ? `${new Set(faults).size} faults` : "all checks passed");
process.exit(faults.length ? 1 : 0);
