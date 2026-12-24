#!/usr/bin/env node
// check.mjs - checks the templates of the summary video in a real browser (headless Edge) and draws the sheets.
//
//   node check.mjs [--map FILE] [--templates DIR] [--kit DIR] [--look NAME] [--format NAME] [--kind NAME] [--sheets DIR]
//
//   --map        another selection map in place of engine/src/video/video_map.json
//   --templates  one more folder of templates; a file here wins over the kit's file of the same name
//   --kit        another copy of engine/assets/video (to try a change)
//   --look, --format, --kind  only this one (looks and kinds: one or more, with commas)
//   --sheets     also write the contact sheets (PNG) into this folder
//
// In the files: each kind has a template and each template a kind; no clock, no CSS animation or transition, no colour
// or typeface that is not made from the look tokens; the looks pass check_look.mjs; each sample text is at its limit.
// In the browser, for each kind, format and look, with each text at its limit: see LIMITS below, and also: the stage
// reports no problem; every letter is inside its box and the safe area, none is cut or covered; one typeface draws all
// the letters of a text; the same frame drawn twice is the same picture; no word lies over the edge of a body.
// Bands and still pictures after the encoder are measured on a real film, with film.mjs.
// With VALUES=1 in the environment it lists the measured values. CHECK_JOBS sets how many browsers work side by side.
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
  if (!["map", "templates", "kit", "look", "format", "kind", "sheets"].includes(name) || !process.argv[i + 1]) stop(`unknown option or no value: ${process.argv[i]}`);
  options[name] = process.argv[i + 1];
}
function stop(message) { console.error(message); process.exit(2); }

let kit;
try { kit = readKit({ map: options.map, kit: options.kit, extra: options.templates }); } catch (error) { stop(error.message); }
const looks = lookTokens(kit.looks);
if (options.look?.split(",").some((name) => !looks[name])) stop(`no look "${options.look}"; there are: ${Object.keys(looks).join(", ")}`);
if (options.format && !kit.map.formats[options.format]) stop(`no format "${options.format}"`);
const lookNames = options.look ? options.look.split(",") : Object.keys(looks);
if (options.kind?.split(",").some((name) => !kit.map.kinds[name])) stop(`no kind "${options.kind}"`);
const kindNames = Object.keys(kit.map.kinds).filter((kind) => kit.templates[kit.map.kinds[kind].template] && (!options.kind || options.kind.split(",").includes(kind)));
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

