// Change summary-video, task T9: the choice of the voice service on the screen (AC-V35). Gemini has a key of its own, Soniox
// uses the key of the transcription. The requests for a video and the requests that reach the voice stand-in are read.
const path = require('node:path');
const {test, expect, MP4, call, steer, answers, setKey, setSonioxKey, removeSonioxKey, voiceServices, videoOf, waitFor, prefer, openStart, chooseFile, makePiece, openPiece, KEY} = require('./summary-video-tools.js');

const format = (page, name) => page.getByRole('group', {name: 'Summary video', exact: true}).getByRole('button', {name, exact: true});
const row = page => page.locator('#video-row');
const section = page => page.locator('#settings-voice');
const service = (page, name) => section(page).getByRole('radio', {name: new RegExp(`^${name}`)});
const nav = (page, view) => page.locator(`.nav-item[data-view="${view}"]`).click();
const toVoiceSettings = async page => { await nav(page, 'settings'); await page.locator('.settings-nav a[data-section="voice"]').click(); };
/* The person's way: the choice in Settings, Voice, and "Save preferences". */
async function chooseService(page, name) {
  await toVoiceSettings(page);
  await service(page, name).check();
  await page.getByRole('button', {name: 'Save preferences', exact: true}).click();
  await expect(page.locator('#notice')).toHaveText('Preferences saved. New pages will use these defaults.');
}
const saved = async page => (await call(page, '/api/settings')).body.preferences.voice_service;
const link = 'https://www.youtube.com/watch?v=jNQXAC9IVRw';
const paidRow = page => page.locator('#new-paid-row');
const tick = page => page.locator('#new-paid');
const create = page => page.locator('#create-button');
const startYes = name => `I approve that ${name} reads the summary video aloud. ${name} can charge for it.`;
const title = name => `${name} ${Date.now()}`;
/* Holds back every request that makes a job, and returns their bodies. */
async function catchJobs(page) {
  const sent = [];
  for (const path of ['jobs', 'import']) await page.route(`**/api/${path}`, async route => {
    if (route.request().method() !== 'POST') return route.fallback();
    sent.push(route.request().postDataBuffer().toString('utf8'));
    await route.fulfill({status: 500, json: {detail: 'Held by the test.'}});
  });
  return sent;
}
const panel = page => page.getByRole('complementary', {name: 'Summary video'});
const dialog = page => page.getByRole('dialog');
const button = (page, name) => page.getByRole('button', {name, exact: true});
const pieceYes = name => `I approve that ${name} reads this video aloud. ${name} can charge for it.`;
/* The bodies of the requests for a video and for a retry. */
function watch(page) {
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST' && /\/api\/(generations\/[^/]+\/video|jobs\/[^/]+\/retry)$/.test(request.url())) sent.push(request.postDataJSON()); });
  return sent;
}
/* A voice video of one service, asked over the API, that ends as said. */
async function voiceJob(page, id, service, end = 'failed') {
  expect((await call(page, `/api/generations/${id}/video`, 'POST', {format: 'upright', voice: true, voice_service: service, paid_usage_approved: true})).status).toBe(201);
  if (end) await waitFor(page, id, end);
}
async function openJob(page, name) {
  await nav(page, 'jobs');
  await page.locator('.job-item').filter({hasText: name}).first().click();
}
// The stand-in keeps every request since the engine started: a test counts its own.
const requestsNow = async page => (await voiceServices(page)).length;
const servicesSince = async (page, count) => (await voiceServices(page)).slice(count);
async function bothKeys(page) {
  await page.goto('/#library');
  await setKey(page);
  await setSonioxKey(page);
}

test('AC-V35: Settings, Voice offers Gemini and Soniox by keyboard, saves the choice, and the start row follows without a reload', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await setSonioxKey(page);
  await openStart(page);
  await format(page, 'Upright 9:16').click();
  await expect(row(page)).toContainText('Gemini reads the words aloud');
  // From here the page is not loaded again.
  await toVoiceSettings(page);
  await expect(section(page).getByRole('group', {name: 'Voice service', exact: true})).toBeVisible();
  await expect(service(page, 'Gemini')).toBeChecked();
  await expect(service(page, 'Soniox')).not.toBeChecked();
  await service(page, 'Gemini').focus();
  await page.keyboard.press('ArrowRight');
  await expect(service(page, 'Soniox')).toBeChecked();
  await expect(service(page, 'Soniox')).toBeFocused();
  // A choice that is taken back is nothing to save.
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('button', {name: 'Save preferences', exact: true})).toBeHidden();
  await page.keyboard.press('ArrowRight');
  expect(await saved(page)).toBe('gemini');
  const put = page.waitForRequest(request => request.method() === 'PUT' && request.url().endsWith('/api/settings'));
  await page.getByRole('button', {name: 'Save preferences', exact: true}).press('Enter');
  expect((await put).postDataJSON().voice_service).toBe('soniox');
  await expect(page.locator('#notice')).toHaveText('Preferences saved. New pages will use these defaults.');
  expect(await saved(page)).toBe('soniox');
  await nav(page, 'new');
  await expect(row(page)).toContainText('Soniox reads the words aloud and can charge for it.');
  // The page starts at the saved choice.
  await page.goto('about:blank');
  await page.goto('/#settings/voice');
  await expect(service(page, 'Soniox')).toBeChecked();
});

