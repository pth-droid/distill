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
  // Claude Code is offered once its tool is found (the test engine finds a stand-in at least). Codex is not offered
  // for pictures in this release: it is not in the list, and the API refuses it.
  expect(can).toMatchObject({[CLAUDE]: true, [PLAIN]: false, claude_code: true});
  expect(can.codex).toBeUndefined();

  await lab.open(page, '#settings/ai');
  const select = page.locator('#settings-picture-provider');
  // The list is filled when the settings arrive; wait for it before reading it.
  await expect(select).toContainText('Claude Vision · claude-haiku-5-5');
  await expect(select).toHaveValue('off');
  const texts = await select.locator('option').allTextContents();
  expect(texts[0]).toBe('Off (default)');
  expect(texts).toContain('Claude Vision · claude-haiku-5-5');
  expect(texts).toContain('Claude · sonnet');
  expect(texts.some(text => /Codex/.test(text))).toBe(false);
  expect(texts.some(text => /Plain Gateway/.test(text))).toBe(false);
  await expect(page.locator('#picture-reading')).toContainText('Picture model provider');
  // The choice sits in the AI Analyzer section, and says what it is for and at which effort it runs.
  await expect(page.locator('#settings-ai #picture-reading')).toBeVisible();
  await expect(page.locator('#picture-reading')).toContainText('look at the pictures of a video');
  await expect(page.locator('#picture-reading')).toContainText('always uses Low reasoning effort');
  await expect(page.locator('#settings-picture-ask')).toBeChecked();
  // The API refuses a provider that cannot read pictures, whatever the page offers.
  const refused = await lab.put({picture_provider: PLAIN});
  expect(refused.status).toBe(409);
  expect((await lab.put({picture_provider: 'codex'})).status).toBe(409);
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
  await lab.open(page, '#settings/ai');
  await expect(page.locator('#picture-reading h3')).toHaveText('Đọc ảnh chụp màn hình');
  await expect(page.locator('#picture-reading label[for="settings-picture-provider"]')).toHaveText('Nhà cung cấp mô hình đọc ảnh');
  await expect(page.locator('#picture-reading')).toContainText('Dùng để app nhìn hình trong video');
  await expect(page.locator('#picture-reading')).toContainText('luôn chạy ở mức suy luận Low');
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
  await lab.open(page, '#settings/ai');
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

