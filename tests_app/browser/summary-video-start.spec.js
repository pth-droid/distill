// Change summary-video, task T4: the row on the start page, the yes at Create, a source that is already saved, and the
// Voice section of Settings. The requests are read wherever money or "the same as today" matters.
const {test, expect, call, steer, setKey, openStart, chooseFile, makePiece, openPiece, videoOf, waitFor, prefer, language, KEY, VIETNAMESE} = require('./summary-video-tools.js');

const link = 'https://www.youtube.com/watch?v=jNQXAC9IVRw';
const format = (page, name) => page.getByRole('group', {name: 'Summary video', exact: true}).getByRole('button', {name, exact: true});
const voice = (page, name) => page.getByRole('group', {name: 'Voice', exact: true}).getByRole('button', {name, exact: true});
const yes = page => page.getByRole('checkbox', {name: /^I approve/});
const create = page => page.locator('#create-button');

/* Holds back every request that makes a job, and returns their bodies. */
async function catchJobs(page, answer = {status: 409, json: {detail: 'Held by the test.'}}) {
  const sent = [];
  for (const path of ['jobs', 'import', 'audio-import', 'local-import']) await page.route(`**/api/${path}`, async route => {
    if (route.request().method() !== 'POST') return route.fallback();
    sent.push(route.request().postDataBuffer().toString('utf8'));
    await route.fulfill(answer);
  });
  return sent;
}

test('AC-V01: the row has Off, Upright and Wide and starts at Off, for a page and for a deck', async ({page}) => {
  await openStart(page);
  for (const output of ['Interactive page', 'Lecture slides']) {
    await page.getByRole('button', {name: output, exact: true}).click();
    await expect(format(page, 'Off')).toHaveAttribute('aria-pressed', 'true');
    await expect(format(page, 'Upright 9:16')).toHaveAttribute('aria-pressed', 'false');
    await expect(format(page, 'Wide 16:9')).toHaveAttribute('aria-pressed', 'false');
    for (const name of ['On', 'Off']) await expect(voice(page, name)).toBeDisabled();
  }
  for (const source of ['youtube', 'file']) {
    await page.locator(`[data-input="${source}"]`).click();
    await expect(format(page, 'Off')).toHaveAttribute('aria-pressed', 'true');
  }
});

test('AC-V01: with Off nothing about a video is sent, for a link and for a file', async ({page}) => {
  await openStart(page);
  const sent = await catchJobs(page);
  await page.locator('#video-url').fill(link);
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(Object.keys(JSON.parse(sent[0])).sort()).toEqual(['paid_usage_approved', 'preferences', 'regenerate', 'url']);
  // A choice that is taken back leaves no trace.
  await format(page, 'Wide 16:9').click();
  await format(page, 'Off').click();
  await create(page).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toBe(sent[0]);
  await chooseFile(page, 'Off file');
  await create(page).click();
  await expect.poll(() => sent.length).toBe(3);
  expect(sent[2]).not.toMatch(/video_json|upright|wide/);
});

test('AC-V01: a chosen format goes with a link, a transcript, a recording and a file of the app window', async ({page}) => {
  await openStart(page);
  // A refusal with no reason about the file, so that the chosen file stays.
  const sent = await catchJobs(page, {status: 500, json: {detail: 'Held by the test.'}});
  await format(page, 'Upright 9:16').click();
  await page.locator('#video-url').fill(link);
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0]).video).toEqual({format: 'upright', voice: false, music: 'auto'});
  await format(page, 'Wide 16:9').click();
  await chooseFile(page, 'Transcript');
  await create(page).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toMatch(/name="video_json"\r\n\r\n\{"format":"wide","voice":false,"music":"auto"\}/);
  await page.locator('#source-file').setInputFiles({name: 'talk.mp3', mimeType: 'audio/mpeg', buffer: Buffer.alloc(2000)});
  await create(page).click();
  await expect.poll(() => sent.length).toBe(3);
  expect(sent[2]).toMatch(/name="recording_type"/);
  expect(sent[2]).toMatch(/name="video_json"\r\n\r\n\{"format":"wide","voice":false,"music":"auto"\}/);
  await page.evaluate(() => chooseHandle({id: 'a'.repeat(32), name: 'notes.srt', size: 200, kind: 'transcript', route: 'transcript'}));
  await create(page).click();
  await expect.poll(() => sent.length).toBe(4);
  expect(JSON.parse(sent[3]).video).toEqual({format: 'wide', voice: false, music: 'auto'});
});

