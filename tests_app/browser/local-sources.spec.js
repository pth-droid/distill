// Change local-sources (R1): local files. The page reads the one format list of the engine (GET /api/formats).
const {test, expect} = require('@playwright/test');

test('the file field accepts exactly the kinds of the format list', async ({page}) => {
  await page.goto('/');
  const list = await page.evaluate(() => fetch('/api/formats').then(response => response.json()));
  const audio = list.formats.filter(item => item.route === 'audio').map(item => item.ext);
  expect(audio).toContain('.mov');
  expect(audio).toContain('.mkv');
  await page.locator('[data-input="file"]').click();
  await expect(page.locator('#source-file')).toHaveAttribute('accept', list.formats.map(item => item.ext).join(','));
});

// Test media are made by FFmpeg at test time (tones and a test picture); no recording of a person.
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
// Every folder made here is removed after the file's tests.
const made = [];
test.afterAll(() => { for (const folder of made) fs.rmSync(folder, {recursive: true, force: true}); });
function makeMedia(name, args) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'distill-pw-media-'));
  made.push(folder);
  const output = path.join(folder, name);
  const result = spawnSync('ffmpeg', ['-nostdin', '-v', 'error', '-y', ...args, output]);
  if (result.status !== 0) throw new Error(`FFmpeg could not make ${name}: ${result.stderr}`);
  return output;
}
const TWO_TRACKS = ['-f', 'lavfi', '-i', 'testsrc=size=160x120:rate=5', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=16000',
  '-f', 'lavfi', '-i', 'sine=frequency=880:sample_rate=16000', '-t', '4', '-map', '0:v', '-map', '1:a', '-map', '2:a', '-c:v', 'mpeg4', '-c:a', 'aac',
  '-ac:a:1', '2', '-metadata:s:a:0', 'language=vie', '-metadata:s:a:1', 'language=eng', '-disposition:a:0', 'default', '-disposition:a:1', '0'];
const ONE_TRACK = ['-f', 'lavfi', '-i', 'testsrc=size=160x120:rate=5', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=16000', '-t', '4',
  '-c:v', 'mpeg4', '-c:a', 'aac', '-ac', '2', '-metadata:s:a:0', 'language=eng'];

async function importAudio(page, file) {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles(file);
  await page.locator('#create-button').click();
  await expect(page.locator('#approve-audio')).toBeVisible();
}

test('AC-L7: the approval card lists both audio tracks, the default one chosen, and sends the chosen one', async ({page}) => {
  await importAudio(page, makeMedia('two.mkv', TWO_TRACKS));
  const choice = page.locator('#audio-track');
  await expect(choice.locator('option')).toHaveCount(2);
  await expect(choice).toHaveValue('0');
  await expect(choice.locator('option').nth(0)).toContainText('(vie)');
  await expect(choice.locator('option').nth(1)).toContainText('(eng)');
  await choice.selectOption('1');
  // The answer is caught here: no transcription service is asked in this test.
  let sent = null;
  await page.route('**/api/jobs/*/approve', async route => { sent = route.request().postDataJSON(); await route.fulfill({status: 409, json: {detail: 'Stopped by the test.'}}); });
  await page.locator('#audio-consent').check();
  const paid = page.locator('#paid-audio-confirm');
  if (await paid.count()) await paid.check();
  const free = page.locator('#free-confirm');
  if (await free.count()) await free.check();
  await page.locator('#approve-audio').click();
  await expect.poll(() => sent && sent.audio_track).toBe(1);
});

test('AC-L8: a file with one audio track shows the track line and no choice', async ({page}) => {
  await importAudio(page, makeMedia('one.mp4', ONE_TRACK));
  await expect(page.locator('#audio-track')).toHaveCount(0);
  await expect(page.locator('.track-line')).toContainText('(eng)');
});

