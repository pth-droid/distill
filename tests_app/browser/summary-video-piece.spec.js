// Change summary-video, task T4: a finished piece. The dialog, the progress, a failure and its ways out, the player, a new
// script, and the video job in Processing.
const {readFileSync} = require('node:fs');
const {VIETNAMESE, test, expect, MP4, call, steer, answers, voiceRequests, setKey, setSonioxKey, videoOf, waitFor, openStart, chooseFile, makePiece, makeVideo, openPiece, prefer, language} = require('./summary-video-tools.js');

const panel = page => page.getByRole('complementary', {name: 'Summary video'});
const dialog = page => page.getByRole('dialog');
const player = page => panel(page).locator('video');
const button = (page, name) => page.getByRole('button', {name, exact: true});
const title = name => `${name} ${Date.now()}`;
/* The bodies of the requests for a video and for a retry. */
function watch(page) {
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST' && /\/api\/(generations\/[^/]+\/video|jobs\/[^/]+\/retry)$/.test(request.url())) sent.push({path: new URL(request.url()).pathname, body: request.postDataJSON()}); });
  return sent;
}
const settled = page => expect.poll(async () => player(page).evaluate(node => node.readyState)).toBeGreaterThanOrEqual(1);

test('AC-V01, AC-V14: the action asks for the shape and the voice, shows the progress, and the player comes without a reload', async ({page}) => {
  const name = title('First video');
  const id = await makePiece(page, name);
  await steer(page, {draw: 'wait'});
  const sent = watch(page);
  await openPiece(page, name);
  await expect(panel(page)).toBeHidden();
  await button(page, 'Make summary video').click();
  await expect(dialog(page)).toHaveAccessibleName('Make summary video');
  await expect(dialog(page).getByRole('radio', {name: /^Upright 9:16/})).toBeChecked();
  await expect(dialog(page).getByRole('radio', {name: /^On/})).toBeDisabled();
  await expect(dialog(page).getByRole('radio', {name: /^Off/})).toBeChecked();
  await expect(dialog(page).getByRole('checkbox')).toBeHidden();
  await expect(dialog(page).getByRole('link', {name: 'Set up the voice in Settings'})).toBeVisible();
  // Cancel asks for nothing.
  await button(page, 'Cancel').click();
  await expect(dialog(page)).toBeHidden();
  expect(sent).toHaveLength(0);
  await button(page, 'Make summary video').click();
  await button(page, 'Create video').click();
  await expect(panel(page)).toContainText('Drawing');
  const bar = panel(page).getByRole('progressbar', {name: 'Drawing'});
  await expect(bar).toHaveAttribute('max', /^[1-9]\d*$/);
  await expect(panel(page)).toContainText(/Picture \d+ of \d+/);
  expect(sent.map(item => item.body)).toEqual([{format: 'upright', voice: false, music: 'carefree', paid_usage_approved: false, rewrite: false}]);
  // The state is the engine's: it is there after a reload of the app.
  await openPiece(page, name);
  await expect(panel(page)).toContainText('Drawing');
  await steer(page, {draw: 'ok'});
  await expect(player(page)).toBeVisible({timeout: 15000});
  await expect(player(page)).toHaveAccessibleName(`Summary video: ${name}, Upright 9:16`);
  await expect(page.locator('#notice')).toHaveText('The summary video is ready.');
  await expect(button(page, 'Summary video')).toHaveAttribute('aria-expanded', 'true');
  expect((await videoOf(page, id)).videos.upright.voice).toBe(false);
});

test('AC-V01: after Create with a shape, the finished piece shows by itself that its video is made, and then the player', async ({page}) => {
  const name = title('From the start');
  await page.goto('/#library');
  await steer(page, {draw: 'wait'});
  await openStart(page);
  await page.getByRole('button', {name: 'Upright 9:16', exact: true}).click();
  await chooseFile(page, name);
  await page.locator('#create-button').click();
  await page.locator('#job-detail').getByRole('button', {name: 'Explore learning page'}).click({timeout: 25000});
  await expect(panel(page)).toContainText('Drawing', {timeout: 15000});
  await steer(page, {draw: 'ok'});
  await expect(player(page)).toBeVisible({timeout: 15000});
});

