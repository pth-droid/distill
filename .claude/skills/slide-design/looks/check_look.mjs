#!/usr/bin/env node
// check_look.mjs - check a deck look before it is used on a shared screen. No dependencies.
//
//   node check_look.mjs presets.css [lookName] [--strict] [--brief]
//
// Reads every :root[data-look=NAME] block (light) and :root[data-look=NAME][data-theme=dark]
// block (dark, which must sit inside @media screen so print stays light), resolves var() and
// color-mix(), then checks for each look and mode:
//   - the token contract is complete (colours, data-1..5, --display/--sans/--mono)
//   - WCAG 2 contrast of the text pairs the layouts draw (4.5:1; 3:1 for the focus ring), with a
//     higher projector target for ink and muted text (a warning, not a failure)
//   - each data colour is at least 3:1 against --surface
//   - adjacent data colours stay apart under simulated deuteranopia, protanopia and tritanopia
//     (Machado, Oliveira & Fernandes 2009, severity 1.0, in linear RGB); distance is OKLab dE x100:
//     >= 8 ok, 6-8 warn, < 6 fail. Normal vision needs dE >= 15 between neighbours.
//   - --warning is not reused as a data colour
// Exit status: 0 all pass (warnings allowed), 1 a check failed (or a warning with --strict), 2 bad input.

import { readFileSync } from "node:fs";
import { basename } from "node:path";

// ---------- arguments ----------
const args = process.argv.slice(2);
const flags = new Set(args.filter(a => a.startsWith("--")));
const positional = args.filter(a => !a.startsWith("--"));
if (!positional.length || flags.has("--help")) {
  console.log("usage: node check_look.mjs <file.css> [lookName] [--strict] [--brief]\n" +
    "  --strict  treat warnings as failures\n  --brief   print only rows that warn or fail");
  process.exit(positional.length ? 0 : 2);
}
const [cssPath, onlyLook] = positional;
const STRICT = flags.has("--strict"), BRIEF = flags.has("--brief");

let css;
try { css = readFileSync(cssPath, "utf8"); }
catch (e) { console.error(`cannot read ${cssPath}: ${e.message}`); process.exit(2); }

