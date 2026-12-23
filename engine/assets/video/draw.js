// The drawing of a summary video in a headless browser: every picture of the show goes through the stage into a canvas,
// from there into the browser's own H.264 encoder, and in parts to the app (docs/changes/summary-video-plan.md, 3.8).
// The page reports codes and numbers only; the app writes the words for the person.
(async () => {
  'use strict';
  const read = (id) => JSON.parse(document.getElementById(id).textContent);
  const show = read('show'), order = read('order');
  const place = location.pathname;

  const PART = 1 << 20; // The app takes at most four times as much in one part.
  const PART_TIME = 1000; // A part leaves after this time (ms), also when it is small.
  const MOST_WAITING = 8 * PART; // More than this is not kept in memory: the drawing waits for the app.
  const SIGN_TIME = 5000; // Without a part for this time, a drawn picture is told by its number.
  const MOST_QUEUED = 6; // Pictures in the encoder.
  const KEY_EVERY = 2 * show.fps; // A player can go to every second second.
  const LOOK_EVERY = 10; // How often a scene that has not changed yet is looked at.

  // Why the drawing stops. `scene` counts from 1.
  class Stop extends Error {
    constructor(code, step, scene) {
      super(code);
      Object.assign(this, { code, step, scene });
    }
  }
  let step = 'start';

  // ---------- to the app ----------
  let told = performance.now(), left = told; // The last answer of the app, and the last part that went out.
  let parts = 0, waiting = [], waitingBytes = 0, unsent = 0, sending = Promise.resolve(), refused = false;

  async function post(name, body) {
    const answer = await fetch(`${place}/${name}`, { method: 'POST', body });
    if (!answer.ok) throw new Stop('drawing_stopped', `send${answer.status}`);
    told = performance.now();
  }

  // Parts go one after the other. A failed one is seen at the next `check`.
  function send() {
    if (!waitingBytes) return;
    const body = new Blob(waiting), size = waitingBytes, number = parts++;
    waiting = [];
    waitingBytes = 0;
    left = performance.now();
    unsent += size;
    sending = sending.then(() => post(`part?n=${number}`, body)).then(() => { unsent -= size; });
    sending.catch((error) => { refused = error; });
  }

  // ---------- the encoder ----------
  async function encoders() {
    const config = {
      codec: 'avc1.640028', width: show.width, height: show.height, framerate: show.fps, bitrate: order.bitrate,
      avc: { format: 'annexb' }, latencyMode: 'quality',
    };
    const usable = [];
    for (const hardwareAcceleration of ['prefer-hardware', 'prefer-software']) {
      const wanted = { ...config, hardwareAcceleration };
      const answer = await VideoEncoder.isConfigSupported(wanted).catch(() => null);
      if (answer?.supported) usable.push(wanted);
    }
    return usable;
  }

  function start(config) {
    const state = { fault: null, wake: () => {} };
    state.encoder = new VideoEncoder({
      output(chunk) {
        const bytes = new Uint8Array(chunk.byteLength);
        chunk.copyTo(bytes);
        waiting.push(bytes);
        waitingBytes += bytes.length;
      },
      error() {
        state.fault = new Stop('drawing_stopped', 'encoder');
        state.wake();
      },
    });
    state.encoder.addEventListener('dequeue', () => state.wake());
    state.encoder.configure(config);
    return state;
  }

  // ---------- the picture ----------
  const canvas = document.getElementById('picture'), stage = document.getElementById('stage');
  const lacking = () => new Stop('browser_lacks_feature', 'feature');

  function paint(context, frame) {
    return new Promise((resolve, reject) => {
      canvas.onpaint = () => {
        canvas.onpaint = null;
        try {
          context.reset();
          context.drawElementImage(stage, 0, 0);
          resolve(new VideoFrame(canvas, { timestamp: Math.round((frame * 1e6) / show.fps), duration: Math.round(1e6 / show.fps) }));
        } catch (error) {
          reject(error);
        }
      };
      VideoStage.seek(frame);
      canvas.requestPaint();
    });
  }

  // Looks whether a scene moves. The pictures are compared as they go to the encoder, before it can hide a small change.
  // Most scenes have changed at the second look, so this costs two or three readings for each scene.
  const looks = show.scenes.map(() => ({ first: null, moved: false }));
  async function look(picture, frame) {
    const index = show.scenes.findLastIndex((scene) => scene.start <= frame);
    const scene = show.scenes[index], seen = looks[index], at = frame - scene.start;
    const last = at === scene.frames - 1;
    if (seen.moved || (at % LOOK_EVERY && !last)) return;
    const bytes = new Uint8Array(picture.allocationSize({ format: 'RGBX' }));
    await picture.copyTo(bytes, { format: 'RGBX' });
    const now = new Uint32Array(bytes.buffer);
    if (!seen.first) seen.first = now;
    else if (now.some((value, i) => value !== seen.first[i])) Object.assign(seen, { first: null, moved: true });
    if (last && !seen.moved) throw new Stop('drawing_still', 'look', index + 1);
  }

  async function drawAll(config) {
    const state = start(config);
    const check = () => {
      if (state.fault) throw state.fault;
      if (refused) throw refused;
    };
    const context = canvas.getContext('2d', { alpha: false });
    canvas.addEventListener('contextlost', () => { state.fault = new Stop('drawing_stopped', 'contextlost'); state.wake(); });
    for (let frame = 0; frame < show.frames; frame++) {
      step = 'paint';
      const picture = await paint(context, frame);
      await look(picture, frame);
      check();
      step = 'encode';
      state.encoder.encode(picture, { keyFrame: frame % KEY_EVERY === 0 });
      picture.close();
      while (state.encoder.encodeQueueSize > MOST_QUEUED && !state.fault) await new Promise((resolve) => { state.wake = resolve; });
      check();
      step = 'send';
      if (waitingBytes >= PART || performance.now() - left > PART_TIME) send();
      if (unsent > MOST_WAITING) await sending;
      if (performance.now() - told > SIGN_TIME) await post(`alive?frame=${frame + 1}`);
    }
    step = 'flush';
    await state.encoder.flush();
    check();
    state.encoder.close();
    send();
    await sending;
  }

  try {
    if (!('drawElementImage' in CanvasRenderingContext2D.prototype) || !('requestPaint' in canvas) || typeof VideoEncoder === 'undefined') throw lacking();
    const configs = await encoders();
    if (!configs.length) throw lacking();
    canvas.width = show.width;
    canvas.height = show.height;
    canvas.style.cssText = `display:block;width:${show.width}px;height:${show.height}px`;
    document.body.style.margin = 0;
    step = 'build';
    await VideoStage.build(show, stage);
    const fault = VideoStage.problems()[0];
    if (fault) throw new Stop('text_does_not_fit', String(fault.reason), show.scenes.findIndex((scene) => scene.id === fault.scene) + 1);
    for (;;) {
      try {
        await drawAll(configs.shift());
        break;
      } catch (error) {
        // A hardware encoder can say yes and still fail at its first picture. Nothing is sent yet: the next one starts anew.
        if (error.step !== 'encoder' || parts || !configs.length) throw error;
        waiting = [];
        waitingBytes = 0;
        looks.forEach((seen) => Object.assign(seen, { first: null, moved: false }));
      }
    }
    await post('done');
  } catch (error) {
    const known = error instanceof Stop;
    const report = known ? { code: error.code, scene: error.scene, step: error.step } : { code: 'drawing_stopped', step: `${step}${error?.name}` };
    await fetch(`${place}/failed`, { method: 'POST', body: JSON.stringify(report) }).catch(() => {});
  }
})();
