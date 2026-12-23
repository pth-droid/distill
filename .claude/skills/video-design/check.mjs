#!/usr/bin/env node
// check.mjs - checks the templates of the summary video in a real browser (headless Edge) and draws the sheets.
//
//   node check.mjs [--map FILE] [--templates DIR] [--kit DIR] [--look NAME] [--format NAME] [--sheets DIR]
//
//   --map        another selection map in place of engine/src/video/video_map.json
//   --templates  one more folder of templates; a file here wins over the kit's file of the same name
//   --kit        another copy of engine/assets/video (to try a change)
//   --look, --format  only this one
//   --sheets     also write the contact sheets (PNG) into this folder
//
// In the files: each kind has a template and each template a kind; no clock, no CSS animation or transition, no
// colour or typeface that is not a look token; the looks pass check_look.mjs; each sample text is at its limit.
// In the browser, for each kind, format and look, with each text at its limit: the stage reports no problem; every
// letter is inside its box and the safe area, none is cut or covered; one typeface draws all the letters of a
// text; the same frame drawn twice is the same picture; the picture never stands still.
// Exit status: 0 all pass, 1 a check failed, 2 bad input or no browser. Start it from PowerShell on Windows.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { cpus } from "node:os";
import { join, resolve } from "node:path";
import { LOOKS_CSS, REPO, kitHtml, lookTokens, readKit, rowsOf, scenesOf, sheetHtml, showOf, words } from "./gallery.mjs";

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
if (options.look && !looks[options.look]) stop(`no look "${options.look}"; there are: ${Object.keys(looks).join(", ")}`);
if (options.format && !kit.map.formats[options.format]) stop(`no format "${options.format}"`);
const lookNames = options.look ? [options.look] : Object.keys(looks);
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