// ---------- a small CSS reader: rules with their @media context ----------
function stripComments(s) { return s.replace(/\/\*[\s\S]*?\*\//g, ""); }

function matchBrace(s, open) { // index of the } that closes s[open] === "{"
  let depth = 0, quote = null;
  for (let i = open; i < s.length; i++) {
    const c = s[i];
    if (quote) { if (c === "\\") i++; else if (c === quote) quote = null; continue; }
    if (c === '"' || c === "'") quote = c;
    else if (c === "{") depth++;
    else if (c === "}" && --depth === 0) return i;
  }
  return -1;
}

function parseRules(s, media = [], out = []) {
  let i = 0;
  while (i < s.length) {
    const brace = s.indexOf("{", i), semi = s.indexOf(";", i);
    if (brace < 0) break;
    if (semi >= 0 && semi < brace && s.slice(i, semi).trim().startsWith("@")) { // @import, @charset...
      out.push({ at: s.slice(i, semi).trim(), media });
      i = semi + 1; continue;
    }
    const prelude = s.slice(i, brace).trim();
    const close = matchBrace(s, brace);
    if (close < 0) throw new Error(`unbalanced braces after "${prelude.slice(0, 60)}"`);
    const body = s.slice(brace + 1, close);
    if (/^@(media|supports|layer|container)\b/i.test(prelude)) parseRules(body, [...media, prelude], out);
    else if (prelude.startsWith("@")) out.push({ at: prelude, body, media });
    else out.push({ selector: prelude, body, media });
    i = close + 1;
  }
  return out;
}

function splitTop(s, sep) { // split on sep outside parentheses and quotes
  const parts = []; let depth = 0, quote = null, cur = "";
  for (const c of s) {
    if (quote) { cur += c; if (c === quote) quote = null; continue; }
    if (c === '"' || c === "'") quote = c;
    else if (c === "(") depth++;
    else if (c === ")") depth--;
    if (c === sep && depth === 0) { parts.push(cur); cur = ""; } else cur += c;
  }
  if (cur.trim()) parts.push(cur);
  return parts;
}

function declarations(body) {
  const map = {};
  for (const d of splitTop(body, ";")) {
    const k = d.indexOf(":");
    if (k < 0) continue;
    const prop = d.slice(0, k).trim();
    if (prop.startsWith("--")) map[prop] = d.slice(k + 1).trim();
  }
  return map;
}

// :root / html with attribute selectors -> {look, theme} or null
function readSelector(sel) {
  const m = sel.trim().replace(/\s+/g, "").match(/^(?::root|html)((?:\[[^\]]+\])*)$/i);
  if (!m) return null;
  const attrs = {};
  for (const a of m[1].matchAll(/\[([\w-]+)(?:=(["']?)([^\]"']*)\2)?\]/g)) attrs[a[1]] = a[3] ?? "";
  const extra = Object.keys(attrs).filter(k => k !== "data-look" && k !== "data-theme");
  if (extra.length) return null;
  return { look: attrs["data-look"] ?? null, theme: attrs["data-theme"] ?? null };
}

const appliesToScreen = media => media.every(m => !/^@media\b/i.test(m) || !/\bprint\b/i.test(m) || /\bscreen\b/i.test(m));
const screenOnly = media => media.some(m => /^@media\b[^{]*\bscreen\b/i.test(m) && !/\bprint\b/i.test(m));

// ---------- colour maths ----------
const clamp01 = x => Math.min(1, Math.max(0, x));
const toLin = c => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toGam = c => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);

function linToOklab([r, g, b]) {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
          1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
          0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s];
}
function oklabToLin([L, a, b]) {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3;
  return [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
         -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
         -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s];
}
// colours are kept as gamma-encoded sRGB triples in 0..1
const fromLin = lin => lin.map(c => clamp01(toGam(clamp01(c))));
const lin = rgb => rgb.map(toLin);
const oklab = rgb => linToOklab(lin(rgb));
const hex = rgb => "#" + rgb.map(c => Math.round(clamp01(c) * 255).toString(16).padStart(2, "0")).join("");

function luminance(rgb) { const [r, g, b] = lin(rgb); return 0.2126 * r + 0.7152 * g + 0.0722 * b; }
function contrast(a, b) { const x = luminance(a), y = luminance(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); }
// The same pair in a lit room: ambient light raises the screen's black to 15% of its white (linear light).
function litContrast(a, b) { const x = 0.15 + 0.85 * luminance(a), y = 0.15 + 0.85 * luminance(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); }
function deltaE(a, b) { const p = oklab(a), q = oklab(b); return 100 * Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]); }

// Machado, Oliveira & Fernandes (2009), severity 1.0, applied to linear RGB.
const CVD = {
  deutan: [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
  protan: [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
  tritan: [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
};
function simulate(rgb, kind) {
  const v = lin(rgb), M = CVD[kind];
  return fromLin(M.map(row => row[0] * v[0] + row[1] * v[1] + row[2] * v[2]));
}

// ---------- colour parsing ----------
const NAMED = { white: [1, 1, 1], black: [0, 0, 0] };
function num(tok, scale = 1) { // "50%" -> 0.5*scale... returns number
  tok = tok.trim();
  if (tok.endsWith("%")) return (parseFloat(tok) / 100) * scale;
  return parseFloat(tok);
}
function hueDeg(tok) {
  tok = tok.trim();
  const v = parseFloat(tok);
  if (tok.endsWith("turn")) return v * 360;
  if (tok.endsWith("rad")) return (v * 180) / Math.PI;
  return v;
}
function fnArgs(inner) { // "a b c / d" or "a, b, c, d" -> {parts, alpha}
  const [main, slashAlpha] = inner.split("/");
  let parts = main.includes(",") ? main.split(",").map(p => p.trim()) : main.trim().split(/\s+/);
  let alpha = slashAlpha === undefined ? null : num(slashAlpha);
  if (parts.length === 4) { alpha = num(parts[3]); parts = parts.slice(0, 3); }
  return { parts, alpha };
}
function parseColor(raw, resolve) {
  const v = resolve(raw).trim().toLowerCase();
  if (NAMED[v]) return NAMED[v];
  let m = v.match(/^#([0-9a-f]{3,8})$/);
  if (m) {
    let h = m[1];
    if (h.length === 3 || h.length === 4) h = [...h].map(c => c + c).join("");
    if (h.length !== 6 && h.length !== 8) throw new Error(`bad hex ${raw}`);
    if (h.length === 8 && h.slice(6) !== "ff") throw new Error(`${raw} is translucent; tokens must be opaque`);
    return [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16) / 255);
  }
  m = v.match(/^([a-z-]+)\((.*)\)$/s);
  if (!m) throw new Error(`cannot read colour "${raw}"`);
  const [, fn, inner] = m;
  if (fn === "color-mix") return colorMix(inner, resolve);
  const { parts, alpha } = fnArgs(inner);
  if (alpha !== null && alpha < 1) throw new Error(`${raw} is translucent; tokens must be opaque`);
  if (fn === "rgb" || fn === "rgba") return parts.slice(0, 3).map(p => clamp01(num(p, 255) / 255));
  if (fn === "hsl" || fn === "hsla") {
    const h = hueDeg(parts[0]), s = clamp01(num(parts[1], 100) / 100), l = clamp01(num(parts[2], 100) / 100);
    const f = n => { const k = (n + h / 30) % 12, a = s * Math.min(l, 1 - l); return l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)); };
    return [f(0), f(8), f(4)];
  }
  if (fn === "oklab") return fromLin(oklabToLin([num(parts[0]), num(parts[1], 0.4), num(parts[2], 0.4)]));
  if (fn === "oklch") {
    const L = num(parts[0]), C = num(parts[1], 0.4), H = (hueDeg(parts[2]) * Math.PI) / 180;
    return fromLin(oklabToLin([L, C * Math.cos(H), C * Math.sin(H)]));
  }
  throw new Error(`unsupported colour function ${fn}()`);
}
function colorMix(inner, resolve) {
  const [space, ...rest] = splitTop(inner, ",").map(s => s.trim());
  const sp = space.replace(/^in\s+/, "");
  if (rest.length !== 2) throw new Error(`color-mix needs two colours: ${inner}`);
  const items = rest.map(r => {
    const pm = r.match(/\s(\d+(?:\.\d+)?)%\s*$/) || r.match(/^(\d+(?:\.\d+)?)%\s/);
    const colour = pm ? r.replace(pm[0], " ").trim() : r;
    return { c: parseColor(colour, resolve), p: pm ? parseFloat(pm[1]) / 100 : null };
  });
  let [p1, p2] = [items[0].p, items[1].p];
  if (p1 === null && p2 === null) p1 = p2 = 0.5;
  else if (p1 === null) p1 = 1 - p2;
  else if (p2 === null) p2 = 1 - p1;
  const t = p2 / (p1 + p2);
  const mix = (a, b) => a.map((x, i) => x + (b[i] - x) * t);
  if (sp === "srgb") return mix(items[0].c, items[1].c);
  if (sp === "srgb-linear") return fromLin(mix(lin(items[0].c), lin(items[1].c)));
  if (sp === "oklab") return fromLin(oklabToLin(mix(oklab(items[0].c), oklab(items[1].c))));
  throw new Error(`color-mix space "${sp}" not supported (use srgb, srgb-linear or oklab)`);
}

// ---------- the contract ----------
const COLOUR_TOKENS = ["--paper", "--surface", "--ink", "--muted", "--line", "--accent", "--on-accent", "--tint",
  "--feature", "--on-feature", "--warning", "--warning-bg", "--inference", "--focus",
  "--data-1", "--data-2", "--data-3", "--data-4", "--data-5"];
const TYPE_TOKENS = ["--display", "--sans", "--mono"];
// [foreground, background, minimum, projector target]
const PAIRS = [
  ["--ink", "--surface", 4.5, 7], ["--ink", "--paper", 4.5, 7], ["--ink", "--tint", 4.5, 7],
  ["--muted", "--surface", 4.5, 5.5], ["--muted", "--tint", 4.5, 5.5],
  ["--accent", "--surface", 4.5, 4.5], ["--accent", "--tint", 4.5, 4.5],
  ["--on-accent", "--accent", 4.5, 4.5], ["--on-feature", "--feature", 4.5, 4.5],
  ["--warning", "--warning-bg", 4.5, 4.5], ["--warning", "--surface", 4.5, 4.5],
  ["--inference", "--surface", 4.5, 4.5], ["--focus", "--surface", 3, 3],
];
const DATA = [1, 2, 3, 4, 5].map(n => `--data-${n}`);
const GENERIC = /(^|,)\s*(serif|sans-serif|monospace|system-ui|ui-serif|ui-sans-serif|ui-monospace|ui-rounded|cursive|fantasy)\s*$/i;

// ---------- collect looks ----------
let rules;
try { rules = parseRules(stripComments(css)); }
catch (e) { console.error(`${cssPath}: ${e.message}`); process.exit(2); }

const fileProblems = [];
for (const r of rules) {
  if (r.at && /^@import/i.test(r.at)) fileProblems.push(`${r.at} - looks must not download anything`);
  if (r.at && /^@font-face/i.test(r.at) && /url\(/i.test(r.body || "")) fileProblems.push("@font-face with url() - use installed fonts only");
}

const base = {};                // plain :root tokens, inherited by every look
const looks = new Map();        // name -> {light:{}, dark:{}, darkOutsideScreen:bool, order}
for (const r of rules) {
  if (!r.selector) continue;
  for (const sel of splitTop(r.selector, ",")) {
    const s = readSelector(sel);
    if (!s) continue;
    if (!appliesToScreen(r.media)) continue;           // print-only overrides are not what the room sees
    const decl = declarations(r.body);
    if (!s.look) { if (!s.theme) Object.assign(base, decl); continue; }
    if (!looks.has(s.look)) looks.set(s.look, { light: {}, dark: {}, darkOutsideScreen: false, hasDark: false });
    const L = looks.get(s.look);
    if (s.theme === "dark") {
      Object.assign(L.dark, decl); L.hasDark = true;
      if (!screenOnly(r.media)) L.darkOutsideScreen = true;
    } else Object.assign(L.light, decl);
  }
}

if (!looks.size) { console.error(`${cssPath}: no :root[data-look=NAME] blocks found`); process.exit(2); }
if (onlyLook && !looks.has(onlyLook)) {
  console.error(`no look named "${onlyLook}" in ${basename(cssPath)}; found: ${[...looks.keys()].join(", ")}`);
  process.exit(2);
}

// ---------- checking ----------
const fmt = (x, d = 2) => x.toFixed(d).padStart(6);
const pad = (s, n) => String(s).padEnd(n);
const mark = st => ({ ok: "ok", warn: "WARN", fail: "FAIL" }[st]);
let totalFail = 0, totalWarn = 0;
const summary = [];

function checkMode(name, mode, tokens, extraProblems) {
  const lines = [], issues = { fail: 0, warn: 0 };
  const head = text => { if (!BRIEF) lines.push(text); };
  const row = (st, text) => {
    if (st !== "ok") issues[st]++;
    if (!BRIEF || st !== "ok") lines.push(`  ${pad(mark(st), 5)}${text}`);
  };
  const resolve = (raw, depth = 0) => { // expand var(--x, fallback) from this look's tokens
    if (depth > 20) throw new Error("var() loop");
    const at = raw.indexOf("var(");
    if (at < 0) return raw;
    let d = 0, end = -1;
    for (let i = at + 3; i < raw.length; i++) {
      if (raw[i] === "(") d++;
      else if (raw[i] === ")" && --d === 0) { end = i; break; }
    }
    if (end < 0) throw new Error(`unclosed var() in "${raw}"`);
    const [name, ...fallback] = splitTop(raw.slice(at + 4, end), ",");
    let val = tokens[name.trim()];
    if (val === undefined) {
      if (!fallback.length) throw new Error(`refers to ${name.trim()}, which is not defined`);
      val = fallback.join(",");
    }
    return resolve(raw.slice(0, at) + resolve(val, depth + 1) + raw.slice(end + 1), depth + 1);
  };
  for (const p of extraProblems) row("fail", p);

  const col = {};
  for (const t of COLOUR_TOKENS) {
    if (tokens[t] === undefined) { row("fail", `${t} is not defined`); continue; }
    try { col[t] = parseColor(tokens[t], resolve); }
    catch (e) { row("fail", `${t}: ${e.message}`); }
  }
  for (const t of TYPE_TOKENS) {
    const v = tokens[t];
    if (!v) { row("fail", `${t} is not defined`); continue; }
    if (!GENERIC.test(v.trim())) row("warn", `${t} should end with a generic family (serif, sans-serif, monospace, system-ui)`);
  }

  head("  text pairs                       ratio    min  target   lit room");
  for (const [fg, bg, min, target] of PAIRS) {
    if (!col[fg] || !col[bg]) continue;
    const r = contrast(col[fg], col[bg]);
    const st = r < min ? "fail" : r < target ? "warn" : "ok";
    row(st, `${pad(`${fg.slice(2)} on ${bg.slice(2)}`, 27)}${fmt(r)}  ${fmt(min, 1)}  ${fmt(target, 1)}  ${fmt(litContrast(col[fg], col[bg]))}${st === "warn" ? "  (below projector target)" : ""}`);
  }

  const data = DATA.map(t => col[t]);
  if (data.every(Boolean) && col["--surface"]) {
    head("  data on surface                  ratio    min");
    DATA.forEach((t, i) => {
      const r = contrast(data[i], col["--surface"]);
      row(r < 3 ? "fail" : "ok", `${pad(`${t.slice(2)} ${hex(data[i])}`, 27)}${fmt(r)}  ${fmt(3, 1)}`);
    });
    head("  neighbours, OKLab dE x100       normal  deutan  protan  tritan");
    for (let i = 0; i < 4; i++) {
      const a = data[i], b = data[i + 1];
      const n = deltaE(a, b);
      const sims = ["deutan", "protan", "tritan"].map(k => deltaE(simulate(a, k), simulate(b, k)));
      const worst = Math.min(...sims);
      const st = n < 15 || worst < 6 ? "fail" : worst < 8 ? "warn" : "ok";
      const why = n < 15 ? "  (too close for normal vision, need 15)" : worst < 6 ? "  (merges under CVD, need 6, aim 8)" : worst < 8 ? "  (close under CVD, aim 8)" : "";
      row(st, `${pad(`data-${i + 1} / data-${i + 2}`, 27)}${fmt(n, 1)}  ${fmt(sims[0], 1)}  ${fmt(sims[1], 1)}  ${fmt(sims[2], 1)}${why}`);
    }
    // Not graded: five colours cannot all stay apart under CVD, so name the pairs that merge.
    const merged = [];
    for (let i = 0; i < 5; i++) for (let j = i + 2; j < 5; j++) {
      const w = Math.min(...["deutan", "protan", "tritan"].map(k => deltaE(simulate(data[i], k), simulate(data[j], k))));
      if (w < 6) merged.push(`${i + 1}+${j + 1}`);
    }
    if (merged.length) head(`  note data ${merged.join(", ")} merge under some CVD: when they share a chart, label series directly`);
    if (col["--warning"]) {
      DATA.forEach((t, i) => {
        const d = deltaE(col["--warning"], data[i]);
        if (hex(col["--warning"]) === hex(data[i])) row("fail", `${t.slice(2)} is the --warning colour; status colours are not data series`);
        else if (d < 6) row("warn", `${t.slice(2)} is close to --warning (dE ${d.toFixed(1)}); keep status and data apart`);
      });
    }
  }
  totalFail += issues.fail; totalWarn += issues.warn;
  summary.push({ name, mode, fail: issues.fail, warn: issues.warn });
  return lines;
}

console.log(`check_look  ${basename(cssPath)}  ${onlyLook ? `look "${onlyLook}"` : `${looks.size} looks`}`);
for (const p of fileProblems) { console.log(`  FAIL ${p}`); totalFail++; }

for (const [name, L] of looks) {
  if (onlyLook && name !== onlyLook) continue;
  const light = { ...base, ...L.light };
  const lightLines = checkMode(name, "light", light, []);
  console.log(`\n${name}  light`); lightLines.forEach(l => console.log(l));
  const darkProblems = [];
  if (!L.hasDark) darkProblems.push(`no dark block (:root[data-look=${name}][data-theme=dark] inside @media screen)`);
  if (L.darkOutsideScreen) darkProblems.push("dark tokens sit outside @media screen; print must always use light");
  const darkLines = checkMode(name, "dark", { ...light, ...L.dark }, darkProblems);
  console.log(`\n${name}  dark`); darkLines.forEach(l => console.log(l));
}

console.log("\nsummary");
for (const s of summary) {
  const st = s.fail ? "FAIL" : s.warn ? "warn" : "pass";
  console.log(`  ${pad(st, 5)}${pad(`${s.name} ${s.mode}`, 22)}${s.fail} failed, ${s.warn} warnings`);
}
const failed = totalFail > 0 || (STRICT && totalWarn > 0);
console.log(failed ? `\n${totalFail} failed check(s)${STRICT && totalWarn ? `, ${totalWarn} warning(s) under --strict` : ""}.`
  : `\nall checks passed${totalWarn ? ` (${totalWarn} warning(s))` : ""}.`);
process.exit(failed ? 1 : 0);