test('AC-V01: a second request while one runs gives the message and queues nothing', async ({page}) => {
  const name = title('Twice');
  const id = await makePiece(page, name);
  await openPiece(page, name);
  await button(page, 'Make summary video').click();
  // Another window starts a video while the dialog is open.
  await steer(page, {draw: 'wait'});
  expect((await call(page, `/api/generations/${id}/video`, 'POST', {format: 'wide', voice: false})).status).toBe(201);
  await button(page, 'Create video').click();
  await expect(dialog(page).getByRole('alert')).toHaveText('A video of this piece is already being made. Wait for it, or cancel it first.');
  const jobs = (await call(page, '/api/jobs')).body.jobs.filter(job => job.input.kind === 'video' && job.input.generation_id === id);
  expect(jobs).toHaveLength(1);
});

test('AC-V14: the player waits for the person, moves in time, keeps its shape, changes shape, and saves the file', async ({page}) => {
  const name = title('Two shapes');
  const id = await makePiece(page, name);
  await makeVideo(page, id, 'upright');
  await makeVideo(page, id, 'wide');
  await page.setViewportSize({width: 1280, height: 720});
  await openPiece(page, name);
  await settled(page);
  const video = player(page);
  expect(await video.evaluate(node => [node.paused, node.autoplay, node.controls])).toEqual([true, false, true]);
  const shapes = panel(page).getByRole('group', {name: 'Shape of the video'});
  await expect(shapes.getByRole('button', {name: 'Wide 16:9'})).toHaveAttribute('aria-pressed', 'true');
  let box = await video.boundingBox();
  expect(box.width / box.height).toBeCloseTo(16 / 9, 1);
  await shapes.getByRole('button', {name: 'Upright 9:16'}).click();
  await settled(page);
  box = await video.boundingBox();
  expect(box.width / box.height).toBeCloseTo(9 / 16, 1);
  expect(box.height).toBeLessThanOrEqual(720 * .6);
  // It plays, and it can be moved to another time.
  await video.evaluate(node => { node.muted = true; return node.play(); });
  await expect.poll(() => video.evaluate(node => node.currentTime)).toBeGreaterThan(.2);
  expect(await video.evaluate(node => [node.webkitVideoDecodedByteCount > 0, node.webkitAudioDecodedByteCount > 0])).toEqual([true, true]);
  await video.evaluate(node => { node.pause(); node.currentTime = 4; });
  await expect.poll(() => video.evaluate(node => [Math.round(node.currentTime), node.seeking])).toEqual([4, false]);
  // Save: the same file, under a name of the piece.
  const link = panel(page).getByRole('link', {name: 'Save video'});
  const [file] = await Promise.all([page.waitForEvent('download'), link.click()]);
  expect(file.suggestedFilename()).toMatch(/\.mp4$/);
  const now = await page.evaluate(async url => (await (await fetch(url)).arrayBuffer()).byteLength, (await videoOf(page, id)).videos.upright.url);
  expect(readFileSync(await file.path()).length).toBe(now);
  // A new video of the same shape replaces the old one in the player.
  const before = await video.getAttribute('src');
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'upright', voice: false});
  await expect.poll(() => video.getAttribute('src'), {timeout: 20000}).not.toBe(before);
});