test('the consent for a transcription on this computer names the chosen model', async ({page}) => {
  const meeting = value => page.evaluate(service => fetch('/api/settings', {method: 'PUT', headers: {'x-distill': document.querySelector('meta[name="distill-token"]').content, 'Content-Type': 'application/json'},
    body: JSON.stringify({transcription_providers: {video: 'soniox', meeting: service, lecture: 'soniox'}})}).then(response => response.status), value);
  await page.goto('/');
  expect(await meeting('local')).toBe(200);
  try {
    await importAudio(page, makeMedia('local.mp4', ONE_TRACK));
    await expect(page.locator('label:has(#audio-consent)')).toHaveText('I approve transcribing this source on this computer with Cohere Transcribe 2.0.');
  } finally {
    // The defaults that the other browser checks expect.
    await meeting('soniox');
  }
});

async function formatList(page) {
  return (await page.evaluate(() => fetch('/api/formats').then(response => response.json()))).formats;
}

test('AC-L1: the drop zone lists exactly the format list in three columns; click, Enter and Space open the picker', async ({page}) => {
  await page.goto('/');
  const list = await formatList(page);
  await page.locator('[data-input="file"]').click();
  const zone = page.locator('#drop-zone');
  await expect(zone).toBeVisible();
  for (const column of ['audio', 'video', 'document']) {
    await expect(page.locator(`.drop-column[data-column="${column}"] .drop-kinds`)).toHaveText(list.filter(item => item.column === column && item.ext !== '.htm').map(item => item.ext).join(' '));
  }
  await expect(page.locator('.drop-column')).toHaveCount(3);
  // In an ordinary browser the zone opens the page's own file field. Each way is tried on a page of its own: Chromium
  // drops a request for a file dialog while it still holds the one before, a few milliseconds after that one opened.
  for (const [at, open] of [() => zone.press('Enter'), () => zone.press('Space'), () => zone.click()].entries()) {
    if (at) {
      await page.reload();
      await page.locator('[data-input="file"]').click();
    }
    const chooser = page.waitForEvent('filechooser');
    await open();
    await chooser;
  }
});

// The Distill window, as the desktop shell makes it: the shell's start script sets window.distillDesktop, and the
// engine's picker answers through the test route in place of the Windows dialog.
async function desktopPage(page) {
  await page.addInitScript(() => { window.distillDesktop = true; });
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await expect(page.locator('#drop-zone')).toBeVisible();
}
const secret = page => page.evaluate(() => document.querySelector('meta[name="distill-token"]').content);
async function testRoute(page, route, body) {
  const token = await secret(page);
  return page.evaluate(async ([route, body, token]) => (await fetch(route, {method: 'POST', headers: {'x-distill': token, 'Content-Type': 'application/json'}, body: JSON.stringify(body)})).json(), [route, body, token]);
}
function scratchFile(name, text) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'distill-pw-file-'));
  made.push(folder);
  const file = path.join(folder, name);
  fs.writeFileSync(file, text);
  return file;
}
const SRT = '1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:00:20,000 --> 00:00:25,000\nCooling slows it.\n';

test('AC-L1 (window): a click opens the engine picker, the chosen file shows with its kind, and the job uses its handle', async ({page}) => {
  await desktopPage(page);
  const file = scratchFile('picked notes.srt', SRT);
  await testRoute(page, '/api/_test/next-pick', {path: file});
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST') sent.push(request.url()); });
  await page.locator('#drop-zone').click();
  await expect(page.locator('#chosen-file')).toBeVisible();
  await expect(page.locator('#chosen-name')).toHaveText('picked notes.srt');
  await expect(page.locator('#drop-zone')).toBeHidden();
  await expect(page.locator('#import-url-row')).toBeVisible();
  await expect(page.locator('#recording-row')).toBeHidden();
  await page.locator('#import-title').fill('Picked in the window');
  await page.locator('#create-button').click();
  await expect(page.locator('#view-jobs')).toBeVisible();
  expect(sent.some(url => url.endsWith('/api/local-import'))).toBe(true);
  expect(sent.some(url => url.endsWith('/api/import') || url.endsWith('/api/audio-import'))).toBe(false);
});

