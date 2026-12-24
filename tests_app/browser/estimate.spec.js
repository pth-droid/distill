const {test: base, expect} = require('@playwright/test');

const test = base.extend({
  restorePreferences: [async ({request}, use) => {
    const saved = (await (await request.get('/api/settings')).json()).preferences;
    const html = await (await request.get('/')).text();
    const token = html.match(/name="distill-token" content="([^"]+)"/)[1];
    try { await use(); }
    finally {
      const response = await request.put('/api/settings', {data: saved, headers: {'x-distill': token}});
      expect(response.ok()).toBeTruthy();
    }
  }, {auto: true}],
});

const videoUrl = 'https://www.youtube.com/watch?v=jNQXAC9IVRw';

async function post(request, data) {
  const html = await (await request.get('/')).text();
  const token = html.match(/name="distill-token" content="([^"]+)"/)[1];
  return request.post('/api/estimate', {data, headers: {'x-distill': token}});
}

test('the engine estimates a transcript from its size, with the built-in rate', async ({request}) => {
  // 14,000 characters are 1,000 seconds of speech: 150 s fixed + 0.6 x 1000 for a subscription tool.
  const response = await post(request, {file: {kind: 'transcript', extension: 'txt', size: 14000}, preferences: {provider: 'codex', output_format: 'page'}});
  expect(response.ok()).toBeTruthy();
  expect(await response.json()).toEqual({seconds: 750, source_seconds: 1000, basis: 'default'});
  const lecture = await (await post(request, {file: {kind: 'transcript', extension: 'txt', size: 14000}, preferences: {provider: 'codex', output_format: 'lecture'}})).json();
  expect(lecture.seconds).toBeGreaterThan(750);
});

test('the engine refuses a link that is not a YouTube link and a body with no source', async ({request}) => {
  expect((await post(request, {url: 'https://example.com/a'})).status()).toBe(422);
  expect((await post(request, {})).status()).toBe(422);
});

test('a pasted link shows a time rounded to 5 minutes, and a lecture takes longer', async ({page}) => {
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('#estimate')).toBeHidden();
  await page.locator('#video-url').fill(videoUrl);
  await expect(page.locator('#estimate')).toContainText(/^About (\d+ min|\d+ h( \d+ min)?) until your page is ready · rough estimate$/);
  const minutes = async () => {
    const match = (await page.locator('#estimate').innerText()).match(/About (?:(\d+) h)? ?(?:(\d+) min)?/);
    return Number(match[1] || 0) * 60 + Number(match[2] || 0);
  };
  const page_ = await minutes();
  expect(page_ % 5).toBe(0);
  await page.getByRole('button', {name: /Lecture slides/}).click();
  await expect(page.locator('#estimate')).toContainText('until your slides are ready');
  expect(await minutes()).toBeGreaterThan(page_);
  await page.locator('#video-url').fill('');
  await expect(page.locator('#estimate')).toBeHidden();
});

test('the estimate rounds to 5 minutes and says when the length is unknown', async ({page}) => {
  let seconds = 100;
  await page.route('**/api/estimate', route => route.fulfill({json: {seconds, source_seconds: 600, basis: 'history'}}));
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.locator('#video-url').fill(videoUrl);
  await expect(page.locator('#estimate')).toHaveText('Under 5 min until your page is ready · based on your earlier pages');
  seconds = 4500;
  await page.locator('#video-url').fill(videoUrl + '&t=1');
  await expect(page.locator('#estimate')).toHaveText('About 1 h 15 min until your page is ready · based on your earlier pages');
  seconds = null;
  await page.locator('#video-url').fill(videoUrl + '&t=2');
  await expect(page.locator('#estimate')).toHaveText('The video length could not be read, so there is no time estimate.');
});

test('a chosen file shows an estimate and a cleared file hides it', async ({page}) => {
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.locator('[data-input="file"]').click();
  await page.locator('#source-file').setInputFiles({name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.alloc(14000, 'a')});
  await expect(page.locator('#estimate')).toContainText(/^About \d+ min until your page is ready/);
  await page.locator('[data-input="youtube"]').click();
  await expect(page.locator('#estimate')).toBeHidden();
});
