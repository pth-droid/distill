#!/usr/bin/env node
// gallery.mjs - every template of the summary video, in both formats and all looks, as one HTML page.
//
//   node gallery.mjs OUT.html [--texts limit|usual]
//
// The page needs no server: open it in Edge or Chrome, press Play or move the slider. check.mjs uses the same
// functions. The kit is read from the repository; this folder holds no copy of a template.

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
export const REPO = resolve(here, "../../..");
export const LOOKS_CSS = join(REPO, "engine/assets/reader/slide-looks.css");
const FONT = join(REPO, "ui/fonts/bricolage-grotesque.woff2");

/** The kit: the map, the stage and the templates by file name. `extra` is one more folder of templates. */
export function readKit({ map, kit, extra } = {}) {
  const folder = kit || join(REPO, "engine/assets/video");
  const templates = {};
  for (const from of [join(folder, "templates"), extra]) {
    if (!from) continue;
    if (!existsSync(from)) throw new Error(`no folder ${from}`);
    for (const name of readdirSync(from)) templates[name] = readFileSync(join(from, name), "utf8");
  }
  return {
    map: JSON.parse(readFileSync(map || join(REPO, "engine/src/video/video_map.json"), "utf8")),
    css: readFileSync(join(folder, "stage.css"), "utf8"),
    js: readFileSync(join(folder, "stage.js"), "utf8"),
    looks: readFileSync(LOOKS_CSS, "utf8"),
    samples: JSON.parse(readFileSync(join(here, "samples.json"), "utf8")),
    templates,
  };
}

/** The light tokens of each look: {forest: {"--paper": "#f6f5f1", ...}, ...}. */
export function lookTokens(css) {
  const looks = {};
  for (const [, name, body] of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/:root\[data-look=([\w-]+)\]\{([^}]*)\}/g)) {
    looks[name] = Object.fromEntries([...body.matchAll(/(--[\w-]+):([^;]+)/g)].map(([, key, value]) => [key, value.trim()]));
  }
  return looks;
}

export const words = (text) => text.split(/\s+/).filter(Boolean).length;

/** A text exactly at the limit of its slot, made from the passage: long real words. */
function atLimit(limit, passage) {
  if (limit.words) return Array.from({ length: limit.words }, (_, i) => passage.split(" ")[i % words(passage)]).join(" ");
  let text = passage;
  while (text.length < limit.characters) text += ` ${passage}`;
  return text.slice(0, limit.characters).replace(/ $/, "g");
}

function textsOf(kit, kind, set, written = {}) {
  return Object.fromEntries(Object.entries(kit.map.kinds[kind].slots).map(([slot, limit]) => {
    if (written[slot]) return [slot, written[slot]];
    const text = atLimit(limit, kit.samples.passage);
    return [slot, limit.items ? Array(limit.items[1]).fill(text) : text];
  }));
}

/** How many compositions the template of a kind has: <style data-turns="4">. */
export const turnsOf = (kit, kind) => Number(/<style[^>]*data-turns="(\d+)"/.exec(kit.templates[kit.map.kinds[kind].template] || "")?.[1] || 1);

/** The scenes that show a kind, one for each composition. `all` adds what the check needs: a full box, the fewest items, an empty
    optional text, and capitals. */
export function scenesOf(kit, kind, { set = "limit", all = false } = {}) {
  const entry = kit.map.kinds[kind];
  const several = [kit.samples[set][kind]].flat();
  const list = Array.from({ length: turnsOf(kit, kind) }, (_, i) => ({ note: i ? `composition ${i + 1}` : "", texts: textsOf(kit, kind, set, several[i % several.length]) }));
  const { texts } = list[0];
  // A short headline of two lines: it gets so large that it fills its box, with the marks of its capital at the top.
  const full = kit.samples.full?.[kind];
  if (all && full) list.push(...Array.from({ length: turnsOf(kit, kind) }, (_, i) => ({ note: `full box, composition ${i + 1}`, texts: textsOf(kit, kind, set, full) })));
  for (const [slot, limit] of Object.entries(entry.slots)) {
    if (all && limit.items) list.push({ note: "fewest items", texts: { ...texts, [slot]: texts[slot].slice(0, limit.items[0]) } });
    if (all && limit.characters) list.push({ note: `${slot} in capitals`, texts: { ...texts, [slot]: texts[slot].toUpperCase() } });
    const optional = new RegExp(`data-optional[^>]*>(?:(?!data-slot)[\\s\\S])*data-slot="${slot}"`);
    if (all && optional.test(kit.templates[entry.template] || "")) list.push({ note: `no ${slot}`, texts: { ...texts, [slot]: "" } });
  }
  const unit = entry.grounds === "unit";
  return list.map(({ note, texts }) => ({
    kind, note, texts,
    label: unit || entry.grounds === "main_conclusion" ? "Không chắc chắn" : null,
    source: unit ? "Nguồn 1:12:34" : null,
  }));
}

