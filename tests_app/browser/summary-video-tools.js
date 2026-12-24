/* What the summary-video specs share: the stand-ins of the test engine (drawing and voice), the key of the voice service,
 * and a finished piece. API calls go through the page's own fetch, as in the other specs. The key is a test text that the
 * test engine keeps in memory; the Credential Manager of this computer is never read or written, and the engine must run
 * without GEMINI_VOICE_API_KEY, GEMINI_API_KEY and SONIOX_API_KEY (`noRealKey` stops the run otherwise). */
const {test: base, expect} = require('@playwright/test');
const path = require('node:path');

const MP4 = format => path.join(__dirname, '..', 'fixtures', `summary-video-${format}.mp4`);
const KEY = 'test-voice-key-not-real';

const call = (page, url, method = 'GET', body = undefined) => page.evaluate(async ([url, method, body]) => {
  const token = document.querySelector('meta[name="distill-token"]').content;
  const response = await fetch(url, {method, headers: {'x-distill': token, ...(body === undefined ? {} : {'content-type': 'application/json'})}, body: body === undefined ? undefined : JSON.stringify(body)});
  let answer = null; try { answer = await response.json(); } catch {}
  return {status: response.status, body: answer};
}, [url, method, body]);

const settings = async page => (await call(page, '/api/settings')).body;
const steer = async (page, body) => { const answer = await call(page, '/api/_test/video', 'POST', body); expect(answer.status).toBe(200); };
const answers = async (page, list) => { const answer = await call(page, '/api/_test/voice', 'POST', {answers: list}); expect(answer.status).toBe(200); };
const voiceRequests = async page => (await call(page, '/api/_test/voice')).body.requests.length;
const setKey = async page => { expect((await call(page, '/api/credentials/gemini_voice', 'PUT', {key: KEY})).status).toBe(200); };
const removeKey = page => call(page, '/api/credentials/gemini_voice', 'DELETE');
// Soniox has no key of its own for the voice: it is the one of the transcription.
const setSonioxKey = async page => { expect((await call(page, '/api/credentials/soniox', 'PUT', {key: KEY})).status).toBe(200); };
const removeSonioxKey = page => call(page, '/api/credentials/soniox', 'DELETE');
// The service that each recorded voice request was for.
const voiceServices = async page => (await call(page, '/api/_test/voice')).body.requests.map(request => request.service);
const videoOf = async (page, id) => (await call(page, `/api/generations/${id}/video`)).body;
const waitFor = (page, id, state) => expect.poll(async () => (await videoOf(page, id)).job?.state, {timeout: 25000}).toBe(state);

async function noRealKey(page) {
  const {credentials} = await settings(page);
  for (const [name, variables] of [['gemini_voice', 'GEMINI_VOICE_API_KEY and GEMINI_API_KEY'], ['soniox', 'SONIOX_API_KEY']])
    if (credentials[name].configured && credentials[name].source === 'environment') throw new Error(`Run the suite without ${variables}.`);
}

/* Every test starts with a stand-in that works, no voice key, Gemini and English words, and leaves the engine as it found it. */
const test = base.extend({
  clean: [async ({page}, use) => {
    await page.goto('/#library');
    await noRealKey(page);
    const saved = (await settings(page)).preferences;
    await removeKey(page);
    await removeSonioxKey(page);
    await prefer(page, {language: 'en', provider: 'codex', allow_paid_llm: false, voice_service: 'gemini'});
    await steer(page, {on: true, browser: 'ok', ffmpeg: 'ok', sound: 'ok', draw: 'ok', mux: 'ok', file: MP4('upright')});
    await answers(page, []);
    // The page loads again in the test, with these settings.
    await page.goto('about:blank');
    try { await use(); } finally {
      await page.unrouteAll({behavior: 'ignoreErrors'});
      await page.goto('/#library');
      const running = (await call(page, '/api/jobs')).body.jobs.filter(job => job.input.kind === 'video' && !['complete', 'failed', 'cancelled'].includes(job.state));
      for (const job of running) await call(page, `/api/jobs/${job.id}/cancel`, 'POST');
      await steer(page, {on: true, browser: 'ok', ffmpeg: 'ok', sound: 'ok', draw: 'ok', mux: 'ok', file: null});
      await steer(page, {on: false});
      await answers(page, []);
      await removeKey(page);
      await removeSonioxKey(page);
      const back = await call(page, '/api/settings', 'PUT', saved);
      expect(back.status).toBe(200);
    }
  }, {auto: true}],
});

