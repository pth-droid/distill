#!/usr/bin/env node
// film.mjs - measures a film after its encoder: pictures that stand still, and bands in the ground.
//
//   node film.mjs [--look NAME] [--format NAME] [--seconds N] [--save FILE.h264] [--kit DIR]
//   node film.mjs --file FILE.h264 [--scenes N]
//
//   the first form   draws the sample film (nine scenes of N seconds, or 10) in headless Edge, with the encoder settings
//                    and the bit rate that the app has for a film of 90 seconds, and measures it. It takes about a minute.
//   --file           measures a film that exists, for example `pictures.h264` of the app. --scenes (or 9) says into how many
//                    equal parts it divides the numbers.
//
// The rules: at most 5 % of the pictures nearly stand still, and at most 10 one after the other; a band is a step in the
// ground that a viewer can see, and at most 0.25 % of the smooth places of a picture may have one.
// Exit status: 0 all pass, 1 a rule is broken, 2 bad input or no browser. Start it from PowerShell on Windows.

import { createServer } from "node:http";
import { createRequire } from "node:module";
import { createReadStream, existsSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { REPO, kitHtml, lookTokens, readKit, scenesOf, showOf } from "./gallery.mjs";

const stop = (why) => { console.error(`film.mjs: ${why}`); process.exit(2); };
const options = {};
for (let i = 2; i < process.argv.length; i += 2) {
  const name = process.argv[i].replace(/^--/, "");
  if (!["look", "format", "seconds", "save", "kit", "file", "scenes"].includes(name) || process.argv[i + 1] === undefined) stop(`unknown option ${process.argv[i]}`);
  options[name] = process.argv[i + 1];
}
if (options.file && !existsSync(options.file)) stop(`no file ${options.file}`);

const LIMITS = {
  still: 0.05, // The mean change of brightness from one picture to the next, in 1/255, below which the film stands still.
  stillShare: 0.05, stillRun: 10,
  step: 1.7, // A step of one of the 256 levels cannot be left out of a slow gradient. A viewer sees two.
  bands: 0.0025, // Measured: 0.15 % in films with soft light, 0.4 % and more with light in five steps.
};
const BITRATE = 3_040_000; // draw.rs, bitrate(90)

/** What runs in the page. */
async function measure({ show, limits, bitrate, parts, save }) {
  const small = new OffscreenCanvas(540, 540), eye = small.getContext("2d", { willReadFrequently: true });
  const changes = [], bands = [];
  let last = null, fault = null, total = show?.frames ?? 0, seen = 0, wake = () => {};
  const busy = [];

  /** The share of the smooth places of a picture where two flat parts meet at a step. */
  async function bandsOf(picture) {
    const bytes = new Uint8Array(picture.allocationSize()), [{ offset, stride }] = await picture.copyTo(bytes);
    const { width, height } = picture.visibleRect;
    let smooth = 0, steps = 0;
    // Two flat parts of 10 pixels, and a jump between them: three pixels at each end of a part give its height there.
    const look = (at, next) => {
      let low = 255, high = 0;
      for (let i = 0; i < 24; i++) { const v = bytes[at + i * next]; if (v < low) low = v; if (v > high) high = v; }
      if (high - low > 7) return; // A letter, or the edge of a body.
      smooth++;
      const three = (from) => (bytes[at + from * next] + bytes[at + (from + 1) * next] + bytes[at + (from + 2) * next]) / 3;
      const a = three(0), b = three(8), c = three(13), d = three(21);
      if (Math.abs(b - c) >= limits.step && Math.abs(a - b) < 0.5 && Math.abs(c - d) < 0.5) steps++;
    };
    for (let y = 0; y < height - 24; y += 5) for (let x = 0; x < width - 24; x += 5) { const at = offset + y * stride + x; look(at, 1); look(at, stride); }
    return smooth ? steps / smooth : 0;
  }
  const decoder = new VideoDecoder({
    error(error) { fault = error; wake(); },
    output(picture) {
      if (!small.done) { small.height = Math.round((540 * picture.displayHeight) / picture.displayWidth); small.done = true; }
      eye.drawImage(picture, 0, 0, small.width, small.height);
      const { data } = eye.getImageData(0, 0, small.width, small.height), grey = new Uint8Array(data.length / 4);
      for (let i = 0; i < grey.length; i++) grey[i] = Math.round(0.299 * data[i * 4] + 0.587 * data[i * 4 + 1] + 0.114 * data[i * 4 + 2]);
      if (last) { let sum = 0; for (let i = 0; i < grey.length; i++) sum += Math.abs(grey[i] - last[i]); changes.push(sum / grey.length); }
      last = grey;
      // Two pictures of each second are looked at for bands.
      if (seen++ % 15 === 7) { const index = seen - 1; busy.push(bandsOf(picture).then((share) => bands.push([index, share])).finally(() => picture.close())); } else picture.close();
      wake();
    },
  });
  decoder.configure({ codec: "avc1.640028", hardwareAcceleration: "prefer-software" });
  const room = async (queue) => { while (queue() > 8 && !fault) await new Promise((done) => { wake = done; setTimeout(done, 50); }); if (fault) throw fault; };
  const kept = [];

  if (show) {
    const film = document.getElementById("film"), pen = film.getContext("2d", { alpha: false }), root = document.getElementById("stage");
    const stage = await VideoStage.create(show, root);
    const encoder = new VideoEncoder({ error(error) { fault = error; wake(); }, output(chunk) { if (save) { const bytes = new Uint8Array(chunk.byteLength); chunk.copyTo(bytes); kept.push(bytes); } decoder.decode(chunk); } });
    const config = { codec: "avc1.640028", width: show.width, height: show.height, framerate: show.fps, bitrate, avc: { format: "annexb" }, latencyMode: "quality" };
    for (const hardwareAcceleration of ["prefer-hardware", "prefer-software"]) if ((await VideoEncoder.isConfigSupported({ ...config, hardwareAcceleration })).supported) { encoder.configure({ ...config, hardwareAcceleration }); break; }
    for (let frame = 0; frame < show.frames; frame++) {
      const picture = await new Promise((done) => {
        stage.seek(frame);
        film.onpaint = () => { film.onpaint = null; pen.drawElementImage(root, 0, 0); done(new VideoFrame(film, { timestamp: Math.round((frame * 1e6) / show.fps) })); };
        film.requestPaint();
      });
      encoder.encode(picture, { keyFrame: frame % 60 === 0 });
      picture.close();
      await room(() => Math.max(encoder.encodeQueueSize, decoder.decodeQueueSize));
    }
    await encoder.flush();
  } else {
    // The film as a row of NAL units. A picture is a slice (type 1 or 5) with what comes before it; here one slice can
    // be a part of a picture, and only the first one of a picture begins with a set bit.
    const bytes = new Uint8Array(await (await fetch("/film")).arrayBuffer()), marks = [];
    for (let i = 0; i < bytes.length - 4; i++) if (!bytes[i] && !bytes[i + 1] && bytes[i + 2] === 1) { marks.push(i); i += 3; }
    const starts = [], keys = [];
    let head = -1;
    for (const at of marks) {
      const type = bytes[at + 3] & 31, slice = type === 1 || type === 5;
      if (!slice) { if (head < 0) head = at; continue; }
      if (bytes[at + 4] & 128) { starts.push(head < 0 ? at : head); keys.push(type === 5); }
      head = -1;
    }
    total = starts.length;
    for (let i = 0; i < total; i++) {
      decoder.decode(new EncodedVideoChunk({ type: keys[i] ? "key" : "delta", timestamp: i * 33333, data: bytes.subarray(starts[i], starts[i + 1] ?? bytes.length) }));
      await room(() => decoder.decodeQueueSize);
    }
  }
  await decoder.flush();
  await Promise.all(busy);
  if (fault) throw fault;
  const length = total / parts, rows = Array.from({ length: parts }, () => ({ still: 0, run: 0, change: 0, count: 0, bands: 0 }));
  let run = 0, most = 0, still = 0;
  changes.forEach((change, i) => {
    const row = rows[Math.min(parts - 1, Math.floor((i + 1) / length))];
    row.change += change; row.count++;
    run = change < limits.still ? run + 1 : 0;
    if (run) { still++; row.still++; row.run = Math.max(row.run, run); most = Math.max(most, run); }
  });
  for (const [index, share] of bands) { const row = rows[Math.min(parts - 1, Math.floor(index / length))]; row.bands = Math.max(row.bands, share); }
  if (save) await fetch("/save", { method: "POST", body: new Blob(kept) });
  return { pictures: changes.length + 1, still, most, rows };
}

function playwright() {
  for (const from of [process.env.NODE_PATH, REPO, ...(process.env.NODE_PATH || "").split(";")].filter(Boolean)) {
    for (const place of [join(from, "playwright-core"), "playwright-core"]) {
      try { return createRequire(join(resolve(from), "x.js"))(place); } catch { /* the next place */ }
    }
  }
  stop("playwright-core not found: run npm ci, or set NODE_PATH to a node_modules folder that has it");
}

let show = null, name = options.file, kit = null;
const format = options.format || "upright", look = options.look || "forest", parts = Number(options.scenes || 9);
if (!options.file) {
  kit = readKit({ kit: options.kit });
  if (!lookTokens(kit.looks)[look] || !kit.map.formats[format]) stop("no such look or format");
  // One film as the app makes it: the sample texts of a usual length, all four compositions of the idea.
  const own = (kind) => scenesOf(kit, kind, { set: "usual" }), ideas = own("idea");
  const scenes = [own("hook")[0], ideas[0], ideas[1], own("steps")[0], own("quote")[0], ideas[2], ideas[3], own("takeaway")[0], own("source")[0]];
  show = showOf(kit, format, look, scenes);
  const frames = Math.round(Number(options.seconds || 10) * show.fps);
  show.scenes.forEach((scene, i) => { scene.start = i * frames; scene.frames = frames; });
  show.frames = frames * scenes.length;
  name = `${format} ${look}, the sample film`;
}
// The page needs a safe origin for the encoder, so it comes from this computer, not from a string.
const server = createServer((request, response) => {
  if (request.url === "/film") return void createReadStream(options.file).pipe(response);
  if (request.url === "/save") { const bytes = []; request.on("data", (part) => bytes.push(part)).on("end", () => { writeFileSync(options.save, Buffer.concat(bytes)); response.end(); }); return; }
  response.setHeader("content-type", "text/html; charset=utf-8");
  response.end(`<!doctype html><html data-look="${look}"><head><meta charset="utf-8">${kit ? kitHtml(kit) : ""}</head><body style="margin:0">${show ? `<canvas id="film" content="drawable" width="${show.width}" height="${show.height}" style="display:block"><div id="stage" drawable></div></canvas>` : ""}</body></html>`);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const { chromium } = playwright();
const browser = await chromium.launch({ channel: "msedge", headless: true }).catch((error) => stop(`Edge did not start (on Windows, use PowerShell): ${error.message.split("\n")[0]}`));
const page = await browser.newPage({ viewport: { width: show?.width || 800, height: show?.height || 600 } });
await page.goto(`http://127.0.0.1:${server.address().port}/`);
const found = await page.evaluate(measure, { show, limits: LIMITS, bitrate: BITRATE, parts, save: Boolean(options.save) }).catch((error) => stop(error.message.split("\n")[0]));
await browser.close();
server.close();

console.log(`film: ${name}: ${found.pictures} pictures`);
found.rows.forEach((row, i) => console.log(`  scene ${i + 1}: ${row.still} still (${row.run} in a row), mean change ${(row.change / row.count).toFixed(3)}, bands in ${(row.bands * 100).toFixed(2)}% of the smooth places`));
const share = found.still / found.pictures, bands = Math.max(...found.rows.map((row) => row.bands)), faults = [];
console.log(`  whole film: ${found.still} still (${(share * 100).toFixed(1)}%), ${found.most} in a row, bands at most ${(bands * 100).toFixed(2)}%`);
if (share > LIMITS.stillShare || found.most > LIMITS.stillRun) faults.push(`the film stands still: ${(share * 100).toFixed(1)}% of its pictures, ${found.most} in a row; at most ${LIMITS.stillShare * 100}% and ${LIMITS.stillRun}`);
if (bands > LIMITS.bands) faults.push(`bands in the ground: in ${(bands * 100).toFixed(2)}% of the smooth places; at most ${LIMITS.bands * 100}%`);
for (const fault of faults) console.log(`FAIL ${name}: ${fault}`);
console.log(faults.length ? `${faults.length} faults` : "all checks passed");
process.exit(faults.length ? 1 : 0);
