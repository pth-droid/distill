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

test('home opens ready for a link and submits saved defaults with Enter', async ({page, request}) => {
  await page.goto('/#settings');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.locator('#settings-language').selectOption('en');
  await page.locator('#settings-level').selectOption('advanced');
  await page.locator('#settings-provider').selectOption('codex');
  await page.getByRole('button', {name: 'Save preferences', exact: true}).click();
  await expect(page.locator('#notice')).toContainText('Preferences saved');

  await page.goto('/');
  await expect(page.getByRole('heading', {name: 'What do you want to make?', exact: true})).toBeVisible();
  await expect(page.locator('#view-library')).toBeHidden();
  await expect(page.locator('#video-url')).toBeFocused();
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('#page-options')).not.toHaveAttribute('open');
  await expect(page.locator('#new-language')).toBeHidden();
  await expect(page.locator('#defaults-summary')).toContainText('English');
  await expect(page.locator('#defaults-summary')).toContainText('Advanced');
  await expect(page.locator('#defaults-label')).toHaveText('Using your saved defaults');

  await page.locator('#video-url').fill(videoUrl);
  const sent = page.waitForRequest(req => req.method() === 'POST' && req.url().endsWith('/api/jobs'));
  await page.locator('#video-url').press('Enter');
  const payload = (await sent).postDataJSON();
  expect(payload.preferences).toMatchObject({language: 'en', knowledge_level: 'advanced', provider: 'codex'});
  await expect(page.locator('#view-jobs')).toBeVisible();
  await expect(page.locator('#job-detail')).toContainText('English');
  const jobs = await (await request.get('/api/jobs')).json();
  const job = jobs.jobs.find(item => item.input.url === videoUrl);
  expect(job.input.preferences).toMatchObject({language: 'en', knowledge_level: 'advanced', provider: 'codex'});
  await page.getByRole('button', {name: 'Cancel processing', exact: true}).click();
  await expect(page.locator('#job-detail .job-stage strong')).toHaveText('Cancelled');
});

// Holds the first answer of GET /api/settings until the test lets it go.
async function holdSettings(page) {
  let answer;
  const held = new Promise(resolve => { answer = resolve; });
  await page.route('**/api/settings', async route => { if (route.request().method() === 'GET') await held; await route.continue(); });
  return answer;
}

test('choices made on Create before the saved settings arrive stay, and are the ones sent', async ({page, request}) => {
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  const output = saved.output_format === 'lecture' ? 'page' : 'lecture';
  const answer = await holdSettings(page);
  await page.goto('/');
  await page.locator('#video-url').fill(videoUrl);
  await page.locator(`[data-output="${output}"]`).click();
  await page.getByText('Options for this page', {exact: true}).click();
  // Language, level and AI are chosen with the chips, which show only once the saved settings are here.
  await expect(page.locator('[data-pick]')).toHaveCount(0);
  await expect(page.locator('#new-language')).toBeHidden();
  await page.locator('#learning-goal').fill('An early goal.');
  await page.locator('#source-language').fill('ko');
  await expect(page.locator('#create-button')).toBeDisabled();
  answer();

  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator(`[data-output="${output}"]`)).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#create-button')).toHaveText(output === 'lecture' ? 'Create lecture slides' : 'Create interactive page');
  await expect(page.locator('#learning-goal')).toHaveValue('An early goal.');
  await expect(page.locator('#source-language')).toHaveValue('ko');
  await expect(page.locator('#defaults-label')).toHaveText('Using options for this page');
  // What was not touched still comes from the saved settings.
  await expect(page.locator('#new-language')).toHaveValue(saved.language);
  await expect(page.locator('#new-level')).toHaveValue(saved.knowledge_level);
  await expect(page.locator('#new-provider')).toHaveValue(saved.provider);

  await page.route('**/api/jobs', route => route.request().method() === 'POST' ? route.fulfill({status: 503, json: {detail: 'Not sent by this test.'}}) : route.continue());
  const sent = page.waitForRequest(req => req.method() === 'POST' && req.url().endsWith('/api/jobs'));
  await page.locator('#create-button').click();
  expect((await sent).postDataJSON().preferences).toMatchObject({output_format: output, language: saved.language, learning_goal: 'An early goal.', source_language: 'ko', knowledge_level: saved.knowledge_level});

  // The early choices are for this page only: the saved defaults come back on request.
  await page.getByRole('button', {name: 'Use saved defaults', exact: true}).click();
  await expect(page.locator(`[data-output="${saved.output_format || 'page'}"]`)).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#source-language')).toHaveValue(saved.source_language || '');
  await expect(page.locator('#learning-goal')).toHaveValue(saved.learning_goal || '');
  await expect(page.locator('#defaults-label')).toHaveText('Using your saved defaults');
});