// PR 32 puts a change back that was made before the first settings answer: the lines must follow it.
test('AC-V35: a service that is chosen before the saved settings arrive stays, and the lines name it', async ({page}) => {
  let answer;
  const held = new Promise(resolve => { answer = resolve; });
  await page.route('**/api/settings', async route => { if (route.request().method() === 'GET') await held; await route.continue(); });
  await page.goto('/#settings/voice');
  await service(page, 'Soniox').check({force: true});
  answer();
  await expect(page.locator('#voice-soniox-status')).not.toBeEmpty();
  await expect(service(page, 'Soniox')).toBeChecked();
  await expect(page.locator('#voice-charge')).toContainText('Soniox');
  await expect(page.locator('#voice-sent')).toContainText('Soniox');
  await expect(page.getByRole('button', {name: 'Save preferences', exact: true})).toBeVisible();
  await page.unroute('**/api/settings');
});

test('AC-V35: each service shows its key, Soniox has no field of its own, and the lines name the chosen service', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  // A change of the hash alone does not load the page again.
  await page.goto('about:blank');
  await page.goto('/#settings/voice');
  const gemini = section(page).locator('#gemini_voice-status'), soniox = section(page).locator('#voice-soniox-status');
  await expect(gemini).toHaveText('Key available');
  await expect(soniox).toHaveText('No key');
  await expect(section(page)).toContainText('The voice uses the Soniox key that transcription uses. There is no second key to enter.');
  await expect(section(page).locator('input[type="password"]')).toHaveCount(1);
  const sent = section(page).locator('#voice-sent'), charge = section(page).locator('#voice-charge');
  await expect(sent).toHaveText('Only the words to say and the name of the voice go to Gemini. The source and the page are not sent.');
  await expect(charge).toHaveText(/^Gemini can charge your account/);
  // The lines speak of the service that is chosen now, saved or not.
  await service(page, 'Soniox').check();
  await expect(sent).toHaveText('Only the words to say, their language and the name of the voice go to Soniox. The source and the page are not sent.');
  await expect(charge).toHaveText(/^Soniox can charge your account/);
  // The documentation of Soniox does not say whether it keeps the text, so the app says nothing about it.
  expect(`${await sent.innerText()} ${await charge.innerText()}`).not.toMatch(/keep|kept|stor|delet|retain/i);
  expect(await section(page).innerText()).not.toMatch(/Soniox[^.]*(keeps|stores|deletes|retains)/i);
  await page.getByRole('button', {name: 'Discard', exact: true}).click();
  await expect(sent).toHaveText(/go to Gemini/);
  // The link leads to the one field of the key, and a key that is saved there shows here.
  const link = section(page).getByRole('link', {name: 'Open the Soniox key under Transcription'});
  await expect(link).toHaveAttribute('href', '#settings/audio');
  await link.press('Enter');
  await expect(page).toHaveURL(/#settings\/audio$/);
  await expect(page.locator('#soniox-key')).toBeFocused();
  await page.keyboard.type(KEY);
  await page.keyboard.press('Enter');
  await expect(page.locator('#notice')).toHaveText('API key saved in the operating system credential store.');
  await page.locator('.settings-nav a[data-section="voice"]').click();
  await expect(soniox).toHaveText('Key available');
  await expect(gemini).toHaveText('Key available');
});

test('AC-V35: the start row names the chosen service in its yes and sends that service, for a link and for a file', async ({page}) => {
  await bothKeys(page);
  await prefer(page, {voice_service: 'soniox'});
  await openStart(page);
  const sent = await catchJobs(page);
  await format(page, 'Upright 9:16').click();
  await expect(paidRow(page)).toHaveText(startYes('Soniox'));
  await page.locator('#video-url').fill(link);
  await create(page).click();
  await expect(page.locator('#new-error')).toHaveText('Give your approval for Soniox first, or turn the voice off.');
  expect(sent).toHaveLength(0);
  await tick(page).check();
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0])).toMatchObject({paid_usage_approved: true});
  expect(JSON.parse(sent[0]).video).toEqual({format: 'upright', voice: true, voice_service: 'soniox'});
  await chooseFile(page, 'Soniox file');
  await create(page).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toContain('{"format":"upright","voice":true,"voice_service":"soniox"}');
});

