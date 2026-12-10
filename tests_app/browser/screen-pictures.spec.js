const {test: base, expect} = require('@playwright/test');
const fs = require('fs');
const path = require('path');

// Task F3 of change video-analysis: the picture model provider setting and the approval card.
// No picture leaves the machine: the test engine answers every picture call itself, through the test-only job
// `screen_read_test` (POST /api/_test/screen-read-job). Set F3_SCREENSHOT_DIR to keep screenshots.
const SHOTS = process.env.F3_SCREENSHOT_DIR || '';
async function shot(target, name) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, {recursive: true});
  await target.screenshot({path: path.join(SHOTS, name)});
}

const CLAUDE = 'pic_claude';
const PLAIN = 'pic_plain';
const connections = {
  [CLAUDE]: {name: 'Claude Vision', endpoint: 'https://api.anthropic.com/v1', model: 'claude-haiku-5-5', protocol: 'anthropic'},
  [PLAIN]: {name: 'Plain Gateway', endpoint: 'http://127.0.0.1:1234/v1', model: 'anything-v2', protocol: 'openai'},
};

// API calls go through the page's own fetch, as the other specs do (see connection-kinds.spec.js).
const test = base.extend({
  lab: async ({page}, use) => {
    await page.goto('/');
    const api = (method, url, data) => page.evaluate(async ([method, url, data]) => {
      const token = document.querySelector('meta[name="distill-token"]').content;
      const response = await fetch(url, {method, headers: {'x-distill': token, 'content-type': 'application/json'}, body: data === undefined ? undefined : JSON.stringify(data)});
      let body = null;
      try { body = await response.json(); } catch (error) { body = null; }
      return {status: response.status, ok: response.ok, body};
    }, [method, url, data]);
    const get = async () => (await api('GET', '/api/settings')).body;
    const original = (await get()).preferences;
    const put = data => api('PUT', '/api/settings', data);
    const jobs = [];
    const lab = {
      api,
      get,
      put,
      async prepare(language) {
        expect((await put({language, api_connections: {...original.api_connections, ...connections}})).ok).toBeTruthy();
      },
      async choose(id) {
        expect((await put({picture_provider: id})).ok).toBeTruthy();
      },
      async newJob(data = {}) {
        const response = await api('POST', '/api/_test/screen-read-job', data);
        expect(response.ok).toBeTruthy();
        jobs.push(response.body.id);
        return response.body.id;
      },
      async job(id) {
        return (await api('GET', `/api/jobs/${id}`)).body;
      },
      async waitFor(id, state) {
        await expect.poll(async () => (await lab.job(id)).state, {timeout: 25000, intervals: [300]}).toBe(state);
      },
      // A full page load: the page reads the saved language once, when it loads.
      async open(page, hash) {
        await page.goto('about:blank');
        await page.goto('/' + hash);
      },
      async openJob(page, id) {
        await lab.open(page, '#jobs');
        await page.locator(`[data-job="${id}"]`).click();
      },
    };
    try {
      await use(lab);
    } finally {
      await page.goto('/');
      for (const id of jobs) {
        const job = await lab.job(id);
        if (!['complete', 'failed', 'cancelled'].includes(job.state)) await api('POST', `/api/jobs/${id}/cancel`, {});
      }
      await put({picture_provider: 'off', picture_ask_before_send: true, picture_price: {}, language: original.language});
      const current = (await get()).preferences;
      for (const id of Object.keys(connections)) {
        if (current.api_connections[id]) await api('DELETE', `/api/connections/${id}`);
      }
    }
  },
});