test('Use saved defaults, pressed before the saved settings arrive, drops the early choices', async ({page, request}) => {
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  const output = saved.output_format === 'lecture' ? 'page' : 'lecture';
  const answer = await holdSettings(page);
  await page.goto('/');
  await page.locator(`[data-output="${output}"]`).click();
  await page.getByText('Options for this page', {exact: true}).click();
  await page.locator('#learning-goal').fill('A goal to drop.');
  await page.locator('#source-language').fill('ko');
  await page.getByRole('button', {name: 'Use saved defaults', exact: true}).click();
  answer();
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator(`[data-output="${saved.output_format || 'page'}"]`)).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('#learning-goal')).toHaveValue(saved.learning_goal || '');
  await expect(page.locator('#source-language')).toHaveValue(saved.source_language || '');
  await expect(page.locator('#new-language')).toHaveValue(saved.language);
  await expect(page.locator('#defaults-label')).toHaveText('Using your saved defaults');
});

test('options affect one page and can return to saved defaults', async ({page, request}) => {
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  await page.getByText('Options for this page', {exact: true}).click();
  const language = saved.language === 'en' ? 'vi' : 'en';
  await page.locator('[data-pick="language"]').selectOption(language);
  await page.locator('#learning-goal').fill('Understand the main connections.');
  await expect(page.locator('#defaults-label')).toHaveText('Using options for this page');
  await expect(page.locator('#defaults-summary')).toContainText('Learning goal set');
  const unchanged = (await (await request.get('/api/settings')).json()).preferences;
  expect(unchanged).toEqual(saved);
  await page.getByRole('button', {name: 'Use saved defaults', exact: true}).click();
  await expect(page.locator('#new-language')).toHaveValue(saved.language);
  await expect(page.locator('#learning-goal')).toHaveValue(saved.learning_goal);
  await expect(page.locator('#page-options')).not.toHaveAttribute('open');
  await expect(page.locator('#defaults-label')).toHaveText('Using your saved defaults');

  await page.getByRole('button', {name: 'Edit defaults', exact: true}).click();
  await expect(page.locator('#view-settings')).toBeVisible();
  await page.getByRole('link', {name: 'Distill home', exact: true}).click();
  await expect(page.locator('#view-new')).toBeVisible();
  await expect(page.locator('#video-url')).toBeFocused();
});

test('settings must load before a page can start', async ({page}) => {
  let release;
  const pending = new Promise(resolve => { release = resolve; });
  await page.route('**/api/settings', async route => {
    await pending;
    await route.continue();
  });
  await page.goto('/');
  await expect(page.locator('#view-new')).toBeVisible();
  await expect(page.locator('#create-button')).toBeDisabled();
  await expect(page.locator('#defaults-label')).toContainText('Loading');
  await page.locator('#video-url').fill(videoUrl);
  release();
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('#video-url')).toHaveValue(videoUrl);
});

test('unavailable settings keep the start action disabled', async ({page}) => {
  await page.route('**/api/settings', route => route.fulfill({status: 503, json: {detail: 'Settings unavailable.'}}));
  await page.goto('/');
  await expect(page.locator('#new-error')).toContainText('Refresh the app');
  await expect(page.locator('#create-button')).toBeDisabled();
  await expect(page.locator('#defaults-label')).toHaveText('Saved settings are unavailable');
});

test('API approval stays visible outside the collapsed options', async ({page}) => {
  await page.route('**/api/settings', async route => {
    const response = await route.fetch();
    const settings = await response.json();
    settings.preferences.provider = 'deepseek';
    settings.preferences.allow_paid_llm = false;
    await route.fulfill({json: settings});
  });
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('#page-options')).not.toHaveAttribute('open');
  await expect(page.locator('#new-paid')).toBeVisible();
  await expect(page.locator('#new-paid')).not.toBeChecked();
  await expect(page.locator('#defaults-summary')).toContainText('DeepSeek');
});

test('a saved "without approval" choice is turned off, and the start page asks again', async ({page, request}) => {
  await page.goto('/');
  const token = await page.evaluate(() => document.querySelector('meta[name="distill-token"]').content);
  expect((await request.put('/api/settings', {headers: {'x-distill': token}, data: {allow_paid_llm: true}})).ok()).toBeTruthy();
  await page.reload();
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect.poll(async () => (await (await request.get('/api/settings')).json()).preferences.allow_paid_llm).toBe(false);
  await page.goto('/#settings/defaults');
  await expect(page.locator('#allow-paid')).toHaveCount(0);
});