test('AC-V14: the video of an earlier piece never shows in a later one', async ({page}) => {
  const [one, two, three] = [title('Piece one'), title('Piece two'), title('Piece three')];
  const first = await makePiece(page, one), second = await makePiece(page, two);
  await makePiece(page, three);
  await makeVideo(page, first, 'upright');
  await makeVideo(page, second, 'wide');
  // The answer for the first piece comes late, after the second one is open.
  let release, arrive; const held = new Promise(resolve => { release = resolve; }), arrived = new Promise(resolve => { arrive = resolve; });
  await openPiece(page, three);
  const late = `/api/generations/${first}/video`;
  await page.route(`**${late}`, async route => { const answer = await route.fetch(); await held; await route.fulfill({response: answer}); });
  page.on('requestfinished', request => { if (new URL(request.url()).pathname === late) arrive(); });
  const go = async name => { await page.locator('.nav-item[data-view="library"]').click(); await page.locator('.page-card').filter({hasText: name}).first().locator('[data-open]').click(); };
  await go(one);
  await go(two);
  await expect(player(page)).toHaveAttribute('src', new RegExp(second));
  // Every video that the player gets from now on is written down, so that a wrong one is seen even for a moment.
  await page.evaluate(() => { const node = document.querySelector('#video-player'); window.shownVideos = []; new MutationObserver(() => window.shownVideos.push(node.getAttribute('src'))).observe(node, {attributes: true, attributeFilter: ['src']}); });
  release();
  await arrived;
  // The page has read the answer when a question that it asks after it has come back too.
  await page.evaluate(async () => { await (await fetch('/api/video')).json(); await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))); });
  expect((await page.evaluate(() => window.shownVideos)).filter(src => src?.includes(first))).toEqual([]);
  await expect(player(page)).toHaveAttribute('src', new RegExp(second));
  await expect(player(page)).toHaveAccessibleName(`Summary video: ${two}, Wide 16:9`);
  await go(three);
  await expect(panel(page)).toBeHidden();
  expect(await page.locator('#video-player').getAttribute('src')).toBeNull();
});

test('AC-V19: a failure shows the reason and "Try again", and the piece stays complete', async ({page}) => {
  const name = title('Failure');
  const id = await makePiece(page, name);
  await makeVideo(page, id, 'upright');
  await steer(page, {draw: 'drawing_stopped'});
  await openPiece(page, name);
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'wide', voice: false});
  await expect(panel(page)).toContainText('Video failed', {timeout: 15000});
  await expect(panel(page)).toContainText('The drawing stopped before the end. Try again.');
  await expect(panel(page)).toContainText('The piece itself is complete and did not change.');
  await expect(player(page)).toBeVisible();
  await expect(page.frameLocator('#reader-frame').locator('h1').first()).toBeVisible();
  await steer(page, {draw: 'ok'});
  const sent = watch(page);
  await button(page, 'Try again').click();
  await waitFor(page, id, 'complete');
  await expect(button(page, 'Try again')).toBeHidden();
  expect(sent).toHaveLength(1);
  expect(sent[0].path).toMatch(/retry$/);
  expect((await call(page, `/api/generations/${id}/page`)).status).toBe(200);
});

test('AC-V29: in the dialog the yes names the voice service, and a clip that failed is asked for again only with a new yes', async ({page}) => {
  const name = title('Voice clip');
  const id = await makePiece(page, name);
  await setKey(page);
  await answers(page, ['tone', 'drop']);
  const sent = watch(page);
  await openPiece(page, name);
  await button(page, 'Make summary video').click();
  await expect(dialog(page).getByRole('radio', {name: /^On/})).toBeChecked();
  const yes = page.getByRole('checkbox', {name: 'I approve that Gemini reads this video aloud. Gemini can charge for it.'});
  await expect(yes).not.toBeChecked();
  await button(page, 'Create video').click();
  await expect(dialog(page).getByRole('alert')).toHaveText('Give your approval for Gemini first, or make the video without voice.');
  expect(sent).toHaveLength(0);
  expect(await voiceRequests(page)).toBe(0);
  // Voice off takes the question away; back on, the yes is asked again.
  await yes.check();
  await dialog(page).getByRole('radio', {name: /^Off/}).check();
  await expect(yes).toBeHidden();
  await dialog(page).getByRole('radio', {name: /^On/}).check();
  await expect(yes).not.toBeChecked();
  await yes.check();
  await button(page, 'Create video').click();
  await expect(panel(page)).toContainText('Video failed', {timeout: 20000});
  expect(sent[0].body).toMatchObject({voice: true, paid_usage_approved: true});
  // The app does not know whether the clip was made: it says plainly what a new try can cost.
  await expect(panel(page)).toContainText('that part may be charged again.');
  const asked = await voiceRequests(page);
  expect(asked).toBe(2);
  await button(page, 'Try again').click();
  await expect(panel(page).getByRole('alert')).toHaveText('Give your approval for Gemini first, or make the video without voice.');
  expect(sent).toHaveLength(1);
  await yes.check();
  await button(page, 'Try again').click();
  await waitFor(page, id, 'complete');
  expect(sent[1].body).toEqual({paid_usage_approved: true, voice_service: 'gemini'});
  // Only the missing clips were asked for: the first one was kept.
  const scenes = (await call(page, '/api/_test/voice')).body.requests.map(item => JSON.stringify(item));
  expect(scenes.filter(item => item === scenes[0])).toHaveLength(1);
  await expect(player(page)).toBeVisible({timeout: 15000});
  await expect(panel(page)).toContainText('with voice');
});