test('AC-V01: the piece is made first, then one video of it, and the row is at Off again', async ({page}) => {
  const title = `Row to video ${Date.now()}`;
  await openStart(page);
  await format(page, 'Wide 16:9').click();
  await chooseFile(page, title);
  await create(page).click();
  await expect(page.locator('#job-detail')).toContainText('Your learning page is ready.', {timeout: 25000});
  await expect(page.locator('#job-detail')).toContainText('with a summary video, Wide 16:9');
  const piece = (await call(page, '/api/library')).body.generations.find(item => item.title === title);
  await waitFor(page, piece.id, 'complete');
  const jobs = (await call(page, '/api/jobs')).body.jobs.filter(job => job.input.title === title);
  expect(jobs.map(job => job.input.kind).filter(kind => kind === 'video')).toHaveLength(1);
  expect(jobs.find(job => job.input.kind === 'video').input).toMatchObject({format: 'wide', voice: false, generation_id: piece.id});
  expect((await videoOf(page, piece.id)).videos).toHaveProperty('wide');
  await page.locator('.nav-item[data-view="new"]').click();
  await expect(format(page, 'Off')).toHaveAttribute('aria-pressed', 'true');
});

test('AC-V12: without a browser for it the row says why, and Create with Off works', async ({page}) => {
  await page.goto('/#library');
  await steer(page, {browser: 'browser_old'});
  await openStart(page);
  await expect(page.locator('#video-row')).toContainText('Update Microsoft Edge to make a video.');
  await expect(format(page, 'Upright 9:16')).toBeDisabled();
  await expect(format(page, 'Wide 16:9')).toBeDisabled();
  await steer(page, {browser: 'browser_missing'});
  await page.reload();
  await expect(page.locator('#video-row')).toContainText('Install Microsoft Edge or Google Chrome to make a video.');
  const sent = await catchJobs(page);
  await page.locator('#video-url').fill(link);
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0])).not.toHaveProperty('video');
});

test('AC-V26: with no voice service the voice is Off, cannot be changed, and the row leads to Settings', async ({page}) => {
  await openStart(page);
  await format(page, 'Upright 9:16').click();
  await expect(voice(page, 'Off')).toHaveAttribute('aria-pressed', 'true');
  await expect(voice(page, 'On')).toBeDisabled();
  await expect(yes(page)).toBeHidden();
  await page.locator('#video-row').getByRole('link', {name: 'Set up the voice in Settings'}).click();
  await expect(page.getByRole('heading', {name: 'Voice', exact: true})).toBeVisible();
  await expect(page).toHaveURL(/#settings\/ai$/);
});

test('AC-V26, AC-V29: with a service the voice starts On, the row names it, and the yes is asked beside a subscription tool', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await openStart(page);
  const sent = await catchJobs(page);
  await page.locator('#video-url').fill(link);
  await format(page, 'Upright 9:16').click();
  await expect(voice(page, 'On')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#video-row')).toContainText('Gemini reads the words aloud and can charge for it.');
  await expect(yes(page)).not.toBeChecked();
  await expect(page.locator('#new-paid-row')).toHaveText('I approve that Gemini reads the summary video aloud. Gemini can charge for it.');
  // Without the yes nothing is sent, and the page says what is missing.
  await create(page).click();
  await expect(page.locator('#new-error')).toHaveText('Give your approval for Gemini first, or turn the voice off.');
  await expect(yes(page)).toBeFocused();
  expect(sent).toHaveLength(0);
  await yes(page).check();
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0])).toMatchObject({paid_usage_approved: true, video: {format: 'upright', voice: true}});
  // Voice off: no question is left, and no yes is sent.
  await voice(page, 'Off').click();
  await expect(yes(page)).toBeHidden();
  await create(page).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(JSON.parse(sent[1])).toMatchObject({paid_usage_approved: false, video: {format: 'upright', voice: false}});
});