test('AC-V35: a tick for one service does not count after the choice of another', async ({page}) => {
  await bothKeys(page);
  await openStart(page);
  const sent = await catchJobs(page);
  await format(page, 'Upright 9:16').click();
  await page.locator('#video-url').fill(link);
  await expect(paidRow(page)).toHaveText(startYes('Gemini'));
  await tick(page).check();
  await chooseService(page, 'Soniox');
  await nav(page, 'new');
  await expect(paidRow(page)).toHaveText(startYes('Soniox'));
  await expect(tick(page)).not.toBeChecked();
  await create(page).click();
  await expect(page.locator('#new-error')).toHaveText('Give your approval for Soniox first, or turn the voice off.');
  expect(sent).toHaveLength(0);
  await tick(page).check();
  await create(page).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(JSON.parse(sent[0]).video.voice_service).toBe('soniox');
});

test('AC-V35: a change of the service in another window reaches the start row with the next dialog, and the old tick goes', async ({page}) => {
  await bothKeys(page);
  const name = title('Elsewhere');
  await makePiece(page, name);
  await openStart(page);
  await format(page, 'Upright 9:16').click();
  await tick(page).check();
  await prefer(page, {voice_service: 'soniox'});
  // The dialog of a finished piece asks what the service is now.
  await nav(page, 'library');
  await page.locator('.page-card').filter({hasText: name}).first().locator('[data-open]').click();
  await page.getByRole('button', {name: 'Make summary video', exact: true}).click();
  await expect(page.getByRole('dialog')).toContainText('Soniox reads the words aloud');
  await page.getByRole('button', {name: 'Cancel', exact: true}).click();
  await nav(page, 'new');
  await expect(paidRow(page)).toHaveText(startYes('Soniox'));
  await expect(tick(page)).not.toBeChecked();
});

test('AC-V35: the dialog sends the service of its yes; a second shape asks for no voice; another service only after a new yes', async ({page}) => {
  await bothKeys(page);
  const name = title('Two shapes');
  const id = await makePiece(page, name);
  await prefer(page, {voice_service: 'soniox'});
  await openPiece(page, name);
  const sent = watch(page), before = await requestsNow(page);
  await button(page, 'Make summary video').click();
  await expect(dialog(page)).toContainText('Soniox reads the words aloud');
  const yes = dialog(page).getByRole('checkbox');
  await expect(yes).toHaveAccessibleName(pieceYes('Soniox'));
  await steer(page, {file: MP4('upright')});
  await yes.check();
  await button(page, 'Create video').click();
  await waitFor(page, id, 'complete');
  expect(sent[0]).toEqual({format: 'upright', voice: true, voice_service: 'soniox', paid_usage_approved: true, rewrite: false});
  const first = await servicesSince(page, before);
  expect(first.length).toBeGreaterThan(0);
  expect(new Set(first)).toEqual(new Set(['soniox']));
  // The other shape with the same service uses the clips that are there.
  await steer(page, {file: MP4('wide')});
  await button(page, 'Make another video').click();
  await expect(dialog(page).getByRole('radio', {name: /^Wide 16:9/})).toBeChecked();
  await expect(yes).not.toBeChecked();
  await yes.check();
  await button(page, 'Create video').click();
  await waitFor(page, id, 'complete');
  await expect.poll(async () => Object.keys((await call(page, `/api/generations/${id}/video`)).body.videos).sort()).toEqual(['upright', 'wide']);
  expect(await servicesSince(page, before)).toEqual(first);
  // Another service makes the clips again, and only after a yes that names it.
  await chooseService(page, 'Gemini');
  await openPiece(page, name);
  await button(page, 'Make another video').click();
  await expect(yes).toHaveAccessibleName(pieceYes('Gemini'));
  await expect(yes).not.toBeChecked();
  await button(page, 'Create video').click();
  await expect(dialog(page).getByRole('alert')).toHaveText('Give your approval for Gemini first, or make the video without voice.');
  expect(sent).toHaveLength(2);
  expect(await servicesSince(page, before)).toEqual(first);
  await yes.check();
  await button(page, 'Create video').click();
  await waitFor(page, id, 'complete');
  expect(sent[2]).toMatchObject({voice: true, voice_service: 'gemini', paid_usage_approved: true});
  await expect.poll(async () => (await servicesSince(page, before)).length).toBe(first.length * 2);
  expect(new Set(await servicesSince(page, before + first.length))).toEqual(new Set(['gemini']));
});