test('picture reading is off by default and the choice lists only providers that can read pictures', async ({page, lab}) => {
  await lab.prepare('en');
  const settings = await lab.get();
  expect(settings.preferences.picture_provider ?? 'off').toBe('off');
  expect(settings.preferences.picture_ask_before_send ?? true).toBe(true);
  const can = Object.fromEntries(settings.picture_providers.map(option => [option.id, option.can_read]));
  expect(can).toMatchObject({[CLAUDE]: true, [PLAIN]: false, codex: false, claude_code: false});

  await lab.open(page, '#settings/defaults');
  const select = page.locator('#settings-picture-provider');
  // The list is filled when the settings arrive; wait for it before reading it.
  await expect(select).toContainText('Claude Vision · claude-haiku-5-5');
  await expect(select).toHaveValue('off');
  const texts = await select.locator('option').allTextContents();
  expect(texts[0]).toBe('Off (default)');
  expect(texts).toContain('Claude Vision · claude-haiku-5-5');
  expect(texts.some(text => /Plain Gateway|^Codex|^Claude ·/.test(text))).toBe(false);
  await expect(page.locator('#picture-reading')).toContainText('Picture model provider');
  await expect(page.locator('#settings-picture-ask')).toBeChecked();
  // The API refuses a provider that cannot read pictures, whatever the page offers.
  const refused = await lab.put({picture_provider: PLAIN});
  expect(refused.status).toBe(409);
  expect((await lab.get()).preferences.picture_provider ?? 'off').toBe('off');

  await select.selectOption(CLAUDE);
  await expect(page.locator('#settings-form')).toBeVisible();
  await page.locator('#settings-form button[type="submit"]').click();
  await expect(page.locator('#notice')).toContainText('Preferences saved');
  expect((await lab.get()).preferences.picture_provider).toBe(CLAUDE);
  await expect(select).toHaveValue(CLAUDE);
  await expect(page.locator('#settings-form')).toBeHidden();
  await shot(page.locator('#picture-reading'), 'setting-en.png');
});

test('the setting shows in Vietnamese when the language is Vietnamese', async ({page, lab}) => {
  await lab.prepare('vi');
  await lab.open(page, '#settings/defaults');
  await expect(page.locator('#picture-reading h3')).toHaveText('Đọc ảnh chụp màn hình');
  await expect(page.locator('#picture-reading label[for="settings-picture-provider"]')).toHaveText('Nhà cung cấp mô hình đọc ảnh');
  await expect(page.locator('#settings-picture-provider option').first()).toHaveText('Tắt (mặc định)');
  await shot(page.locator('#picture-reading'), 'setting-vi.png');
});

test('the card shows the frames, the provider and the sentence that pictures leave this machine, and nothing is sent before a yes', async ({page, lab}) => {
  await lab.prepare('vi');
  await lab.choose(CLAUDE);
  const id = await lab.newJob({frame_count: 12});
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  const card = page.locator('#screen-approval');
  await expect(card).toBeVisible();
  await expect(card.locator('h3')).toContainText('Gửi ảnh chụp của video tới dịch vụ AI?');
  await expect(page.locator('#screen-frames')).toHaveText('12');
  await expect(page.locator('#screen-provider')).toHaveText('Claude Vision · claude-haiku-5-5');
  await expect(page.locator('#screen-leave')).toHaveText('Ảnh chụp của video này sẽ rời khỏi máy tính và được gửi tới Claude Vision.');
  // No price is configured: no figure, and no invented one.
  await expect(page.locator('#screen-cost')).toHaveText('không ước tính được chi phí');
  await expect(card.getByLabel('Không hỏi lại')).not.toBeChecked();
  await expect(card.getByRole('button', {name: 'Đồng ý gửi ảnh'})).toBeVisible();
  await expect(card.getByRole('button', {name: 'Không gửi'})).toBeVisible();
  // The audio card and the transcript import are not shown for this job.
  await expect(page.getByRole('heading', {name: 'Approve audio transcription'})).toHaveCount(0);
  await expect(page.locator('#recover-form')).toHaveCount(0);
  await shot(card, 'card-vi.png');
  // The job waits: nothing was sent and nothing ends it.
  await page.waitForTimeout(2500);
  const waiting = await lab.job(id);
  expect(waiting.state).toBe('awaiting_approval');
  expect(waiting.approval).toMatchObject({kind: 'screen_pictures', approved: false, frames: 12, leaves_machine: true});
  expect(waiting.error).toBeNull();

  // English card, with a price the owner configured for this provider and model.
  expect((await lab.put({language: 'en', picture_price: {provider: CLAUDE, model: 'claude-haiku-5-5', input_per_million: 3, output_per_million: 15}})).ok).toBeTruthy();
  const priced = await lab.newJob({frame_count: 12});
  await lab.waitFor(priced, 'awaiting_approval');
  await lab.openJob(page, priced);
  await expect(page.locator('#screen-leave')).toHaveText('Pictures of this video leave this computer and go to Claude Vision.');
  // 12 frames x 1,459 in and 1,611 out at 3 and 15 dollars per million tokens.
  await expect(page.locator('#screen-cost')).toContainText('About 0.343 USD');
  await expect(page.getByLabel('Do not ask again')).toBeVisible();
  await shot(page.locator('#screen-approval'), 'card-en-with-price.png');
});