/* Four ideas: the smallest piece that can have a video (the fixture provider knows these three lines). */
const srt = title => ['Quầy Bắc đạt 24 phần trăm.', 'Quầy Nam đạt 16,5 phần trăm.', 'Quầy Đông đạt 8 phần trăm.', `Phần cuối: ${title}.`]
  .map((text, index) => `${index + 1}\n00:0${index}:10,000 --> 00:0${index}:15,000\n${text}\n`).join('\n');

async function openStart(page) {
  // A change of the hash alone does not load the page again, and the settings of the test must arrive.
  await page.goto('about:blank');
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('#video-row')).toHaveAttribute('data-ready', 'true');
}
async function chooseFile(page, title, text = srt(title)) {
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'source.srt', mimeType: 'text/plain', buffer: Buffer.from(text)});
  await page.locator('#import-title').fill(title);
}
/* A finished piece made through the API as the start page makes it. Returns its id. */
async function makePiece(page, title, {output = 'page', text = srt(title), video = null, approved = false} = {}) {
  if (!page.url().startsWith('http')) await page.goto('/#library');
  const job = await page.evaluate(async ([title, output, text, video, approved]) => {
    const form = new FormData();
    form.append('file', new File([text], 'source.srt', {type: 'text/plain'}));
    form.append('title', title);
    form.append('preference_json', JSON.stringify({output_format: output, provider: 'codex'}));
    form.append('paid_usage_approved', String(approved));
    form.append('url', ''); form.append('language', 'unknown');
    if (video) form.append('video_json', JSON.stringify(video));
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch('/api/import', {method: 'POST', headers: {'x-distill': token}, body: form});
    if (!response.ok) throw new Error(`import ${response.status} ${await response.text()}`);
    return (await response.json()).job.id;
  }, [title, output, text, video, approved]);
  let id = null;
  await expect.poll(async () => { const row = (await call(page, `/api/jobs/${job}`)).body; id = row.generation_id; return row.state; }, {timeout: 25000}).toBe('complete');
  return id;
}
/* Asks for a video over the API and waits for its end. */
async function makeVideo(page, id, format, voice = false, end = 'complete') {
  await steer(page, {file: MP4(format)});
  const answer = await call(page, `/api/generations/${id}/video`, 'POST', {format, voice, paid_usage_approved: voice});
  expect(answer.status).toBe(201);
  await waitFor(page, id, end);
}
async function openPiece(page, title) {
  await page.goto('/#library');
  await page.reload();
  await page.locator('.page-card').filter({hasText: title}).first().locator('[data-open]').click();
  await expect(page.locator('#reader-title')).toHaveText(title);
}
const prefer = async (page, values) => { expect((await call(page, '/api/settings', 'PUT', values)).status).toBe(200); };
const language = (page, value) => prefer(page, {language: value});

// The interface is English whatever the language of the Settings (owner decision Q-01): no Vietnamese letter in our words.
const VIETNAMESE = /[ạảãàáâậầấẩẫăặằắẳẵẹẻẽèéêệềếểễịỉĩìíọỏõòóôộồốổỗơợờớởỡụủũùúưựừứửữỵỷỹỳýđ]/i;

module.exports = {VIETNAMESE, test, expect, MP4, KEY, call, settings, steer, answers, voiceRequests, setKey, removeKey, setSonioxKey, removeSonioxKey, voiceServices, videoOf, waitFor, srt, openStart, chooseFile, makePiece, makeVideo, openPiece, prefer, language};