for (const [place, made, chosen] of [['the panel', 'Gemini', 'Soniox'], ['Processing', 'Soniox', 'Gemini']]) test(`AC-V35: a job made with ${made} still says ${made} in ${place} after the setting changes, and its new try sends it`, async ({page}) => {
  await bothKeys(page);
  const name = title('Kept service');
  const id = await makePiece(page, name);
  const before = await requestsNow(page);
  await answers(page, [429]);
  await voiceJob(page, id, made.toLowerCase());
  await prefer(page, {voice_service: chosen.toLowerCase()});
  const area = place === 'Processing' ? page.locator('#job-detail') : panel(page);
  if (place === 'Processing') {
    await page.goto('about:blank');
    await page.goto('/#library');
    await openJob(page, name);
    await expect(area).toContainText(`Summary video · Upright 9:16 · with voice (${made})`);
  } else {
    await openPiece(page, name);
    await expect(area.getByText(`Voice: ${made}`, {exact: true})).toBeVisible();
  }
  await expect(area).toContainText(`${made} says that a limit of your account is reached.`);
  await expect(area.getByRole('checkbox')).toHaveAccessibleName(pieceYes(made));
  // A refusal offers the other service; apart from that offer, no word names it.
  await expect(area.getByRole('button', {name: `Use ${chosen} instead`})).toBeVisible();
  expect((await area.innerText()).replace(`Use ${chosen} instead`, '')).not.toContain(chosen);
  const sent = watch(page);
  await area.getByRole('button', {name: 'Try again'}).click();
  await expect(area.getByRole('alert')).toHaveText(`Give your approval for ${made} first, or make the video without voice.`);
  expect(sent).toHaveLength(0);
  await area.getByRole('checkbox').check();
  await area.getByRole('button', {name: 'Try again'}).click();
  await waitFor(page, id, 'complete');
  expect(sent).toEqual([{paid_usage_approved: true, voice_service: made.toLowerCase()}]);
  expect(new Set(await servicesSince(page, before))).toEqual(new Set([made.toLowerCase()]));
  // A finished job names it too, in Processing and beside the piece.
  if (place === 'Processing') await expect(area).toContainText(`with voice (${made})`);
  else await expect(panel(page).locator('#video-facts')).toContainText(`with voice (${made})`);
});

test('AC-V35: a running job and a cancelled one name the service of the job', async ({page}) => {
  await bothKeys(page);
  const name = title('Running service');
  const id = await makePiece(page, name);
  await answers(page, ['hang']);
  await voiceJob(page, id, 'soniox', null);
  await openPiece(page, name);
  await expect(panel(page)).toContainText('Reading aloud', {timeout: 20000});
  await expect(panel(page).getByText('Voice: Soniox', {exact: true})).toBeVisible();
  await openJob(page, name);
  await expect(page.locator('#job-detail')).toContainText('Summary video · Upright 9:16 · with voice (Soniox)');
  await page.locator('#job-detail').getByRole('button', {name: 'Cancel video'}).click();
  await waitFor(page, id, 'cancelled');
  await openPiece(page, name);
  await expect(panel(page)).toContainText('The video was cancelled.');
  await expect(panel(page).getByText('Voice: Soniox', {exact: true})).toBeVisible();
  await expect(panel(page).getByRole('checkbox')).toHaveAccessibleName(pieceYes('Soniox'));
});

test('AC-V35: a job from before there was a choice is a Gemini job', async ({page}) => {
  await bothKeys(page);
  const name = title('Old job');
  const id = await makePiece(page, name);
  await answers(page, [429]);
  await voiceJob(page, id, 'gemini');
  await prefer(page, {voice_service: 'soniox'});
  // The answers as for a job that was saved without the field.
  const without = change => async route => { if (route.request().method() !== 'GET') return route.fallback(); const answer = await route.fetch(), body = await answer.json(); change(body); await route.fulfill({response: answer, json: body}); };
  await page.route(`**/api/generations/${id}/video`, without(body => { delete body.job.voice_service; }));
  await page.route('**/api/jobs', without(body => { for (const job of body.jobs) delete job.input.voice_service; }));
  await openPiece(page, name);
  await expect(panel(page).getByText('Voice: Gemini', {exact: true})).toBeVisible();
  await expect(panel(page).getByRole('checkbox')).toHaveAccessibleName(pieceYes('Gemini'));
  await openJob(page, name);
  await expect(page.locator('#job-detail')).toContainText('with voice (Gemini)');
});

