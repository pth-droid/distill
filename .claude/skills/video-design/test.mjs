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
import { REPO, kitHtml, lookTokens, readKit, scenesOf, showOf } from "./gallery.mjs";

const CHECK = join(dirname(fileURLToPath(import.meta.url)), "check.mjs");
const scratch = mkdtempSync(join(tmpdir(), "distill-video-kit-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const check = (...args) => new Promise((done) => {
  execFile(process.execPath, [CHECK, "--look", "forest", ...args], { encoding: "utf8" }, (error, out, err) => done({ code: error ? error.code : 0, out: out + err }));
});

/** A copy of the kit with one file changed. */
function brokenKit(name, file, change) {
  const folder = join(scratch, name);
  cpSync(join(REPO, "engine/assets/video"), folder, { recursive: true });
  const path = join(folder, file), text = readFileSync(path, "utf8"), changed = change(text);
  assert.notEqual(changed, text, "the change did nothing");
  writeFileSync(path, changed);
  return folder;
}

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
  writeFileSync(join(folder, "pair.html"), `<style>
.half{position:absolute;left:var(--safe-left);right:var(--safe-right);height:520px}
.one{top:var(--top)}.two{top:800px}
.bar{position:absolute;left:0;top:775px;width:100%;height:10px;background:var(--mark);transform:scaleX(var(--p));transform-origin:0 50%}
:scope[data-format=wide] .half{right:auto;top:var(--top);width:760px}
:scope[data-format=wide] .two{left:1020px}
:scope[data-format=wide] .bar{top:760px}
</style>
<div class="bar"></div>
<div class="half one" data-box><h2 class="video-title" data-slot="left" data-part></h2></div>
<div class="half two" data-box><h2 class="video-title" data-slot="right" data-part></h2></div>`);

  test("the new kind is drawn and passes, with no other change", async () => {
    const sheets = join(scratch, "sheets");
    const { code, out } = await check("--map", mapFile, "--templates", folder, "--sheets", sheets);
    assert.equal(code, 0, out);
    assert.match(out, /7 templates, 7 kinds, 0 faults/);
    assert.equal(readFileSync(join(sheets, "upright-kinds-limit.png")).subarray(1, 4).toString(), "PNG");
  });
  test("a kind without its file is a fault", async () => {
    const { code, out } = await check("--map", mapFile, "--templates", empty, "--format", "wide");
    assert.equal(code, 1, out);
    assert.match(out, /pair: no template file "pair.html"/);
  });
  test("a file without its kind is a fault", async () => {
    const { code, out } = await check("--templates", folder, "--format", "wide");
    assert.equal(code, 1, out);
    assert.match(out, /pair.html: no kind in the map/);
  });
});

describe("the check fails when a rule is broken", { concurrency: 4 }, () => {
  const style = (css) => (text) => text.replace("</style>", `${css}\n</style>`);
  for (const [name, file, change, expected, look = "forest"] of [
    ["text outside its box", "templates/idea.html", style(".second p{margin-left:300px;width:900px}"), /support outside_box/],
    ["text outside the safe area", "templates/hook.html", style(".video-safe{left:20px}"), /letters outside the safe area/],
    ["text that is cut", "templates/hook.html", style(".video-title{clip-path:inset(0 40% 0 0)}"), /letters are cut or covered at the right/],
    ["a CSS transition", "templates/quote.html", style(".open{transition:opacity 1s}"), /quote.html: a CSS animation or transition/],
    ["a CSS animation in the stage", "stage.css", (css) => `${css}@keyframes x{to{opacity:0}}`, /stage.css: a CSS animation or transition/],
    ["a script in a template", "templates/hook.html", (text) => `${text}<script>1</script>`, /hook.html: a script/],
    ["a clock in the stage", "stage.js", (js) => js.replace("element.style.setProperty('--p', scene", "element.style.setProperty('--now', performance.now() % 7); element.style.setProperty('--p', scene"), /stage.js: a clock/],
    ["a picture that depends on the way to the frame", "stage.js", (js) => js.replace("function pose(", "let turn = 0;\n  function pose(").replace("element.style.setProperty('--p', scene", "element.style.marginLeft = `${(turn++ % 5) * 9}px`; element.style.setProperty('--p', scene"), /drawn twice gives two pictures/],
    ["a colour that is not a token", "templates/idea.html", style(".edge{background:#c00}"), /idea.html: a colour that is not a token: "background: #c00"/],
    ["a named colour", "templates/idea.html", style(".edge{background:teal}"), /idea.html: a colour that is not a token/],
    ["a white ground", "stage.css", (css) => css.replace("--ground:var(--tone)", "--ground:var(--surface)"), /of the picture is white or nearly white/],
    ["a large white field", "templates/idea.html", style(".video-field{background:var(--surface)}"), /idea: \d+% of the picture is white/],
    ["grounds without their material", "stage.css", (css) => `${css}\n.video-stage .video-scene.video-scene::before{visibility:hidden}`, /a plain area covers \d+% of the picture/],
    ["a square figure across the whole width", "templates/hook.html", style(".video-figure{width:1180px!important;left:-50px!important;top:1390px!important}"), /hook: a plain band from edge to edge covers \d+% of the picture/, "contrast"],
    ["a material that is too strong", "stage.css", (css) => css.replace("--grain:.16", "--grain:.6"), /the material of a ground has a contrast of/],
    ["a chip on the figure", "templates/idea.html", style(".video-chips{bottom:300px!important}"), /idea \(composition 3\): (label|source) lies on a figure/],
    ["a text at the edge of its card", "templates/steps.html", style("li{padding-left:0!important}.number{display:none!important}"), /steps: step is too near the edge of its card/],
    ["a colour that is mixed with no token", "stage.css", (css) => css.replace("var(--accent) 17%", "red 17%"), /stage.css: a colour that is not a token/],
    ["text without contrast to what is behind it", "templates/quote.html", style(".video-title{color:var(--mark)}"), /quote has a contrast of/],
    ["a scene that stands still", "templates/hook.html", style(".video-figure{transform:none!important}"), /hook: the picture stands still/],
  ]) {
    test(name, async () => {
      const kit = brokenKit(name.replace(/\W+/g, "-"), file, change);
      const { code, out } = await check("--kit", kit, "--format", "upright", "--look", look);
      assert.equal(code, 1, out);
      assert.match(out, expected);
    });
  }
});