test('AC-V29: a yes for the text AI alone is not a yes for the voice', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  const before = Object.keys((await call(page, '/api/settings')).body.preferences.api_connections || {});
  const made = await call(page, '/api/connections', 'POST', {name: 'Paid text', endpoint: 'https://example.invalid/v1', model: 'm', protocol: 'openai', api_key: 'x-test', requires_key: true, json_mode: true, token_parameter: 'max_tokens', price_per_picture: null});
  expect(made.status).toBeLessThan(300);
  const id = Object.keys((await call(page, '/api/settings')).body.preferences.api_connections).find(name => !before.includes(name));
  try {
    await openStart(page);
    const sent = await catchJobs(page);
    await page.locator('#video-url').fill(link);
    await page.locator('[data-pick="provider"]').selectOption(id);
    await expect(page.locator('#new-paid-row')).toHaveText('I approve API requests for this page. Hosted providers may charge.');
    await yes(page).check();
    await format(page, 'Upright 9:16').click();
    await expect(yes(page)).not.toBeChecked();
    await expect(page.locator('#new-paid-row')).toHaveText('I approve API requests for this page and its summary video, and that Gemini reads the video aloud. Hosted providers and Gemini can charge.');
    await create(page).click();
    await expect(page.locator('#new-error')).toContainText('Give your approval');
    expect(sent).toHaveLength(0);
    // Off and On again: the yes from before is not used again.
    await yes(page).check();
    await voice(page, 'Off').click();
    await expect(page.locator('#new-paid-row')).toHaveText('I approve API requests for this page and its summary video. Hosted providers may charge.');
    await voice(page, 'On').click();
    await expect(yes(page)).not.toBeChecked();
    // The shape alone changes nothing about the money, so the yes stays.
    await yes(page).check();
    await format(page, 'Wide 16:9').click();
    await expect(yes(page)).toBeChecked();
    await create(page).click();
    await expect.poll(() => sent.length).toBe(1);
    expect(JSON.parse(sent[0])).toMatchObject({paid_usage_approved: true, video: {format: 'wide', voice: true}});
  } finally { await call(page, `/api/connections/${id}`, 'DELETE'); }
});

test('AC-V29: a yes for the voice does not stay behind when the video is turned off', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await openStart(page);
  const sent = await catchJobs(page);
  await page.locator('#video-url').fill(link);
  await format(page, 'Upright 9:16').click();
  await yes(page).check();
  await format(page, 'Off').click();
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0])).toMatchObject({paid_usage_approved: false});
  expect(JSON.parse(sent[0])).not.toHaveProperty('video');
  await format(page, 'Upright 9:16').click();
  await expect(yes(page)).not.toBeChecked();
});

test('the estimate line says that a video is included', async ({page}) => {
  await page.route('**/api/estimate', route => route.fulfill({json: {seconds: 1500, source_seconds: 600, basis: 'default'}}));
  await openStart(page);
  await page.locator('#video-url').fill(link);
  await expect(page.locator('#estimate')).toHaveText('About 25 min until your page is ready · rough estimate');
  await format(page, 'Upright 9:16').click();
  await expect(page.locator('#estimate')).toHaveText('About 25 min until your page is ready · rough estimate · summary video included');
  await format(page, 'Off').click();
  await expect(page.locator('#estimate')).toHaveText('About 25 min until your page is ready · rough estimate');
});