test('AC-V29: "Make without voice" gives a silent video with no further voice request, and the voice can be added later', async ({page}) => {
  const name = title('Without voice');
  const id = await makePiece(page, name);
  await setKey(page);
  await answers(page, [401]);
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'upright', voice: true, paid_usage_approved: true});
  await waitFor(page, id, 'failed');
  const asked = await voiceRequests(page);
  await openPiece(page, name);
  await expect(panel(page)).toContainText('Gemini did not accept the key. Replace the key in Settings, under Services API Key, then try again.');
  await expect(panel(page).getByRole('link', {name: 'Open Services API Key'})).toHaveAttribute('href', '#settings/ai');
  const sent = watch(page);
  await button(page, 'Make without voice').click();
  await expect(player(page)).toBeVisible({timeout: 15000});
  await expect(panel(page)).toContainText('no voice');
  expect(sent.map(item => item.body)).toEqual([{format: 'upright', voice: false, paid_usage_approved: false, rewrite: false}]);
  expect(await voiceRequests(page)).toBe(asked);
  await button(page, 'Add voice').click();
  await expect(dialog(page).getByRole('radio', {name: /^Upright 9:16/})).toBeChecked();
  await expect(dialog(page).getByRole('radio', {name: /^On/})).toBeChecked();
  await expect(dialog(page)).toContainText('The new video replaces the saved one of this shape.');
  await expect(dialog(page).getByRole('checkbox')).not.toBeChecked();
});

test('AC-V15: "Write a new script" says what goes and asks first', async ({page}) => {
  const name = title('New script');
  const id = await makePiece(page, name);
  await makeVideo(page, id, 'upright');
  await openPiece(page, name);
  const sent = watch(page);
  await button(page, 'Write a new script').click();
  await expect(dialog(page)).toHaveAccessibleName('Write a new script');
  await expect(dialog(page).getByText('When the new script is ready, it replaces the saved script, the voice recordings and all videos of this piece. This cannot be undone.')).toBeVisible();
  await button(page, 'Cancel').click();
  expect(sent).toHaveLength(0);
  expect(Object.keys((await videoOf(page, id)).videos)).toEqual(['upright']);
  await button(page, 'Write a new script').click();
  await steer(page, {file: MP4('wide')});
  await dialog(page).getByRole('radio', {name: /^Wide 16:9/}).check();
  await button(page, 'Replace and create').click();
  await expect.poll(async () => Object.keys((await videoOf(page, id)).videos), {timeout: 20000}).toEqual(['wide']);
  expect(sent.map(item => item.body)).toEqual([{format: 'wide', voice: false, music: 'carefree', paid_usage_approved: false, rewrite: true}]);
  await expect(player(page)).toHaveAttribute('src', /\/video\/wide\?/);
  // The usual action keeps the script.
  await button(page, 'Make another video').click();
  await button(page, 'Create video').click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1].body.rewrite).toBe(false);
});