test('AC-V35: with no key for the chosen service, the start row and the dialog lead to the place where that key is entered', async ({page}) => {
  await page.goto('/#library');
  const name = title('No Soniox key');
  await makePiece(page, name);
  await setKey(page);
  await prefer(page, {voice_service: 'soniox'});
  await openStart(page);
  await format(page, 'Upright 9:16').click();
  await expect(row(page)).toContainText('No voice service is set up, so the video has no sound.');
  await expect(page.getByRole('group', {name: 'Voice', exact: true}).getByRole('button', {name: 'On', exact: true})).toBeDisabled();
  const start = row(page).getByRole('link', {name: 'Add the Soniox key in Settings'});
  await expect(start).toHaveAttribute('href', '#settings/audio');
  await start.click();
  await expect(page.locator('#soniox-key')).toBeFocused();
  await openPiece(page, name);
  await button(page, 'Make summary video').click();
  const inDialog = dialog(page).getByRole('link', {name: 'Add the Soniox key in Settings'});
  await expect(inDialog).toHaveAttribute('href', '#settings/audio');
  await inDialog.click();
  await expect(dialog(page)).toBeHidden();
  await expect(page.locator('#soniox-key')).toBeFocused();
  // The key is there: the row has its voice, without a reload.
  await page.keyboard.type(KEY);
  await page.keyboard.press('Enter');
  await nav(page, 'new');
  // The piece was opened after a new load of the page, so the shape is chosen again.
  await format(page, 'Upright 9:16').click();
  await expect(row(page)).toContainText('Soniox reads the words aloud');
  // With Gemini chosen the link is the one of the voice settings, as before.
  await call(page, '/api/credentials/gemini_voice', 'DELETE');
  await chooseService(page, 'Gemini');
  await nav(page, 'new');
  await expect(row(page).getByRole('link', {name: 'Set up the voice in Settings'})).toHaveAttribute('href', '#settings/voice');
});

test('AC-V35: a failed Soniox job says where its key is and leads there, in the panel and in Processing', async ({page}) => {
  await bothKeys(page);
  const name = title('Soniox refused');
  const id = await makePiece(page, name);
  await answers(page, [401]);
  await voiceJob(page, id, 'soniox');
  await openPiece(page, name);
  await expect(panel(page)).toContainText('Soniox did not accept the key. Replace the key in Settings, under Transcription, then try again.');
  await expect(panel(page).getByRole('link', {name: 'Open the transcription settings'})).toHaveAttribute('href', '#settings/audio');
  await openJob(page, name);
  const detail = page.locator('#job-detail');
  await expect(detail).toContainText('Replace the key in Settings, under Transcription, then try again.');
  await detail.getByRole('link', {name: 'Open the transcription settings'}).click();
  await expect(page.locator('#soniox-key')).toBeFocused();
  // The key goes away between the request and the reading.
  await steer(page, {ffmpeg: 'wait'});
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'wide', voice: true, voice_service: 'soniox', paid_usage_approved: true, rewrite: true});
  await removeSonioxKey(page);
  await steer(page, {ffmpeg: 'ok'});
  await waitFor(page, id, 'failed');
  await openPiece(page, name);
  await expect(panel(page)).toContainText('No Soniox key is saved. Add it in Settings, under Transcription, or make the video without voice.');
  await expect(panel(page).getByRole('link', {name: 'Open the transcription settings'})).toHaveAttribute('href', '#settings/audio');
});

// The one dead end of "Try again": it keeps the service of the job, whose key is gone, while the other service has one.
for (const [place, made, other] of [['the panel', 'Soniox', 'Gemini'], ['Processing', 'Gemini', 'Soniox']]) test(`AC-V35: in ${place}, a ${made} job without its key offers ${other}, with a yes of its own`, async ({page}) => {
  await bothKeys(page);
  const name = title('Dead end');
  const id = await makePiece(page, name);
  // A lost answer, not a refusal: with its key, the service of the job can still do it.
  await answers(page, ['drop']);
  await voiceJob(page, id, made.toLowerCase());
  const area = place === 'Processing' ? page.locator('#job-detail') : panel(page);
  const open = async () => { if (place === 'Processing') { await page.goto('about:blank'); await page.goto('/#library'); await openJob(page, name); } else await openPiece(page, name); };
  const use = area.getByRole('button', {name: `Use ${other} instead`});
  await open();
  await expect(area).toContainText('Video failed');
  // While the key of the job is there, its own new try is the way.
  await expect(use).toBeHidden();
  await call(page, `/api/credentials/${made === 'Gemini' ? 'gemini_voice' : 'soniox'}`, 'DELETE');
  await open();
  const before = await requestsNow(page), sent = watch(page);
  await use.click();
  const yes = dialog(page).getByRole('checkbox');
  await expect(yes).toHaveAccessibleName(pieceYes(other));
  await expect(yes).not.toBeChecked();
  await expect(dialog(page).getByRole('radio', {name: /^On/})).toBeChecked();
  await expect(dialog(page)).toContainText(`${other} reads the words aloud`);
  await button(page, 'Create video').click();
  await expect(dialog(page).getByRole('alert')).toHaveText(`Give your approval for ${other} first, or make the video without voice.`);
  expect(sent).toHaveLength(0);
  expect(await requestsNow(page)).toBe(before);
  await yes.check();
  await button(page, 'Create video').click();
  await waitFor(page, id, 'complete');
  expect(sent).toEqual([{format: 'upright', voice: true, voice_service: other.toLowerCase(), paid_usage_approved: true, rewrite: false}]);
  expect(new Set(await servicesSince(page, before))).toEqual(new Set([other.toLowerCase()]));
  // The setting stays what it was: only this video is made with the other service.
  expect(await saved(page)).toBe('gemini');
});