test('a source that is already saved: the box offers a video of the saved piece with the choices of the row, and asks its own yes', async ({page}) => {
  const title = `Already saved ${Date.now()}`;
  const id = await makePiece(page, title);
  await setKey(page);
  const piece = (await call(page, '/api/library')).body.generations.find(item => item.id === id);
  await openStart(page);
  const sent = await catchJobs(page, {status: 200, json: {existing: [piece], job: null}});
  await page.locator('#video-url').fill(link);
  await create(page).click();
  const box = page.locator('#existing-result');
  await expect(box).toContainText(title);
  await expect(box.getByRole('button', {name: 'Make summary video'})).toBeHidden();
  await format(page, 'Wide 16:9').click();
  await yes(page).check();
  await box.getByRole('button', {name: 'Create a new version'}).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(JSON.parse(sent[1])).toMatchObject({regenerate: true, paid_usage_approved: true, video: {format: 'wide', voice: true}});
  await box.getByRole('button', {name: 'Make summary video'}).click();
  const dialog = page.getByRole('dialog', {name: 'Make summary video'});
  await expect(dialog.getByRole('radio', {name: /^Wide 16:9/})).toBeChecked();
  await expect(dialog.getByRole('radio', {name: /^On/})).toBeChecked();
  await expect(dialog.getByRole('checkbox', {name: 'I approve that Gemini reads this video aloud. Gemini can charge for it.'})).not.toBeChecked();
  const asked = page.waitForRequest(request => request.method() === 'POST' && request.url().endsWith(`/api/generations/${id}/video`));
  await dialog.getByRole('checkbox').check();
  await dialog.getByRole('button', {name: 'Create video'}).click();
  expect((await asked).postDataJSON()).toMatchObject({format: 'wide', voice: true, paid_usage_approved: true, rewrite: false});
  await expect(page.locator('#view-jobs')).toBeVisible();
  await waitFor(page, id, 'complete');
});

test('AC-V30: Settings has the Voice section: set, replace and remove the key, which is never shown again', async ({page}) => {
  await page.goto('/#settings/ai');
  const section = page.locator('#settings-ai');
  const card = section.locator('form[data-provider="gemini_voice"]');
  const field = section.getByLabel(/Gemini API key/);
  await expect(section.locator('#gemini_voice-status')).toHaveText('No key');
  const voiceTab = page.locator('#settings-voice');
  await expect(voiceTab).toContainText('Only the words to say and the name of the voice go to Gemini.');
  await expect(voiceTab).toContainText('Gemini can charge your account');
  await expect(card.getByRole('button', {name: 'Remove saved key'})).toBeHidden();
  await field.fill(KEY);
  await field.press('Enter');
  await expect(page.locator('#notice')).toHaveText('The key for the voice is saved.');
  await expect(section.locator('#gemini_voice-status')).toHaveText('Key available');
  await expect(field).toHaveValue('');
  expect((await call(page, '/api/video')).body.voice).toEqual({ready: true, service: 'Gemini', id: 'gemini'});
  expect(await page.content()).not.toContain(KEY);
  await field.fill(`${KEY}-2`);
  const put = page.waitForRequest(request => request.method() === 'PUT' && request.url().endsWith('/api/credentials/gemini_voice'));
  await card.getByRole('button', {name: 'Replace key'}).click();
  expect((await put).postDataJSON()).toEqual({key: `${KEY}-2`});
  await expect(field).toHaveValue('');
  // The row knows the key without a reload.
  await page.locator('.nav-item[data-view="new"]').click();
  await format(page, 'Upright 9:16').click();
  await expect(voice(page, 'On')).toHaveAttribute('aria-pressed', 'true');
  await page.goto('/#settings/ai');
  await card.getByRole('button', {name: 'Remove saved key'}).click();
  await expect(page.locator('#notice')).toHaveText('The key for the voice is removed.');
  await expect(section.locator('#gemini_voice-status')).toHaveText('No key');
  await page.locator('.nav-item[data-view="new"]').click();
  await expect(voice(page, 'Off')).toHaveAttribute('aria-pressed', 'true');
  await expect(voice(page, 'On')).toBeDisabled();
});