// Change subscription-pictures: Claude Code as the picture provider (Codex is not offered in this release). The picture calls here are answered
// by the test engine; no subscription tool is started.
for (const [language, words] of [
  ['en', {title: 'Send pictures of the video to an AI service?', usage: 'Usage limits', leave: 'Pictures of this video leave this computer and go to Claude.', limits: 'usage limits', codex: 'Codex', claudeNone: 'started with no tools'}],
  ['vi', {title: 'Gửi ảnh chụp của video tới dịch vụ AI?', usage: 'Giới hạn sử dụng', leave: 'Ảnh chụp của video này sẽ rời khỏi máy tính và được gửi tới Claude.', limits: 'giới hạn sử dụng', codex: 'Codex', claudeNone: 'không có công cụ nào'}],
]) {
  test(`a subscription provider is listed for pictures, and Settings and the card say what it means (${language})`, async ({page, lab}) => {
    await lab.prepare(language);
    // A tall page, so that the bar "Unsaved changes" does not cover the text in the screenshots.
    await page.setViewportSize({width: 1100, height: 1500});
    await lab.open(page, '#settings/ai');
    const select = page.locator('#settings-picture-provider');
    await expect(select).toContainText('Claude · sonnet');
    const hint = page.locator('#settings-picture-subscription-hint');
    await expect(hint).toBeHidden();
    // Claude Code: pictures leave, calls count against the usage limits, and the tool is started with no tools (the app checks what it reports).
    await select.selectOption('claude_code');
    await expect(hint).toBeVisible();
    await expect(hint).toContainText(words.limits);
    await expect(hint).toContainText(words.claudeNone);
    await expect(hint).not.toContainText(words.codex);
    await shot(page.locator('#picture-reading'), `setting-claude-${language}.png`);
    // Codex is not offered: no choice for it, no text about it anywhere in the picture settings.
    await expect(select.locator('option[value="codex"]')).toHaveCount(0);
    await expect(page.locator('#picture-reading')).not.toContainText(words.codex);
    await select.selectOption('off');
    await expect(hint).toBeHidden();
    // The choice saves, and the API accepts it.
    await select.selectOption('claude_code');
    await page.locator('#settings-form button[type="submit"]').click();
    await expect(page.locator('#notice')).toBeVisible();
    expect((await lab.get()).preferences.picture_provider).toBe('claude_code');
    await lab.open(page, '#settings/ai');
    await expect(select).toHaveValue('claude_code');
    await expect(hint).toBeVisible();

    // The card: pictures leave this computer, the calls count against the usage limits, and there is no money figure,
    // even when a price was saved for this very provider and model.
    expect((await lab.put({picture_price: {provider: 'claude_code', model: 'sonnet', input_per_million: 3, output_per_million: 15}})).ok).toBeTruthy();
    const id = await lab.newJob({frame_count: 8});
    await lab.waitFor(id, 'awaiting_approval');
    await lab.openJob(page, id);
    const card = page.locator('#screen-approval');
    await expect(card).toBeVisible();
    await expect(card.locator('h3')).toContainText(words.title);
    await expect(page.locator('#screen-leave')).toHaveText(words.leave);
    await expect(page.locator('#screen-frames')).toHaveText('8');
    await expect(page.locator('#screen-provider')).toHaveText('Claude · sonnet');
    await expect(card.locator('dt', {hasText: words.usage})).toBeVisible();
    await expect(page.locator('#screen-usage')).toContainText(words.limits);
    await expect(page.locator('#screen-cost')).toHaveCount(0);
    expect(await card.innerText()).not.toMatch(/USD|\$|About|Khoảng/);
    await shot(card, `card-subscription-${language}.png`);
    const waiting = await lab.job(id);
    expect(waiting.approval).toMatchObject({kind: 'screen_pictures', provider: 'claude_code', model: 'sonnet', endpoint: 'subscription-cli', subscription: true, frames: 8, leaves_machine: true});
    expect(waiting.approval.estimate).toEqual({known: false});

    // The yes, with the tick: the frames are read and the next job has no card.
    await card.getByLabel(language === 'en' ? 'Do not ask again' : 'Không hỏi lại').check();
    await card.getByRole('button', {name: language === 'en' ? 'Send the pictures' : 'Đồng ý gửi ảnh'}).click();
    await lab.waitFor(id, 'complete');
    expect((await lab.job(id)).progress.message).toBe('Read 8 of 8 frames. Sent 8 to claude_code · sonnet.');
    const next = await lab.newJob({frame_count: 3});
    await lab.waitFor(next, 'complete');
    expect((await lab.job(next)).progress.message).toBe('Read 3 of 3 frames. Sent 3 to claude_code · sonnet.');
    // The tick stands for this tool and this model only: another provider asks again, with its own card.
    await lab.choose(CLAUDE);
    const other = await lab.newJob({frame_count: 3});
    await lab.waitFor(other, 'awaiting_approval');
    const otherCard = (await lab.job(other)).approval;
    expect(otherCard).toMatchObject({provider: CLAUDE});
    expect(otherCard.subscription).toBeUndefined();
  });
}

// Task A of change local-sources-r2: an empty model field is the default model of the tool (the cases above show it).
// The typed name "CLI default" is still the name of the tool's own model: the card names it as typed.
test('a typed CLI default stays CLI default on the card (the tool runs its own model)', async ({page, lab}) => {
  await lab.prepare('en');
  const before = (await lab.get()).preferences.claude_code_model || '';
  try {
    expect((await lab.put({claude_code_model: 'CLI default'})).ok).toBeTruthy();
    await lab.choose('claude_code');
    const id = await lab.newJob({frame_count: 2});
    await lab.waitFor(id, 'awaiting_approval');
    expect((await lab.job(id)).approval).toMatchObject({provider: 'claude_code', model: 'CLI default'});
    await lab.openJob(page, id);
    await expect(page.locator('#screen-provider')).toHaveText('Claude · CLI default');
  } finally {
    expect((await lab.put({claude_code_model: before})).ok).toBeTruthy();
  }
});