test('a script that no longer fits: the piece says so, and only a new script is offered', async ({page}) => {
  const name = title('Outdated');
  const id = await makePiece(page, name);
  await makeVideo(page, id, 'upright');
  await page.route(`**/api/generations/${id}/video`, async route => { if (route.request().method() !== 'GET') return route.fallback(); const answer = await route.fetch(); await route.fulfill({response: answer, json: {...await answer.json(), script: false, script_outdated: true}}); });
  await openPiece(page, name);
  await expect(panel(page)).toContainText('This piece changed after its script was written, so the saved script cannot be used.');
  await expect(player(page)).toBeVisible();
  await expect(button(page, 'Make another video')).toBeHidden();
  await button(page, 'Write a new script').click();
  await expect(button(page, 'Replace and create')).toBeVisible();
});

test('AC-V12: without a browser for it the action of a piece is not available and says why', async ({page}) => {
  const name = title('No browser');
  const id = await makePiece(page, name);
  await makeVideo(page, id, 'upright');
  await steer(page, {browser: 'browser_old'});
  await openPiece(page, name);
  // A saved video still plays; only the making is off.
  await expect(player(page)).toBeVisible();
  await expect(panel(page)).toContainText('Update Microsoft Edge to make a video.');
  await expect(button(page, 'Make another video')).toBeDisabled();
  const other = title('No browser, no video');
  await makePiece(page, other);
  await openPiece(page, other);
  const action = button(page, 'Make summary video');
  await expect(action).toHaveAttribute('aria-disabled', 'true');
  await expect(action).toHaveAccessibleDescription('Update Microsoft Edge to make a video.');
  await action.click({force: true});
  await expect(dialog(page)).toBeHidden();
  await expect(page.locator('#notice')).toHaveText('Update Microsoft Edge to make a video.');
});

test('AC-V19: Processing shows the video job in its own words, and its cancel, retry and result', async ({page}) => {
  const name = title('In Processing');
  const id = await makePiece(page, name);
  await steer(page, {draw: 'wait'});
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'wide', voice: false});
  await page.locator('.nav-item[data-view="jobs"]').click();
  await page.locator('.job-item').filter({hasText: name}).first().click();
  const detail = page.locator('#job-detail');
  await expect(detail).toContainText('Summary video · Wide 16:9 · no voice');
  await expect(detail).toContainText('Drawing');
  await expect(detail.getByRole('progressbar', {name: 'Drawing'})).toBeVisible({timeout: 15000});
  await expect(detail).not.toContainText(/transcript|Codex|Saving page|Captions/);
  await detail.getByRole('button', {name: 'Cancel video'}).click();
  await expect(detail).toContainText('The video was cancelled.', {timeout: 15000});
  await expect(detail.locator('#retry-provider')).toHaveCount(0);
  await steer(page, {draw: 'ok'});
  await expect.poll(async () => { await detail.getByRole('button', {name: 'Try again'}).click({timeout: 1000}).catch(() => {}); return (await videoOf(page, id)).job.state; }, {timeout: 20000, intervals: [1500]}).toBe('complete');
  await detail.getByRole('button', {name: 'Open the piece with its video'}).click();
  await expect(page.locator('#reader-title')).toHaveText(name);
  await expect(player(page)).toBeVisible();
});

test('AC-V29: Processing asks the yes for the voice again before a new try', async ({page}) => {
  const name = title('Processing voice');
  const id = await makePiece(page, name);
  await setKey(page);
  await answers(page, [429]);
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'wide', voice: true, paid_usage_approved: true});
  await waitFor(page, id, 'failed');
  const sent = watch(page);
  await page.locator('.nav-item[data-view="jobs"]').click();
  await page.locator('.job-item').filter({hasText: name}).first().click();
  const detail = page.locator('#job-detail');
  await expect(detail).toContainText('Video failed');
  // The line stops at the step that failed.
  await expect(detail.locator('.stop.wait')).toHaveText('Voice');
  await expect(detail).toContainText('Gemini says that a limit of your account is reached.');
  await detail.getByRole('button', {name: 'Try again'}).click();
  await expect(detail.getByRole('alert')).toHaveText('Give your approval for Gemini first, or make the video without voice.');
  expect(sent).toHaveLength(0);
  await detail.getByRole('checkbox', {name: /Gemini reads this video aloud/}).check();
  await detail.getByRole('button', {name: 'Try again'}).click();
  await waitFor(page, id, 'complete');
  expect(sent.map(item => item.body)).toEqual([{paid_usage_approved: true, voice_service: 'gemini'}]);
});

