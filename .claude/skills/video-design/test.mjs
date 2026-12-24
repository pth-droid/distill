// The tests of the kit: the stage, the recipe "add a template" (AC-V25), and that check.mjs can fail.
//
//   node --test .claude/skills/video-design/test.mjs      (on Windows from PowerShell; needs Edge)

import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { after, before, describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { REPO, kitHtml, lookTokens, readKit, scenesOf, sheetHtml, showOf } from "./gallery.mjs";

const CHECK = join(dirname(fileURLToPath(import.meta.url)), "check.mjs");
const scratch = mkdtempSync(join(tmpdir(), "distill-video-kit-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const run = (...args) => new Promise((done) => {
  execFile(process.execPath, args, { encoding: "utf8" }, (error, out, err) => done({ code: error ? error.code : 0, out: out + err }));
});
const check = (...args) => run(CHECK, "--look", "forest", ...args);
const film = (...args) => run(join(dirname(CHECK), "film.mjs"), ...args);

/** A copy of the kit with one file changed. */
function brokenKit(name, file, change) {
  const folder = join(scratch, name);
  cpSync(join(REPO, "engine/assets/video"), folder, { recursive: true });
  const path = join(folder, file), text = readFileSync(path, "utf8"), changed = change(text);
  assert.notEqual(changed, text, "the change did nothing");
  writeFileSync(path, changed);
  return folder;
}

// The parts run side by side, and each of them starts few browsers: the whole run takes a few minutes and leaves room for
// other work on the computer.
// TEST_JOBS=1 keeps the number of browsers small when other work needs the computer.
const jobs = Number(process.env.TEST_JOBS) || 4;
describe("the kit", { concurrency: Math.min(3, jobs) }, () => {
describe("the recipe: one map entry and one template file", { concurrency: true }, () => {
  const map = JSON.parse(readFileSync(join(REPO, "engine/src/video/video_map.json"), "utf8"));
  map.kinds.pair = {
    place: "middle", count: [0, 2], units: [1, 1], grounds: "unit", use_when: "Two things stand against each other.", avoid_when: "", use_instead: ["idea"],
    slots: { left: { words: 6 }, right: { words: 6 } }, say: true, template: "pair.html", motion: "stagger",
    sizes: { upright: { left: [90, 48], right: [90, 48] }, wide: { left: [84, 44], right: [84, 44] } },
  };
  const mapFile = join(scratch, "map.json"), folder = join(scratch, "more"), empty = join(scratch, "empty");
  writeFileSync(mapFile, JSON.stringify(map));
  mkdirSync(folder); mkdirSync(empty);
  writeFileSync(join(folder, "pair.html"), `<style data-turns="2">
/* Two things, one above the other, or side by side. */
.half{position:absolute;left:var(--safe-left);right:var(--safe-right);height:380px}
.one{top:var(--top)}.two{top:720px}
.video-chips{bottom:auto;top:1130px}
.ball{left:-160px;top:1290px;width:760px;--rise:30}
.hill{left:500px;top:1560px;width:1500px;--rise:30}
:scope[data-turn="1"]{
  .ball{left:560px;top:300px;width:460px}
  .hill{left:-900px;top:1590px;width:1900px}
  .one{top:800px;height:260px}.two{top:1100px;height:230px}
  .video-chips{top:1362px}
}
:scope[data-format=wide]{
  .half{right:auto;top:var(--top);width:760px}
  .two{left:1020px}
  .ball{left:1200px;top:700px;width:560px}
  .hill{left:-500px;top:960px;width:1500px}
  .video-chips{top:700px}
}
:scope[data-turn="1"][data-format=wide]{
  .half{top:560px;height:260px}
  .ball{left:200px;top:210px;width:280px}
  .hill{left:700px;top:1000px;width:1900px}
  .video-chips{top:850px}
}
</style>
<div class="hill" data-far></div><div class="ball" data-body></div>
<div class="half one" data-box><h2 class="video-title" data-slot="left"></h2></div>
<div class="half two" data-box><h2 class="video-title" data-slot="right"></h2></div>`);

  test("the new kind is drawn and passes, with no other change", async () => {
    const sheets = join(scratch, "sheets");
    const { code, out } = await check("--map", mapFile, "--templates", folder, "--kind", "pair", "--sheets", sheets);
    assert.equal(code, 0, out);
    assert.match(out, /7 templates, 7 kinds, 0 faults/);
    assert.equal(readFileSync(join(sheets, "upright-kinds-limit.png")).subarray(1, 4).toString(), "PNG");
  });
  test("a kind without its file is a fault", async () => {
    const { code, out } = await check("--map", mapFile, "--templates", empty, "--format", "wide", "--kind", "source");
    assert.equal(code, 1, out);
    assert.match(out, /pair: no template file "pair.html"/);
  });
  test("a file without its kind is a fault", async () => {
    const { code, out } = await check("--templates", folder, "--format", "wide", "--kind", "source");
    assert.equal(code, 1, out);
    assert.match(out, /pair.html: no kind in the map/);
  });
});

describe("the check fails when a rule is broken", { concurrency: jobs }, () => {
  const style = (css) => (text) => text.replace("</style>", `${css}\n</style>`);
  const swap = (from, to) => (text) => text.replace(from, to);
  const P = "element.style.setProperty('--p', clamp(since";
  const FAR = ".hill{left:-470px;top:1470px;width:1060px";
  const HOLDER = ".holder{left:127px;top:322px;width:256px;--ring:1}"; // The small body of the second composition.
  for (const [name, kind, file, change, expected] of [
    ["text outside its box", "idea", "templates/idea.html", style(".second p{margin-left:300px;width:900px}"), /support outside_box/],
    ["text outside the safe area", "hook", "templates/hook.html", style(".video-safe{left:20px}"), /letters outside the safe area/],
    ["text that is cut", "hook", "templates/hook.html", style(".video-title{clip-path:inset(0 40% 0 0)}"), /letters are cut or covered at the right/],
    ["text at the edge of a body", "quote", "templates/quote.html", style(".light{top:1000px!important}"), /quote.*: ".+" lies over the edge of the body/],
    ["two texts that nearly touch", "idea", "templates/idea.html", swap("top:1352px", "top:1318px"), /only -?\d+ px between support and label/],
    ["a title right above its text", "idea", "stage.js", (js) => swap("const NEAR = 0.6;", "const NEAR = -1;")(swap("if (!inside(line, box))", "if (false)")(js)), /idea \(three lines, composition \d\): only -?\d\.\d+ of the title's size between headline and support/],
    ["a ring that touches the headline", "idea", "templates/idea.html", swap(HOLDER, ".holder{left:110px;top:330px;width:290px;--ring:1}"), /idea \(full box, composition 2\): only -?\d+ px between the ring and "Ẩm"/],
    ["a CSS transition", "quote", "templates/quote.html", style(".light{transition:opacity 1s}"), /quote.html: a CSS animation or transition/],
    ["a CSS animation in the stage", "hook", "stage.css", (css) => `${css}@keyframes x{to{opacity:0}}`, /stage.css: a CSS animation or transition/],
    ["a script in a template", "hook", "templates/hook.html", (text) => `${text}<script>1</script>`, /hook.html: a script/],
    ["a clock in the stage", "hook", "stage.js", swap(P, `element.style.setProperty('--now', performance.now() % 7); ${P}`), /stage.js: a clock/],
    ["a picture that depends on the way to the frame", "hook", "stage.js", (js) => swap(P, `element.style.marginLeft = \`\${(turn++ % 7) * 9}px\`; ${P}`)(swap("function pose(", "let turn = 0;\n  function pose(")(js)), /drawn twice gives two pictures/],
    ["a colour that is not a token", "idea", "templates/idea.html", style(".holder{background:#c00}"), /idea.html: a colour that is not a token: "background: #c00"/],
    ["a named colour", "idea", "templates/idea.html", style(".holder{background:teal}"), /idea.html: a colour that is not a token/],
    ["a colour that is mixed with no token", "hook", "stage.css", swap("var(--tint) 74%", "red 74%"), /stage.css: a colour that is not a token/],
    ["a colour in the stage", "hook", "stage.js", swap("const rgb = (colour) =>", "const red = 'rgb(200, 0, 0)';\n  const rgb = (colour) =>"), /stage.js: a colour that is not a token/],
    ["a white ground", "idea", "stage.css", (css) => css.replace(/--(cream|peach|dawn|mist|leaf):[^;}]+/g, "--$1:var(--surface)"), /of the picture is white or nearly white/],
    ["a ground of one tone", "takeaway", "stage.js", (js) => swap("let share = strength;", "let share = 0;")(swap("[from, to].map((end) => away", "[from, from].map((end) => away")(js)), /takeaway: the ground is nearly one flat colour/],
    ["a scene that stands still", "takeaway", "stage.js", (js) => swap("const time = frame / fps,", "const time = 0,")(js).replaceAll("--rise", "--none"), /takeaway: the picture nearly stands still/],
    ["text without contrast to what is behind it", "quote", "templates/quote.html", style(".video-title{color:var(--strong)}"), /quote has a contrast of/],
    ["a number without contrast to its body", "steps", "templates/steps.html", style(".video-sign{color:var(--strong)!important}"), /number has a contrast of .*; 3 is the least/],
    ["two scenes of a kind with one layout", "idea", "stage.js", swap(/element\.dataset\.turn = [^;]+;/, "element.dataset.turn = 0;"), /idea 1 and idea 2 can follow each other and have the same layout/],
    ["the same far body again", "idea", "templates/idea.html", swap(FAR, ".hill{left:600px;top:1410px;width:900px"), /idea 2 and idea 3 have the same far body/],
  ]) {
    test(name, async () => {
      const { code, out } = await check("--kit", brokenKit(name.replace(/\W+/g, "-"), file, change), "--format", "upright", "--kind", kind);
      assert.equal(code, 1, out);
      assert.match(out, expected);
    });
  }
});

// After the encoder: the limits are for a film of 90 seconds, so this one is short but has the same bit rate.
describe("the film after its encoder", { concurrency: Math.min(2, jobs) }, () => {
  const short = ["--look", "slate", "--format", "wide", "--seconds", "4"];
  test("the film moves and has no bands", async () => {
    const { code, out } = await film(...short);
    assert.equal(code, 0, out);
  });
  test("lights in five steps are bands", async () => {
    const { code, out } = await film(...short, "--kit", brokenKit("bands", "stage.js", (js) => js.replace(/const FADE = .+;/, "const FADE = [[0, 1], [20, 1], [20.1, 0.8], [40, 0.8], [40.1, 0.55], [60, 0.55], [60.1, 0.3], [80, 0.3], [80.1, 0.1], [100, 0.1]];")));
    assert.equal(code, 1, out);
    assert.match(out, /bands in the ground/);
  });
  test("a film that stands still", async () => {
    const { code, out } = await film(...short, "--kit", brokenKit("still", "stage.js", (js) => js.replace("const time = frame / fps,", "const time = 0,").replaceAll("--rise", "--none").replaceAll("--grow", "--none")));
    assert.equal(code, 1, out);
    assert.match(out, /the film stands still/);
  });
});

describe("the stage", { concurrency: 1 }, () => {
  const kit = readKit();
  let browser, page;
  before(async () => {
    const from = [REPO, process.env.NODE_PATH].filter(Boolean).map((folder) => { try { return createRequire(join(folder, "x.js"))(folder === REPO ? "playwright-core" : join(folder, "playwright-core")); } catch { return null; } }).find(Boolean);
    browser = await from.chromium.launch({ channel: "msedge", headless: true });
    page = await browser.newPage({ viewport: { width: 1080, height: 1920 } });
    await page.setContent(`<!doctype html><meta charset="utf-8">${kitHtml(kit)}<body style="margin:0"><div id="stage"></div>`);
  });
  after(() => browser?.close());
  const build = async (scenes, format = "upright", look = "maroon") => {
    const show = showOf(kit, format, look, scenes);
    const problems = await page.evaluate(async (show) => { await VideoStage.build(show, document.getElementById("stage")); return VideoStage.problems(); }, show);
    return { show, problems };
  };
  // A film with every kind, and four ideas.
  const film = (set) => {
    const all = (kind) => scenesOf(kit, kind, { set }), ideas = all("idea");
    return [...all("hook"), ideas[0], ideas[1], all("steps")[0], all("quote")[0], ideas[2], ideas[3], ...all("takeaway"), ...all("source")];
  };
  const hook = (line) => ({ kind: "hook", texts: { line }, label: null, source: null });
  const size = (slot) => page.evaluate((slot) => parseFloat(getComputedStyle(document.querySelector(`[data-slot=${slot}]`)).fontSize), slot);

  test("a short text gets the largest size of the map and a long one a smaller size", async () => {
    const [largest, smallest] = kit.map.kinds.hook.sizes.upright.line;
    await build([hook("Vì sao?")]);
    assert.equal(await size("line"), largest);
    const { problems } = await build(scenesOf(kit, "hook"));
    assert.deepEqual(problems, []);
    assert.ok((await size("line")) < largest && (await size("line")) >= smallest);
  });
  test("a text that cannot fit is a problem of its scene and slot; it stays whole", async () => {
    const line = "nghiêng ngả nghiêm trọng ".repeat(40).trim();
    const { problems } = await build([hook("Vì sao?"), hook(line)]);
    assert.deepEqual(problems, [{ scene: "s02", slot: "line", reason: "outside_box" }]);
    assert.equal(await page.evaluate(() => document.querySelectorAll("[data-slot=line]")[1].textContent), line);
  });
  // The room between a title and the text below it, as a share of the size of the title: from the line on which its last
  // letters stand to the top of a capital in the text. Side by side they have none.
  const rooms = (show) => page.evaluate((show) => {
    const pen = document.createElement("canvas").getContext("2d");
    const linesOf = (element) => {
      const style = getComputedStyle(element), range = document.createRange(), walk = document.createTreeWalker(element, NodeFilter.SHOW_TEXT), rects = [];
      pen.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      const ink = pen.measureText("H");
      while (walk.nextNode()) { range.selectNodeContents(walk.currentNode); rects.push(...[...range.getClientRects()].filter((rect) => rect.width)); }
      const stands = rects.map((rect) => rect.top + ink.fontBoundingBoxAscent);
      return { size: parseFloat(style.fontSize), lines: new Set(stands.map(Math.round)).size, foot: Math.max(...stands), head: Math.min(...stands) - ink.actualBoundingBoxAscent, left: Math.min(...rects.map((rect) => rect.left)), right: Math.max(...rects.map((rect) => rect.right)) };
    };
    return [...document.querySelectorAll(".video-scene")].map((scene, i) => {
      VideoStage.seek(show.scenes[i].start + Math.round(show.scenes[i].frames * 0.6)); // The words stand still.
      const title = linesOf(scene.querySelector(".video-title"));
      const below = [...scene.querySelectorAll(".video-text")].map(linesOf).filter((text) => text.left < title.right && title.left < text.right);
      return { lines: title.lines, room: Math.min(...below.map((text) => (text.head - title.foot) / title.size)) };
    });
  }, show);
  // One to the most lines, in both languages; two of them come from real films.
  const titles = ["Ẩm độ", "Queues", "Dùng hàng chung", "Khách đến không đều", "Quầy càng bận, hàng càng dễ dài", "Make service times more even", "One delay affects people behind", "Truyền thông thường khuếch trương những nghiên cứu", "Internationalization requires organizational responsibility"];
  const texts = ["Khi quầy gần kín, thời gian chờ có thể tăng vọt.", "Customers can have their card ready before their turn.", kit.samples.limit.idea.support];
  const pairs = {
    idea: titles.flatMap((headline) => texts.flatMap((support) => Array(4).fill({ headline, support }))),
    steps: titles.slice(0, 7).flatMap((title) => [kit.samples.limit.steps.step, kit.samples.usual.steps.step.slice(0, 2)].flatMap((step) => Array(2).fill({ title, step }))),
    source: [...titles, scenesOf(kit, "source")[0].texts.title].map((title) => ({ title, source: "Xưởng Rang Buổi Sáng" })),
  };
  for (const [kind, list] of Object.entries(pairs)) test(`${kind}: between a title and the text below it stays 0.6 of the title's size, in every look, format and composition`, async () => {
    const near = [], lines = new Set();
    for (const look of Object.keys(lookTokens(kit.looks))) for (const format of Object.keys(kit.map.formats)) {
      const { show, problems } = await build(list.map((texts) => ({ kind, texts, label: "Không chắc chắn", source: "Nguồn 1:12:34" })), format, look);
      assert.deepEqual(problems, []);
      (await rooms(show)).forEach((found, i) => { lines.add(found.lines); if (found.room < 0.59) near.push(`${look} ${format} ${i % (kind === "idea" ? 4 : kind === "steps" ? 2 : 1) + 1}: ${found.room.toFixed(2)}, ${found.lines} lines, "${Object.values(list[i])[0]}"`); });
    }
    assert.ok(lines.has(1) && lines.has(2) && lines.has(3), [...lines].join());
    assert.deepEqual(near, []);
  });
  test("a short line between two longer ones: the title gets a little smaller when it then breaks better, and stays when not", async () => {
    const lines = () => page.evaluate(() => [...document.querySelectorAll(".video-title")].map((title) => [...title.querySelectorAll(".video-line")].map((line) => line.textContent.trim())));
    const bad = [];
    for (const look of Object.keys(lookTokens(kit.looks))) for (const format of Object.keys(kit.map.formats)) {
      await build([titles[5], titles[6]].flatMap((headline) => Array(4).fill({ kind: "idea", texts: { headline, support: texts[1] } })), format, look);
      for (const [i, title] of (await lines()).entries()) if (title.some((line, k) => k && k < title.length - 1 && !line.includes(" "))) bad.push(`${look} ${format} ${i % 4 + 1}: ${title.join(" / ")}`);
    }
    assert.deepEqual(bad, []);
    // The long word alone gives the size; no smaller step takes the short one beside it.
    const long = "Internationalization";
    await build([`${long} requires ${long.toLowerCase()}`, long].flatMap((headline) => Array(4).fill({ kind: "idea", texts: { headline, support: texts[1] } })), "upright", "forest");
    assert.equal((await lines())[2].length, 3);
    const sizes = await page.evaluate(() => [...document.querySelectorAll(".video-title")].map((title) => parseFloat(getComputedStyle(title).fontSize)));
    assert.ok(Math.abs(sizes[2] - sizes[6]) <= 1, sizes.join());
  });
  test("the gallery shows a title in the size and the lines that it has in a film", async () => {
    const scenes = pairs.idea.slice(48, 72).map((texts) => ({ kind: "idea", texts, label: null, source: "Nguồn 0:09" }));
    const show = showOf(kit, "upright", "forest", scenes, lookTokens(kit.looks).forest);
    const seen = (page) => page.evaluate(() => [...document.querySelectorAll(".video-title")].map((title) => `${getComputedStyle(title).fontSize}, ${title.querySelectorAll(".video-line").length} lines`));
    await page.evaluate((show) => VideoStage.build(show, document.getElementById("stage")), show);
    const sheet = await browser.newPage();
    await sheet.setContent(sheetHtml(kit, { title: "Sheet", rows: [{ title: "Row", cells: [{ title: "Cell", show, scene: 0 }] }], scale: 0.25, columns: 1 }));
    await sheet.waitForFunction(() => window.sheetReady);
    const drawn = await seen(sheet);
    await sheet.close();
    assert.deepEqual(drawn, await seen(page));
  });
  test("a title that cannot keep that room is a problem of its scene", async () => {
    const move = (from, to) => page.evaluate(([from, to]) => { const style = document.querySelector("template[data-kind=idea]").content.querySelector("style"); style.textContent = style.textContent.replace(from, to); }, [from, to]);
    await move(".second{top:756px", ".second{top:290px");
    try {
      const { problems } = await build([{ kind: "idea", texts: { headline: titles[4], support: texts[0] } }]);
      assert.deepEqual(problems, [{ scene: "s01", slot: "headline", reason: "too_near" }]);
    } finally { await move(".second{top:290px", ".second{top:756px"); }
  });
  test("an unknown kind, an unknown slot and an empty text are problems", async () => {
    const { problems } = await build([
      { kind: "nothing", texts: {} }, { kind: "hook", texts: { line: "Vì sao?", extra: "x" } }, { kind: "idea", texts: { headline: "Nhiệt độ", support: "" } },
    ]);
    assert.deepEqual(problems, [
      { scene: "s01", slot: null, reason: "no_template" }, { scene: "s02", slot: "extra", reason: "no_slot" }, { scene: "s03", slot: "support", reason: "no_text" },
    ]);
  });
  test("the end card without a source hides that line and reports nothing", async () => {
    const card = (source) => [{ kind: "source", texts: { title: "Rang cà phê", source } }];
    assert.deepEqual((await build(card(""))).problems, []);
    assert.equal(await page.evaluate(() => document.querySelectorAll(".from").length), 0);
    assert.deepEqual((await build(card("Xưởng Rang"))).problems, []);
    assert.equal(await page.evaluate(() => document.querySelectorAll(".from").length), 1);
  });
  test("a text is text, never markup", async () => {
    await build([hook('<b onclick="x">Vì sao</b>')]);
    assert.equal(await page.evaluate(() => document.querySelector("[data-slot=line]").innerHTML.includes("<b")), false);
  });
  test("the frame alone decides the picture, in any order", async () => {
    const { show } = await build(film("usual"));
    const state = (frame) => page.evaluate((frame) => {
      VideoStage.seek(frame);
      const shown = [...document.getElementById("stage").children].filter((part) => part.style.display !== "none");
      return shown.map((part) => [part, ...part.querySelectorAll("*")].map((inner) => inner.style.cssText).join("|")).join("\n");
    }, frame);
    const frames = show.scenes.flatMap((scene) => [scene.start - 6, scene.start + 6, scene.start + 50]).filter((frame) => frame >= 0);
    const forward = [];
    for (const frame of frames) forward.push(await state(frame));
    for (const i of frames.keys()) { const back = frames.length - 1 - i; assert.equal(await state(frames[back]), forward[back], `frame ${frames[back]}`); }
  });
  test("neighbours never have the same ground, dark and light take turns, and the takeaway alone has the strong one", async () => {
    await build(Array.from({ length: 10 }, () => hook("Vì sao?")));
    const grounds = () => page.evaluate(() => [...document.querySelectorAll(".video-scene")].map((scene) => scene.dataset.ground));
    (await grounds()).forEach((ground, i, all) => { assert.equal(["night", "deep"].includes(ground), i % 2 === 0, all.join()); assert.notEqual(ground, all[i + 1]); });
    await build(film("usual"));
    assert.deepEqual((await grounds()).map((ground) => ground === "strong"), film("usual").map(({ kind }) => kind === "takeaway"));
  });

  // Words. A viewer has read nothing yet when a word comes late, and nothing any more when it leaves early.
  test("all words are in by 45 % of a scene and by 2.4 s, and stay until its last 0.45 s; the last scene keeps them", async () => {
    for (const scenes of [film("usual"), film("limit"), [hook("Vì sao?"), hook("Rồi sao?"), hook("Hết?")]]) {
      const { show } = await build(scenes);
      for (const [i, scene] of show.scenes.entries()) {
        const least = (frame) => page.evaluate(([i, frame]) => {
          VideoStage.seek(frame);
          return Math.min(...[...document.querySelectorAll(".video-scene")[i].querySelectorAll(".video-word > span, .video-chips, [data-glyph] > span")].map((part) => Number(getComputedStyle(part).opacity)));
        }, [i, frame]);
        const seconds = scene.frames / show.fps, last = i === show.scenes.length - 1;
        assert.equal(await least(scene.start + Math.ceil(Math.min(2.4, seconds * 0.45) * show.fps)), 1, `${scene.kind} is late`);
        assert.equal(await least(scene.start + scene.frames - (last ? 1 : Math.floor(0.45 * show.fps))), 1, `${scene.kind} leaves early`);
        assert.equal((await least(scene.start + scene.frames - 1)) < 0.05, !last, `${scene.kind} at its end`);
      }
    }
  });
  test("a text in words keeps its text and its lines", async () => {
    const line = "Vì sao cùng một hạt cà phê lại cho hai hương vị khác hẳn?";
    await build([hook(line)]);
    const seen = await page.evaluate(() => { VideoStage.seek(80); const slot = document.querySelector("[data-slot=line]"); return { text: slot.textContent, words: slot.querySelectorAll(".video-word").length, tops: new Set([...slot.querySelectorAll(".video-word")].map((word) => Math.round(word.getBoundingClientRect().top))).size, lines: slot.querySelectorAll(".video-line").length }; });
    assert.deepEqual({ text: seen.text, words: seen.words }, { text: line, words: 14 });
    assert.equal(seen.tops, seen.lines);
  });

  // The body.
  const bodies = (from, to) => page.evaluate(([from, to]) => Array.from({ length: to - from }, (_, i) => {
    VideoStage.seek(from + i);
    return [".video-body.is-first", ".video-far"].map((name) => { const box = document.querySelector(name).getBoundingClientRect(); return [(box.left + box.right) / 2, (box.top + box.bottom) / 2, box.width]; }).flat();
  }), [from, to]);
  test("the body and the far body never jump, also not where a scene changes", async () => {
    for (const format of ["upright", "wide"]) {
      const { show } = await build(film("usual"), format), way = await bodies(0, show.frames);
      const step = way.slice(1).map((now, i) => now.map((value, k) => value - way[i][k]));
      // A smooth way: a step differs little from the one before it, compared with the longest side of the picture.
      step.slice(1).forEach((now, i) => now.forEach((value, k) => {
        const jolt = Math.abs(value - step[i][k]) / (k % 3 === 2 ? 3 : 1);
        assert.ok(jolt < 40, `${format}, frame ${i + 2}, value ${k}: a jolt of ${jolt.toFixed(0)} px`);
      }));
    }
  });
  test("the body is one, stands apart for each step beside its words, and is one again", async () => {
    for (const format of ["upright", "wide"]) for (const count of [2, 3, 4]) {
      const steps = { kind: "steps", texts: { title: "Mẻ rang", step: Array(count).fill("Làm khô hạt") } };
      const { show } = await build([hook("Vì sao?"), steps, hook("Hết?")], format);
      const at = (scene, share) => page.evaluate((frame) => {
        VideoStage.seek(frame);
        const seen = [...document.querySelectorAll(".video-body")].reverse().filter((body) => body.style.display !== "none").map((body) => body.getBoundingClientRect());
        const rows = [...document.querySelectorAll("[data-slot=step]")].map((row) => row.getBoundingClientRect());
        return { count: seen.length, near: rows.every((row, i) => seen[i] && Math.min(Math.abs((row.top + row.bottom) / 2 - (seen[i].top + seen[i].bottom) / 2), Math.abs(row.left - seen[i].left)) < 60) };
      }, show.scenes[scene].start + Math.round(show.scenes[scene].frames * share));
      assert.equal((await at(0, 0.6)).count, 1);
      assert.deepEqual(await at(1, 0.6), { count, near: true }, `${format} ${count}`);
      assert.equal((await at(2, 0.6)).count, 1);
    }
  });
  test("the ground of the takeaway changes only while the body covers the whole picture, in every look", async () => {
    for (const look of Object.keys(lookTokens(kit.looks))) for (const format of ["upright", "wide"]) {
      const { show } = await build(film("usual"), format, look), index = show.scenes.findIndex(({ kind }) => kind === "takeaway"), { start, frames } = show.scenes[index];
      await page.setViewportSize({ width: show.width, height: show.height });
      const seen = await page.evaluate(([from, to]) => Array.from({ length: to - from }, (_, i) => {
        VideoStage.seek(from + i);
        const { clientWidth: w, clientHeight: h } = document.getElementById("stage");
        const body = document.querySelector(".video-body.is-first");
        const covers = [[1, 1], [w - 2, 1], [1, h - 2], [w - 2, h - 2]].every(([x, y]) => document.elementsFromPoint(x, y).some((part) => part.parentNode === body));
        return { strong: document.querySelector(".video-sky").dataset.ground === "strong", covers: covers && Number(body.style.opacity || 1) === 1 };
      }), [start - 20, start + frames + 20]);
      const changes = seen.flatMap(({ strong }, i) => (i && strong !== seen[i - 1].strong ? [i] : []));
      assert.equal(changes.length, 2, `${look} ${format}`);
      for (const i of changes) assert.ok(seen[i].covers, `${look} ${format}: frame ${i - 20} of the scene`);
      const words = await page.evaluate(([i, frame]) => { VideoStage.seek(frame); return Number(getComputedStyle(document.querySelectorAll(".video-scene")[i].querySelector(".video-word > span")).opacity); }, [index, start + changes[0] - 20]);
      assert.equal(words, 0, `${look} ${format}: a word is there before its ground`);
    }
    await page.setViewportSize({ width: 1080, height: 1920 });
  });
  test("no word lies over the edge of a body, from the time when it can be read", async () => {
    const faults = [];
    for (const look of ["forest", "maroon", "slate"]) for (const format of ["upright", "wide"]) for (const set of ["usual", "limit"]) {
      const { show } = await build(film(set), format, look);
      await page.setViewportSize({ width: show.width, height: show.height });
      faults.push(...await page.evaluate(([show, name]) => show.scenes.flatMap((scene, i) => {
        const element = document.querySelectorAll(".video-scene")[i], found = new Set();
        for (let frame = scene.start; frame < scene.start + scene.frames; frame += 5) {
          VideoStage.seek(frame);
          const shapes = [...document.querySelectorAll(".video-body, .video-far")].filter((part) => part.style.display !== "none" && Number(part.style.opacity || 1) > 0.05);
          for (const text of element.querySelectorAll(".video-word > span, .video-chip")) {
            if (Number(getComputedStyle(text.closest(".video-chips") || text).opacity) < 0.3) continue;
            const box = text.getBoundingClientRect(), pad = box.height * 0.2;
            const points = [box.left, (box.left + box.right) / 2, box.right].flatMap((x) => [box.top + pad, box.bottom - pad].map((y) => document.elementsFromPoint(x, y)));
            for (const shape of shapes) {
              const inside = points.filter((hit) => hit.some((part) => part.parentNode === shape)).length;
              if (inside && inside < points.length) found.add(`${name}, ${scene.kind} ${scene.id}: "${text.textContent}" on the edge of ${shape.className}`);
            }
          }
        }
        return [...found];
      }), [show, `${look} ${format} ${set}`]));
    }
    await page.setViewportSize({ width: 1080, height: 1920 });
    assert.deepEqual(faults, []);
  });
  test("two scenes side by side never have the same layout", async () => {
    const all = (kind, count) => Array.from({ length: count }, (_, i) => { const list = scenesOf(kit, kind, { set: "usual" }); return list[i % list.length]; });
    for (const format of ["upright", "wide"]) for (const kind of ["idea", "steps", "quote"]) {
      const { show } = await build(all(kind, kind === "idea" ? 5 : 2), format);
      const seen = [];
      for (const [i, scene] of show.scenes.entries()) seen.push(await page.evaluate(([i, frame]) => {
        VideoStage.seek(frame);
        const middle = (part) => { const box = part.getBoundingClientRect(); return [(box.left + box.right) / 2, (box.top + box.bottom) / 2]; };
        return [middle(document.querySelector(".video-body.is-first")), middle(document.querySelectorAll(".video-scene")[i].querySelector(".video-title"))];
      }, [i, scene.start + Math.round(scene.frames * 0.6)]));
      seen.slice(1).forEach((now, i) => {
        const [body, title] = now.map(([x, y], k) => Math.hypot(x - seen[i][k][0], y - seen[i][k][1]));
        assert.ok(body > 250 && title + body > 400, `${format} ${kind} ${i + 1} and ${i + 2}: body ${body.toFixed(0)}, title ${title.toFixed(0)}`);
      });
    }
  });
  test("each idea shows its own number once", async () => {
    const idea = { kind: "idea", texts: { headline: "Nhiệt độ", support: "Rang chậm." } };
    await build([hook("Vì sao?"), ...Array(8).fill(idea)]);
    const numbers = await page.evaluate(() => [...document.querySelectorAll(".video-scene[data-kind=idea]")].map((scene) => [...scene.querySelectorAll("[data-glyph]")].map((sign) => sign.textContent).join()));
    assert.deepEqual(numbers, ["1", "2", "3", "4", "5", "6", "7", "8"]);
  });

  test("the head has the title and a line that grows, but not in the hook and not in the end card", async () => {
    const at = (frame) => page.evaluate((frame) => {
      VideoStage.seek(frame);
      const head = document.querySelector(".video-head"), line = head.querySelector("b").getBoundingClientRect();
      return { title: head.querySelector("[data-frame=title]")?.textContent ?? null, there: Number(head.style.opacity), line: line.width };
    }, frame);
    const { show } = await build(film("usual")), middle = (i) => show.scenes[i].start + Math.round(show.scenes[i].frames / 2);
    const seen = [];
    for (const i of show.scenes.keys()) seen.push(await at(middle(i)));
    assert.deepEqual(seen.map(({ there }) => there), show.scenes.map((_, i) => (i === 0 || i === show.scenes.length - 1 ? 0 : 1)));
    seen.slice(1).forEach(({ line }, i) => assert.ok(line > seen[i].line));
    assert.equal(seen[1].title, show.scenes.at(-1).texts.title);
    const end = { kind: "source", texts: { title: "Rang cà phê tại nhà ".repeat(6).trim(), source: "" } };
    await build([hook("Vì sao?"), hook("Vì sao?"), end]);
    assert.equal((await at(150)).title, null, "a title that is too long is left out, not cut");
  });
  test("the head never comes, goes or changes its colour at once", async () => {
    const { show } = await build(film("usual"));
    const seen = await page.evaluate((count) => Array.from({ length: count }, (_, frame) => { VideoStage.seek(frame); const { opacity, color } = document.querySelector(".video-head").style; return [Number(opacity), color]; }), show.frames);
    seen.slice(1).forEach(([opacity, color], i) => {
      assert.ok(Math.abs(opacity - seen[i][0]) < 0.6, `frame ${i + 1}: from ${seen[i][0]} to ${opacity}`);
      if (color !== seen[i][1]) assert.ok(opacity < 0.75 && seen[i][0] < 0.75, `frame ${i + 1}: the colour changes in sight`);
    });
  });
  test("text is readable on every tone of its ground, in all looks and with the colours of a deck", async () => {
    const cases = [...Object.keys(lookTokens(kit.looks)).map((look) => [look, {}]), ...["#cf5f1c", "#ffe14a", "#777777", "#101010", "#ffffff", "#3aa0ff"].flatMap((colour) => [["slate", { "--data-2": colour }], ["forest", { "--data-1": colour, "--feature": "#404040" }]])];
    for (const [look, colours] of cases) {
      const show = showOf(kit, "upright", look, film("usual"), colours);
      const low = await page.evaluate(async (show) => {
        await VideoStage.build(show, document.getElementById("stage"));
        const light = (colour) => { const [r, g, b] = colour.match(/[\d.]+/g).map((part) => part / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
        return show.scenes.map((scene, i) => {
          VideoStage.seek(scene.start + Math.round(scene.frames / 2));
          const on = light(getComputedStyle(document.querySelectorAll(".video-scene")[i]).color);
          // Each light alone over each end of the ground.
          const sky = document.querySelector(".video-sky").style.backgroundImage.match(/rgba?\([^)]*\)/g);
          const base = sky.slice(-2), peaks = sky.filter((colour) => colour.startsWith("rgba"));
          const over = (top, under) => { const [r, g, b, a] = top.match(/[\d.]+/g).map(Number), low = under.match(/[\d.]+/g).map(Number); return `rgb(${[r, g, b].map((part, k) => part * a + low[k] * (1 - a)).join()})`; };
          return Math.min(...[...base, ...peaks.flatMap((peak) => base.map((end) => over(peak, end)))].map((tone) => { const [low, high] = [on, light(tone)].sort((a, b) => a - b); return (high + 0.05) / (low + 0.05); }));
        });
      }, show);
      low.forEach((contrast, i) => assert.ok(contrast >= 4.5, `${look} ${JSON.stringify(colours)} ${show.scenes[i].kind}: ${contrast.toFixed(2)}`));
    }
  });
});

});

test("each template file exists once in the repository", () => {
  const files = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard"], { cwd: REPO, encoding: "utf8" }).split("\n").filter((file) => file.endsWith(".html"));
  const templates = files.filter((file) => file.startsWith("engine/assets/video/templates/"));
  assert.equal(templates.length, Object.keys(readKit().map.kinds).length);
  for (const template of templates) {
    const text = readFileSync(join(REPO, template), "utf8");
    const same = files.filter((file) => readFileSync(join(REPO, file), "utf8") === text);
    assert.deepEqual(same.map((file) => basename(file)), [basename(template)]);
  }
});