describe("the stage", () => {
  const kit = readKit();
  let browser, page;
  before(async () => {
    const from = [REPO, process.env.NODE_PATH].filter(Boolean).map((folder) => { try { return createRequire(join(folder, "x.js"))(folder === REPO ? "playwright-core" : join(folder, "playwright-core")); } catch { return null; } }).find(Boolean);
    browser = await from.chromium.launch({ channel: "msedge", headless: true });
    page = await browser.newPage({ viewport: { width: 1080, height: 1920 } });
    await page.setContent(`<!doctype html><meta charset="utf-8">${kitHtml(kit)}<body style="margin:0"><div id="stage"></div>`);
  });
  after(() => browser?.close());
  const build = async (scenes, format = "upright") => {
    const show = showOf(kit, format, "maroon", scenes);
    const problems = await page.evaluate(async (show) => { await VideoStage.build(show, document.getElementById("stage")); return VideoStage.problems(); }, show);
    return { show, problems };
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
  test("the frame alone decides which scene shows, in any order", async () => {
    const { show } = await build([hook("Một?"), ...scenesOf(kit, "steps"), hook("Hai?")]);
    const state = (frame) => page.evaluate((frame) => {
      VideoStage.seek(frame);
      return [...document.querySelectorAll(".video-scene")].map((scene) => [scene.style.cssText, ...[...scene.querySelectorAll("[data-part]")].map((part) => part.style.cssText)].join());
    }, frame);
    // A scene that is not shown may keep its old pose, so only the shown ones count.
    const shown = (list) => list.map((text) => (text.includes("display: none") ? "" : text));
    const frames = [0, show.scenes[1].start + 4, show.scenes[1].start + 60, show.scenes[2].start + 5, show.frames - 1];
    const forward = [];
    for (const frame of frames) forward.push(shown(await state(frame)));
    for (const i of [3, 0, 4, 2, 1]) assert.deepEqual(shown(await state(frames[i])), forward[i]);
    assert.deepEqual(forward.map((list) => list.map(Boolean)), [[true, false, false], [true, true, false], [false, true, false], [false, true, true], [false, false, true]]);
  });
  test("neighbours never have the same ground, and dark and light take turns", async () => {
    await build(Array.from({ length: 10 }, () => hook("Vì sao?")));
    const grounds = await page.evaluate(() => [...document.querySelectorAll(".video-scene")].map((scene) => scene.dataset.ground));
    grounds.forEach((ground, i) => assert.equal(ground === "deep", i % 2 === 0, grounds.join()));
  });
  test("the takeaway alone has the strong ground", async () => {
    await build([hook("Vì sao?"), { kind: "takeaway", texts: { line: "Hãy nghe." } }, { kind: "source", texts: { title: "Rang cà phê", source: "" } }]);
    assert.deepEqual(await page.evaluate(() => [...document.querySelectorAll(".video-scene")].map((scene) => scene.dataset.ground)), ["deep", "pop", "deep"]);
  });
  const frame = () => page.evaluate(() => [...document.querySelectorAll(".video-scene")].map((scene) => [...scene.querySelectorAll("[data-frame]")].map((part) => part.textContent)));
  test("the page frame has the title of the piece and the place in the film, and the end card no second title", async () => {
    const end = (title) => ({ kind: "source", texts: { title, source: "" } });
    await build([hook("Vì sao?"), end("Rang cà phê tại nhà")]);
    assert.deepEqual(await frame(), [["Rang cà phê tại nhà", "01 / 02"], ["02 / 02"]]);
    await build([hook("Vì sao?"), end("Rang cà phê tại nhà ".repeat(6).trim())]);
    assert.deepEqual(await frame(), [["01 / 02"], ["02 / 02"]], "a title that is too long is left out, not cut");
    await build([hook("Vì sao?")]);
    assert.deepEqual(await frame(), [["01 / 01"]]);
  });
  test("each idea shows its own number, and the row has one shape for each idea", async () => {
    const idea = { kind: "idea", texts: { headline: "Nhiệt độ", support: "Rang chậm." } };
    await build([hook("Vì sao?"), ...Array(6).fill(idea), { kind: "source", texts: { title: "Rang", source: "" } }]);
    const seen = await page.evaluate(() => [...document.querySelectorAll(".video-scene[data-kind=idea], .video-scene[data-kind=source]")].map((scene) => ({
      numbers: [...new Set([...scene.querySelectorAll("[data-glyph]")].map((sign) => sign.textContent))].join(),
      row: [...scene.querySelectorAll("[data-state]")].map((shape) => ({ past: "p", now: "n", next: "x" })[shape.dataset.state]).join(""),
    })));
    assert.deepEqual(seen.map(({ numbers }) => numbers), ["1", "2", "3", "4", "5", "6", ""]);
    assert.deepEqual(seen.map(({ row }) => row), ["nxxxxx", "pnxxxx", "ppnxxx", "pppnxx", "ppppnx", "pppppn", "pppppp"]);
  });
  test("the row of shapes keeps clear of every text, for one to eight ideas", async () => {
    for (const format of ["upright", "wide"]) for (let ideas = 1; ideas <= 8; ideas++) {
      const all = scenesOf(kit, "idea");
      const scenes = [...Array.from({ length: ideas }, (_, i) => all[i % all.length]), scenesOf(kit, "source")[0]];
      const faults = await page.evaluate(async (show) => {
        await VideoStage.build(show, document.getElementById("stage"));
        return show.scenes.flatMap((scene, i) => {
          VideoStage.seek(scene.start + scene.frames - 1);
          const element = document.querySelectorAll(".video-scene")[i];
          const boxes = (list) => [...element.querySelectorAll(list)].map((part) => part.getBoundingClientRect()).filter((box) => box.width);
          const shapes = boxes(".video-row i"), texts = boxes("[data-slot], [data-chip], .video-card, .video-head");
          return shapes.flatMap((a) => (a.left < 0 || a.right > show.width || a.bottom > show.height + 1 || texts.some((b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom) ? [`${show.format} ${ideas(show)} ideas, scene ${i + 1}`] : []));
        });
        function ideas(show) { return show.scenes.length - 1; }
      }, showOf(kit, format, "contrast", scenes));
      assert.deepEqual([...new Set(faults)], []);
    }
  });
  test("text on the strong ground is readable in all looks and with the colours of a deck", async () => {
    const tokens = lookTokens(kit.looks);
    const cases = [...Object.keys(tokens).map((look) => [look, {}]), ...["#cf5f1c", "#ffe14a", "#777777", "#101010", "#ffffff", "#3aa0ff"].map((colour) => ["slate", { "--data-2": colour }])];
    for (const [look, colours] of cases) {
      const show = showOf(kit, "upright", look, [{ kind: "takeaway", texts: { line: "Hãy nghe." } }], colours);
      const contrast = await page.evaluate(async (show) => {
        await VideoStage.build(show, document.getElementById("stage"));
        const pen = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
        const light = (colour) => {
          pen.fillStyle = colour; pen.fillRect(0, 0, 1, 1);
          const [r, g, b] = [...pen.getImageData(0, 0, 1, 1).data].map((part) => part / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const { color, backgroundColor } = getComputedStyle(document.querySelector(".video-scene"));
        const [low, high] = [light(color), light(backgroundColor)].sort((a, b) => a - b);
        return (high + 0.05) / (low + 0.05);
      }, show);
      assert.ok(contrast >= 4.5, `${look} ${JSON.stringify(colours)}: ${contrast.toFixed(2)}`);
    }
  });
  test("a title comes in line by line, and stands whole and without a mask after that", async () => {
    const line = "Vì sao cùng một hạt cà phê lại cho hai hương vị khác hẳn?";
    const { show } = await build([hook(line)]);
    const masks = (frame) => page.evaluate((frame) => { VideoStage.seek(frame); return [...document.querySelectorAll(".video-line")].map((mask) => mask.style.clipPath); }, frame);
    assert.ok((await masks(9)).length > 1 && (await masks(9)).at(-1).startsWith("inset"));
    assert.ok((await masks(Math.floor(show.frames / 2))).every((clip) => clip === "none"));
    assert.equal(await page.evaluate(() => document.querySelector("[data-slot=line]").textContent), line);
  });
  test("every part has come in before a third of the scene, for each motion and many parts", async () => {
    const late = await page.evaluate(() => VideoStage.motions.flatMap((motion) => [3, 5, 12].flatMap((seconds) => [1, 2, 6].map((count) => VideoStage.entrance(motion, count - 1, count, seconds / 3, seconds)))));
    assert.ok(late.every((come) => come === 1), late.join());
    assert.equal(await page.evaluate(() => VideoStage.entrance("rise", 0, 1, 0, 5)), 0);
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