test('AC-V18: the row works with the keyboard, and it is in English also when the explanations are in Vietnamese (Q-01)', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await language(page, 'vi');
  await openStart(page);
  const row = page.locator('#video-row');
  await format(page, 'Off').focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(format(page, 'Upright 9:16')).toHaveAttribute('aria-pressed', 'true');
  await expect(format(page, 'Upright 9:16')).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Space');
  await expect(format(page, 'Wide 16:9')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Tab');
  await expect(voice(page, 'On')).toBeFocused();
  await expect(row).toContainText('Gemini reads the words aloud and can charge for it.');
  await expect(page.locator('#new-paid-row')).toHaveText('I approve that Gemini reads the summary video aloud. Gemini can charge for it.');
  await expect(row).toHaveAttribute('lang', 'en');
  await expect(page.locator('#new-paid-row')).toHaveAttribute('lang', 'en');
  expect(await row.innerText()).not.toMatch(VIETNAMESE);
  await page.goto('/#settings/voice');
  const section = page.locator('#settings-voice');
  await expect(section.getByRole('heading', {name: 'Voice', exact: true})).toBeVisible();
  await expect(section).toHaveAttribute('lang', 'en');
  expect(await section.innerText()).not.toMatch(VIETNAMESE);
  await page.goto('/#settings/ai');
  await expect(page.locator('#gemini_voice-status')).toHaveText('Key available');
  await page.locator('form[data-provider="gemini_voice"]').getByRole('button', {name: 'Remove saved key'}).click();
  await expect(page.locator('#notice')).toHaveText('The key for the voice is removed.');
});

/* AC-V34: the parts of the start sheet from top to bottom. The source is first, the create button is near the end. */
const SHEET = ['.source-row', '#youtube-fields', '.make-choice', '#look-row', '#video-row', '.start-defaults', '#page-options', '#new-paid-row', '#new-error', '#create-button', '#estimate'];
/* Every part of the sheet shown at once: slides, a link with its estimate, a video with a voice, and the line that asks for the yes. */
async function fullSheet(page) {
  await page.goto('/#library');
  await setKey(page);
  await page.route('**/api/estimate', route => route.fulfill({json: {seconds: 1500, source_seconds: 600, basis: 'default'}}));
  await openStart(page);
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('#video-url').fill(link);
  await expect(page.locator('#estimate')).toContainText('until your slides are ready');
  await format(page, 'Upright 9:16').click();
  await create(page).click();
  await expect(page.locator('#new-error')).toBeVisible();
}

test('AC-V34: the source comes first and the create button and its estimate last, in the page as on the screen', async ({page}) => {
  await page.setViewportSize({width: 1200, height: 2000});
  await fullSheet(page);
  const parts = await page.evaluate(selectors => selectors.map((selector, index) => {
    const node = document.querySelector(selector), box = node.getBoundingClientRect(), before = index ? document.querySelector(selectors[index - 1]) : null;
    return {selector, top: box.top, bottom: box.bottom, height: box.height, follows: !before || Boolean(before.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING)};
  }), SHEET);
  for (const [index, part] of parts.entries()) {
    expect(part.height, `${part.selector} is shown`).toBeGreaterThan(0);
    expect(part.follows, `${part.selector} follows ${SHEET[index - 1]} in the page`).toBe(true);
    if (index) expect(part.top, `${part.selector} stands under ${SHEET[index - 1]}`).toBeGreaterThanOrEqual(parts[index - 1].bottom - 1);
  }
  await expect(page.locator('#new-lede')).toContainText('Add a source, then choose what to make from it.');
});

test('AC-V34: the Tab key walks the sheet in the order on the screen, and Enter in the link field creates', async ({page}) => {
  await page.setViewportSize({width: 1200, height: 2000});
  await fullSheet(page);
  expect(await page.locator('#new-form [tabindex]').evaluateAll(items => items.filter(item => item.tabIndex > 0).length)).toBe(0);
  await page.locator('#new-form [data-input="youtube"]').focus();
  const walk = [];
  for (let step = 0; step < 60 && walk.at(-1)?.id !== 'create-button'; step++) {
    walk.push(await page.evaluate(() => { const node = document.activeElement, box = node.getBoundingClientRect();
      return {id: node.id, name: node.id || node.getAttribute('data-output') || node.getAttribute('data-look') || node.getAttribute('data-video-format') || node.getAttribute('data-video-voice') || node.getAttribute('data-pick') || node.textContent.trim(), top: box.top, bottom: box.bottom, left: box.left}; }));
    await page.keyboard.press('Tab');
  }
  const names = walk.map(item => item.name);
  for (const name of ['video-url', 'page', 'lecture', 'forest', 'off', 'upright', 'wide', 'on', 'language', 'Edit defaults', 'new-paid', 'create-button']) expect(names, name).toContain(name);
  expect(names.indexOf('video-url')).toBeLessThan(names.indexOf('page'));
  for (const [index, item] of walk.entries()) {
    if (!index) continue;
    const before = walk[index - 1], sameLine = item.top < before.bottom - 1 && item.bottom > before.top + 1;
    expect(sameLine ? item.left > before.left : item.top >= before.bottom - 1, `${item.name} comes after ${before.name} on the screen`).toBe(true);
  }
  const sent = await catchJobs(page);
  await yes(page).check();
  await page.locator('#video-url').press('Enter');
  await expect.poll(() => sent.length).toBe(1);
});