// The reason that the service gives decides what the person is told to do. Its own code is there for a person who helps.
for (const [status, code, service, words] of [
  [429, 'rate_limit_exceeded', 'gemini', 'Gemini says that it got too many requests in a short time. Wait a minute, then try again.'],
  [429, 'quota_exceeded', 'gemini', 'Gemini says that the limit of your account for today is used up. Try again tomorrow, or change to a paid or higher plan at Gemini.'],
  [402, 'organization_balance_exhausted', 'soniox', 'Soniox says that your account has no credit left, or that its budget is used up. Add credit or check the billing at Soniox, then try again.'],
  [403, 'permission_denied', 'gemini', 'Gemini does not allow this use for your account. Check the billing and the permissions of the key at Gemini, then try again.'],
]) test(`AC-V29: a refusal with ${code} says what to do about it`, async ({page}) => {
  const name = title('Refusal');
  const id = await makePiece(page, name);
  await setKey(page);
  await setSonioxKey(page);
  await answers(page, [{status, body: service === 'soniox' ? {error_type: code, error_message: 'SERVICE WORDS'} : {error: {code, message: 'SERVICE WORDS'}}}]);
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'upright', voice: true, voice_service: service, paid_usage_approved: true});
  await waitFor(page, id, 'failed');
  await openPiece(page, name);
  await expect(panel(page)).toContainText(words);
  await expect(button(page, 'Make without voice')).toBeVisible();
  await expect(panel(page).getByText('Replace the key')).toHaveCount(0);
  await page.locator('.nav-item[data-view="jobs"]').click();
  await page.locator('.job-item').filter({hasText: name}).first().click();
  const detail = page.locator('#job-detail');
  await expect(detail).toContainText(words);
  await expect(detail.locator('.stop.wait')).toHaveText('Voice');
  await detail.getByText('Technical details').click();
  await expect(detail.locator('.diagnostic-log')).toBeVisible();
  expect(JSON.parse(await detail.locator('.diagnostic-log').innerText())).toEqual({service: service === 'soniox' ? 'Soniox' : 'Gemini', status, code});
  expect(await detail.innerText()).not.toContain('SERVICE WORDS');
});

test('AC-V29: with a paid text AI the words of the dialog name both, and "Make without voice" still asks for the text AI', async ({page}) => {
  const name = title('Paid text AI');
  const id = await makePiece(page, name);
  await setKey(page);
  await answers(page, [401]);
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'upright', voice: true, paid_usage_approved: true});
  await waitFor(page, id, 'failed');
  // The library says that a paid provider made the piece.
  await page.route('**/api/library**', async route => { const answer = await route.fetch(); if (!/json/.test(answer.headers()['content-type'] || '')) return route.fulfill({response: answer}); const body = await answer.json(); for (const item of body.generations || []) if (item.id === id) item.provider = 'deepseek'; await route.fulfill({response: answer, json: body}); });
  const sent = watch(page);
  await openPiece(page, name);
  await expect(panel(page).getByRole('checkbox', {name: 'I approve API requests for this video, and that Gemini reads it aloud. Hosted providers and Gemini can charge.'})).toBeVisible();
  await button(page, 'Make without voice').click();
  await expect(dialog(page).getByRole('radio', {name: /^Off/})).toBeChecked();
  await expect(dialog(page).getByRole('checkbox', {name: 'I approve API requests for this video. Hosted providers may charge.'})).not.toBeChecked();
  expect(sent).toHaveLength(0);
});