test('a refusal finishes the job without screen content and keeps the reason', async ({page, lab}) => {
  await lab.prepare('en');
  await lab.choose(CLAUDE);
  const id = await lab.newJob({frame_count: 3});
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  await page.getByLabel('Do not ask again').check();
  await page.getByRole('button', {name: 'Do not send'}).click();
  await lab.waitFor(id, 'complete');
  const job = await lab.job(id);
  expect(job.approval).toMatchObject({declined: true, approved: false});
  expect(job.progress.message).toContain('declined');
  expect(job.progress.message).not.toContain('Sent');
  // A refusal never turns the question off, even with the tick.
  expect((await lab.get()).preferences.picture_ask_before_send).toBe(true);
});

test('a yes with the tick sends the frames, the next job has no card, and the Settings switch brings the card back', async ({page, lab}) => {
  await lab.prepare('en');
  await lab.choose(CLAUDE);
  const first = await lab.newJob({frame_count: 3});
  await lab.waitFor(first, 'awaiting_approval');
  await lab.openJob(page, first);
  await page.getByLabel('Do not ask again').check();
  await page.getByRole('button', {name: 'Send the pictures'}).click();
  await lab.waitFor(first, 'complete');
  // The accounting of the job: frames sent, to which provider and which model.
  expect((await lab.job(first)).progress.message).toBe(`Read 3 of 3 frames. Sent 3 to ${CLAUDE} · claude-haiku-5-5.`);
  expect((await lab.get()).preferences.picture_ask_before_send).toBe(false);

  // The next job sends without a card.
  const second = await lab.newJob({frame_count: 4});
  await lab.waitFor(second, 'complete');
  const sent = await lab.job(second);
  expect(sent.progress.message).toBe(`Read 4 of 4 frames. Sent 4 to ${CLAUDE} · claude-haiku-5-5.`);
  expect(sent.approval ?? {}).toEqual({});

  // Still inside the caps: 100 frames of a one-hour video send 40.
  const long = await lab.newJob({frame_count: 100, duration_seconds: 3600});
  await lab.waitFor(long, 'complete');
  expect((await lab.job(long)).progress.message).toBe(`Read 40 of 100 frames. Sent 40 to ${CLAUDE} · claude-haiku-5-5.`);

  // The Settings switch turns the question on again.
  await lab.open(page, '#settings/defaults');
  const ask = page.locator('#settings-picture-ask');
  await expect(ask).not.toBeChecked();
  await shot(page.locator('#picture-reading'), 'setting-question-off.png');
  await ask.check();
  await page.locator('#settings-form button[type="submit"]').click();
  await expect(page.locator('#notice')).toContainText('Preferences saved');
  expect((await lab.get()).preferences.picture_ask_before_send).toBe(true);
  const third = await lab.newJob({frame_count: 3});
  await lab.waitFor(third, 'awaiting_approval');
  expect((await lab.job(third)).approval).toMatchObject({kind: 'screen_pictures', approved: false});
});

test('changing the choice asks again, and removing the chosen connection turns picture reading off', async ({lab}) => {
  await lab.prepare('en');
  await lab.choose(CLAUDE);
  expect((await lab.put({picture_ask_before_send: false})).ok).toBeTruthy();
  expect((await lab.get()).preferences.picture_ask_before_send).toBe(false);
  // A new choice never inherits "do not ask again".
  await lab.choose('off');
  expect((await lab.get()).preferences.picture_ask_before_send).toBe(true);
  await lab.choose(CLAUDE);
  expect((await lab.put({picture_ask_before_send: false})).ok).toBeTruthy();
  const removed = await lab.api('DELETE', `/api/connections/${CLAUDE}`);
  expect(removed.ok).toBeTruthy();
  const preferences = (await lab.get()).preferences;
  expect(preferences.picture_provider).toBe('off');
  expect(preferences.picture_ask_before_send).toBe(true);
});