for (const [width, height] of [[1440, 920], [1000, 700], [390, 844]]) test(`AC-V34: at ${width}x${height} the create button stays in view while the sheet is in view, and covers no focused control`, async ({page}) => {
  await page.setViewportSize({width, height});
  await fullSheet(page);
  await page.getByText('Options for this page', {exact: true}).click();
  // Above the dock of a narrow window, too: the button is what a click at its middle hits.
  const reachable = () => page.evaluate(() => { const button = document.getElementById('create-button'), box = button.getBoundingClientRect();
    return box.top >= 0 && box.bottom <= innerHeight && [box.top + 2, box.bottom - 2].every(y => button.contains(document.elementFromPoint(box.left + box.width / 2, y))); });
  const sheet = await page.locator('.start-sheet').evaluate(node => ({top: node.getBoundingClientRect().top + scrollY, height: node.offsetHeight}));
  for (const at of [0, sheet.top, sheet.top + (sheet.height - height) / 2, sheet.top + sheet.height - height]) {
    await page.evaluate(y => scrollTo(0, y), Math.max(0, at));
    await expect.poll(reachable, `create button at scroll ${Math.round(at)}`).toBe(true);
  }
  // Forward from the top and back from the bottom: no control with the focus is under the bar.
  for (const [key, first, last] of [['Tab', '[data-input="youtube"]', 'reset-page-options'], ['Shift+Tab', '#reset-page-options', 'video-url']]) {
    await page.evaluate(y => scrollTo(0, y), key === 'Tab' ? 0 : sheet.top + sheet.height);
    await page.locator(`#new-form ${first}`).focus();
    let reached = '';
    for (let step = 0; step < 60 && reached !== last; step++) {
      await page.keyboard.press(key);
      const focus = await page.evaluate(() => { const node = document.activeElement, box = node.getBoundingClientRect(), bar = document.getElementById('create-bar');
        return {id: node.id, name: node.id || node.textContent.trim().slice(0, 30), inBar: bar.contains(node), top: box.top, bottom: box.bottom, bar: bar.getBoundingClientRect().top}; });
      reached = focus.id;
      if (focus.inBar) continue;
      expect(focus.bottom, `${key}: ${focus.name} is above the bar`).toBeLessThanOrEqual(focus.bar + 1);
      expect(focus.top, `${key}: ${focus.name} is in the window`).toBeGreaterThanOrEqual(-1);
    }
    expect(reached, `${key} reaches ${last}`).toBe(last);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});

test('AC-V34: the answer about a saved source stands under the source and comes into view, above the bar', async ({page}) => {
  const title = `Seen answer ${Date.now()}`;
  const id = await makePiece(page, title);
  const piece = (await call(page, '/api/library')).body.generations.find(item => item.id === id);
  await page.setViewportSize({width: 1000, height: 700});
  await openStart(page);
  await catchJobs(page, {status: 200, json: {existing: [piece], job: null}});
  await page.getByRole('button', {name: 'Lecture slides', exact: true}).click();
  await page.locator('#video-url').fill(link);
  // The person has looked at the choices down the sheet and presses Create there.
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  await create(page).click();
  const box = page.locator('#existing-result');
  await expect(box).toContainText(title);
  await expect(box).toBeInViewport({ratio: 1});
  const places = await page.evaluate(() => Object.fromEntries(['youtube-fields', 'existing-result', 'look-row', 'create-bar'].map(id => { const rect = document.getElementById(id).getBoundingClientRect(); return [id, {top: rect.top, bottom: rect.bottom}]; })));
  expect(places['existing-result'].top).toBeGreaterThanOrEqual(places['youtube-fields'].bottom - 1);
  expect(places['existing-result'].bottom).toBeLessThanOrEqual(places['look-row'].top);
  expect(places['existing-result'].bottom).toBeLessThanOrEqual(places['create-bar'].top + 1);
});

test('AC-V33: with Off the video row still says what the video is, and shows the voice as not available', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await openStart(page);
  const group = page.getByRole('group', {name: 'Voice', exact: true});
  for (const [output, made] of [['Interactive page', 'page'], ['Lecture slides', 'slides']]) {
    await page.getByRole('button', {name: output, exact: true}).click();
    await expect(page.locator('#video-row-note')).toHaveText(`A short video of the main ideas, made after the ${made}.`, {useInnerText: true});
    await expect(group).toBeVisible();
    for (const name of ['On', 'Off']) {
      await expect(voice(page, name)).toBeDisabled();
      await expect(voice(page, name)).toHaveAttribute('aria-pressed', 'false');
    }
  }
});