test('AC-L1 (window): a file dropped on the window is selected; the zone lights while a file is over it', async ({page}) => {
  await desktopPage(page);
  const {id} = await testRoute(page, '/api/_test/local-file', {path: scratchFile('dropped.srt', SRT)});
  await page.evaluate(() => window.distillDrop({type: 'over', count: 1}));
  await expect(page.locator('#drop-zone')).toHaveClass(/is-over/);
  await page.evaluate(() => window.distillDrop({type: 'leave'}));
  await expect(page.locator('#drop-zone')).not.toHaveClass(/is-over/);
  await page.evaluate(id => window.distillDrop({type: 'drop', id}), id);
  await expect(page.locator('#chosen-name')).toHaveText('dropped.srt');
});

test('AC-L2: an unsupported kind or a failed drop give the message and send nothing', async ({page}) => {
  await desktopPage(page);
  const sent = [];
  page.on('request', request => { if (/local-import|audio-import|\/api\/import/.test(request.url())) sent.push(request.url()); });
  await page.evaluate(() => window.distillDrop({type: 'drop', error: 'unreadable'}));
  await expect(page.locator('#new-error')).toBeVisible();
  const {id} = await testRoute(page, '/api/_test/local-file', {path: scratchFile('clip.avi', 'not a supported kind')});
  await page.evaluate(id => window.distillDrop({type: 'drop', id}), id);
  await expect(page.locator('#new-error')).toContainText('.mkv');
  await expect(page.locator('#new-error')).toContainText('.json');
  await expect(page.locator('#chosen-file')).toBeHidden();
  // In an ordinary browser too: the page's own field refuses the kind before anything is sent.
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'clip.wmv', mimeType: 'video/x-ms-wmv', buffer: Buffer.from('x')});
  await expect(page.locator('#new-error')).toContainText('.mov');
  await page.locator('#create-button').click();
  await expect(page.locator('#new-error')).toBeVisible();
  expect(sent).toEqual([]);
});

test('AC-L11 and Q-01: the drop zone is a keyboard button with a name for screen readers; its words are English whatever the explanation language, and the vi words stay complete', async ({page}) => {
  const words = {};
  try {
    for (const language of ['en', 'vi']) {
      await page.goto('/');
      const token = await secret(page);
      await page.evaluate(([language, token]) => fetch('/api/settings', {method: 'PUT', headers: {'x-distill': token, 'Content-Type': 'application/json'}, body: JSON.stringify({language})}), [language, token]);
      await page.goto('/');
      await expect(page.locator('#defaults-label')).not.toHaveText(/Loading/);
      await page.locator('[data-input="file"]').click();
      const zone = page.getByRole('button', {name: 'Drop files here, or choose them'});
      await expect(zone).toBeVisible();
      await expect(zone).toHaveAttribute('id', 'drop-zone');
      await zone.focus();
      await expect(zone).toBeFocused();
      words[language] = await page.evaluate(() => [...document.querySelectorAll('[data-local-text], .drop-column-name, .drop-column-limit, #drop-zone-limit')].map(item => item.textContent.trim()));
      expect(words[language].every(Boolean)).toBe(true);
    }
    expect(words.vi).toEqual(words.en);
    expect(words.en).toContain('File');
    const keys = await page.evaluate(() => [Object.keys(LOCAL_TEXT.en).sort(), Object.keys(LOCAL_TEXT.vi).sort()]);
    expect(keys[1]).toEqual(keys[0]);
  } finally {
    await page.evaluate(() => fetch('/api/settings', {method: 'PUT', headers: {'x-distill': document.querySelector('meta[name="distill-token"]').content, 'Content-Type': 'application/json'}, body: JSON.stringify({language: 'vi'})}));
  }
});