test('mobile home keeps the link and start button in view and supports other sources', async ({page}) => {
  await page.setViewportSize({width: 390, height: 844});
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('#video-url')).toBeInViewport();
  await expect(page.locator('#create-button')).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.screenshot({path: '.feasibility/screenshots/start-mobile.png', fullPage: true});
  await page.locator('[data-input="file"]').click();
  // One File tab with a drop zone replaces the two file tabs (change local-sources); the zone opens the file field.
  await expect(page.locator('#drop-zone')).toBeVisible();
  await expect(page.locator('#source-file')).toHaveAttribute('required');
  await expect(page.locator('#video-url')).not.toHaveAttribute('required');
  await page.locator('[data-input="file"]').click();
  await expect(page.locator('#import-help')).toHaveText('Audio up to 1 GB.');
  await expect(page.locator('#import-url-row')).toBeHidden();
  await page.locator('[data-input="youtube"]').click();
  await expect(page.locator('#video-url')).toBeVisible();
  await expect(page.locator('#video-url')).toHaveAttribute('required');
  await expect(page.locator('#source-file')).not.toHaveAttribute('required');
  await page.locator('.nav-item[data-view="library"]').click();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.getByRole('button', {name: 'New learning page'}).click();
  await expect(page.locator('#view-new')).toBeVisible();
});

test('desktop home and explicit navigation work after reload', async ({page}) => {
  await page.setViewportSize({width: 1440, height: 900});
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await expect(page.locator('.nav-item[data-view="new"]')).toHaveClass(/active/);
  await expect(page.locator('#create-button')).toBeInViewport();
  await page.screenshot({path: '.feasibility/screenshots/start-desktop.png', fullPage: true});
  await page.goto('/#library');
  await expect(page.locator('#view-library')).toBeVisible();
  await page.reload();
  await expect(page.locator('#view-library')).toBeVisible();
  await page.goto('/#unknown');
  await expect(page.locator('#view-new')).toBeVisible();
  await page.goto('/');
  await page.reload();
  await expect(page.locator('#view-new')).toBeVisible();
});

test('Ctrl+V pastes a link on the start page even when the field is not focused', async ({page}) => {
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  await page.locator('#video-url').blur();
  await page.evaluate(link => {
    const data = new DataTransfer();
    data.setData('text/plain', link);
    document.body.dispatchEvent(new ClipboardEvent('paste', {clipboardData: data, bubbles: true, cancelable: true}));
  }, videoUrl);
  await expect(page.locator('#video-url')).toHaveValue(videoUrl);
  await expect(page.locator('#video-url')).toBeFocused();
});

test('the Paste button fills the link field from the clipboard', async ({page, context}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.goto('/');
  await expect(page.getByRole('button', {name: 'Paste link', exact: true})).toBeVisible();
  await expect(page.locator('#paste-button')).toHaveText('');
  await page.evaluate(link => navigator.clipboard.writeText(link), videoUrl);
  await page.locator('#paste-button').click();
  await expect(page.locator('#video-url')).toHaveValue(videoUrl);
});

test('the default chips change the options for one page', async ({page, request}) => {
  await page.goto('/');
  await expect(page.locator('#create-button')).toBeEnabled();
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  const language = saved.language === 'en' ? 'vi' : 'en';
  const level = saved.knowledge_level === 'advanced' ? 'beginner' : 'advanced';
  await page.locator('#defaults-summary [data-pick="language"]').selectOption(language);
  await expect(page.locator('#new-language')).toHaveValue(language);
  await expect(page.locator('#defaults-summary [data-pick="language"]')).toHaveValue(language);
  await page.locator('#defaults-summary [data-pick="knowledge_level"]').selectOption(level);
  await expect(page.locator('#new-level')).toHaveValue(level);
  await expect(page.locator('#defaults-label')).toHaveText('Using options for this page');
  const unchanged = (await (await request.get('/api/settings')).json()).preferences;
  expect(unchanged).toEqual(saved);
  await page.getByText('Options for this page', {exact: true}).click();
  await page.getByRole('button', {name: 'Use saved defaults', exact: true}).click();
  await expect(page.locator('#defaults-label')).toHaveText('Using your saved defaults');
  await expect(page.locator('#defaults-summary [data-pick="language"]')).toHaveValue(saved.language);
});