test('AC-V18: every word is there in Vietnamese and in English, for every code of a failure', async ({page}) => {
  await page.goto('/#library');
  const texts = await page.evaluate(() => {
    const flat = (value, path = '') => typeof value === 'object' ? Object.entries(value).flatMap(([key, item]) => flat(item, `${path}.${key}`)) : [[path, typeof value === 'function' ? value('Gemini', 'Gemini', '1 MB') : value]];
    return {en: flat(VIDEO_TEXT.en), vi: flat(VIDEO_TEXT.vi), errors: Object.keys(VIDEO_TEXT.vi.errors), ai: Object.keys(AI_CODES)};
  });
  expect(texts.vi.map(([key]) => key)).toEqual(texts.en.map(([key]) => key));
  const codes = ['cancelled', 'too_few_ideas', 'script_refused', 'voice_not_set_up', 'voice_key_refused', 'voice_not_allowed', 'voice_limit', 'voice_limit_short', 'voice_limit_day', 'voice_no_credit', 'voice_failed', 'voice_unknown', 'voice_bad_clip', 'paid_approval', 'browser_missing', 'browser_old', 'browser_lacks_feature', 'text_does_not_fit', 'drawing_stopped', 'drawing_still', 'drawing_wrong_length', 'too_large', 'ffmpeg_missing', 'sound_bad', 'storage', 'running'];
  for (const code of codes) expect(texts.errors, code).toContain(code);
  for (const code of ['authentication', 'budget', 'configuration', 'invalid_output', 'missing_dependency', 'provider_failed', 'timeout', 'quota', 'rate_limit', 'temporary', 'processing_failed', 'answer_too_large']) expect(texts.ai, code).toContain(code);
  const same = new Set(['.off']);
  const english = new Map(texts.en);
  for (const [key, value] of texts.vi) {
    if (same.has(key)) continue;
    expect(value, key).not.toBe(english.get(key));
    expect(value, key).not.toMatch(/\b(the|video is|your|voice|script|upright|wide|again|with|and)\b/i);
  }
});

test('AC-V18: with Vietnamese explanations the piece, the dialog, a failure and Processing are in English (Q-01), and the dialog works with the keyboard', async ({page}) => {
  const name = title('Keyboard piece');
  const id = await makePiece(page, name);
  await language(page, 'vi');
  await openPiece(page, name);
  const action = button(page, 'Make summary video');
  await action.focus();
  await page.keyboard.press('Enter');
  await expect(dialog(page)).toHaveAccessibleName('Make summary video');
  await expect(dialog(page)).toHaveAttribute('lang', 'en');
  expect(await dialog(page).innerText()).not.toMatch(VIETNAMESE);
  await expect(dialog(page).getByRole('radio', {name: /^Upright 9:16/})).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(dialog(page).getByRole('radio', {name: /^Wide 16:9/})).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(dialog(page)).toBeHidden();
  await expect(action).toBeFocused();
  await page.keyboard.press('Enter');
  // The dialog asks the engine before it opens; the keys are for it, not for the page behind it.
  await expect(dialog(page).getByRole('radio', {name: /^Upright 9:16/})).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(dialog(page).getByRole('radio', {name: /^Wide 16:9/})).toBeChecked();
  await steer(page, {draw: 'drawing_still'});
  await page.keyboard.press('Enter');
  await expect(panel(page)).toContainText('Video failed', {timeout: 15000});
  await expect(panel(page)).toContainText('A part of the video did not move, so the video was not saved. Try again.');
  await expect(panel(page)).toHaveAttribute('lang', 'en');
  expect(await panel(page).innerText()).not.toMatch(VIETNAMESE);
  await steer(page, {draw: 'ok', file: MP4('wide')});
  await button(page, 'Try again').focus();
  await page.keyboard.press('Enter');
  await waitFor(page, id, 'complete');
  await expect(player(page)).toHaveAccessibleName(`Summary video: ${name}, Wide 16:9`);
  // Numbers are written the English way too.
  await expect(panel(page)).toContainText('0.1 MB');
  expect(await panel(page).innerText()).not.toMatch(VIETNAMESE);
  // The player is reached and started with the keyboard alone.
  await player(page).focus();
  await page.keyboard.press('Space');
  await expect.poll(() => player(page).evaluate(node => node.paused)).toBe(false);
  await page.keyboard.press('Space');
  await page.locator('.nav-item[data-view="jobs"]').click();
  await page.locator('.job-item').filter({hasText: name}).first().click();
  await expect(page.locator('#job-detail')).toContainText('Summary video · Wide 16:9 · no voice');
  expect(await page.locator('#job-detail').innerText()).not.toMatch(VIETNAMESE);
});