/** The show of plan section 3.4, with the reading times of the map. */
export function showOf(kit, format, look, scenes, colours = {}) {
  const { timing, formats, kinds } = kit.map;
  let start = 0;
  const timed = scenes.map((scene, i) => {
    const letters = Object.values(scene.texts).flat().join("").replace(/\s/g, "").length;
    const seconds = Math.max(timing.least_seconds, letters / timing.letters_per_second + timing.reading_extra_seconds);
    const placed = { id: `s${String(i + 1).padStart(2, "0")}`, ...scene, start, frames: Math.ceil(seconds * timing.fps) };
    start += placed.frames;
    return placed;
  });
  return {
    format, width: formats[format].width, height: formats[format].height, safe: formats[format].safe,
    fps: timing.fps, frames: start, look, colours, language: "vi",
    kinds: Object.fromEntries(Object.entries(kinds).map(([name, kind]) => [name, { motion: kind.motion, sizes: kind.sizes[format] }])),
    scenes: timed,
  };
}

/** The head of a page that can draw: styles, templates and the stage, all inside the page. */
export function kitHtml(kit) {
  const font = `data:font/woff2;base64,${readFileSync(FONT).toString("base64")}`;
  const templates = Object.entries(kit.map.kinds)
    .filter(([, entry]) => kit.templates[entry.template])
    .map(([kind, entry]) => `<template data-kind="${kind}">${kit.templates[entry.template]}</template>`);
  return `<style>${kit.looks}</style><style>${kit.css.replace('url("bricolage-grotesque.woff2")', `url("${font}")`)}</style>` +
    `${templates.join("")}<script>${kit.js}</script>`;
}

/** A page of small stages. `rows`: [{title, cells: [{title, show, scene}]}]; a cell shows one scene of its show. */
export function sheetHtml(kit, { title, rows, scale, columns, controls = false }) {
  const data = JSON.stringify(rows.flatMap((row) => row.cells.map((cell) => ({ show: cell.show, scene: cell.scene })))).replace(/</g, "\\u003c");
  let n = 0;
  const body = rows.map((row) => `<h2>${row.title}</h2><div class="row">${row.cells.map(({ title, show }) =>
    `<figure><div class="place" style="width:${show.width * scale}px;height:${show.height * scale}px"><div id="stage-${n++}" style="transform:scale(${scale});transform-origin:0 0"></div></div><figcaption>${title}</figcaption></figure>`).join("")}</div>`).join("");
  return `<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>${title}</title>${kitHtml(kit)}<style>
body{margin:0;padding:40px;width:max-content;background:#8d9296;color:#101214;font:16px/1.4 "Segoe UI",sans-serif}
/* Only the headings of this page: a title of a scene is an h2 too. */
body>h1{margin:0 0 8px;font-size:30px}body>h2{margin:28px 0 12px;font-size:22px}
.row{display:grid;grid-template-columns:repeat(${columns},max-content);gap:24px}figure{margin:0}.place{overflow:hidden}figcaption{margin-top:6px}
.controls{position:sticky;top:0;left:0;z-index:1;display:flex;gap:16px;align-items:center;padding:12px 0;background:inherit}.controls input{width:480px}
</style></head><body><h1>${title}</h1>${controls ? '<div class="controls"><button id="play">Play</button><label>Time in the scene <input id="time" type="range" min="0" max="1000" value="800"></label></div>' : ""}${body}
<script>(async () => {
  const cells = ${data};
  const stages = [];
  for (const [i, { show }] of cells.entries()) stages.push(await VideoStage.create(show, document.getElementById('stage-' + i)));
  const at = (share) => stages.forEach((stage, i) => {
    const { start, frames } = cells[i].show.scenes[cells[i].scene];
    stage.seek(start + Math.round(share * (frames - 1)));
  });
  at(0.8);
  window.sheetProblems = stages.flatMap((stage) => stage.problems());
  const time = document.getElementById('time');
  if (time) {
    time.oninput = () => at(time.value / 1000);
    let from = 0;
    const step = (now) => {
      if (!from) return;
      const share = ((now - from) / 6000) % 1;
      time.value = share * 1000; at(share); requestAnimationFrame(step);
    };
    document.getElementById('play').onclick = () => { from = from ? 0 : performance.now(); requestAnimationFrame(step); };
  }
  window.sheetReady = true;
})();</script></body></html>`;
}

/** Rows for a sheet: one row for each look and format, one cell for each composition, in the order of a film. */
export function rowsOf(kit, formats, looks, set) {
  const tokens = lookTokens(kit.looks);
  const scenes = Object.keys(kit.map.kinds).flatMap((kind) => scenesOf(kit, kind, { set }));
  return looks.flatMap((look) => formats.map((format) => {
    const show = showOf(kit, format, look, scenes, tokens[look]);
    return { title: `${look}, ${format}`, cells: scenes.map(({ kind, note }, scene) => ({ title: note ? `${kind}, ${note}` : kind, show, scene })) };
  }));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  const at = args.indexOf("--texts");
  const set = at >= 0 ? args.splice(at, 2)[1] : "limit";
  if (args.length !== 1 || !["limit", "usual"].includes(set)) {
    console.error("usage: node gallery.mjs OUT.html [--texts limit|usual]");
    process.exit(2);
  }
  const kit = readKit();
  const rows = rowsOf(kit, Object.keys(kit.map.formats), Object.keys(lookTokens(kit.looks)), set);
  writeFileSync(args[0], sheetHtml(kit, { title: "Summary video: all templates", rows, scale: 0.25, columns: rows[0].cells.length, controls: true }));
  console.log(`wrote ${resolve(args[0])}`);
}
