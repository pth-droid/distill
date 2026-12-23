// Change summary-video, task T4: the row on the start page, the yes at Create, a source that is already saved, and the
// Voice section of Settings. The requests are read wherever money or "the same as today" matters.
const {test, expect, call, steer, setKey, openStart, chooseFile, makePiece, videoOf, waitFor, prefer, language, KEY, VIETNAMESE} = require('./summary-video-tools.js');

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
    await expect(page.getByRole('group', {name: 'Voice', exact: true})).toBeHidden();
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
  expect(JSON.parse(sent[0]).video).toEqual({format: 'upright', voice: false});
  await format(page, 'Wide 16:9').click();
  await chooseFile(page, 'Transcript');
  await create(page).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toMatch(/name="video_json"\r\n\r\n\{"format":"wide","voice":false\}/);
  await page.locator('#source-file').setInputFiles({name: 'talk.mp3', mimeType: 'audio/mpeg', buffer: Buffer.alloc(2000)});
  await create(page).click();
  await expect.poll(() => sent.length).toBe(3);
  expect(sent[2]).toMatch(/name="recording_type"/);
  expect(sent[2]).toMatch(/name="video_json"\r\n\r\n\{"format":"wide","voice":false\}/);
  await page.evaluate(() => chooseHandle({id: 'a'.repeat(32), name: 'notes.srt', size: 200, kind: 'transcript', route: 'transcript'}));
  await create(page).click();
  await expect.poll(() => sent.length).toBe(4);
  expect(JSON.parse(sent[3]).video).toEqual({format: 'wide', voice: false});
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
  await expect(page).toHaveURL(/#settings\/voice$/);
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

test('AC-V29: with the standing setting nothing is asked, and the row still says that the voice can charge', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await prefer(page, {allow_paid_llm: true});
  await openStart(page);
  await format(page, 'Wide 16:9').click();
  await expect(page.locator('#new-paid-row')).toBeHidden();
  await expect(page.locator('#video-row')).toContainText('Gemini reads the words aloud and can charge for it.');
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
  await page.goto('/#settings/voice');
  const section = page.locator('#settings-voice');
  const field = section.getByLabel(/Gemini API key/);
  await expect(section).toContainText('No key');
  await expect(section).toContainText('Only the words to say and the name of the voice go to Gemini.');
  await expect(section).toContainText('Gemini can charge your account');
  await expect(section.getByRole('button', {name: 'Remove saved key'})).toBeHidden();
  await field.fill(KEY);
  await field.press('Enter');
  await expect(page.locator('#notice')).toHaveText('The key for the voice is saved.');
  await expect(section).toContainText('Key available');
  await expect(field).toHaveValue('');
  expect((await call(page, '/api/video')).body.voice).toEqual({ready: true, service: 'Gemini'});
  expect(await page.content()).not.toContain(KEY);
  await field.fill(`${KEY}-2`);
  const put = page.waitForRequest(request => request.method() === 'PUT' && request.url().endsWith('/api/credentials/gemini_voice'));
  await section.getByRole('button', {name: 'Replace key'}).click();
  expect((await put).postDataJSON()).toEqual({key: `${KEY}-2`});
  await expect(field).toHaveValue('');
  // The row knows the key without a reload.
  await page.locator('.nav-item[data-view="new"]').click();
  await format(page, 'Upright 9:16').click();
  await expect(voice(page, 'On')).toHaveAttribute('aria-pressed', 'true');
  await page.goto('/#settings/voice');
  await section.getByRole('button', {name: 'Remove saved key'}).click();
  await expect(page.locator('#notice')).toHaveText('The key for the voice is removed.');
  await expect(section).toContainText('No key');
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
  await expect(section).toContainText('Key available');
  await expect(section).toHaveAttribute('lang', 'en');
  expect(await section.innerText()).not.toMatch(VIETNAMESE);
  await section.getByRole('button', {name: 'Remove saved key'}).click();
  await expect(page.locator('#notice')).toHaveText('The key for the voice is removed.');
});