// The line under the choices keeps the room of the longest words of either service, and no choice moves what is outside the row.
for (const width of [1000, 1440]) for (const key of [false, true]) test(`AC-V33: ${width} px wide, ${key ? 'with' : 'without'} the keys, the video row has one height for both services and its choices move nothing`, async ({page}) => {
  await page.setViewportSize({width, height: 2200});
  await page.goto('/#library');
  if (key) { await setKey(page); await setSonioxKey(page); }
  const heights = {};
  for (const name of ['Gemini', 'Soniox']) {
    await prefer(page, {voice_service: name.toLowerCase()});
    await openStart(page);
    await page.evaluate(() => document.fonts.ready);
    // Both services are in the room that the line keeps, whichever is chosen.
    const room = await page.locator('#video-row-note').evaluate(note => ['::before', '::after'].map(part => getComputedStyle(note, part).content));
    expect(room[0]).toContain(key ? 'Soniox reads' : 'Add the Soniox key in Settings');
    expect(room[1]).toContain(key ? 'Gemini reads' : 'Set up the voice in Settings');
    const outside = () => page.evaluate(() => ['.source-row', '#youtube-fields', '.make-choice', '.start-defaults', '#page-options'].map(selector => { const box = document.querySelector(selector).getBoundingClientRect(); return [box.left + scrollX, box.top + scrollY, box.height]; }).flat());
    // The sheet comes in with a short movement: measured when it stands still.
    let before = await outside();
    await expect.poll(async () => { const now = await outside(), still = now.every((value, index) => Math.abs(value - before[index]) < 0.01); before = now; return still; }, {intervals: [250]}).toBe(true);
    heights[name] = [];
    for (const [group, choice] of [['Summary video', 'Off'], ['Summary video', 'Upright 9:16'], ['Voice', 'Off'], ['Summary video', 'Wide 16:9'], ...(key ? [['Voice', 'On']] : [])]) {
      await page.getByRole('group', {name: group, exact: true}).getByRole('button', {name: choice, exact: true}).click();
      for (const [index, value] of (await outside()).entries()) expect(value, `${name}, ${group} ${choice}, measure ${index}`).toBeCloseTo(before[index], 0);
      heights[name].push(await row(page).evaluate(node => node.getBoundingClientRect().height));
      // The words that show lie inside their room.
      expect(await page.locator('#video-row-note>span').evaluate(node => node.getBoundingClientRect().bottom <= node.parentElement.getBoundingClientRect().bottom + 0.5)).toBe(true);
    }
  }
  for (const [index, height] of heights.Soniox.entries()) expect(height, `choice ${index}`).toBeCloseTo(heights.Gemini[index], 0);
});

/* The settings answer as on a computer that has a Gemini key in a variable. The test engine runs without such a variable, so
 * the status is put into its answer: while `beforeSaved` is false, a key that the test engine holds stays in front of it. */
async function keyInVariable(page, variable, beforeSaved = false) {
  await page.route('**/api/settings', async route => {
    if (route.request().method() !== 'GET') return route.fallback();
    const answer = await route.fetch(), body = await answer.json();
    if (beforeSaved || !body.credentials.gemini_voice.configured) body.credentials.gemini_voice = {configured: true, source: 'environment', variable};
    await route.fulfill({response: answer, json: body});
  });
}
const geminiField = page => section(page).getByLabel(/Gemini API key/);
const keySource = page => section(page).locator('#voice-key-source');
const geminiCard = page => section(page).locator('form[data-provider="gemini_voice"]');

test('AC-V36: a key from GEMINI_API_KEY is named, can be replaced by a saved one, and comes back after its removal', async ({page}) => {
  await keyInVariable(page, 'GEMINI_API_KEY');
  await page.goto('/#settings/voice');
  const remove = geminiCard(page).getByRole('button', {name: 'Remove saved key'});
  const fromVariable = 'The key comes from this computer: the variable GEMINI_API_KEY. A key that you save here is used instead.';
  await expect(section(page).locator('#gemini_voice-status')).toHaveText('Key available');
  await expect(keySource(page)).toHaveText(fromVariable);
  await expect(remove).toBeHidden();
  // There is no saved key to replace: the field takes one.
  await expect(geminiField(page)).toBeEditable();
  await expect(geminiField(page)).toHaveAttribute('placeholder', 'Enter a key to save it');
  await geminiField(page).fill(KEY);
  await geminiCard(page).getByRole('button', {name: 'Save key'}).click();
  await expect(page.locator('#notice')).toHaveText('The key for the voice is saved.');
  await expect(keySource(page)).toBeHidden();
  await expect(geminiCard(page).getByRole('button', {name: 'Replace key'})).toBeVisible();
  await remove.click();
  await expect(page.locator('#notice')).toHaveText('The key for the voice is removed.');
  await expect(keySource(page)).toHaveText(fromVariable);
  await expect(section(page).locator('#gemini_voice-status')).toHaveText('Key available');
  await expect(remove).toBeHidden();
});