test('AC-L1 and batch (ordinary browser): one dropped file is selected; several become a list of files', async ({page}) => {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  const drop = names => page.locator('#drop-zone').evaluate((zone, names) => {
    const data = new DataTransfer();
    for (const name of names) data.items.add(new File(['1\n00:00:01,000 --> 00:00:02,000\nHello.\n'], name, {type: 'text/plain'}));
    zone.dispatchEvent(new DragEvent('dragover', {dataTransfer: data, bubbles: true, cancelable: true}));
    zone.dispatchEvent(new DragEvent('drop', {dataTransfer: data, bubbles: true, cancelable: true}));
  }, names);
  await drop(['a.srt', 'b.srt']);
  await expect(page.locator('#chosen-name')).toHaveText(/2 files|2 tệp/);
  await expect(page.locator('#batch-list li')).toHaveCount(2);
  await expect(page.locator('#new-error')).toBeHidden();
  // A file taken out of the list leaves one: the ordinary single choice again.
  await page.locator('#batch-list li').first().locator('button').click();
  await expect(page.locator('#chosen-name')).toHaveText('b.srt');
  await expect(page.locator('#batch-list')).toBeHidden();
  await page.locator('#change-file').evaluate(button => { state.chosen = null; showChosen(); });
  await drop(['notes.srt']);
  await expect(page.locator('#chosen-name')).toHaveText('notes.srt');
  await expect(page.locator('#new-error')).toBeHidden();
});

test('ordinary browser: a file chosen before the format list arrives is judged when the list is there', async ({page}) => {
  let answer;
  const held = new Promise(resolve => { answer = resolve; });
  await page.route('**/api/formats', async route => { await held; await route.continue(); });
  await page.goto('/#new');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'early.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)});
  await expect(page.locator('#new-error')).toBeHidden();
  answer();
  await expect(page.locator('#chosen-file')).toBeVisible();
  await expect(page.locator('#chosen-name')).toHaveText('early.srt');
  await expect(page.locator('#new-error')).toBeHidden();
});

test('ordinary browser: a kind that is not supported, chosen before the format list arrives, is refused with the full list', async ({page}) => {
  let answer;
  const held = new Promise(resolve => { answer = resolve; });
  await page.route('**/api/formats', async route => { await held; await route.continue(); });
  await page.goto('/#new');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'early.xyz', mimeType: 'application/octet-stream', buffer: Buffer.from('x')});
  answer();
  await expect(page.locator('#new-error')).toContainText('not supported');
  await expect(page.locator('#new-error')).toContainText('.srt');
  await expect(page.locator('#chosen-file')).toBeHidden();
});

test('N-02: a drag over the window that leaves without a drop keeps the file already chosen', async ({page}) => {
  await desktopPage(page);
  await testRoute(page, '/api/_test/next-pick', {path: scratchFile('kept.srt', SRT)});
  await page.locator('#drop-zone').click();
  await expect(page.locator('#chosen-name')).toHaveText('kept.srt');
  await page.evaluate(() => window.distillDrop({type: 'over', count: 1}));
  await expect(page.locator('#drop-zone')).toBeVisible();
  await expect(page.locator('#drop-zone')).toHaveClass(/is-over/);
  await page.evaluate(() => window.distillDrop({type: 'leave'}));
  await expect(page.locator('#chosen-file')).toBeVisible();
  await expect(page.locator('#chosen-name')).toHaveText('kept.srt');
  await expect(page.locator('#drop-zone')).toBeHidden();
});