/* The top, the left side and the height of each part of the sheet, in the page. */
const places = (page, selectors) => page.evaluate(list => Object.fromEntries(list.map(selector => { const box = document.querySelector(selector).getBoundingClientRect();
  return [selector, [box.left + scrollX, box.top + scrollY, box.height]]; })), selectors);

for (const width of [1000, 1200, 1440]) for (const key of [false, true]) test(`AC-V33: in a window ${width} px wide, ${key ? 'with' : 'without'} a voice key, no choice of the video row moves anything outside it`, async ({page}) => {
  // Tall, so that the whole sheet lies in the page and the bar does not float.
  await page.setViewportSize({width, height: 2200});
  await page.goto('/#library');
  if (key) await setKey(page);
  await page.route('**/api/estimate', route => route.fulfill({json: {seconds: 1500, source_seconds: 600, basis: 'history'}}));
  await openStart(page);
  for (const output of ['Interactive page', 'Lecture slides']) {
    await page.getByRole('button', {name: output, exact: true}).click();
    await format(page, 'Off').click();
    await page.locator('#video-url').fill(link);
    await expect(page.locator('#estimate')).toContainText('based on your earlier pages');
    await page.evaluate(() => document.fonts.ready);
    const above = ['.source-row', '#youtube-fields', '.make-choice', ...(output === 'Lecture slides' ? ['#look-row'] : []), '.start-defaults', '#page-options', '#create-bar'];
    const below = ['#create-button', '#estimate', '#lobe'];
    const before = await places(page, [...above, ...below]), row = await places(page, ['#video-row']);
    const steps = [['Upright 9:16', format], ['Wide 16:9', format], ...(key ? [['Off', voice], ['On', voice]] : [['Off', voice]]), ['Off', format]];
    for (const [name, group] of steps) {
      await group(page, name).click();
      // The yes for the voice comes into the bar: the bar and what is under it may move then, nothing above it.
      const asks = await page.locator('#new-paid-row').isVisible();
      const now = await places(page, [...above, ...below]);
      const at = `${output}, ${group === voice ? 'Voice ' : ''}${name}`;
      for (const selector of [...above, ...(asks ? [] : below)]) for (const [index, side] of [[0, 'left'], [1, 'top'], [2, 'height']]) {
        if (selector === '#create-bar' && side === 'height' && asks) continue;
        expect(Math.abs(now[selector][index] - before[selector][index]), `${at}: the ${side} of ${selector}`).toBeLessThanOrEqual(1);
      }
      expect(Math.abs((await places(page, ['#video-row']))['#video-row'][2] - row['#video-row'][2]), `${at}: the height of the row`).toBeLessThanOrEqual(1);
    }
  }
});