test('AC-V36: GEMINI_VOICE_API_KEY goes before a saved key, and the screen does not promise otherwise', async ({page}) => {
  await page.goto('/#library');
  await setKey(page);
  await keyInVariable(page, 'GEMINI_VOICE_API_KEY', true);
  await page.goto('about:blank');
  await page.goto('/#settings/voice');
  await expect(keySource(page)).toHaveText('The key comes from this computer: the variable GEMINI_VOICE_API_KEY. While this variable is set, it is used, not a key that you save here.');
  await expect(section(page)).not.toContainText('is used instead');
  await expect(geminiCard(page).getByRole('button', {name: 'Remove saved key'})).toBeHidden();
  await expect(geminiCard(page).getByRole('button', {name: 'Replace key'})).toBeHidden();
  await expect(geminiField(page)).toHaveAttribute('placeholder', 'Enter a key to save it');
  // A key that is found is not a yes: the start page asks as with a saved key.
  await openStart(page);
  await format(page, 'Upright 9:16').click();
  await expect(paidRow(page)).toHaveText(startYes('Gemini'));
  await expect(tick(page)).not.toBeChecked();
});

/* A refusal by the voice service itself (its key, its limit, the account) comes back with the next try for as long as the
 * account stays as it is. The other service is then offered beside "Try again". */
const REFUSALS = [
  ['voice_key_refused', 'Gemini', 401],
  ['voice_limit', 'Gemini', 429],
  ['voice_limit_short', 'Gemini', {status: 429, body: {error: {code: 'rate_limit_exceeded'}}}],
  ['voice_limit_day', 'Gemini', {status: 429, body: {error: {code: 'quota_exceeded'}}}],
  ['voice_no_credit', 'Soniox', {status: 402, body: {error_type: 'organization_balance_exhausted'}}],
  ['voice_not_allowed', 'Gemini', {status: 403, body: {error: {code: 'permission_denied'}}}],
  ['voice_failed', 'Soniox', 500],
];
const otherThan = name => name === 'Gemini' ? 'Soniox' : 'Gemini';
const keyOf = name => name === 'Gemini' ? 'gemini_voice' : 'soniox';
/* A piece whose voice video failed as said, with both keys saved. */
async function failedPiece(page, name, made, answer, code) {
  await bothKeys(page);
  const id = await makePiece(page, name);
  await answers(page, [answer]);
  await voiceJob(page, id, made.toLowerCase());
  expect((await videoOf(page, id)).job.error.code).toBe(code);
  return id;
}
// The two places that show a failed video: beside the piece, and on the Processing page.
const PLACES = [
  ['the panel', async (page, name) => { await openPiece(page, name); return panel(page); }],
  ['Processing', async (page, name) => { await page.goto('about:blank'); await page.goto('/#library'); await openJob(page, name); return page.locator('#job-detail'); }],
];

for (const [code, made, answer] of REFUSALS) test(`AC-V35: after ${code} from ${made} the panel and Processing offer ${otherThan(made)}, when it has a key`, async ({page}) => {
  const name = title(code);
  await failedPiece(page, name, made, answer, code);
  for (const [, open] of PLACES) {
    const area = await open(page, name);
    await expect(area.getByRole('button', {name: `Use ${otherThan(made)} instead`})).toBeVisible();
    await expect(area.getByRole('button', {name: 'Try again'})).toBeVisible();
    await expect(area.getByRole('checkbox')).toHaveAccessibleName(pieceYes(made));
  }
  await call(page, `/api/credentials/${keyOf(otherThan(made))}`, 'DELETE');
  for (const [, open] of PLACES) {
    const area = await open(page, name);
    await expect(area).toContainText('Video failed');
    await expect(area.getByRole('button', {name: /^Use .* instead$/})).toBeHidden();
  }
});