test('N-04: a refused file is no longer shown as chosen and the message stays', async ({page}) => {
  const silent = makeMedia('silent.mp4', ['-f', 'lavfi', '-i', 'testsrc=size=160x120:rate=5', '-t', '2', '-c:v', 'mpeg4']);
  // In the window (a handle).
  await desktopPage(page);
  await testRoute(page, '/api/_test/next-pick', {path: silent});
  await page.locator('#drop-zone').click();
  await expect(page.locator('#chosen-name')).toHaveText('silent.mp4');
  await page.locator('#create-button').click();
  await expect(page.locator('#new-error')).toContainText('no audio track');
  await expect(page.locator('#chosen-file')).toBeHidden();
  await expect(page.locator('#drop-zone')).toBeVisible();
  // In an ordinary browser (the upload).
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles(silent);
  await expect(page.locator('#chosen-name')).toHaveText('silent.mp4');
  await page.locator('#create-button').click();
  await expect(page.locator('#new-error')).toContainText('no audio track');
  await expect(page.locator('#chosen-file')).toBeHidden();
});

test('batch (ordinary browser): files of a kind that is not supported are skipped and said so; the rest are kept', async ({page}) => {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles([
    {name: 'a.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'b.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT.replace('Heating', 'Warming'))},
    {name: 'clip.wmv', mimeType: 'video/x-ms-wmv', buffer: Buffer.from('x')},
  ]);
  await expect(page.locator('#batch-list li')).toHaveCount(2);
  await expect(page.locator('#new-error')).toContainText('clip.wmv');
  await expect(page.locator('#import-url-row')).toBeHidden();
});

test('batch (ordinary browser): Create sends one request per file, each its own job, with the same answer on AI usage', async ({page}) => {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  // Chromium gives no readable multipart body to Playwright here, so the page itself records each uploaded file name.
  await page.evaluate(() => {
    window.__imports = [];
    const original = window.fetch;
    window.fetch = (url, options) => {
      if (String(url).endsWith('/api/import') && options?.body instanceof FormData) window.__imports.push(options.body.get('file').name);
      return original(url, options);
    };
  });
  await page.locator('#source-file').setInputFiles([
    {name: 'first.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'second.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT.replace('Heating', 'Warming'))},
    {name: 'third.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT.replace('Cooling', 'Chilling'))},
  ]);
  await expect(page.locator('#batch-list li')).toHaveCount(3);
  await page.locator('#create-button').click();
  await expect(page.locator('#view-jobs')).toBeVisible();
  expect(await page.evaluate(() => window.__imports)).toEqual(['first.srt', 'second.srt', 'third.srt']);
  expect(await page.evaluate(() => state.jobs.length)).toBeGreaterThanOrEqual(3);
});

test('batch (window): several dropped files are listed by their handles and go to the engine as one local import each', async ({page}) => {
  await desktopPage(page);
  const ids = [];
  for (const name of ['one.srt', 'two.srt']) ids.push((await testRoute(page, '/api/_test/local-file', {path: scratchFile(name, SRT.replace('Heating', name))})).id);
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST' && request.url().endsWith('/api/local-import')) sent.push(request.postDataJSON()); });
  await page.evaluate(ids => window.distillDrop({type: 'drop', ids}), ids);
  await expect(page.locator('#chosen-name')).toHaveText(/2 files|2 tệp/);
  await expect(page.locator('#batch-list li')).toHaveCount(2);
  await page.locator('#create-button').click();
  await expect(page.locator('#view-jobs')).toBeVisible();
  expect(sent.map(body => body.handle)).toEqual(ids);
});

test('batch (ordinary browser): two recordings are approved once at Start and each is approved with the default track', async ({page}) => {
  const files = [makeMedia('one.mp4', ONE_TRACK), makeMedia('two.mkv', TWO_TRACKS)];
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles(files);
  await expect(page.locator('#batch-list li')).toHaveCount(2);
  await expect(page.locator('#batch-consent')).toBeVisible();
  // Without the one answer nothing is sent.
  const created = [];
  page.on('request', request => { if (request.method() === 'POST' && request.url().endsWith('/api/audio-import')) created.push(request.url()); });
  await page.locator('#create-button').click();
  await expect(page.locator('#new-error')).toContainText('Tick the box');
  expect(created).toEqual([]);
  const approvals = [];
  await page.route('**/api/jobs/*/approve', async route => { approvals.push(route.request().postDataJSON()); await route.fulfill({status: 409, json: {detail: 'Stopped by the test.'}}); });
  await page.locator('#batch-audio-consent').check();
  if (await page.locator('#batch-audio-extra-row').isVisible()) await page.locator('#batch-audio-extra').check();
  await page.locator('#create-button').click();
  await expect.poll(() => approvals.length).toBe(2);
  expect(created.length).toBe(2);
  expect(approvals.every(body => body.approved === true && body.audio_track === undefined)).toBe(true);
});