// A colour made from tokens alone: a mix of two, or one with another lightness, chroma or hue. A mix can hold a mix.
const PART = String.raw`(?:var\(--[\w-]+\)|currentColor|transparent)`, SHARE = String.raw`(?:\s+[\d.]+%)?`;
const MADE = new RegExp(String.raw`color-mix\(in (?:srgb|oklab),\s*${PART}${SHARE},\s*${PART}${SHARE}\)|oklch\(from ${PART}(?:\s+(?:[lch]|calc\([lch]\s*[*+-]\s*[\d.]+\))){3}\)`, "g");
const fromTokens = (css) => { for (let last; last !== css;) { last = css; css = css.replace(MADE, "currentColor"); } return css; };
function checkStyle(where, css) {
  css = fromTokens(css);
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
// The stage writes the tones that it made from the tokens; it never names a colour itself.
if (/#[0-9a-f]{3,8}\b|\b(rgba?|hsla?|oklab|oklch)\(\s*[\d.]/i.test(script)) fail("stage.js", "a colour that is not a token");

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
const LIMITS = {
  // The contrast (WCAG 2) between a text and the picture behind its letters, at each of the TIMES.
  text: 4.5,
  // A number in a body: 3 is the limit of WCAG 2 for large text (from 24 px), and these figures are 60 px high or more.
  // With 4.5 the body of a look with a light number would lose the light side that makes it round.
  number: 3,
  // The most of a picture that may be white or nearly white: each channel at `nearWhite` or above.
  white: 0.1, nearWhite: 236,
  // The least span of tones in a ground: the distance in OKLab (x100) between its 4 % and 96 % ends. A ground that
  // looked like one plain colour had 3.5 to 4.4; the present ones have 9 and more.
  span: 7,
  // The least mean change of brightness between two neighbour pictures, in 1/255. The encoder drops what is weaker, and
  // the film stands still there: a scene with 0.01 to 0.02 did, scenes with 0.04 do not. film.mjs measures the film.
  change: 0.03,
  // The least distance between two blocks of text, one above the other, in stage pixels between their letters.
  gap: 20,
  // The least room between a title and the text below it, as a share of the size of the title: from the line on which its
  // last letters stand to the top of a capital in the text. The stage keeps 0.6.
  near: 0.59,
  // The least distance between the ring round a body, with its moon at any place on it, and the letters of a text.
  ring: 12,
  // Two compositions of one kind that can follow each other: the body and the title together move by this many pixels.
  moved: 400,
};
// When a scene is measured, as a share of it: all words stand, and none has begun to leave.
const TIMES = [0.46, 0.56, 0.66, 0.76, 0.86];

function playwright() {
  for (const from of [process.env.NODE_PATH, REPO, ...(process.env.NODE_PATH || "").split(";")].filter(Boolean)) {
    for (const place of [join(from, "playwright-core"), "playwright-core"]) {
      try { return createRequire(join(resolve(from), "x.js"))(place); } catch { /* the next place */ }
    }
  }
  stop("playwright-core not found: run npm ci, or set NODE_PATH to a node_modules folder that has it");
}
const { chromium } = playwright();
const launch = () => chromium.launch({ channel: "msedge", headless: true }).catch((error) => stop(`Edge did not start (on Windows, use PowerShell): ${error.message.split("\n")[0]}`));

// The ground of a scene follows from its place in the film, and its composition from how many of its kind came before.
// So the cases run once more, one place later, and each scene is seen on a dark and on a light ground.
const once = kindNames.flatMap((kind) => { const list = scenesOf(kit, kind, { all: true }); while (list.length % turnsOf(kit, kind)) list.push(list[0]); return list; });
const others = Object.keys(kit.map.kinds).filter((kind) => kit.templates[kit.map.kinds[kind].template]);
const spare = scenesOf(kit, others.find((kind) => turnsOf(kit, kind) === 1 && !kindNames.includes(kind)) || others.find((kind) => turnsOf(kit, kind) === 1) || others[0])[0];
// The last scene gives the head a title that fits; the titles at their limit are too long for it.
const titled = others.filter((kind) => kind === "source").map((kind) => scenesOf(kit, kind, { set: "usual" })[0]);
// Headlines of three lines, which end next to the text below them. They stand at the end, so that the other scenes keep
// their times: the light of a scene follows from its time in the film.
const three = kindNames.filter((kind) => kit.samples.three?.[kind]).flatMap((kind) => scenesOf(kit, kind, { set: "three" }).map((scene, i) => ({ ...scene, note: `three lines, composition ${i + 1}` })));
const cases = [...once, ...(once.length % 2 ? [] : [spare]), ...once, ...titled, ...three];
// Of these the first `source` gives the title, so the one that fits goes in front when there is one at its limit.
if (kindNames.includes("source") && titled.length) cases.unshift(...cases.splice(cases.length - three.length - 1, 1));
const seen = { scenes: 0, pictures: 0, white: [], text: [], number: [], span: [], change: [], gap: [], near: [], ring: [], fonts: new Map() };
const worst = { white: Math.max, text: Math.min, number: Math.min, span: Math.min, change: Math.min, gap: Math.min, near: Math.min, ring: Math.min };

/** What runs in the page. Two stages of one show: one in a canvas, drawn as the drawing page of the app does it, for
    pixels; and a plain one, for places. */
function lab(show, limits, times, openers) {
  const film = document.getElementById("film"), pen = film.getContext("2d", { willReadFrequently: true });
  const ruler = document.createElement("canvas").getContext("2d");
  const { width, height } = show, root = document.getElementById("stage");
  let stage, plain, pictures = 0;
  const part = Array.from({ length: 256 }, (_, v) => { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });
  const light = (r, g, b) => 0.2126 * part[r] + 0.7152 * part[g] + 0.0722 * part[b];
  const draw = (frame, hide = "") => new Promise((done) => {
    document.body.className = hide;
    stage.seek(frame);
    pictures++;
    film.onpaint = () => { film.onpaint = null; pen.reset(); pen.drawElementImage(root, 0, 0); done(pen.getImageData(0, 0, width, height).data); };
    film.requestPaint();
  });
  const same = (a, b) => { const x = new Uint32Array(a.buffer), y = new Uint32Array(b.buffer); return x.every((value, i) => value === y[i]); };

  /** A kind that always comes first has no head above it, and nothing moves into its place. Here such scenes follow others. */
  const first = (kind) => openers.includes(kind);
  /** Where the last line of a text stands, and the top of a capital in its first line. */
  const standOf = (style, rects) => {
    ruler.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const ink = ruler.measureText("H"), stands = rects.map((rect) => rect.top + ink.fontBoundingBoxAscent);
    return { foot: Math.max(...stands), head: Math.min(...stands) - ink.actualBoundingBoxAscent };
  };
  /** The texts of a scene: their boxes and colours, and the boxes of their lines. */
  const textsOf = (element) => [...element.querySelectorAll("[data-slot], [data-chip], [data-body] [data-glyph]"), ...root.querySelectorAll("[data-frame=title]")]
    .filter((text) => text.textContent.trim() && (!text.dataset.frame || !first(element.dataset.kind) && Number(text.closest(".video-head").style.opacity) === 1))
    .map((text) => {
      const style = getComputedStyle(text), size = parseFloat(style.fontSize);
      const box = (text.closest("[data-box], .video-safe, .video-chips, .video-head") || element).getBoundingClientRect();
      const range = document.createRange(), walk = document.createTreeWalker(text, NodeFilter.SHOW_TEXT), rects = [];
      while (walk.nextNode()) { range.selectNodeContents(walk.currentNode); rects.push(...[...range.getClientRects()].filter((rect) => rect.width)); }
      const number = "glyph" in text.dataset;
      return {
        title: text.matches(".video-title"), below: text.matches(".video-text"), ...standOf(style, rects),
        slot: number ? "number" : text.dataset.slot || text.dataset.chip || "title of the film", number, size, colour: style.color,
        over: !number && rects.some((rect) => rect.left < box.left - 1 || rect.right > box.right + 1 || rect.top + size * 0.3 < box.top || rect.bottom - size * 0.3 > box.bottom),
        chip: text.dataset.chip ? text.getBoundingClientRect() : null, frame: Boolean(text.dataset.frame),
        rects, left: Math.min(...rects.map((r) => r.left)), top: Math.min(...rects.map((r) => r.top)), right: Math.max(...rects.map((r) => r.right)), bottom: Math.max(...rects.map((r) => r.bottom)),
      };
    });
  /** The letters of a text that a viewer sees: where the picture changes when they go. Their box, and their contrast. */
  const lettersOf = (text, full, bare) => {
    const [r, g, b] = text.colour.match(/[\d.]+/g).map(Number), own = light(Math.round(r), Math.round(g), Math.round(b));
    const box = { left: 1e9, top: 1e9, right: -1, bottom: -1 }, found = [];
    for (let y = Math.max(0, Math.floor(text.top)); y < Math.min(height, text.bottom); y++) for (let x = Math.max(0, Math.floor(text.left)); x < Math.min(width, text.right); x++) {
      const i = (y * width + x) * 4, change = Math.abs(full[i] - bare[i]) + Math.abs(full[i + 1] - bare[i + 1]) + Math.abs(full[i + 2] - bare[i + 2]);
      if (!change) continue;
      box.left = Math.min(box.left, x); box.right = Math.max(box.right, x + 1); box.top = Math.min(box.top, y); box.bottom = y + 1;
      if (change < 24 || (x + y) % 2) continue;
      const behind = light(bare[i], bare[i + 1], bare[i + 2]);
      found.push((Math.max(own, behind) + 0.05) / (Math.min(own, behind) + 0.05));
    }
    found.sort((a, b) => a - b); // The edge of a layer may touch a few points of a letter.
    return { box, contrast: found.length ? found[Math.floor(found.length * 0.03)] : 0 };
  };
  const change = (a, b) => {
    let sum = 0, count = 0;
    for (let y = 0; y < height; y += 2) for (let i = y * width * 4, end = i + width * 4; i < end; i += 8, count++) sum += Math.abs(0.2126 * (a[i] - b[i]) + 0.7152 * (a[i + 1] - b[i + 1]) + 0.0722 * (a[i + 2] - b[i + 2]));
    return sum / count;
  };
  /** The distance between the ends of the tones of a picture, in OKLab, x100: 4 % and 96 % of each of the three parts. */
  const spanOf = (data) => {
    const parts = [[], [], []];
    for (let i = 0; i < data.length; i += 4 * 97) {
      const [r, g, b] = [part[data[i]], part[data[i + 1]], part[data[i + 2]]];
      const l = Math.cbrt(0.4122 * r + 0.5363 * g + 0.0514 * b), m = Math.cbrt(0.2119 * r + 0.6807 * g + 0.1074 * b), s = Math.cbrt(0.0883 * r + 0.2817 * g + 0.63 * b);
      parts[0].push(0.2105 * l + 0.7936 * m - 0.0041 * s); parts[1].push(1.978 * l - 2.4286 * m + 0.4506 * s); parts[2].push(0.0259 * l + 0.7828 * m - 0.8087 * s);
    }
    return 100 * Math.hypot(...parts.map((list) => { list.sort((a, b) => a - b); return list[Math.floor(list.length * 0.96)] - list[Math.floor(list.length * 0.04)]; }));
  };

  async function pixelsOf(index, tokens) {
    const scene = show.scenes[index], element = root.querySelectorAll(".video-scene")[index], faults = [], values = [];
    const last = index === show.scenes.length - 1, seconds = scene.frames / show.fps;
    const end = last ? scene.frames - 2 : scene.frames - Math.ceil(0.46 * show.fps), at = [...times.map((share) => Math.round(share * scene.frames)), end].filter((frame) => frame <= end).map((frame) => scene.start + frame);
    const middle = at[1] ?? at[0], entering = scene.start + 11;
    const first = { entering: await draw(entering), middle: await draw(middle) };
    let least = null;
    for (const frame of at) {
      const full = frame === middle ? first.middle : await draw(frame), texts = textsOf(element), bare = await draw(frame, "no-letters");
      const letters = texts.map((text) => lettersOf(text, full, bare));
      texts.forEach((text, i) => {
        const { contrast } = letters[i], kind = text.number ? "number" : "text";
        values.push([kind, contrast, text.slot]);
        if (contrast < limits[kind]) faults.push(`${text.slot} has a contrast of ${contrast.toFixed(2)} with what is behind it at ${(frame - scene.start) / show.fps} s of ${seconds} s; ${limits[kind]} is the least`);
      });
      let white = 0;
      for (let i = 0; i < bare.length; i += 4) if (bare[i] >= limits.nearWhite && bare[i + 1] >= limits.nearWhite && bare[i + 2] >= limits.nearWhite) white++;
      white /= bare.length / 4;
      values.push(["white", white, ""]);
      if (white > limits.white) faults.push(`${Math.round(white * 100)}% of the picture is white or nearly white; the limit is ${limits.white * 100}%`);
      const moved = change(full, await draw(frame + 1));
      values.push(["change", moved, `at ${frame - scene.start}`]);
      if (moved < limits.change) faults.push(`the picture nearly stands still: a change of ${moved.toFixed(3)} at frame ${frame - scene.start} of ${scene.frames}; ${limits.change} is the least`);
      if (frame !== middle) continue;

      least = { safe: show.safe };
      const { safe } = show;
      texts.forEach((text, i) => {
        if (text.over) faults.push(`${text.slot} leaves its box`);
        if (text.number) return;
        const { box } = letters[i], room = { left: 0.3, top: 0.75, right: 0.3, bottom: 0.75 }; // Empty room of a letter, in its size.
        if (box.left < safe.left - 1 || box.top < safe.top - 1 || box.right > width - safe.right + 1 || box.bottom > height - safe.bottom + 1) faults.push(`${text.slot}: letters outside the safe area: ${JSON.stringify(box)}`);
        const cut = Object.keys(room).filter((side) => Math.abs(box[side] - text[side]) > text.size * room[side]);
        if (cut.length) faults.push(`${text.slot}: letters are cut or covered at the ${cut.join(", ")}`);
      });
      // The blocks of text: a chip counts with its line, the other texts with their letters.
      const blocks = texts.map((text, i) => ({ slot: text.slot, ...(text.chip ? { left: text.chip.left, right: text.chip.right, top: text.chip.top, bottom: text.chip.bottom } : letters[i].box), number: text.number })).filter((block) => !block.number);
      blocks.forEach((a, i) => blocks.forEach((b, k) => {
        if (i === k || a.left >= b.right || b.left >= a.right || a.top > b.top) return;
        const gap = b.top - a.bottom;
        values.push(["gap", gap, `${a.slot} to ${b.slot}`]);
        if (gap < limits.gap) faults.push(`only ${Math.round(gap)} px between ${a.slot} and ${b.slot}; ${limits.gap} is the least`);
      }));

      for (const title of texts.filter((text) => text.title)) for (const text of texts.filter((text) => text.below)) {
        if (title.left >= text.right || text.left >= title.right || text.foot <= title.head) continue;
        const room = (text.head - title.foot) / title.size;
        values.push(["near", room, `${title.slot} to ${text.slot}`]);
        if (room < limits.near) faults.push(`only ${room.toFixed(2)} of the title's size between ${title.slot} and ${text.slot}; ${limits.near} is the least`);
      }

      const probe = document.createElement("i"), allowed = new Set(["rgba(0, 0, 0, 0)"]);
      element.append(probe);
      for (const value of [...tokens, "var(--on)", "var(--ground)", "var(--mark)", "var(--strong)", "var(--on-strong)"]) { probe.style.color = value; allowed.add(getComputedStyle(probe).color); }
      probe.remove();
      for (const node of [element, ...element.querySelectorAll("*")]) for (const pseudo of [null, "::before", "::after"]) {
        const style = getComputedStyle(node, pseudo);
        if (pseudo && style.content === "none") continue;
        for (const property of ["color", "backgroundColor", "borderTopColor"]) {
          if (property === "borderTopColor" && !parseFloat(style.borderTopWidth)) continue;
          if (!allowed.has(style[property])) faults.push(`a colour that is not a token: ${property} ${style[property]}`);
        }
      }
      if (document.getAnimations().length) faults.push("running CSS animations or transitions");
    }
    const span = spanOf(await draw(middle, "only-grounds"));
    values.push(["span", span, ""]);
    if (span < limits.span) faults.push(`the ground is nearly one flat colour: its tones span ${span.toFixed(1)}; ${limits.span} is the least`);
    for (const [when, frame] of [["entering", entering], ["middle", middle]]) if (!same(first[when], await draw(frame))) faults.push(`the same frame (${when}) drawn twice gives two pictures`);
    return { faults: [...new Set(faults)], values, pictures };
  }

  /** The least distance between the ring and the letters of a text, over the whole scene. Where the moon is, and how far
      the body has breathed, follows from the time in the film. So the moon counts at every place of the ring, and the ring
      with its largest size in this scene. */
  function ringOf(scene, home, element) {
    const ring = home.querySelector(".video-ring"), moon = home.querySelector(".video-moon"), seen = [];
    const words = [...element.querySelectorAll(".video-word > span, .video-chip"), ...home.querySelectorAll("[data-frame=title]")].filter((word) => word.textContent.trim()).map((word) => {
      const style = getComputedStyle(word), range = document.createRange();
      pen.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      const ink = pen.measureText(word.textContent), chip = word.classList.contains("video-chip");
      range.selectNodeContents(word);
      return { word, range, chip, above: ink.fontBoundingBoxAscent - ink.actualBoundingBoxAscent, below: ink.fontBoundingBoxDescent - ink.actualBoundingBoxDescent, over: word.closest(".video-chips, .video-head") || word };
    });
    for (let frame = scene.start; frame < scene.start + scene.frames; frame += 3) {
      plain.seek(frame);
      if (ring.style.display === "none" || Number(ring.style.opacity) < 0.1) continue;
      const box = ring.getBoundingClientRect();
      const near = words.filter(({ over }) => Number(getComputedStyle(over).opacity) >= 0.1).map(({ word, range, chip, above, below }) => {
        const { left, right, top, bottom } = (chip ? word : range).getBoundingClientRect();
        return { text: word.textContent, left, right, top: top + (chip ? 0 : above), bottom: bottom - (chip ? 0 : below) };
      });
      seen.push({ frame, x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2, reach: box.width / 2, full: Number(ring.style.opacity) === 1, near });
    }
    const largest = Math.max(...seen.filter(({ full }) => full).map(({ reach }) => reach)), half = moon.offsetWidth / 2;
    let least = null;
    for (const { frame, x, y, reach, full, near } of seen) for (const { text, left, right, top, bottom } of near) {
      const gap = Math.hypot(Math.max(left - x, 0, x - right), Math.max(top - y, 0, y - bottom)) - (full ? largest : reach) - half;
      if (!least || gap < least.gap) least = { gap, text, at: (frame - scene.start) / show.fps };
    }
    return least;
  }

  /** No word lies over the edge of a body, from the time when it can be read. And where the things of the scene stand. */
  function placesOf(index) {
    const scene = show.scenes[index], home = document.getElementById("plain"), element = home.querySelectorAll(".video-scene")[index], faults = new Set(), found = new Set();
    for (let frame = scene.start + (first(scene.kind) ? 30 : 0); frame < scene.start + scene.frames; frame += 5) {
      plain.seek(frame);
      const shapes = [...home.querySelectorAll(".video-body, .video-far")].filter((shape) => shape.style.display !== "none" && Number(shape.style.opacity || 1) > 0.05);
      for (const text of element.querySelectorAll(".video-word > span, .video-chip")) {
        if (Number(getComputedStyle(text.closest(".video-chips") || text).opacity) < 0.3) continue;
        const box = text.getBoundingClientRect(), pad = box.height * 0.2;
        const points = [box.left, (box.left + box.right) / 2, box.right].flatMap((x) => [box.top + pad, box.bottom - pad].map((y) => document.elementsFromPoint(x, y)));
        for (const shape of shapes) {
          const inside = points.filter((hit) => hit.some((node) => node.parentNode === shape)).length;
          if (inside && inside < points.length && !found.has(text)) faults.add(`"${text.textContent}" lies over the edge of the ${shape.classList.contains("video-far") ? "far body" : "body"} at ${((frame - scene.start) / show.fps).toFixed(1)} s of ${(scene.frames / show.fps).toFixed(1)} s`), found.add(text);
        }
      }
    }
    const ring = ringOf(scene, home, element);
    if (ring && ring.gap < limits.ring) faults.add(`only ${Math.round(ring.gap)} px between the ring and "${ring.text}" at ${ring.at.toFixed(1)} s; ${limits.ring} is the least`);
    plain.seek(scene.start + Math.round(scene.frames * 0.6));
    const middle = (part) => { const box = part.getBoundingClientRect(); return { x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2, top: box.top, size: box.width }; };
    // The place that the template gives, without the sway: that follows from the time in the film.
    const anchor = element.querySelector("[data-far]"), far = anchor?.offsetWidth ? middle(anchor) : null;
    return { faults: [...faults], ring, body: middle(home.querySelector(".video-body.is-first")), title: middle(element.querySelector(".video-title, [data-slot]")), far: far && far.top < height - 40 ? far : null };
  }
  return {
    pixelsOf, placesOf,
    async start() {
      stage = await VideoStage.create(show, root);
      return stage.problems();
    },
    async toPlaces() {
      film.remove();
      plain = await VideoStage.create(show, document.getElementById("plain"));
    },
  };
}

async function checkShow(browser, look, format) {
  const show = showOf(kit, format, look, cases);
  const context = await browser.newContext({ viewport: { width: show.width, height: show.height } });
  const page = await context.newPage();
  const place = `${look} ${format}`;
  page.on("pageerror", (error) => fail(place, `script error: ${error.message}`));
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8">${kitHtml(kit)}<style>body{margin:0;overflow:hidden}
.no-letters :is([data-slot],[data-chip],[data-frame],[data-body] [data-glyph]){color:transparent!important}
.only-grounds .video-stage>:not(.video-sky){visibility:hidden!important}</style></head><body><canvas id="film" content="drawable" width="${show.width}" height="${show.height}" style="display:block"><div id="stage" drawable></div></canvas><div id="plain"></div></body></html>`);
  if (!(await page.evaluate(() => "drawElementImage" in CanvasRenderingContext2D.prototype))) stop("this Edge has no HTML-in-Canvas; version 157 or later has it");
  await page.evaluate((look) => { document.documentElement.dataset.look = look; }, look);
  const name = (id) => { const scene = show.scenes.find((scene) => scene.id === id); return `${place} ${scene.kind}${scene.note ? ` (${scene.note})` : ""}`; };
  const problems = await page.evaluate(([source, ...given]) => { window.kitLab = (0, eval)(`(${source})`)(...given); return window.kitLab.start(); }, [lab.toString(), show, LIMITS, TIMES, Object.keys(kit.map.kinds).filter((kind) => kit.map.kinds[kind].place === "first")]);
  for (const problem of problems) fail(name(problem.scene), `${problem.slot || "scene"} ${problem.reason}`);

  const tokens = Object.entries(looks[look]).filter(([key]) => !/--(display|sans|mono)$/.test(key)).map(([, value]) => value);
  let pictures = 0;
  for (const [index, scene] of show.scenes.entries()) {
    const found = await page.evaluate(([index, tokens]) => window.kitLab.pixelsOf(index, tokens), [index, tokens]);
    for (const fault of found.faults) fail(name(scene.id), fault);
    for (const [what, value, note] of found.values) seen[what].push([value, `${name(scene.id)}${note ? ` ${note}` : ""}`]);
    seen.scenes++;
    pictures = found.pictures;
  }
  seen.pictures += pictures;

  await page.evaluate(() => window.kitLab.toPlaces());
  const forms = new Map();
  for (const [index, scene] of show.scenes.entries()) {
    const { faults, ring, ...form } = await page.evaluate((index) => window.kitLab.placesOf(index), index);
    for (const fault of faults) fail(name(scene.id), fault);
    if (ring) seen.ring.push([ring.gap, `${name(scene.id)} "${ring.text}"`]);
    if (!scene.note || scene.note.startsWith("composition")) forms.set(`${scene.kind} ${show.scenes.slice(0, index).filter(({ kind }) => kind === scene.kind).length % turnsOf(kit, scene.kind) + 1}`, { ...form, kind: scene.kind });
  }
  // Scenes of one kind can follow each other when the map allows two of them. Then they need two layouts.
  for (const kind of kindNames) {
    const own = [...forms].filter(([, form]) => form.kind === kind);
    if ((kit.map.kinds[kind].count?.[1] ?? 1) < 2) continue;
    own.forEach(([name, a], i) => {
      const [next, b] = own[(i + 1) % own.length], far = (what) => Math.hypot(a[what].x - b[what].x, a[what].y - b[what].y);
      if (far("body") + far("title") < LIMITS.moved) fail(place, `${name} and ${next} can follow each other and have the same layout`);
    });
  }
  // Each composition has its own far body, so a film does not show the same outline at its foot again and again.
  const hills = [...forms].filter(([, form]) => form.far);
  hills.forEach(([name, { far: a }], i) => hills.slice(i + 1).forEach(([other, { far: b }]) => {
    if (Math.abs(a.x - b.x) < 120 && Math.abs(a.top - b.top) < 60 && Math.abs(a.size / b.size - 1) < 0.15) fail(place, `${name} and ${other} have the same far body`);
  }));

  // One typeface for all the letters of a text, marks included.
  const devtools = await context.newCDPSession(page);
  await devtools.send("DOM.enable");
  await devtools.send("CSS.enable");
  const { root } = await devtools.send("DOM.getDocument");
  await page.addStyleTag({ content: ".video-scene{display:block!important}" });
  const { nodeIds } = await devtools.send("DOM.querySelectorAll", { nodeId: root.nodeId, selector: "#plain .video-word > span, #plain [data-chip], #plain [data-frame]" });
  const used = new Set((await Promise.all(nodeIds.map((nodeId) => devtools.send("CSS.getPlatformFontsForNode", { nodeId })))).flatMap(({ fonts }) => { if (new Set(fonts.map((font) => font.familyName)).size > 1) fail(place, `a word needs more than one typeface: ${fonts.map((font) => font.familyName).join(", ")}`); return fonts.map((font) => font.familyName); }));
  seen.fonts.set(look, new Set([...(seen.fonts.get(look) || []), ...used]));
  await context.close();
}

// One browser for each worker: the drawing of a browser runs in one process, so more pages in it gain nothing.
const started = Date.now(), work = lookNames.flatMap((look) => formats.map((format) => [look, format]));
let version = "";
await Promise.all(Array.from({ length: Math.min(work.length, Number(process.env.CHECK_JOBS) || Math.max(2, Math.floor(cpus().length / 4))) }, async () => {
  const browser = await launch();
  version = browser.version();
  while (work.length) await checkShow(browser, ...work.shift());
  await browser.close();
}));
console.log(`browser: Edge ${version}, ${seen.scenes} scenes, ${seen.pictures} pictures, ${Math.round((Date.now() - started) / 1000)} s`);
for (const [look, fonts] of seen.fonts) console.log(`  ${look}: ${[...fonts].join(", ")}`);
for (const [what, pick] of Object.entries(worst)) {
  const list = seen[what].sort((a, b) => (pick === Math.min ? a[0] - b[0] : b[0] - a[0]));
  if (list.length) console.log(`  ${what}: ${list[0][0].toFixed(2)} (${list[0][1]}); the limit is ${LIMITS[what]}`);
  if (process.env.VALUES) for (const [value, where] of list) console.log(`${what} ${value.toFixed(3)} ${where}`);
}

// ---------- the sheets ----------
if (options.sheets) {
  const browser = await launch();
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
  await browser.close();
}

for (const fault of [...new Set(faults)]) console.log(`FAIL ${fault}`);
console.log(faults.length ? `${new Set(faults).size} faults` : "all checks passed");
process.exit(faults.length ? 1 : 0);