// The case of the real window: the other service was even the one chosen in Settings, and only the refused one was offered.
for (const [place, open] of PLACES) test(`AC-V35: from ${place}, the offered service makes the video after a yes of its own`, async ({page}) => {
  const name = title('Stuck');
  const id = await failedPiece(page, name, 'Gemini', 429, 'voice_limit');
  await prefer(page, {voice_service: 'soniox'});
  const area = await open(page, name);
  const before = await requestsNow(page), sent = watch(page);
  await area.getByRole('button', {name: 'Use Soniox instead'}).click();
  const yes = dialog(page).getByRole('checkbox');
  await expect(yes).toHaveAccessibleName(pieceYes('Soniox'));
  await expect(yes).not.toBeChecked();
  await button(page, 'Create video').click();
  await expect(dialog(page).getByRole('alert')).toHaveText('Give your approval for Soniox first, or make the video without voice.');
  expect(sent).toHaveLength(0);
  expect(await requestsNow(page)).toBe(before);
  await yes.check();
  await button(page, 'Create video').click();
  await waitFor(page, id, 'complete');
  expect(sent).toEqual([{format: 'upright', voice: true, voice_service: 'soniox', paid_usage_approved: true, rewrite: false}]);
  expect(new Set(await servicesSince(page, before))).toEqual(new Set(['soniox']));
  expect((await videoOf(page, id)).job.voice_service).toBe('soniox');
});

// A fault that the other service cannot help with, or one whose part may have been paid: only the ways that were there.
for (const [code, answer, draw] of [['voice_unknown', 'drop', 'ok'], ['voice_bad_clip', 'silent', 'ok'], ['drawing_stopped', 'tone', 'drawing_stopped']]) test(`AC-V35: after ${code} no other service is offered`, async ({page}) => {
  const name = title(code);
  await page.goto('/#library');
  await steer(page, {draw});
  await failedPiece(page, name, 'Gemini', answer, code);
  for (const [, open] of PLACES) {
    const area = await open(page, name);
    await expect(area.getByRole('button', {name: 'Try again'})).toBeVisible();
    await expect(area.getByRole('button', {name: /^Use .* instead$/})).toBeHidden();
  }
});

/* One button more: at 1000 px and on a phone, in both languages of the screen's words, every button stays whole, inside its
 * box and clear of the others. A refused key is the case with the most ways out. The app shows English; the Vietnamese words
 * are shown here by the same code with the other language set. */
const crowded = area => area.evaluate(box => {
  const shown = [...box.querySelectorAll('.button-row > button, .button-row > a')].filter(node => node.getClientRects().length);
  const frame = box.getBoundingClientRect(), list = [];
  const items = shown.map(node => ({name: node.textContent.trim(), node, box: node.getBoundingClientRect()}));
  for (const {name, node, box: at} of items) {
    if (at.left < frame.left - 0.5 || at.right > frame.right + 0.5) list.push(`${name} leaves its box`);
    if (node.scrollWidth > node.clientWidth + 1 || node.scrollHeight > node.clientHeight + 1) list.push(`${name} has its words cut`);
  }
  for (let a = 0; a < items.length; a += 1) for (let b = a + 1; b < items.length; b += 1) {
    const one = items[a].box, two = items[b].box;
    if (one.left < two.right - 0.5 && two.left < one.right - 0.5 && one.top < two.bottom - 0.5 && two.top < one.bottom - 0.5) list.push(`${items[a].name} lies on ${items[b].name}`);
  }
  if (document.documentElement.scrollWidth > document.documentElement.clientWidth) list.push('the window scrolls sideways');
  return {count: shown.length, list};
});
for (const [spoken, offer] of [['en', 'Use Soniox instead'], ['vi', 'Dùng Soniox thay thế']]) test(`AC-V35: the failure with the offer stays readable at 1000 px and on a phone, words in ${spoken}`, async ({page}) => {
  const name = title('Readable');
  await failedPiece(page, name, 'Gemini', 401, 'voice_key_refused');
  if (spoken !== 'en') await page.route('**/static/app.js*', async route => {
    const response = await route.fetch(), code = await response.text();
    expect(code).toContain("const INTERFACE_LANGUAGE='en';");
    await route.fulfill({response, body: code.replace("const INTERFACE_LANGUAGE='en';", `const INTERFACE_LANGUAGE='${spoken}';`)});
  });
  const found = [];
  for (const [place, open] of PLACES) {
    await page.setViewportSize({width: 1280, height: 900});
    let area = await open(page, name);
    // With the other words the panel has another name too.
    if (place !== 'Processing') area = page.locator('#video-panel');
    await expect(area.getByRole('button', {name: offer})).toBeVisible();
    for (const [width, height] of [[1000, 800], [390, 844]]) {
      await page.setViewportSize({width, height});
      const {count, list} = await crowded(area);
      expect(count).toBeGreaterThanOrEqual(3);
      found.push(...list.map(fault => `${place} ${width}: ${fault}`));
      if (process.env.DISTILL_VIDEO_OFFER_PICTURES) {
        const file = path.join(process.env.DISTILL_VIDEO_OFFER_PICTURES, `offer-${place === 'Processing' ? 'processing' : 'panel'}-${width}-${spoken}.png`);
        await area.screenshot({path: file, animations: 'disabled'});
      }
    }
  }
  expect(found).toEqual([]);
});