/* A new try that fails before the page has seen it run: the engine's answers wait until the job has ended again. */
for (const place of ['the panel', 'Processing']) test(`AC-V29: one yes is for one request: a try that fails at once leaves an empty tick in ${place}`, async ({page}) => {
  const name = title('One yes');
  const id = await makePiece(page, name);
  await setKey(page);
  await answers(page, [401, 401]);
  await call(page, `/api/generations/${id}/video`, 'POST', {format: 'upright', voice: true, paid_usage_approved: true});
  await waitFor(page, id, 'failed');
  const asked = await voiceRequests(page);
  const area = place === 'Processing' ? page.locator('#job-detail') : panel(page);
  if (place === 'Processing') {
    await page.locator('.nav-item[data-view="jobs"]').click();
    await page.locator('.job-item').filter({hasText: name}).first().click();
  } else await openPiece(page, name);
  await expect(area).toContainText('Gemini did not accept the key.');
  const job = (await videoOf(page, id)).job.id;
  const ended = async route => {
    if (route.request().method() !== 'GET') return route.fallback();
    for (;;) {
      const state = (await (await page.request.get(`/api/jobs/${job}`)).json()).state;
      if (['failed', 'complete'].includes(state)) return route.fallback();
      await new Promise(resolve => setTimeout(resolve, 50));
    }
  };
  await page.route('**/api/jobs', ended);
  await page.route(`**/api/generations/${id}/video`, ended);
  const sent = watch(page), yes = area.getByRole('checkbox', {name: /^I approve that Gemini/});
  await yes.check();
  await area.getByRole('button', {name: 'Try again'}).click();
  await expect.poll(() => voiceRequests(page)).toBe(asked + 1);
  await waitFor(page, id, 'failed');
  await expect(yes).toBeVisible();
  await expect(yes).not.toBeChecked();
  await area.getByRole('button', {name: 'Try again'}).click();
  await expect(area.getByRole('alert')).toHaveText('Give your approval for Gemini first, or make the video without voice.');
  expect(sent).toHaveLength(1);
  expect(await voiceRequests(page)).toBe(asked + 1);
});

test('titles go in as text, and a deck has the same action', async ({page}) => {
  const name = '<img src=x onerror="window.hurt=1">Deck <b>video</b>';
  const id = await makePiece(page, name, {output: 'lecture'});
  await makeVideo(page, id, 'wide');
  await openPiece(page, name);
  await expect(player(page)).toHaveAccessibleName(`Summary video: ${name}, Wide 16:9`);
  // While the slides are edited, the panel and its action step aside.
  await page.locator('#reader-edit').click();
  await expect(panel(page)).toBeHidden();
  await expect(page.locator('#reader-video')).toBeHidden();
  await page.locator('#edit-cancel').click();
  await expect(player(page)).toBeVisible();
  // The person can close the panel, and the pages keep their full width.
  await button(page, 'Summary video').click();
  await expect(panel(page)).toBeHidden();
  await expect(button(page, 'Summary video')).toHaveAttribute('aria-expanded', 'false');
  await page.locator('.nav-item[data-view="jobs"]').click();
  await page.locator('.job-item').filter({hasText: 'Deck'}).first().click();
  await expect(page.locator('#job-detail')).toContainText(name);
  expect(await page.evaluate(() => window.hurt)).toBeUndefined();
  await prefer(page, {language: 'en'});
});