/* The background music of the start row and of the dialog: the tracks of the app, a file of the person, or none. */
const music = scope => scope.getByRole('combobox', {name: 'Background music'});
// The bytes that an MP3 with a tag starts with; the test engine does not play it.
const SONG = {name: 'my song.mp3', mimeType: 'audio/mpeg', buffer: Buffer.concat([Buffer.from('ID3'), Buffer.alloc(3000)])};

test('the music of the start row is picked by the app at first, and can be another one, a file of the person or none', async ({page}) => {
  await openStart(page);
  const row = page.locator('#video-row'), sent = await catchJobs(page);
  await expect(music(row)).toBeDisabled();
  await format(page, 'Upright 9:16').click();
  await expect(music(row)).toHaveValue('auto');
  await expect(music(row).locator('option:checked')).toHaveText('Automatic, to match the content');
  await expect(row).toContainText('No voice service is set up, so the video has only music.');
  await page.locator('#video-url').fill(link);
  await music(row).selectOption({label: 'Wallpaper'});
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0]).video).toEqual({format: 'upright', voice: false, music: 'wallpaper'});
  await music(row).selectOption({label: 'No music'});
  await expect(row).toContainText('No voice service is set up, so the video has no sound.');
  await create(page).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(JSON.parse(sent[1]).video).toEqual({format: 'upright', voice: false});
  // A file that is not audio is refused, and the choice stays.
  await row.locator('.video-music-file').setInputFiles({name: 'page.mp3', mimeType: 'audio/mpeg', buffer: Buffer.from('<html>')});
  await expect(page.locator('#notice')).toHaveText('Choose an MP3, M4A, WAV, OGG or FLAC file.');
  await expect(music(row)).toHaveValue('');
  await row.locator('.video-music-file').setInputFiles(SONG);
  await expect(music(row)).toHaveValue('own');
  await expect(music(row).locator('option:checked')).toHaveText('My file: my song.mp3');
  await create(page).click();
  await expect.poll(() => sent.length).toBe(3);
  expect(JSON.parse(sent[2]).video).toEqual({format: 'upright', voice: false, music: 'own'});
});

test('a finished video says its music and its author, and the dialog offers the same music again', async ({page}) => {
  const id = await makePiece(page, 'Music piece');
  await openPiece(page, 'Music piece');
  await page.getByRole('button', {name: 'Make summary video'}).click();
  const dialog = page.getByRole('dialog', {name: 'Make summary video'});
  await expect(music(dialog)).toHaveValue('auto');
  await music(dialog).selectOption({label: 'Sneaky Snitch'});
  // Another change in the dialog keeps the choice.
  await dialog.getByRole('radio', {name: /^Wide 16:9/}).check();
  await expect(music(dialog)).toHaveValue('sneaky-snitch');
  await dialog.getByRole('button', {name: 'Create video'}).click();
  await waitFor(page, id, 'complete');
  await expect(page.locator('#video-facts')).toContainText('no voice · music: Sneaky Snitch · ');
  await expect(page.locator('#video-credit')).toBeVisible();
  await expect(page.locator('#video-credit-text')).toContainText('"Sneaky Snitch" Kevin MacLeod (incompetech.com)');
  await expect(page.locator('#video-credit-text')).toContainText('http://creativecommons.org/licenses/by/4.0/');
  await page.getByRole('button', {name: 'Make another video'}).click();
  const again = page.getByRole('dialog', {name: 'Make summary video'});
  await expect(music(again)).toHaveValue('sneaky-snitch');
  // Left to the app, the video says which track was picked, and the next dialog leaves it to the app again.
  await music(again).selectOption({label: 'Automatic, to match the content'});
  await again.getByRole('radio', {name: /^Wide 16:9/}).check();
  await again.getByRole('button', {name: 'Create video'}).click();
  await expect(page.locator('#video-facts')).toContainText('music: Easy Lemon (automatic)', {timeout: 60000});
  await page.getByRole('button', {name: 'Make another video'}).click();
  await expect(music(page.getByRole('dialog', {name: 'Make summary video'}))).toHaveValue('auto');
});