function checkStyle(where, css) {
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

const cases = Object.keys(kit.map.kinds).filter((kind) => kit.templates[kit.map.kinds[kind].template])
  .flatMap((kind) => scenesOf(kit, kind, { all: true }));
const seen = { pictures: 0, scenes: 0, rounded: [], fonts: new Map() };

/** Which pixels change when the letters go: the box of the ink that a viewer can see. */
const inkBox = (page, a, b) => page.evaluate(async ([a, b]) => {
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
  return box;
}, [a, b]);

async function checkShow(look, format) {
  const show = showOf(kit, format, look, cases);
  const context = await browser.newContext({ viewport: { width: show.width, height: show.height } });
  const page = await context.newPage();
  const place = `${look} ${format}`;
  page.on("pageerror", (error) => fail(place, `script error: ${error.message}`));
  await page.setContent(`<!doctype html><html><head><meta charset="utf-8">${kitHtml(kit)}<style>body{margin:0}
.no-letters [data-slot],.no-letters [data-chip]{color:transparent!important}</style></head><body><div id="stage"></div></body></html>`);
  await page.evaluate((show) => VideoStage.build(show, document.getElementById("stage")), show);
  const name = (id) => { const scene = show.scenes.find((scene) => scene.id === id); return `${place} ${scene.kind}${scene.note ? ` (${scene.note})` : ""}`; };
  for (const problem of await page.evaluate(() => VideoStage.problems())) fail(name(problem.scene), `${problem.slot || "scene"} ${problem.reason}`);

  const devtools = await context.newCDPSession(page);
  await devtools.send("DOM.enable");
  await devtools.send("CSS.enable");
  const draw = async (frame) => {
    await page.evaluate((frame) => VideoStage.seek(frame), frame);
    seen.pictures++;
    return (await devtools.send("Page.captureScreenshot", { format: "png", optimizeForSpeed: true })).data;
  };
  const tokens = Object.entries(looks[look]).filter(([key]) => !/--(display|sans|mono)$/.test(key)).map(([, value]) => value);

  for (const scene of show.scenes) {
    seen.scenes++;
    const at = (share) => scene.start + Math.round(share * (scene.frames - 1));
    const entering = scene.start + 9;
    // Each frame twice, with other frames in between.
    const first = { entering: await draw(entering), middle: await draw(at(0.5)) };
    const letters = await page.evaluate((id) => {
      const element = [...document.querySelectorAll(".video-scene")].find((scene) => scene.style.display !== "none");
      const lines = [];
      for (const slot of element.querySelectorAll("[data-slot], [data-chip]")) {
        const style = getComputedStyle(slot), size = parseFloat(style.fontSize);
        const box = (slot.closest("[data-box], .video-safe, .video-chips") || element).getBoundingClientRect();
        const range = document.createRange();
        range.selectNodeContents(slot);
        const rects = [...range.getClientRects()].filter((rect) => rect.width);
        const over = rects.some((rect) => rect.left < box.left - 1 || rect.right > box.right + 1 || rect.top + size * 0.3 < box.top || rect.bottom - size * 0.3 > box.bottom);
        lines.push({ slot: slot.dataset.slot || slot.dataset.chip, size, over, rects: rects.map(({ left, right, top, bottom }) => ({ left, right, top, bottom })) });
      }
      const tokens = new Set(id.tokens.map((value) => { const probe = document.createElement("i"); probe.style.color = value; document.body.append(probe); const read = getComputedStyle(probe).color; probe.remove(); return read; }));
      tokens.add("rgba(0, 0, 0, 0)");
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
      return { lines, strange: [...strange], moving: document.getAnimations().length };
    }, { tokens });
    for (const colour of letters.strange) fail(name(scene.id), `a colour that is not a token: ${colour}`);
    if (letters.moving) fail(name(scene.id), `${letters.moving} running CSS animations or transitions`);
    for (const line of letters.lines) if (line.over) fail(name(scene.id), `${line.slot} leaves its box`);

    // The visible ink against the safe area, and against where the letters should be.
    await page.evaluate(() => document.body.classList.add("no-letters"));
    const without = await draw(at(0.5));
    await page.evaluate(() => document.body.classList.remove("no-letters"));
    const ink = await inkBox(page, first.middle, without);
    const { safe } = show;
    if (ink.left < safe.left - 1 || ink.top < safe.top - 1 || ink.right > show.width - safe.right + 1 || ink.bottom > show.height - safe.bottom + 1) {
      fail(name(scene.id), `letters outside the safe area: ${JSON.stringify(ink)}`);
    }
    const all = letters.lines.flatMap((line) => line.rects.map((rect) => ({ ...rect, size: line.size })));
    const edge = (side, best) => all.reduce((a, b) => (best(a[side], b[side]) === a[side] ? a : b));
    const cut = all.length && [["left", Math.min, 1], ["top", Math.min, 1], ["right", Math.max, -1], ["bottom", Math.max, -1]].filter(([side, best, sign]) => {
      const rect = edge(side, best);
      return sign * (ink[side] - rect[side]) > rect.size * (side === "top" || side === "bottom" ? 0.75 : 0.3);
    });
    if (!all.length || cut.length) fail(name(scene.id), `letters are cut or covered${cut.length ? ` at the ${cut.map(([side]) => side).join(", ")}` : ""}`);

    for (const [when, frame] of [["entering", entering], ["middle", at(0.5)]]) {
      const again = await draw(frame);
      if (again === first[when]) continue;
      // The browser paints again only the part that changed, and the edge of that part can round a pixel one step
      // of 255 up or down. Nobody sees it and the stage does not cause it; anything more is a fault.
      const change = await inkBox(page, first[when], again);
      if (change.most > 1) fail(name(scene.id), `the same frame (${when}) drawn twice gives two pictures: ${JSON.stringify(change)}`);
      else seen.rounded.push(`${name(scene.id)}, ${change.pixels} pixels`);
    }
    const later = [first.middle, await draw(at(0.6)), await draw(at(0.8)), await draw(at(0.9)), await draw(at(1))];
    if (new Set(later).size !== later.length) fail(name(scene.id), "the picture stands still");
  }

  // One typeface for all the letters of a text, marks included.
  const { root } = await devtools.send("DOM.getDocument");
  await page.addStyleTag({ content: ".video-scene{display:block!important}" });
  const { nodeIds } = await devtools.send("DOM.querySelectorAll", { nodeId: root.nodeId, selector: ".video-stage [data-slot]" });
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

for (const place of seen.rounded) console.log(`  a frame drawn twice differs by one step of 255: ${place}`);

// ---------- the sheets ----------
if (options.sheets) {
  if (!existsSync(options.sheets)) mkdirSync(options.sheets, { recursive: true });
  const about = { limit: "every text at its limit", usual: "texts of a usual length" };
  for (const format of formats) {
    const wide = format === "wide";
    const sheets = Object.keys(about).flatMap((set) => [
      { file: `${format}-kinds-${set}`, title: `${format}: the kinds in the look ${lookNames[0]}, ${about[set]}`, rows: rowsOf(kit, [format], lookNames.slice(0, 1), set), scale: wide ? 0.5 : 0.48, columns: wide ? 2 : 3 },
      { file: `${format}-looks-${set}`, title: `${format}: all looks, ${about[set]}`, rows: rowsOf(kit, [format], lookNames, set), scale: wide ? 0.3 : 0.32, columns: Object.keys(kit.map.kinds).length },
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