// Change join-files: several recordings or transcripts with times become one page, one chapter for each file.
test('join (ordinary browser): the choice appears for two or more files, orders them by the numbers in their names, and sends one group', async ({page}) => {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  const headers = [];
  page.on('request', request => { if (request.url().endsWith('/api/import')) headers.push(request.headers()['x-distill-join']); });
  await page.locator('#source-file').setInputFiles([
    {name: 'Buoi 10.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'Buoi 2.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT.replace('Heating', 'Warming'))},
    {name: 'Buoi 1.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT.replace('Cooling', 'Chilling'))},
  ]);
  await expect(page.locator('#join-box')).toBeVisible();
  // Separate pages stay the default: no order, no arrows.
  await expect(page.locator('#join-on')).not.toBeChecked();
  await expect(page.locator('[data-batch-move]')).toHaveCount(0);
  await page.locator('#join-on').check();
  await expect(page.locator('#batch-list .batch-name')).toHaveText(['Buoi 1.srt', 'Buoi 2.srt', 'Buoi 10.srt']);
  await expect(page.locator('#join-hint')).toContainText('numbers in the file names');
  await page.locator('[data-batch-move="0:1"]').click();
  await expect(page.locator('#batch-list .batch-name').first()).toHaveText('Buoi 2.srt');
  await page.locator('#create-button').click();
  await expect(page.locator('#view-jobs')).toBeVisible();
  expect(headers).toHaveLength(3);
  const sent = headers.map(value => JSON.parse(decodeURIComponent(value)));
  expect(new Set(sent.map(item => item.group)).size).toBe(1);
  expect(sent.map(item => [item.index, item.total, item.part])).toEqual([[0, 3, 'Buoi 2'], [1, 3, 'Buoi 1'], [2, 3, 'Buoi 10']]);
  // In the real engine the three files end as one page: one job complete, the other two joined into it.
  await expect.poll(() => page.evaluate(async () => {
    const answer = await (await fetch('/api/jobs', {headers: {'x-distill': token}})).json();
    return answer.jobs.filter(job => job.input?.join).map(job => job.state).sort().join();
  }), {timeout: 40000}).toBe('complete,joined,joined');
});

test('join (ordinary browser): a letter before the number does not decide the order, the number does', async ({page}) => {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles([
    {name: 'a_Buoi_3.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'b_Buoi_1.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'c_Buoi_2.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
  ]);
  await page.locator('#join-on').check();
  await expect(page.locator('#batch-list .batch-name')).toHaveText(['b_Buoi_1.srt', 'c_Buoi_2.srt', 'a_Buoi_3.srt']);
  await expect(page.locator('#join-hint')).toContainText('numbers in the file names');
});

test('join (ordinary browser): names without numbers are said to be sorted by name, and a document cannot be joined', async ({page}) => {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles([
    {name: 'intro.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'basics.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
  ]);
  await page.locator('#join-on').check();
  await expect(page.locator('#join-hint')).toContainText('do not say which comes first');
  await page.locator('#join-on').uncheck();
  await page.locator('#source-file').setInputFiles([
    {name: 'a.srt', mimeType: 'text/plain', buffer: Buffer.from(SRT)},
    {name: 'b.md', mimeType: 'text/markdown', buffer: Buffer.from('# Title\n\nSome words.\n')},
  ]);
  await expect(page.locator('#join-on')).toBeDisabled();
  await expect(page.locator('#join-hint')).toContainText('2 to 12 files');
});
